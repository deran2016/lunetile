#include <windows.h>
#include <wincodec.h>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <future>
#include <string>
#include <vector>
#include <list>
#include <stdexcept>
#include <wrl/client.h>
#include <ruby.h>
#include <ruby/encoding.h>
#include "graphics.h"

#ifdef RGSS_VXA
// Opaque method-entry APIs belong to the pinned Ruby 4.0.7 build; no VM layout is copied.
extern "C" {
struct rb_method_entry_struct;
const rb_method_entry_struct* rb_method_entry(VALUE,ID);
const rb_method_entry_struct* rb_method_entry_clone(const rb_method_entry_struct*);
int rb_method_entry_eq(const rb_method_entry_struct*,const rb_method_entry_struct*);
}
#endif

namespace {
VALUE bitmap_class, graphics_error;
void free_canvas(void* pointer) {
    auto* canvas = static_cast<Canvas*>(pointer);
    if (canvas->view) canvas->view->Release();
    if (canvas->texture) canvas->texture->Release();
    if (canvas->pixels) rb_gc_adjust_memory_usage(-static_cast<ssize_t>(static_cast<size_t>(canvas->width)*canvas->height*4));
    free(canvas->pixels);
    ruby_xfree(canvas);
}
size_t canvas_size(const void* pointer) {
    const auto* canvas = static_cast<const Canvas*>(pointer);
    return sizeof(Canvas) + (canvas->pixels ? static_cast<size_t>(canvas->width) * canvas->height * 4 : 0);
}
const rb_data_type_t canvas_type = {"RGSSXP::Bitmap", {nullptr, free_canvas, canvas_size}, nullptr, nullptr, RUBY_TYPED_FREE_IMMEDIATELY};
VALUE canvas_alloc(VALUE klass) { return TypedData_Wrap_Struct(klass, &canvas_type, ruby_xcalloc(1, sizeof(Canvas))); }
Canvas* raw_canvas(VALUE self) {
    Canvas* canvas;
    TypedData_Get_Struct(self, Canvas, &canvas_type, canvas);
    return canvas;
}
void dimensions(int width, int height) {
    if (width < 1 || height < 1 || width > 16384 || height > 16384 || static_cast<uint64_t>(width) * height * 4 > 128 * 1024 * 1024)
        rb_raise(rb_eArgError, "Bitmap shape exceeds supported 128 MiB / 16384 pixel limits");
}
VALUE canvas_empty(VALUE self, VALUE w, VALUE h) {
    int width = NUM2INT(w), height = NUM2INT(h);
    dimensions(width, height);
    auto* canvas = raw_canvas(self);
    if (canvas->pixels || canvas->disposed) rb_raise(graphics_error, "Bitmap is already initialized");
    auto* pixels = static_cast<unsigned char*>(calloc(static_cast<size_t>(width) * height, 4));
    if (!pixels) rb_memerror();
    canvas->width = width; canvas->height = height; canvas->pixels = pixels;
    rb_gc_adjust_memory_usage(static_cast<ssize_t>(static_cast<size_t>(width)*height*4));
    canvas_changed(canvas, 0, 0, width, height);
    return self;
}
struct Image { unsigned char* pixels = nullptr; UINT width = 0, height = 0; HRESULT result = E_FAIL; };
Image decode(std::vector<unsigned char> bytes) {
    using Microsoft::WRL::ComPtr;
    Image image;
    HRESULT initialized = CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    if (FAILED(initialized)) { image.result = initialized; return image; }
    {
        ComPtr<IWICImagingFactory> factory;
        ComPtr<IWICStream> stream;
        ComPtr<IWICBitmapDecoder> decoder;
        ComPtr<IWICBitmapFrameDecode> frame;
        ComPtr<IWICFormatConverter> converter;
        HRESULT hr = CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&factory));
        if (SUCCEEDED(hr)) hr = factory->CreateStream(&stream);
        if (SUCCEEDED(hr)) hr = stream->InitializeFromMemory(bytes.data(), static_cast<DWORD>(bytes.size()));
        if (SUCCEEDED(hr)) hr = factory->CreateDecoderFromStream(stream.Get(), nullptr, WICDecodeMetadataCacheOnLoad, &decoder);
        if (SUCCEEDED(hr)) hr = decoder->GetFrame(0, &frame);
        if (SUCCEEDED(hr)) hr = frame->GetSize(&image.width, &image.height);
        uint64_t size = static_cast<uint64_t>(image.width) * image.height * 4;
        if (SUCCEEDED(hr) && (!image.width || !image.height || image.width > 16384 || image.height > 16384 || size > 128 * 1024 * 1024)) hr = E_INVALIDARG;
        if (SUCCEEDED(hr)) hr = factory->CreateFormatConverter(&converter);
        if (SUCCEEDED(hr)) hr = converter->Initialize(frame.Get(), GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, nullptr, 0, WICBitmapPaletteTypeCustom);
        if (SUCCEEDED(hr)) {
            image.pixels = static_cast<unsigned char*>(malloc(static_cast<size_t>(size)));
            if (!image.pixels) hr = E_OUTOFMEMORY;
        }
        if (SUCCEEDED(hr)) hr = converter->CopyPixels(nullptr, image.width * 4, static_cast<UINT>(size), image.pixels);
        image.result = hr;
        if (FAILED(hr)) { free(image.pixels); image.pixels = nullptr; }
    }
    CoUninitialize();
    return image;
}
VALUE canvas_decode(VALUE self, VALUE bytes) {
    StringValue(bytes);
    if (RSTRING_LEN(bytes) > 128 * 1024 * 1024) rb_raise(rb_eArgError, "Encoded image exceeds 128 MiB");
    auto* canvas = raw_canvas(self);
    if (canvas->pixels || canvas->disposed) rb_raise(graphics_error, "Bitmap is already initialized");
    Image image;
    char error[256]{};
    {
        try {
            std::vector<unsigned char> copied(RSTRING_PTR(bytes), RSTRING_PTR(bytes) + RSTRING_LEN(bytes));
            image = std::async(std::launch::async, decode, std::move(copied)).get();
        } catch (const std::exception& e) { strncpy_s(error, e.what(), _TRUNCATE); }
    }
    RB_GC_GUARD(bytes);
    if (*error) rb_raise(graphics_error, "Image worker: %s", error);
    if (FAILED(image.result)) rb_raise(graphics_error, "Image decode failed (HRESULT 0x%08lx)", image.result);
    canvas->pixels = image.pixels; canvas->width = image.width; canvas->height = image.height;
    rb_gc_adjust_memory_usage(static_cast<ssize_t>(static_cast<size_t>(canvas->width)*canvas->height*4));
    canvas_changed(canvas, 0, 0, canvas->width, canvas->height);
    return self;
}
VALUE canvas_dispose(VALUE self) {
    auto* canvas = raw_canvas(self);
    if (canvas->pixels) rb_gc_adjust_memory_usage(-static_cast<ssize_t>(static_cast<size_t>(canvas->width)*canvas->height*4));
    free(canvas->pixels); canvas->pixels = nullptr;
    if (canvas->view) { canvas->view->Release(); canvas->view = nullptr; }
    if (canvas->texture) { canvas->texture->Release(); canvas->texture = nullptr; }
    canvas->disposed = true;
    return Qnil;
}
VALUE canvas_disposed(VALUE self) { return raw_canvas(self)->disposed ? Qtrue : Qfalse; }
VALUE canvas_width(VALUE self) { return INT2NUM(canvas_get(self)->width); }
VALUE canvas_height(VALUE self) { return INT2NUM(canvas_get(self)->height); }
int component(VALUE color, const char* field) {
    return std::clamp(static_cast<int>(NUM2DBL(rb_funcall(color, rb_intern(field), 0))), 0, 255);
}
void color_bytes(VALUE color, unsigned char* bytes) {
    if (!rb_obj_is_kind_of(color, rb_path2class("Color"))) rb_raise(rb_eTypeError, "Expected Color");
    bytes[0] = static_cast<unsigned char>(component(color, "red")); bytes[1] = static_cast<unsigned char>(component(color, "green"));
    bytes[2] = static_cast<unsigned char>(component(color, "blue")); bytes[3] = static_cast<unsigned char>(component(color, "alpha"));
}
VALUE canvas_get_pixel(VALUE self, VALUE vx, VALUE vy) {
    auto* canvas = canvas_get(self);
    int x = NUM2INT(vx), y = NUM2INT(vy);
    unsigned char zero[4]{};
    auto* bytes = x >= 0 && y >= 0 && x < canvas->width && y < canvas->height ? canvas->pixels + (static_cast<size_t>(y) * canvas->width + x) * 4 : zero;
    VALUE args[] = {INT2NUM(bytes[0]), INT2NUM(bytes[1]), INT2NUM(bytes[2]), INT2NUM(bytes[3])};
    return rb_class_new_instance(4, args, rb_path2class("Color"));
}
VALUE canvas_set_pixel(VALUE self, VALUE vx, VALUE vy, VALUE color) {
    auto* canvas = canvas_get(self);
    int x = NUM2INT(vx), y = NUM2INT(vy);
    unsigned char bytes[4]; color_bytes(color, bytes);
    if (x >= 0 && y >= 0 && x < canvas->width && y < canvas->height) {
        memcpy(canvas->pixels + (static_cast<size_t>(y) * canvas->width + x) * 4, bytes, 4);
        canvas_changed(canvas, x, y, x + 1, y + 1);
    }
    return Qnil;
}
VALUE canvas_fill(VALUE self, VALUE vx, VALUE vy, VALUE vw, VALUE vh, VALUE color) {
    auto* canvas = canvas_get(self);
    int64_t x = NUM2INT(vx), y = NUM2INT(vy), width = NUM2INT(vw), height = NUM2INT(vh);
    unsigned char pixel[4]; color_bytes(color, pixel);
    if (width <= 0 || height <= 0) return Qnil;
    int left = static_cast<int>(std::clamp<int64_t>(x, 0, canvas->width));
    int top = static_cast<int>(std::clamp<int64_t>(y, 0, canvas->height));
    int right = static_cast<int>(std::clamp<int64_t>(x + width, 0, canvas->width));
    int bottom = static_cast<int>(std::clamp<int64_t>(y + height, 0, canvas->height));
    for (int j = top; j < bottom; ++j)
        for (int i = left; i < right; ++i) memcpy(canvas->pixels + (static_cast<size_t>(j) * canvas->width + i) * 4, pixel, 4);
    canvas_changed(canvas, left, top, right, bottom);
    return Qnil;
}
void over(unsigned char* target, const unsigned char* source, int opacity) {
    int alpha = (source[3] * opacity + 127) / 255;
    if (!target[3]) { memcpy(target, source, 3); target[3] = static_cast<unsigned char>(alpha); return; }
    if (!alpha) return;
    int numerator = alpha * 255 + target[3] * (255 - alpha);
    int weight = alpha * 65025 / numerator + 1;
    for (int c = 0; c < 3; ++c) target[c] = static_cast<unsigned char>((source[c] * weight + target[c] * (256 - weight)) >> 8);
    target[3] = static_cast<unsigned char>(numerator / 255);
}
VALUE canvas_blt(VALUE self, VALUE spec) {
    Check_Type(spec, T_ARRAY);
    if (RARRAY_LEN(spec) != 10) rb_raise(rb_eArgError, "Invalid blt descriptor");
    auto* target = canvas_get(self);
    auto* source = canvas_get(rb_ary_entry(spec, 4));
    int x = NUM2INT(rb_ary_entry(spec, 0)), y = NUM2INT(rb_ary_entry(spec, 1));
    int w = NUM2INT(rb_ary_entry(spec, 2)), h = NUM2INT(rb_ary_entry(spec, 3));
    int sx = NUM2INT(rb_ary_entry(spec, 5)), sy = NUM2INT(rb_ary_entry(spec, 6));
    int sw = NUM2INT(rb_ary_entry(spec, 7)), sh = NUM2INT(rb_ary_entry(spec, 8));
    int opacity = std::clamp(NUM2INT(rb_ary_entry(spec, 9)), 0, 255);
    if (w <= 0 || h <= 0 || sw <= 0 || sh <= 0 || !opacity) return Qnil;
    unsigned char* snapshot = nullptr;
    if (target == source) {
        size_t size = static_cast<size_t>(source->width) * source->height * 4;
        snapshot = static_cast<unsigned char*>(malloc(size));
        if (!snapshot) rb_memerror();
        memcpy(snapshot, source->pixels, size);
    }
    const unsigned char* input = snapshot ? snapshot : source->pixels;
    int left = static_cast<int>(std::clamp<int64_t>(x, 0, target->width));
    int top = static_cast<int>(std::clamp<int64_t>(y, 0, target->height));
    int right = static_cast<int>(std::clamp<int64_t>(static_cast<int64_t>(x) + w, 0, target->width));
    int bottom = static_cast<int>(std::clamp<int64_t>(static_cast<int64_t>(y) + h, 0, target->height));
    for (int j = top; j < bottom; ++j) {
        int64_t v = sy + (static_cast<int64_t>(j) - y) * sh / h;
        if (v < 0 || v >= source->height) continue;
        for (int i = left; i < right; ++i) {
            int64_t u = sx + (static_cast<int64_t>(i) - x) * sw / w;
            if (u < 0 || u >= source->width) continue;
            over(target->pixels + (static_cast<size_t>(j) * target->width + i) * 4,
                 input + (static_cast<size_t>(v) * source->width + static_cast<size_t>(u)) * 4, opacity);
        }
    }
    free(snapshot);
    canvas_changed(target, left, top, right, bottom);
    return Qnil;
}
VALUE canvas_copy(VALUE self, VALUE other) {
    if (self == other) return self;
    auto* source = canvas_get(other);
    canvas_empty(self, INT2NUM(source->width), INT2NUM(source->height));
    auto* target = canvas_get(self);
    memcpy(target->pixels, source->pixels, static_cast<size_t>(source->width) * source->height * 4);
    return self;
}

constexpr size_t text_budget=4*1024*1024;
struct TextMask {
    std::wstring text,face;
    int size=0;bool bold=false,italic=false,raster=false;
    SIZE extent{};
    std::vector<unsigned char> alpha;
    size_t bytes()const{return sizeof(*this)+2*sizeof(void*)+(text.capacity()+face.capacity())*sizeof(wchar_t)+alpha.capacity();}
};
std::list<TextMask> text_masks;
size_t text_bytes=0;
uint64_t text_hits=0,text_misses=0,text_evictions=0,text_rasters=0,text_bypasses=0;
bool text_pending=false,text_enabled=true;
void clear_text_masks(){
    text_masks.clear();text_bytes=0;text_pending=false;
    text_hits=text_misses=text_evictions=text_rasters=text_bypasses=0;
}
void account_text(size_t before){
    if(before!=text_bytes)rb_gc_adjust_memory_usage(static_cast<ssize_t>(text_bytes)-static_cast<ssize_t>(before));
}
struct GdiText {
    HDC dc=nullptr;HFONT font=nullptr;HBITMAP bitmap=nullptr;HGDIOBJ old_font=nullptr,old_bitmap=nullptr;
    ~GdiText(){
        if(old_bitmap&&old_bitmap!=HGDI_ERROR)SelectObject(dc,old_bitmap);
        if(bitmap)DeleteObject(bitmap);
        if(old_font&&old_font!=HGDI_ERROR)SelectObject(dc,old_font);
        if(font)DeleteObject(font);
        if(dc)DeleteDC(dc);
    }
};
TextMask raster_text(const wchar_t* face,int size,bool bold,bool italic,const wchar_t* characters,int count,bool pixels){
    GdiText g;
    g.dc=CreateCompatibleDC(nullptr);
    g.font=CreateFontW(size,0,0,0,bold?FW_BOLD:FW_NORMAL,italic,FALSE,FALSE,
        DEFAULT_CHARSET,OUT_DEFAULT_PRECIS,CLIP_DEFAULT_PRECIS,ANTIALIASED_QUALITY,DEFAULT_PITCH,face);
    if(!g.dc||!g.font)throw std::runtime_error("GDI font allocation failed");
    g.old_font=SelectObject(g.dc,g.font);
    TextMask result;result.size=size;result.bold=bold;result.italic=italic;
    GetTextExtentPoint32W(g.dc,characters,count,&result.extent);
    if(!count)result.extent={};
    auto extent=result.extent;
    if(pixels&&count&&extent.cx>0&&extent.cy>0&&extent.cx<=32768){
        uint64_t bytes=static_cast<uint64_t>(extent.cx)*extent.cy;
        if(bytes>128*1024*1024/4)throw std::runtime_error("GDI text mask allocation failed");
        BITMAPINFO info{};info.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);
        info.bmiHeader.biWidth=extent.cx;info.bmiHeader.biHeight=-extent.cy;
        info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;info.bmiHeader.biCompression=BI_RGB;
        void* bits=nullptr;g.bitmap=CreateDIBSection(g.dc,&info,DIB_RGB_COLORS,&bits,nullptr,0);
        if(!g.bitmap||!bits)throw std::runtime_error("GDI text mask allocation failed");
        g.old_bitmap=SelectObject(g.dc,g.bitmap);
        memset(bits,0,static_cast<size_t>(bytes)*4);
        SetTextColor(g.dc,RGB(255,255,255));SetBkColor(g.dc,RGB(0,0,0));SetBkMode(g.dc,OPAQUE);
        TextOutW(g.dc,0,0,characters,count);GdiFlush();
        result.alpha.resize(static_cast<size_t>(bytes));
        for(size_t i=0;i<result.alpha.size();++i)result.alpha[i]=static_cast<unsigned char*>(bits)[i*4];
        result.raster=true;++text_rasters;
    }
    return result;
}
void paint_text(Canvas* canvas,const TextMask& mask,int x,int y,int w,int h,int align,const unsigned char* color){
    if(!mask.raster||w<=0||h<=0)return;
    int width=std::min(w,static_cast<int>(mask.extent.cx));
    int64_t left=static_cast<int64_t>(x)+(align==1?(w-width)/2:align==2?w-width:0);
    int64_t top=static_cast<int64_t>(y)+(static_cast<int64_t>(h)-mask.extent.cy)/2;
    int x1=static_cast<int>(std::clamp<int64_t>(left,0,canvas->width));
    int x2=static_cast<int>(std::clamp<int64_t>(left+width,0,canvas->width));
    int y1=static_cast<int>(std::clamp<int64_t>(std::max<int64_t>(top,y),0,canvas->height));
    int y2=static_cast<int>(std::clamp<int64_t>(std::min<int64_t>(top+mask.extent.cy,static_cast<int64_t>(y)+h),0,canvas->height));
    if(x1>=x2||y1>=y2)return;
    if(width==mask.extent.cx){
        for(int dy=y1;dy<y2;++dy){
            const auto* alpha=mask.alpha.data()+static_cast<size_t>(dy-top)*mask.extent.cx+static_cast<size_t>(x1-left);
            auto* target=canvas->pixels+(static_cast<size_t>(dy)*canvas->width+x1)*4;
            for(int dx=x1;dx<x2;++dx,++alpha,target+=4){
                unsigned char pixel[]={color[0],color[1],color[2],static_cast<unsigned char>(*alpha*color[3]/255)};
                over(target,pixel,255);
            }
        }
    }else{
        // Quotient/remainder stepping keeps the original floor mapping without per-pixel division.
        int64_t scaled=(x1-left)*mask.extent.cx;
        size_t first=static_cast<size_t>(scaled/width),step=mask.extent.cx/width;
        int64_t first_error=scaled%width,remainder=mask.extent.cx%width;
        for(int dy=y1;dy<y2;++dy){
            const auto* alpha=mask.alpha.data()+static_cast<size_t>(dy-top)*mask.extent.cx;
            auto* target=canvas->pixels+(static_cast<size_t>(dy)*canvas->width+x1)*4;
            size_t u=first;int64_t error=first_error;
            for(int dx=x1;dx<x2;++dx,target+=4){
                unsigned char pixel[]={color[0],color[1],color[2],static_cast<unsigned char>(alpha[u]*color[3]/255)};
                over(target,pixel,255);
                u+=step;error+=remainder;if(error>=width){++u;error-=width;}
            }
        }
    }
    canvas_changed(canvas,x1,y1,x2,y2);
}

// The RGSS1 font size is GDI's positive cell height, not a negative em height.
VALUE canvas_text_impl(VALUE self, VALUE text, VALUE font, VALUE spec,bool effects) {
    auto* canvas = canvas_get(self);
    Check_Type(text, T_STRING); Check_Type(spec, T_ARRAY);
    if (RARRAY_LEN(spec) != (effects?7:6)) rb_raise(rb_eArgError, "Invalid text descriptor");
    VALUE name = rb_funcall(font, rb_intern("name"), 0);
    if (RB_TYPE_P(name, T_ARRAY)) name = rb_funcall(font, rb_intern("__face"), 0);
    StringValue(name);
    int size = NUM2INT(rb_funcall(font, rb_intern("size"), 0));
    bool bold = RTEST(rb_funcall(font, rb_intern("bold"), 0)), italic = RTEST(rb_funcall(font, rb_intern("italic"), 0));
    unsigned char color[4]; color_bytes(rb_funcall(font, rb_intern("color"), 0), color);
    int x = NUM2INT(rb_ary_entry(spec, 0)), y = NUM2INT(rb_ary_entry(spec, 1));
    int w = NUM2INT(rb_ary_entry(spec, 2)), h = NUM2INT(rb_ary_entry(spec, 3));
    int align = NUM2INT(rb_ary_entry(spec, 4)); bool measure = RTEST(rb_ary_entry(spec, 5));
    unsigned char outline_color[4]{};bool outline=false,shadow=false;
    if(effects){
        outline=RTEST(rb_funcall(font,rb_intern("outline"),0));shadow=RTEST(rb_funcall(font,rb_intern("shadow"),0));
        if(outline||shadow)color_bytes(rb_funcall(font,rb_intern("out_color"),0),outline_color);
        if(measure||x==INT_MIN||x==INT_MAX||y==INT_MIN||y==INT_MAX)rb_raise(rb_eArgError,"Invalid text effect descriptor");
    }

    VALUE utf = rb_str_encode(text, rb_enc_from_encoding(rb_utf8_encoding()), 0, Qnil);
    int count = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, RSTRING_PTR(utf), static_cast<int>(RSTRING_LEN(utf)), nullptr, 0);
    if (RSTRING_LEN(utf) && !count) rb_raise(rb_eEncodingError, "Invalid UTF-8 text");
    VALUE wide_text = rb_str_new(nullptr, (count + 1) * sizeof(wchar_t));
    MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, RSTRING_PTR(utf), static_cast<int>(RSTRING_LEN(utf)), reinterpret_cast<wchar_t*>(RSTRING_PTR(wide_text)), count);
    reinterpret_cast<wchar_t*>(RSTRING_PTR(wide_text))[count] = 0;
    VALUE utf_name = rb_str_encode(name, rb_enc_from_encoding(rb_utf8_encoding()), 0, Qnil);
    wchar_t face[LF_FACESIZE]{};
    MultiByteToWideChar(CP_UTF8, 0, StringValueCStr(utf_name), -1, face, LF_FACESIZE);

    canvas=canvas_get(self);
    auto paint=[&](const TextMask& mask){
        if(outline){
            paint_text(canvas,mask,x-1,y,w,h,align,outline_color);paint_text(canvas,mask,x+1,y,w,h,align,outline_color);
            paint_text(canvas,mask,x,y-1,w,h,align,outline_color);paint_text(canvas,mask,x,y+1,w,h,align,outline_color);
        }else if(shadow)paint_text(canvas,mask,x+1,y+1,w,h,align,outline_color);
        paint_text(canvas,mask,x,y,w,h,align,color);
    };
    SIZE extent{};char failure[192]{};size_t before=text_bytes;
    {
        try{
            if(text_pending)clear_text_masks();
            auto* characters=reinterpret_cast<const wchar_t*>(RSTRING_PTR(wide_text));
            bool eligible=text_enabled&&count>0&&count<=512;
            bool need_pixels=!measure&&w>0&&h>0;
            auto found=text_masks.end();
            if(eligible)for(auto it=text_masks.begin();it!=text_masks.end();++it){
                if(it->size==size&&it->bold==bold&&it->italic==italic&&it->face==face&&
                    it->text.size()==static_cast<size_t>(count)&&!memcmp(it->text.data(),characters,count*sizeof(wchar_t))){
                    found=it;break;
                }
            }
            if(found!=text_masks.end()&&(!need_pixels||found->raster)){
                ++text_hits;text_masks.splice(text_masks.begin(),text_masks,found);
                extent=text_masks.front().extent;
                if(!measure)paint(text_masks.front());
            }else{
                ++text_misses;
                TextMask result=raster_text(face,size,bold,italic,characters,count,need_pixels);
                extent=result.extent;
                if(!measure)paint(result);
                if(found!=text_masks.end()){text_bytes-=found->bytes();text_masks.erase(found);}
                if(eligible&&result.alpha.size()<=1024*1024){
                    try{
                        result.text.assign(characters,count);result.face=face;
                        size_t bytes=result.bytes();
                        while(!text_masks.empty()&&(text_masks.size()>=128||text_bytes+bytes>text_budget)){
                            text_bytes-=text_masks.back().bytes();text_masks.pop_back();++text_evictions;
                        }
                        if(bytes<=text_budget){text_masks.push_front(std::move(result));text_bytes+=text_masks.front().bytes();}
                        else ++text_bypasses;
                    }catch(const std::bad_alloc&){++text_bypasses;}
                }else ++text_bypasses;
            }
        }catch(const std::exception& error){strncpy_s(failure,error.what(),_TRUNCATE);}
    }
    account_text(before);
    RB_GC_GUARD(self);RB_GC_GUARD(utf);RB_GC_GUARD(utf_name);RB_GC_GUARD(wide_text);
    if(*failure)rb_raise(graphics_error,"%s",failure);
    return effects?Qnil:rb_ary_new_from_args(2,INT2NUM(extent.cx),INT2NUM(extent.cy));
}
#ifdef RGSS_VXA
VALUE plain_text(VALUE,VALUE,VALUE);
#endif
VALUE canvas_text(VALUE self,VALUE text,VALUE font,VALUE spec){
#ifdef RGSS_VXA
    if(RB_TYPE_P(spec,T_ARRAY)&&RARRAY_LEN(spec)==7&&rb_ary_entry(spec,6)==Qtrue){
        if(!RTEST(plain_text(self,text,font)))return Qfalse;
        VALUE normalized=rb_funcall(rb_path2class("RGSSXP"),rb_intern("text"),1,rb_funcall(text,rb_intern("to_s"),0));
        VALUE result=canvas_text_impl(self,normalized,font,spec,true);
        RB_GC_GUARD(normalized);RB_GC_GUARD(text);return result;
    }
#endif
    return canvas_text_impl(self,text,font,spec,false);
}
#ifdef RGSS_VXA
struct TextMethod {VALUE klass=Qnil,entry=Qnil;ID id=0;};
TextMethod text_methods[48];size_t text_method_count=0;
VALUE text_font=Qnil,text_color=Qnil,text_module=Qnil;
bool text_methods_ready=false;
VALUE text_guard_root=Qnil;
void mark_text_methods(void*){
    rb_gc_mark(text_font);rb_gc_mark(text_color);rb_gc_mark(text_module);
    for(size_t i=0;i<text_method_count;++i){rb_gc_mark(text_methods[i].klass);rb_gc_mark(text_methods[i].entry);}
}
const rb_data_type_t text_guard_type={"Lunetile::TextMethods",{mark_text_methods,nullptr,nullptr},nullptr,nullptr,RUBY_TYPED_FREE_IMMEDIATELY|RUBY_TYPED_WB_PROTECTED};

void remember_text_method(VALUE klass,const char* name){
    if(text_method_count>=sizeof(text_methods)/sizeof(TextMethod))rb_raise(rb_eRuntimeError,"Text method guard capacity exceeded");
    ID id=rb_intern(name);auto* original=rb_method_entry(klass,id);
    if(!original)rb_raise(rb_eRuntimeError,"Missing text method: %s",name);
    auto& m=text_methods[text_method_count++];m.id=id;
    RB_OBJ_WRITE(text_guard_root,&m.klass,klass);
    VALUE entry=reinterpret_cast<VALUE>(rb_method_entry_clone(original));
    RB_OBJ_WRITE(text_guard_root,&m.entry,entry);
}
VALUE plain_text(VALUE self,VALUE text,VALUE font){
    if(!text_methods_ready||RB_SPECIAL_CONST_P(text)||RB_SPECIAL_CONST_P(font)||
        RBASIC_CLASS(self)!=bitmap_class||RBASIC_CLASS(text)!=rb_cString||RBASIC_CLASS(font)!=text_font)return Qfalse;
    VALUE color=rb_ivar_get(font,rb_intern("@color")),out=rb_ivar_get(font,rb_intern("@out_color")),name=rb_ivar_get(font,rb_intern("@name"));
    for(VALUE value:{color,out,name})if(RB_SPECIAL_CONST_P(value))return Qfalse;
    if(RBASIC_CLASS(color)!=text_color||RBASIC_CLASS(out)!=text_color||RBASIC_CLASS(name)!=rb_cString||OBJ_FROZEN(color))return Qfalse;
    if(rb_const_get(rb_cObject,rb_intern("Font"))!=text_font||rb_const_get(rb_cObject,rb_intern("Color"))!=text_color||
        rb_const_get(rb_cObject,rb_intern("Bitmap"))!=bitmap_class||rb_const_get(rb_cObject,rb_intern("String"))!=rb_cString||
        rb_const_get(rb_cObject,rb_intern("RGSSXP"))!=text_module)return Qfalse;
    for(size_t i=0;i<text_method_count;++i){
        auto& m=text_methods[i];auto* current=rb_method_entry(m.klass,m.id);
        if(!current||!rb_method_entry_eq(current,reinterpret_cast<const rb_method_entry_struct*>(m.entry)))return Qfalse;
    }
    return Qtrue;
}
#endif
VALUE canvas_hue(VALUE self, VALUE angle) {
    auto* canvas = canvas_get(self);
    double shift = std::fmod(NUM2DBL(angle), 360.0) / 60.0;
    for (size_t i = 0, count = static_cast<size_t>(canvas->width) * canvas->height; i < count; ++i) {
        auto* p = canvas->pixels + i * 4;
        double r=p[0]/255.0,g=p[1]/255.0,b=p[2]/255.0;
        double hi=std::max({r,g,b}),lo=std::min({r,g,b}),delta=hi-lo;
        if (!delta) continue;
        double hue=(hi==r?(g-b)/delta:hi==g?2+(b-r)/delta:4+(r-g)/delta)+shift;
        hue=std::fmod(hue+12,6.0); double saturation=delta/hi;
        double c=hi*saturation,second=c*(1-std::abs(std::fmod(hue,2.0)-1)),m=hi-c;
        double rgb[3]{};
        int sector=static_cast<int>(hue);
        if(sector==0){rgb[0]=c;rgb[1]=second;}else if(sector==1){rgb[0]=second;rgb[1]=c;}
        else if(sector==2){rgb[1]=c;rgb[2]=second;}else if(sector==3){rgb[1]=second;rgb[2]=c;}
        else if(sector==4){rgb[0]=second;rgb[2]=c;}else{rgb[0]=c;rgb[2]=second;}
        for(int j=0;j<3;++j)p[j]=static_cast<unsigned char>(std::clamp(static_cast<int>((rgb[j]+m)*255+0.5),0,255));
    }
    canvas_changed(canvas,0,0,canvas->width,canvas->height); return Qnil;
}
}

static int CALLBACK found_font(const LOGFONTW*,const TEXTMETRICW*,DWORD,LPARAM result) {
    *reinterpret_cast<bool*>(result)=true;return 0;
}
static VALUE font_exists(VALUE,VALUE name) {
    StringValue(name);
    VALUE utf=rb_str_encode(name,rb_enc_from_encoding(rb_utf8_encoding()),0,Qnil);
    LOGFONTW font{};font.lfCharSet=DEFAULT_CHARSET;
    int count=MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,RSTRING_PTR(utf),static_cast<int>(RSTRING_LEN(utf)),font.lfFaceName,LF_FACESIZE-1);
    if(!count)return Qfalse;
    bool found=false;
    HDC dc=GetDC(nullptr);
    if(!dc)return Qfalse;
    EnumFontFamiliesExW(dc,&font,found_font,reinterpret_cast<LPARAM>(&found),0);
    ReleaseDC(nullptr,dc);
    return found?Qtrue:Qfalse;
}
#ifdef RGSS_VXA
static VALUE vxa_blur(VALUE object) {
    Canvas* canvas=canvas_get(object);
    const int w=canvas->width,h=canvas->height;
    VALUE buffer=rb_str_new(nullptr,static_cast<long>(w)*h*4);
    auto* out=reinterpret_cast<unsigned char*>(RSTRING_PTR(buffer));
    for(int y=0;y<h;++y)for(int x=0;x<w;++x)for(int c=0;c<4;++c){
        unsigned sum=0;
        for(int dy=-1;dy<=1;++dy)for(int dx=-1;dx<=1;++dx)
            sum+=canvas->pixels[(static_cast<size_t>(std::clamp(y+dy,0,h-1))*w+std::clamp(x+dx,0,w-1))*4+c];
        out[(static_cast<size_t>(y)*w+x)*4+c]=static_cast<unsigned char>((sum+4)/9);
    }
    memcpy(canvas->pixels,out,static_cast<size_t>(w)*h*4);
    canvas_changed(canvas,0,0,w,h);
    RB_GC_GUARD(buffer);
    return Qnil;
}
static VALUE vxa_radial_blur(VALUE object,VALUE angle_value,VALUE division_value) {
    const int angle=std::clamp(NUM2INT(angle_value),0,359);
    const int divisions=std::clamp(NUM2INT(division_value),2,100);
    Canvas* canvas=canvas_get(object);
    const int w=canvas->width,h=canvas->height;
    VALUE buffer=rb_str_new(nullptr,static_cast<long>(w)*h*4);
    auto* out=reinterpret_cast<unsigned char*>(RSTRING_PTR(buffer));
    const double cx=(w-1)*.5,cy=(h-1)*.5;
    double cosine[100]{},sine[100]{};
    for(int i=0;i<divisions;++i){
        double radians=(static_cast<double>(i)/(divisions-1)-.5)*angle*3.141592653589793/180;
        cosine[i]=cos(radians);sine[i]=sin(radians);
    }
    for(int y=0;y<h;++y)for(int x=0;x<w;++x){
        unsigned sum[4]{};
        for(int i=0;i<divisions;++i){
            int sx=static_cast<int>(std::round(cx+(x-cx)*cosine[i]-(y-cy)*sine[i]));
            int sy=static_cast<int>(std::round(cy+(x-cx)*sine[i]+(y-cy)*cosine[i]));
            if(sx<0||sy<0||sx>=w||sy>=h)continue;
            const auto* p=canvas->pixels+(static_cast<size_t>(sy)*w+sx)*4;
            for(int c=0;c<4;++c)sum[c]+=p[c];
        }
        for(int c=0;c<4;++c)out[(static_cast<size_t>(y)*w+x)*4+c]=static_cast<unsigned char>(sum[c]/divisions);
    }
    memcpy(canvas->pixels,out,static_cast<size_t>(w)*h*4);
    canvas_changed(canvas,0,0,w,h);
    RB_GC_GUARD(buffer);
    return Qnil;
}
#endif

Canvas* canvas_get(VALUE object) {
    auto* canvas = raw_canvas(object);
    if (canvas->disposed || !canvas->pixels) rb_raise(graphics_error, "disposed bitmap");
    return canvas;
}
Canvas* canvas_optional(VALUE object) {
    if(NIL_P(object))return nullptr;
    auto* canvas=raw_canvas(object);
    return canvas->disposed?nullptr:canvas_get(object);
}
namespace {
VALUE canvas_pixel_bytes(VALUE self) {
    auto* c=canvas_get(self);
    VALUE result=rb_str_new(reinterpret_cast<const char*>(c->pixels),static_cast<long>(static_cast<size_t>(c->width)*c->height*4));
    RB_GC_GUARD(self);return result;
}
}
void bitmap_text_cache_invalidate(){text_pending=true;}
void bitmap_text_cache_clear(bool account){size_t before=text_bytes;clear_text_masks();if(account)account_text(before);}
void canvas_changed(Canvas* canvas, int left, int top, int right, int bottom) {
    if (left >= right || top >= bottom) return;
    canvas->transparency_known=false;
    RECT rect{left,top,right,bottom};
    if (!canvas->dirty) canvas->changed=rect;
    else UnionRect(&canvas->changed,&canvas->changed,&rect);
    canvas->dirty=true;
}
namespace {
VALUE text_cache_stats(VALUE){
    if(text_pending)bitmap_text_cache_clear();
    return rb_ary_new_from_args(7,ULL2NUM(text_hits),ULL2NUM(text_misses),SIZET2NUM(text_bytes),SIZET2NUM(text_masks.size()),ULL2NUM(text_evictions),ULL2NUM(text_rasters),ULL2NUM(text_bypasses));
}
VALUE text_cache_enabled(VALUE,VALUE value){bitmap_text_cache_clear();text_enabled=RTEST(value);return value;}
VALUE invalidate_text_cache(VALUE){bitmap_text_cache_invalidate();return Qnil;}
VALUE canvas_transparent(VALUE self) {
    auto* canvas = canvas_get(self);
    if (!canvas->transparency_known) {
        canvas->transparent = true;
        size_t bytes = static_cast<size_t>(canvas->width) * canvas->height * 4;
        for (size_t i = 3; i < bytes; i += 4) {
            if (canvas->pixels[i]) { canvas->transparent = false; break; }
        }
        canvas->transparency_known = true;
    }
    return canvas->transparent ? Qtrue : Qfalse;
}
}
void init_bitmap() {
    graphics_error = rb_define_class("RGSSError",rb_eStandardError);
    bitmap_class = rb_define_class("Bitmap",rb_cObject);
    rb_global_variable(&graphics_error);
    rb_global_variable(&bitmap_class);
    rb_define_alloc_func(bitmap_class,canvas_alloc);
    rb_define_private_method(bitmap_class,"__empty",RUBY_METHOD_FUNC(canvas_empty),2);
    rb_define_private_method(bitmap_class,"__decode",RUBY_METHOD_FUNC(canvas_decode),1);
    rb_define_private_method(bitmap_class,"__fill",RUBY_METHOD_FUNC(canvas_fill),5);
    rb_define_private_method(bitmap_class,"__blt",RUBY_METHOD_FUNC(canvas_blt),1);
    rb_define_private_method(bitmap_class,"__text",RUBY_METHOD_FUNC(canvas_text),3);
    rb_define_private_method(bitmap_class,"__copy",RUBY_METHOD_FUNC(canvas_copy),1);
    rb_define_method(bitmap_class,"width",RUBY_METHOD_FUNC(canvas_width),0);
    rb_define_method(bitmap_class,"height",RUBY_METHOD_FUNC(canvas_height),0);
    rb_define_method(bitmap_class,"get_pixel",RUBY_METHOD_FUNC(canvas_get_pixel),2);
    rb_define_method(bitmap_class,"set_pixel",RUBY_METHOD_FUNC(canvas_set_pixel),3);
    rb_define_method(bitmap_class,"dispose",RUBY_METHOD_FUNC(canvas_dispose),0);
    rb_define_method(bitmap_class,"disposed?",RUBY_METHOD_FUNC(canvas_disposed),0);
    rb_define_method(bitmap_class,"__transparent?",RUBY_METHOD_FUNC(canvas_transparent),0);
    rb_define_method(bitmap_class,"hue_change",RUBY_METHOD_FUNC(canvas_hue),1);
    rb_define_method(bitmap_class,"__pixel_bytes",RUBY_METHOD_FUNC(canvas_pixel_bytes),0);
    rb_define_singleton_method(bitmap_class,"__text_cache_stats",RUBY_METHOD_FUNC(text_cache_stats),0);
    rb_define_singleton_method(bitmap_class,"__text_cache_enabled=",RUBY_METHOD_FUNC(text_cache_enabled),1);
    rb_define_singleton_method(bitmap_class,"__invalidate_text_cache",RUBY_METHOD_FUNC(invalidate_text_cache),0);
#ifdef RGSS_VXA
    rb_define_method(bitmap_class,"__blur",RUBY_METHOD_FUNC(vxa_blur),0);
    rb_define_method(bitmap_class,"__radial_blur",RUBY_METHOD_FUNC(vxa_radial_blur),2);
#endif
    rb_define_singleton_method(rb_define_class("Font",rb_cObject),"exist?",RUBY_METHOD_FUNC(font_exists),1);
}

void bitmap_capture_text_methods(){
#ifdef RGSS_VXA
    if(text_methods_ready)return;
    text_font=rb_path2class("Font");text_color=rb_path2class("Color");text_module=rb_path2class("RGSSXP");
    // Immutable after capture; write barriers avoid rescanning the method tree on minor GC.
    text_guard_root=TypedData_Wrap_Struct(rb_cObject,&text_guard_type,text_methods);
    rb_global_variable(&text_guard_root);
    for(const char* name:{"name","size","bold","italic","color","color=","outline","shadow","out_color"})remember_text_method(text_font,name);
    for(const char* name:{"red","green","blue","alpha","red=","green=","blue=","alpha=","set","vxa_set","clone","initialize_clone","initialize_copy"})remember_text_method(text_color,name);
    for(const char* name:{"to_s","encode","encoding","valid_encoding?","force_encoding","dup","initialize_dup","initialize_copy"})remember_text_method(rb_cString,name);
    remember_text_method(rb_singleton_class(rb_cString),"try_convert");remember_text_method(rb_singleton_class(text_module),"text");
    remember_text_method(bitmap_class,"__text");remember_text_method(bitmap_class,"vxa_draw_text");
    VALUE reference=rb_funcall(bitmap_class,rb_intern("instance_method"),1,ID2SYM(rb_intern("__text")));
    VALUE methods=rb_hash_new();rb_hash_aset(methods,ID2SYM(rb_intern("__text")),reference);
    rb_hash_aset(rb_ivar_get(text_module,rb_intern("@display_methods")),bitmap_class,methods);
    text_methods_ready=true;
#endif
}
