#include <windows.h>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <ruby.h>
#include <ruby/encoding.h>

namespace {
struct Api {
    HMODULE module;
    FARPROC function;
    char arguments[16];
    int count;
    char result;
};
void api_free(void* pointer) {
    auto* api = static_cast<Api*>(pointer);
    if (api->module) FreeLibrary(api->module);
    ruby_xfree(api);
}
size_t api_size(const void*) { return sizeof(Api); }
const rb_data_type_t api_type = {"RGSSXP::Win32API", {nullptr, api_free, api_size}, nullptr, nullptr, RUBY_TYPED_FREE_IMMEDIATELY};
Api* get_api(VALUE self) {
    Api* api;
    TypedData_Get_Struct(self, Api, &api_type, api);
    return api;
}
VALUE api_alloc(VALUE klass) { return TypedData_Wrap_Struct(klass, &api_type, ruby_xcalloc(1, sizeof(Api))); }
// The original reads the first letter only: N and L are numbers, I an integer, P a pointer; 0 marks anything else.
char type_code(VALUE value) {
    StringValue(value);
    char type = RSTRING_LEN(value) ? RSTRING_PTR(value)[0] : 0;
    if (type >= 'a' && type <= 'z') type -= 'a' - 'A';
    if (type == 'N') type = 'L';
    return type == 'I' || type == 'L' || type == 'P' || type == 'V' ? type : 0;
}
// Unknown argument letters take no argument, as in the original.
void add_argument(Api* api, VALUE value) {
    const char type = type_code(value);
    if (type) api->arguments[api->count++] = type;
}
VALUE api_init(VALUE self, VALUE library, VALUE name, VALUE arguments, VALUE result) {
    auto* api = get_api(self);
    if (api->module) rb_raise(rb_eRuntimeError, "Win32API object is already initialized");
    StringValue(library); StringValue(name);
    if (RSTRING_LEN(name) < 1 || RSTRING_LEN(name) > 1024 || RSTRING_LEN(library) > 32767)
        rb_raise(rb_eArgError, "Invalid Win32API library/function name length");
    if (RB_TYPE_P(arguments, T_ARRAY)) {
        if (RARRAY_LEN(arguments) > 16) rb_raise(rb_eArgError, "At most 16 Win32API arguments supported");
        for (long i = 0; i < RARRAY_LEN(arguments); ++i) add_argument(api, rb_ary_entry(arguments, i));
    } else if (!NIL_P(arguments)) {
        StringValue(arguments);
        if (RSTRING_LEN(arguments) > 16) rb_raise(rb_eArgError, "At most 16 Win32API arguments supported");
        for (long i = 0; i < RSTRING_LEN(arguments); ++i) add_argument(api, rb_str_substr(arguments, i, 1));
    }
    if (api->count == 1 && api->arguments[0] == 'V') api->count = 0;
    for (int i = 0; i < api->count; ++i)
        if (api->arguments[i] == 'V') rb_raise(rb_eArgError, "Void cannot be combined with Win32API arguments");
    api->result = NIL_P(result) ? 0 : type_code(result);
    VALUE unicode = rb_str_encode(library, rb_enc_from_encoding(rb_utf8_encoding()), 0, Qnil);
    const char* bytes = StringValueCStr(unicode);
    int length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, bytes, -1, nullptr, 0);
    if (!length) rb_raise(rb_eArgError, "Invalid Win32API library path");
    VALUE buffer = rb_str_new(nullptr, length * sizeof(wchar_t));
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, bytes, -1, reinterpret_cast<wchar_t*>(RSTRING_PTR(buffer)), length);
    api->module = LoadLibraryW(reinterpret_cast<const wchar_t*>(RSTRING_PTR(buffer)));
    RB_GC_GUARD(unicode); RB_GC_GUARD(buffer);
    if (!api->module) rb_raise(rb_eLoadError, "Cannot load Win32API library (Windows error %lu)", GetLastError());
    const char* function = StringValueCStr(name);
    api->function = GetProcAddress(api->module, function);
    if (!api->function) {
        // Scripts name ANSI functions without the suffix, for example MessageBox for MessageBoxA.
        char ansi[1026];
        sprintf_s(ansi, "%sA", function);
        api->function = GetProcAddress(api->module, ansi);
    }
    if (!api->function) rb_raise(rb_eLoadError, "Cannot find Win32API function: %s", function);
    return self;
}
// Restore ESP explicitly: legacy Win32API accepts both stdcall and cdecl exports.
__declspec(noinline) DWORD invoke(FARPROC function, const DWORD* arguments, int count) {
    DWORD result, saved_stack;
    __asm {
        mov saved_stack, esp
        mov ecx, count
        mov edx, arguments
    push_argument:
        test ecx, ecx
        jz call_function
        dec ecx
        push dword ptr [edx + ecx * 4]
        jmp push_argument
    call_function:
        call function
        mov result, eax
        mov esp, saved_stack
    }
    return result;
}
VALUE api_call(int argc, VALUE* argv, VALUE self) {
    auto* api = get_api(self);
    if (!api->function) rb_raise(rb_eRuntimeError, "Uninitialized Win32API object");
    rb_check_arity(argc, api->count, api->count);
    DWORD arguments[16]{};
    for (int i = 0; i < argc; ++i) {
        if (api->arguments[i] == 'P') {
            if (NIL_P(argv[i])) arguments[i] = 0;
            else if (RB_INTEGER_TYPE_P(argv[i])) arguments[i] = NUM2ULONG(argv[i]);
            else {
                Check_Type(argv[i], T_STRING);
                rb_str_modify(argv[i]);
            }
        } else arguments[i] = NUM2ULONG(argv[i]);
    }
    // Collect pointers only after every potentially allocating conversion has finished.
    for (int i = 0; i < argc; ++i)
        if (api->arguments[i] == 'P' && RB_TYPE_P(argv[i], T_STRING))
            arguments[i] = reinterpret_cast<DWORD>(RSTRING_PTR(argv[i]));
    DWORD bits = invoke(api->function, arguments, argc);
    if (api->result == 'V' || !api->result) return INT2FIX(0);
    if (api->result == 'P') return bits ? rb_str_new_cstr(reinterpret_cast<const char*>(bits)) : Qnil;
    return LONG2NUM(static_cast<LONG>(bits));
}
}

void init_win32_api() {
    VALUE klass = rb_define_class("Win32API", rb_cObject);
    rb_define_alloc_func(klass, api_alloc);
    rb_define_method(klass, "initialize", RUBY_METHOD_FUNC(api_init), 4);
    rb_define_method(klass, "call", RUBY_METHOD_FUNC(api_call), -1);
    rb_define_method(klass, "Call", RUBY_METHOD_FUNC(api_call), -1);
}
