#include <windows.h>
#include <zlib.h>
#include <cstdio>
#include <cstdint>
#include <filesystem>
#include <mutex>
#include <stdexcept>
#include <string>
#include <vector>
#include "graphics.h"
#include "audio.h"
#include "network.h"
#include "browser.h"
#include <ruby.h>
#include <ruby/encoding.h>
#include <ruby/version.h>
#include "builtin.h"
#ifdef RGSS_VXA
#include "vxa_builtin.h"
#include "movie.h"
#endif

void init_rgss_types();
void init_win32_api();
void init_file_io(VALUE module);
extern "C" void init_runtime_json();

namespace {
bool initialized = false;
bool ever_initialized = false;
bool failed = false;
DWORD owner = 0;
std::vector<std::wstring> rtp_paths;
std::string data_encoding = "UTF-8";
std::vector<std::wstring> private_fonts;

std::mutex log_mutex;
std::wstring log_path;
size_t log_written = 0;
constexpr size_t log_limit = 8 * 1024 * 1024;
std::string failure_text;
HWND game_window = nullptr;

// The game folder is the current directory at startup; scripts may change it later.
void open_log() {
    wchar_t path[32768]{};
    GetFullPathNameW(L"rgssxp.log", 32768, path, nullptr);
    log_path = path;
    WIN32_FILE_ATTRIBUTE_DATA info{};
    if (GetFileAttributesExW(path, GetFileExInfoStandard, &info) && (info.nFileSizeHigh || info.nFileSizeLow > log_limit))
        MoveFileExW(path, (log_path.substr(0, log_path.size() - 4) + L".previous.log").c_str(), MOVEFILE_REPLACE_EXISTING);
}
void log_line(const std::string& text) {
    std::lock_guard<std::mutex> lock(log_mutex);
    if (log_path.empty()) open_log();
    if (log_written > log_limit) return;
    FILE* stream = nullptr;
    if (_wfopen_s(&stream, log_path.c_str(), L"ab") == 0 && stream) {
        fwrite(text.data(), 1, text.size(), stream);
        fwrite("\n", 1, 1, stream);
        log_written += text.size() + 1;
        if (log_written > log_limit) fputs("Log limit reached; later messages of this run are dropped\n", stream);
        fclose(stream);
    }
}
std::wstring message_text(const std::string& text) {
    int size = MultiByteToWideChar(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), nullptr, 0);
    std::wstring result(size, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), result.data(), size);
    for (auto& unit : result) if (!unit) unit = L' ';
    if (result.size() > 4000) result = result.substr(0, 4000) + L"...";
    return result;
}
// Automated runs set LUNETILE_TEST_BACKGROUND: nobody is there to close a dialog.
void show_dialog(const std::wstring& text, UINT icon) {
    wchar_t background[2]{};
    if (GetEnvironmentVariableW(L"LUNETILE_TEST_BACKGROUND", background, 2) == 1 && background[0] == L'1') return;
    wchar_t title[256]{};
    HWND parent = game_window && IsWindow(game_window) ? game_window : nullptr;
    if (!parent || !GetWindowTextW(parent, title, 256)) wcscpy_s(title, L"Lunetile");
    MessageBoxW(parent, text.c_str(), title, MB_OK | MB_SETFOREGROUND | icon);
}
void show_failure() {
    if (failure_text.empty()) return;
    show_dialog(message_text(failure_text) + L"\n\n" + log_path, MB_ICONERROR);
    failure_text.clear();
}
std::wstring wide(const char* bytes, UINT codepage) {
    if (!bytes || !*bytes) return {};
    int size = MultiByteToWideChar(codepage, MB_ERR_INVALID_CHARS, bytes, -1, nullptr, 0);
    if (!size) throw std::runtime_error("Invalid path encoding");
    std::wstring result(size, L'\0');
    MultiByteToWideChar(codepage, MB_ERR_INVALID_CHARS, bytes, -1, result.data(), size);
    result.resize(size - 1);
    return result;
}
std::string utf8(const std::wstring& text) {
    int size = WideCharToMultiByte(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), nullptr, 0, nullptr, nullptr);
    std::string result(size, '\0');
    WideCharToMultiByte(CP_UTF8, 0, text.data(), static_cast<int>(text.size()), result.data(), size, nullptr, nullptr);
    return result;
}
VALUE error_string(VALUE error) { return rb_funcall(error, rb_intern("full_message"), 0); }
VALUE error_summary(VALUE error) { return rb_funcall(rb_const_get(rb_cObject, rb_intern("RGSSXP")), rb_intern("error_text"), 1, error); }
bool ruby_failed(int status) {
    if (!status) return false;
    int formatting = 0;
    VALUE message = rb_protect(error_string, rb_errinfo(), &formatting);
    if (!formatting && RB_TYPE_P(message, T_STRING)) log_line(std::string(RSTRING_PTR(message), RSTRING_LEN(message)));
    else log_line("Ruby exception; full_message could not be formatted");
    int summarizing = 0;
    VALUE summary = rb_protect(error_summary, rb_errinfo(), &summarizing);
    failure_text = !summarizing && RB_TYPE_P(summary, T_STRING) ? std::string(RSTRING_PTR(summary), RSTRING_LEN(summary)) : "The game stopped because of a script error.";
    rb_set_errinfo(Qnil);
    failed = true;
    return true;
}
VALUE log_text(VALUE, VALUE text) {
    StringValue(text);
    log_line(std::string(RSTRING_PTR(text), RSTRING_LEN(text)));
    return Qnil;
}
VALUE script_dialog(VALUE, VALUE text) {
    StringValue(text);
    {
        std::string message(RSTRING_PTR(text), RSTRING_LEN(text));
        log_line("Dialog: " + message);
        show_dialog(message_text(message), 0);
    }
    RB_GC_GUARD(text);
    return Qnil;
}
// Facts needed to read a bug report. Folder names stay out of the log because players share it.
void log_environment() {
    OSVERSIONINFOW version{sizeof(version)};
    using Query = LONG(WINAPI*)(OSVERSIONINFOW*);
    auto query = reinterpret_cast<Query>(GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "RtlGetVersion"));
    if (query) query(&version);
    HMODULE module = nullptr;
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, reinterpret_cast<LPCWSTR>(&log_environment), &module);
    auto* base = reinterpret_cast<const unsigned char*>(module);
    auto* headers = reinterpret_cast<const IMAGE_NT_HEADERS*>(base + reinterpret_cast<const IMAGE_DOS_HEADER*>(base)->e_lfanew);
    char text[160];
    sprintf_s(text, "Lunetile for %s, build %08lx; Windows %lu.%lu.%lu; ",
#ifdef RGSS_VXA
        "VX Ace",
#else
        "XP",
#endif
        headers->FileHeader.TimeDateStamp, version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber);
    log_line(text + graphics_summary() + "; project text " + data_encoding);
}
VALUE inflate_source(VALUE, VALUE input) {
    StringValue(input);
    const uLong length = static_cast<uLong>(RSTRING_LEN(input));
    uLongf capacity = 4096;
    for (; capacity <= 128 * 1024 * 1024; capacity *= 2) {
        VALUE output = rb_str_new(nullptr, capacity);
        uLongf actual = capacity;
        uLong consumed = length;
        int status = uncompress2(reinterpret_cast<Bytef*>(RSTRING_PTR(output)), &actual,
                                 reinterpret_cast<const Bytef*>(RSTRING_PTR(input)), &consumed);
        RB_GC_GUARD(input);
        if (status == Z_OK) {
            if (consumed != length) rb_raise(rb_eRuntimeError, "Trailing bytes after zlib script");
            rb_str_set_len(output, actual); return output;
        }
        if (status != Z_BUF_ERROR) rb_raise(rb_eRuntimeError, "Invalid zlib script: %s", zError(status));
    }
    rb_raise(rb_eRuntimeError, "Inflated script exceeds 128 MiB");
}
VALUE decode_archive(VALUE, VALUE input, VALUE key_value) {
    StringValue(input);
    uint32_t key = NUM2UINT(key_value);
    long length = RSTRING_LEN(input);
    if (length > 128 * 1024 * 1024) rb_raise(rb_eArgError, "RGSSAD entry exceeds 128 MiB");
    VALUE output = rb_str_new(nullptr, length);
    const auto* source = reinterpret_cast<const unsigned char*>(RSTRING_PTR(input));
    auto* target = reinterpret_cast<unsigned char*>(RSTRING_PTR(output));
    for (long i = 0; i < length; ++i) {
        target[i] = source[i] ^ static_cast<unsigned char>(key >> ((i % 4) * 8));
        if (i % 4 == 3) key = key * 7 + 3;
    }
    RB_GC_GUARD(input);
    return output;
}
// Ruby exceptions remain inside rb_protect; no C++ owner is on the longjmp path.
VALUE evaluate_bootstrap(VALUE) {
    init_runtime_json();
    init_network();
    rb_eval_string(network_support);
    init_file_io(rb_const_get(rb_cObject, rb_intern("RGSSXP")));
    init_rgss_types();
    init_win32_api();
    rb_eval_string(value_types);
    rb_eval_string(data_types);
    rb_eval_string(text_support);
    rb_eval_string(script_compat_support);
    rb_eval_string(integer_map_support);
    init_bitmap();
    init_graphics();
    rb_eval_string(graphics_support);
    rb_eval_string(rpg_graphics_support);
    rb_eval_string(display_commands_support);
    init_input();
    rb_eval_string(controls_support);
    rb_eval_string(comfort_support);
    rb_eval_string(comfort_scene_support);
    init_browser();
    rb_eval_string(browser_support);
    init_audio();
    rb_eval_string(audio_support);
#ifdef RGSS_VXA
    evaluate_vxa();
    init_movie();
#endif
#ifndef RGSS_VXA
    bitmap_capture_text_methods();
#endif
    rb_funcall(rb_const_get(rb_cObject,rb_intern("RGSSXP")),rb_intern("__capture_display_methods"),0);
#ifdef RGSS_VXA
    const VALUE rgss1=Qfalse;
#else
    const VALUE rgss1=Qtrue;
#endif
    rb_funcall(rb_const_get(rb_cObject,rb_intern("RGSSXP")),rb_intern("restore_legacy_names"),1,rgss1);
#ifdef RGSS_VXA
    bitmap_capture_text_methods();
#endif
    return rb_eval_string(R"RUBY(# encoding: UTF-8
module RGSSXP
  VERSION = '0.1.0'
  def self.run_scripts(path)
    entries = Marshal.load(RGSSXP.read_file(path))
    raise TypeError, 'Scripts must be an Array' unless entries.is_a?(Array)
    $RGSS_SCRIPTS = entries
    audit = nil
    custom = []
    entries.each_with_index do |entry, index|
      unless entry.is_a?(Array) && entry.size == 3 && entry[0].is_a?(Integer) && entry[1].is_a?(String) && entry[2].is_a?(String)
        raise TypeError, "Invalid script entry #{index}"
      end
      source = inflate(entry[2])
      source.force_encoding(Encoding::UTF_8)
      raise EncodingError, "Script #{index} requires explicit encoding migration" unless source.valid_encoding?
      name = entry[1].dup.force_encoding(Encoding::UTF_8).scrub
      file = "#{index}:#{name}"
      if index == entries.size - 1 && audit
        ScriptAudit.report(audit, custom).each { |line| RGSSXP.log(line) }
        audit = nil
      end
      if ScriptAudit.custom?(name) && !source.empty? && !ScriptAudit.editor_fix?(source)
        audit ||= ScriptAudit.snapshot
        custom << file
      end
      begin
        eval(source, TOPLEVEL_BINDING, file, 1)
      rescue SyntaxError => error
        # A parse failure of this entry runs none of its code, so one repaired retry is safe.
        raise unless error.path == file && (repaired = LegacySyntax.repair(source, file, error))
        repaired[1].each { |edit| RGSSXP.log("Lunetile: script #{file} line #{edit[:line]}: removed space before '(' (Ruby 1.8 call syntax)") }
        eval(repaired[0], TOPLEVEL_BINDING, file, 1)
      end
    end
  end
end
)RUBY");
}
struct ScriptPaths { const char* scripts; long scripts_length; const char* archive; long archive_length; };
VALUE run_scripts(VALUE pointer) {
    const auto* paths = reinterpret_cast<const ScriptPaths*>(pointer);
    VALUE module = rb_const_get(rb_cObject, rb_intern("RGSSXP"));
    VALUE archive = paths->archive_length ? rb_utf8_str_new(paths->archive, paths->archive_length) : Qnil;
    rb_funcall(module, rb_intern("open_archive"), 1, archive);
    VALUE path = rb_utf8_str_new(paths->scripts, paths->scripts_length);
    return rb_funcall(module, rb_intern("run_scripts"), 1, path);
}
VALUE handle_reset(VALUE error) {
    ID name=rb_intern("Reset");
    if(!rb_const_defined_at(rb_cObject,name))return Qfalse;
    VALUE klass=rb_const_get_at(rb_cObject,name);
    if(!RB_TYPE_P(klass,T_CLASS)||!rb_obj_is_kind_of(error,klass))return Qfalse;
    network_shutdown();
    audio_shutdown();
    rb_funcall(rb_const_get(rb_cObject,rb_intern("RGSSXP")),rb_intern("reset_display"),0);
    graphics_reset();
    log_line("Ruby Reset: scripts reloading; globals, Font defaults and frame_count preserved");
    return Qtrue;
}
int finish_ruby(int result) {
    if (!initialized) return result;
    log_line("Ruby finalizing");
    browser_shutdown();
    network_shutdown(true);
    bitmap_text_cache_clear();
    int status = ruby_cleanup(result);
    audio_shutdown();
    graphics_shutdown();
#ifdef RGSS_VXA
    movie_attach(nullptr);
#endif
    for (const auto& font : private_fonts) RemoveFontResourceExW(font.c_str(), FR_PRIVATE, nullptr);
    private_fonts.clear();
    initialized = false;
    log_line("Ruby finalized");
    return status;
}
}

void runtime_log(const std::string& text) { log_line(text); }

#ifdef RGSS_VXA
extern "C" int __cdecl RGSSSetupRTP(const wchar_t* ini, wchar_t* error, int capacity) {
#else
extern "C" int __cdecl RGSSSetupRTP(const char* ini, char* error, int capacity) {
#endif
    try {
        rtp_paths.clear();
#ifdef RGSS_VXA
        std::wstring ini_path = ini ? ini : L"";
#else
        std::wstring ini_path = wide(ini, CP_ACP);
#endif
        wchar_t encoding[32]{};
        GetPrivateProfileStringW(L"RGSSXP", L"DataEncoding", L"UTF-8", encoding, 32, ini_path.c_str());
        data_encoding = utf8(encoding);
        if (data_encoding != "UTF-8" && data_encoding != "CP949" && data_encoding != "CP932")
            throw std::runtime_error("Unsupported explicit project data encoding");
        for (int i = 1; i <=
#ifdef RGSS_VXA
            1
#else
            3
#endif
            ; ++i) {
            wchar_t name[512]{};
#ifdef RGSS_VXA
            std::wstring key = L"RTP";
            const wchar_t* registry = L"SOFTWARE\\Enterbrain\\RGSS3\\RTP";
#else
            std::wstring key = L"RTP" + std::to_wstring(i);
            const wchar_t* registry = L"SOFTWARE\\Enterbrain\\RGSS\\RTP";
#endif
            GetPrivateProfileStringW(L"Game", key.c_str(), L"", name, 512, ini_path.c_str());
            if (!*name) continue;
            wchar_t path[32768]{};
            DWORD bytes = sizeof(path);
            LSTATUS status = RegGetValueW(HKEY_LOCAL_MACHINE, registry, name,
                RRF_RT_REG_SZ, nullptr, path, &bytes);
            if (status != ERROR_SUCCESS || !std::filesystem::is_directory(path))
                throw std::runtime_error("Configured RTP is not installed: " + utf8(name));
            rtp_paths.emplace_back(path);
        }
        if (error && capacity > 0) error[0] = '\0';
        return 1;
    } catch (const std::exception& e) {
        if (error && capacity > 0) {
#ifdef RGSS_VXA
            auto message = wide(e.what(), CP_UTF8);
            wcsncpy_s(error, capacity, message.c_str(), _TRUNCATE);
#else
            strncpy_s(error, capacity, e.what(), _TRUNCATE);
#endif
        }
        log_line(e.what());
        return 0;
    }
}
#ifdef RGSS_VXA
extern "C" void __cdecl RGSSSetupFonts() {
    try {
        if (!std::filesystem::is_directory(L"Fonts")) return;
        for (const auto& entry : std::filesystem::directory_iterator(L"Fonts")) {
            if (!entry.is_regular_file()) continue;
            auto path = entry.path().wstring();
            if (AddFontResourceExW(path.c_str(), FR_PRIVATE, nullptr)) {private_fonts.push_back(path);bitmap_text_cache_invalidate();}
        }
    } catch (const std::exception& e) { log_line(e.what()); }
}
extern "C" void __cdecl RGSSInitialize3(HMODULE) {
#else
extern "C" void __cdecl RGSSInitialize(HMODULE) {
#endif
    if (ever_initialized) { failed = true; log_line("Repeated Ruby initialization is unsupported"); return; }
    ever_initialized = true;
    graphics_prepare();
    owner = GetCurrentThreadId();
    failed = false;
    static char program[] = "RGSSXP";
    static char* arguments[] = {program, nullptr};
    int argc = 1;
    char** argv = arguments;
    ruby_sysinit(&argc, &argv);
    RUBY_INIT_STACK;
    int status = ruby_setup();
    if (status) { failed = true; log_line("ruby_setup failed"); return; }
    initialized = true;
    // ruby_setup alone leaves Ruby's builtin methods (including Marshal.load) private.
    char no_gems[] = "--disable-gems";
    char expression[] = "-e";
    char empty[] = "";
    char* options[] = {program, no_gems, expression, empty, nullptr};
    void* node = ruby_options(4, options);
    if (!ruby_executable_node(node, &status) || ruby_exec_node(node) != 0) {
        failed = true;
        log_line("Ruby builtin initialization failed");
        return;
    }
    ruby_script("RGSSXP");
    VALUE module = rb_define_module("RGSSXP");
    rb_define_const(module, "DATA_ENCODING", rb_obj_freeze(rb_utf8_str_new_cstr(data_encoding.c_str())));
    rb_define_singleton_method(module, "inflate", RUBY_METHOD_FUNC(inflate_source), 1);
    rb_define_singleton_method(module, "decode_archive", RUBY_METHOD_FUNC(decode_archive), 2);
    rb_define_singleton_method(module, "log", RUBY_METHOD_FUNC(log_text), 1);
    rb_define_singleton_method(module, "__dialog", RUBY_METHOD_FUNC(script_dialog), 1);
    VALUE rtp = rb_ary_new();
    for (const auto& path : rtp_paths) {
        std::string bytes = utf8(path);
        rb_ary_push(rtp, rb_obj_freeze(rb_utf8_str_new(bytes.data(), static_cast<long>(bytes.size()))));
    }
    rb_define_const(module, "RTP_PATHS", rb_obj_freeze(rtp));
    rb_protect(evaluate_bootstrap, Qnil, &status);
    ruby_failed(status);
    log_line(std::string("Ruby initialized: ") + ruby_description);
}
extern "C" unsigned long __cdecl RGSSEval(const char* source) {
    if (!initialized || failed || GetCurrentThreadId() != owner) return 0;
    int status = 0;
    VALUE result = rb_eval_string_protect(source, &status);
    if (ruby_failed(status)) return 0;
    return static_cast<unsigned long>(result);
}
#ifdef RGSS_VXA
extern "C" int __cdecl RGSSGameMain(HWND window, const wchar_t* scripts, const wchar_t* archive) {
#else
extern "C" int __cdecl RGSSGameMain(HWND window, const char* scripts, const char* archive) {
#endif
    if (GetCurrentThreadId() != owner) return 1;
    game_window = window;
    if (!initialized || failed) {
        if (failure_text.empty()) failure_text = "Lunetile could not start.";
        show_failure();
        return finish_ruby(1);
    }
    int result = 1;
    try {
        graphics_attach(window);
        log_environment();
#ifdef RGSS_VXA
        movie_attach(window);
#endif
#ifdef RGSS_VXA
        std::string path = utf8(scripts ? scripts : L"");
        std::string archive_path = utf8(archive ? archive : L"");
#else
        std::string path = utf8(wide(scripts, CP_ACP));
        std::string archive_path = utf8(wide(archive, CP_ACP));
#endif
        ScriptPaths paths{path.data(), static_cast<long>(path.size()), archive_path.data(), static_cast<long>(archive_path.size())};
        for(;;){
            int status=0;
            rb_protect(run_scripts,reinterpret_cast<VALUE>(&paths),&status);
            if(status){
                VALUE error=rb_errinfo();int reset_status=0;
                rb_set_errinfo(Qnil);
                VALUE reset=rb_protect(handle_reset,error,&reset_status);
                RB_GC_GUARD(error);
                if(reset_status){ruby_failed(reset_status);result=1;break;}
                if(RTEST(reset))continue;
                rb_set_errinfo(error);
            }
            if(status&&rb_obj_is_kind_of(rb_errinfo(),rb_eSystemExit)){
                result=NUM2INT(rb_funcall(rb_errinfo(),rb_intern("status"),0));rb_set_errinfo(Qnil);
            }else result=ruby_failed(status)?1:0;
            break;
        }
    } catch (const std::exception& e) { log_line(e.what()); failure_text = std::string("Lunetile could not start.\n\n") + e.what(); }
    show_failure();
    // This launcher calls RGSSFinalize only from its native exception handler.
    return finish_ruby(result);
}
extern "C" void __cdecl RGSSFinalize(void) {
    if (!initialized || GetCurrentThreadId() != owner) return;
    finish_ruby(failed ? 1 : 0);
}
