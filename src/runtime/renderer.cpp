#include <windows.h>
#include <d3d11.h>
#include <d3dcompiler.h>
#include <dxgi1_4.h>
#include <wrl/client.h>
#include <array>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <stdexcept>
#include <string>
#include <ruby.h>
#include "graphics.h"
#include "ui_input.h"
#include "browser.h"
#include "output_color.h"
#include "render_shader.h"
#include "display_geometry.h"
#include "refresh_clock.h"
#include "engine_profile.h"
#include <memory>
#ifdef RGSS_VXA
#include "vxa_tile_cache.h"
#else
#include "xp_tile_cache.h"
#endif

namespace {
using Microsoft::WRL::ComPtr;
struct DeviceError:std::runtime_error {
    HRESULT code;
    DeviceError(HRESULT result,const char* message):std::runtime_error(message),code(result){}
};
void checked(HRESULT result, const char* operation) {
    if (FAILED(result)) { char error[160]; sprintf_s(error,"%s failed (HRESULT 0x%08lx)",operation,result); throw DeviceError(result,error); }
}
bool device_loss(HRESULT code){
    return code==DXGI_ERROR_DEVICE_REMOVED||code==DXGI_ERROR_DEVICE_RESET||code==DXGI_ERROR_DEVICE_HUNG||code==DXGI_ERROR_DRIVER_INTERNAL_ERROR;
}
bool dispatch_messages();
struct Surface {
    ComPtr<ID3D11Texture2D> texture;
    ComPtr<ID3D11RenderTargetView> target;
    ComPtr<ID3D11ShaderResourceView> view;
};
using rgss_render::Constants;
using rgss_render::shader;
struct Query { ComPtr<ID3D11Query> disjoint,start,end; bool pending=false; UINT64 sequence=0; };
UINT64 thread_cpu(){FILETIME create{},exit{},kernel{},user{};if(!GetThreadTimes(GetCurrentThread(),&create,&exit,&kernel,&user))return 0;ULARGE_INTEGER k{},u{};k.LowPart=kernel.dwLowDateTime;k.HighPart=kernel.dwHighDateTime;u.LowPart=user.dwLowDateTime;u.HighPart=user.dwHighDateTime;return k.QuadPart+u.QuadPart;}
struct Renderer {
    HWND window=nullptr;
    WNDPROC previous_proc=nullptr;
    DWORD window_style=0;
    WINDOWPLACEMENT window_placement{sizeof(WINDOWPLACEMENT)};
    bool fullscreen=false;
    UINT width=engine_width,height=engine_height;
    UINT back_width=640,back_height=480;
    HANDLE previous_dpi=nullptr;
    HMONITOR color_monitor=nullptr;
    ULONGLONG color_checked=0;
    float white_scale=1.0f;
    DWORD owner=0;
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<IDXGISwapChain> swap;
    ComPtr<ID3D11RenderTargetView> back;
    ComPtr<ID3D11VertexShader> vertex;
    ComPtr<ID3D11PixelShader> pixel;
    ComPtr<ID3D11Buffer> constants;
    struct TileInstance { float position[4],source[4]; };
    static_assert(sizeof(TileInstance)==32,"Tile instance ABI");
    struct BatchStats { UINT quads=0,tile_draws=0,regular_draws=0,constant_maps=0,instance_maps=0;double scene_ms=0,present_ms=0; } batches;
    ComPtr<ID3D11VertexShader> tile_vertex;
    ComPtr<ID3D11InputLayout> tile_layout;
    ComPtr<ID3D11Buffer> tile_buffer;
    std::unique_ptr<TileInstance[]> tile_data;
    UINT tile_capacity=0,tile_cpu_capacity=0;
    bool tile_active=false;
    ComPtr<ID3D11SamplerState> sampler;
    ComPtr<ID3D11RasterizerState> raster;
    ComPtr<ID3D11BlendState> blend[3],replace;
    Surface scene,group,frozen;
    std::array<Query,16> queries;
    unsigned int query_index=0;
    double gpu_ms=-1;
    UINT64 gpu_valid=0,gpu_invalid=0;
    UINT64 sequence=0,gpu_sequence=0,cpu_begin=0,last_cpu=0;
    bool frozen_valid=false,close=false,ready=false,test_background=false,background_update=false;
    LARGE_INTEGER frequency{},deadline{},last_end{};
    int rate=engine_rate,frame=0;
    int remainder=0;
    double wait_ms=0,render_ms=0,parse_ms=0,scene_ms=0,present_ms=0;
    size_t scratch_used=0,scratch_reserved=0,tile_scratch_used=0,tile_scratch_reserved=0,expanded=0;
    double script_cpu_ms=0,render_cpu_ms=0,wait_cpu_ms=0;
    double focus_pause_ms=0;
    uint64_t upload_rects=0,upload_bytes=0,texture_creations=0;
    HANDLE timer=nullptr;
    HANDLE frame_latency=nullptr;
    rgss_refresh::Clock refresh;
    // Bitmaps keep their pixels in memory; a texture from an older generation is uploaded again.
    UINT generation=1;
    // The scene surface is blank after a recovery until the next present.
    bool scene_lost=false,no_gpu=false;
    enum Fault{NoFault,BeforeDraw,AtPresent};
    int fault=NoFault;
    void surface(Surface& out) {
        D3D11_TEXTURE2D_DESC desc{};
        desc.Width=width;desc.Height=height;desc.MipLevels=desc.ArraySize=1;
        desc.Format=DXGI_FORMAT_R8G8B8A8_UNORM;desc.SampleDesc.Count=1;
        desc.BindFlags=D3D11_BIND_RENDER_TARGET|D3D11_BIND_SHADER_RESOURCE;
        checked(device->CreateTexture2D(&desc,nullptr,&out.texture),"Create surface");
        checked(device->CreateRenderTargetView(out.texture.Get(),nullptr,&out.target),"Create surface target");
        checked(device->CreateShaderResourceView(out.texture.Get(),nullptr,&out.view),"Create surface view");
    }
    void log_adapter(){
        ComPtr<IDXGIDevice> dxgi;ComPtr<IDXGIAdapter> adapter;DXGI_ADAPTER_DESC desc{};
        if(FAILED(device.As(&dxgi))||FAILED(dxgi->GetAdapter(&adapter))||FAILED(adapter->GetDesc(&desc)))return;
        char name[512]{};WideCharToMultiByte(CP_UTF8,0,desc.Description,-1,name,sizeof(name)-1,nullptr,nullptr);
        runtime_log(std::string("GPU: ")+name);
    }
    void release_device(){
        ready=false;frozen_valid=false;tile_active=false;tile_capacity=0;query_index=0;++generation;
        // A window accepts one flip-model swap chain; unbind and flush so that the old one is really destroyed.
        if(context)context->ClearState();
        back.Reset();scene={};group={};frozen={};queries={};
        vertex.Reset();pixel.Reset();constants.Reset();tile_vertex.Reset();tile_layout.Reset();tile_buffer.Reset();
        sampler.Reset();raster.Reset();for(auto& state:blend)state.Reset();replace.Reset();
        if(frame_latency){CloseHandle(frame_latency);frame_latency=nullptr;}
        swap.Reset();
        if(context)context->Flush();
        context.Reset();device.Reset();
    }
    void simulate(int point){if(fault==point){fault=NoFault;throw DeviceError(DXGI_ERROR_DEVICE_REMOVED,"Simulated graphics device loss");}}
    bool lost(const std::exception& error){
        auto* failure=dynamic_cast<const DeviceError*>(&error);
        return (failure&&device_loss(failure->code))||(device&&FAILED(device->GetDeviceRemovedReason()));
    }
    // Returns false when the window closes while waiting. A driver that is being replaced has no usable
    // adapter for some seconds, so hardware is retried before the software renderer takes over.
    bool recover(const std::exception& error){
        HRESULT reason=device?device->GetDeviceRemovedReason():S_OK;
        char text[512];sprintf_s(text,"Graphics device lost: %s (reason 0x%08lx); recovering",error.what(),reason);runtime_log(text);
        release_device();scene_lost=true;
        ULONGLONG begin=GetTickCount64();
        for(;;){
            bool software=GetTickCount64()-begin>=10000;
            try{initialize(software);break;}
            catch(const std::exception& failure){
                if(software){
                    sprintf_s(text,"The graphics device stopped and could not be restored (%s). A graphics driver update, reset or removal does this; restart the game.",failure.what());
                    throw std::runtime_error(text);
                }
            }
            MsgWaitForMultipleObjectsEx(0,nullptr,250,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
            if(!dispatch_messages())return false;
        }
        sprintf_s(text,"Graphics device restored after %llu ms",GetTickCount64()-begin);runtime_log(text);
        return true;
    }
    // Runs a device operation and repeats it from the start after a device loss.
    template<class Action> bool guarded(Action action){
        for(int attempt=0;;++attempt){
            try{initialize();simulate(BeforeDraw);action();return true;}
            catch(const std::exception& error){
                if(attempt==3||!lost(error))throw;
                if(!recover(error))return false;
            }
        }
    }
    void initialize(bool software=true){
        if(ready)return;
        try{create(software);}catch(...){release_device();throw;}
    }
    void create(bool software) {
        if(!window||!IsWindow(window)) throw std::runtime_error("Game window is unavailable");
        DXGI_SWAP_CHAIN_DESC desc{};
        desc.BufferDesc.Width=back_width;desc.BufferDesc.Height=back_height;
        // Explicit linear presentation avoids implicit SDR conversion and preserves output precision.
        desc.BufferDesc.Format=DXGI_FORMAT_R16G16B16A16_FLOAT;
        desc.SampleDesc.Count=1;desc.BufferCount=2;
        desc.BufferUsage=DXGI_USAGE_RENDER_TARGET_OUTPUT;desc.OutputWindow=window;
        desc.Windowed=TRUE;desc.SwapEffect=DXGI_SWAP_EFFECT_FLIP_DISCARD;
        if(refresh.high())desc.Flags=DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
        D3D_FEATURE_LEVEL level=D3D_FEATURE_LEVEL_11_0;
        auto open=[&](D3D_DRIVER_TYPE type){return D3D11CreateDeviceAndSwapChain(nullptr,type,nullptr,0,&level,1,D3D11_SDK_VERSION,&desc,&swap,&device,nullptr,&context);};
        HRESULT opened=no_gpu?DXGI_ERROR_UNSUPPORTED:open(D3D_DRIVER_TYPE_HARDWARE);
        if(FAILED(opened)&&software){
            char text[160];sprintf_s(text,"No usable graphics hardware (HRESULT 0x%08lx); using the slower software renderer",opened);runtime_log(text);
            opened=open(D3D_DRIVER_TYPE_WARP);
        }
        checked(opened,"D3D11 device");
        if(refresh.high()){
            ComPtr<IDXGISwapChain2> paced;checked(swap.As(&paced),"Frame latency interface");
            checked(paced->SetMaximumFrameLatency(1),"Set frame latency");frame_latency=paced->GetFrameLatencyWaitableObject();
            if(!frame_latency)throw std::runtime_error("Frame latency wait handle unavailable");
        }
        ComPtr<IDXGISwapChain3> color_swap;checked(swap.As(&color_swap),"Swap-chain color interface");
        UINT color_support=0;checked(color_swap->CheckColorSpaceSupport(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709,&color_support),"Linear output support query");
        if(!(color_support&DXGI_SWAP_CHAIN_COLOR_SPACE_SUPPORT_FLAG_PRESENT))throw std::runtime_error("Linear output color space unavailable");
        checked(color_swap->SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709),"Explicit linear output color space");
        // Our window procedure owns Alt+Enter and geometry; DXGI must not change them again.
        ComPtr<IDXGIFactory> factory;
        checked(swap->GetParent(IID_PPV_ARGS(&factory)),"Get swap-chain factory");
        log_adapter();
        checked(factory->MakeWindowAssociation(window,DXGI_MWA_NO_WINDOW_CHANGES),"Disable automatic DXGI window changes");
        ComPtr<ID3D11Texture2D> buffer;
        checked(swap->GetBuffer(0,IID_PPV_ARGS(&buffer)),"Get back buffer");
        checked(device->CreateRenderTargetView(buffer.Get(),nullptr,&back),"Back buffer target");

        ComPtr<ID3DBlob> vs,ps,error;
        checked(D3DCompile(shader,sizeof(shader)-1,nullptr,nullptr,nullptr,"vs","vs_4_0",D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&vs,&error),"Compile vertex shader");
        checked(D3DCompile(shader,sizeof(shader)-1,nullptr,nullptr,nullptr,"ps","ps_4_0",D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&ps,&error),"Compile pixel shader");
        checked(device->CreateVertexShader(vs->GetBufferPointer(),vs->GetBufferSize(),nullptr,&vertex),"Create vertex shader");
        checked(device->CreatePixelShader(ps->GetBufferPointer(),ps->GetBufferSize(),nullptr,&pixel),"Create pixel shader");
        ComPtr<ID3DBlob> tiles;
        checked(D3DCompile(shader,sizeof(shader)-1,nullptr,nullptr,nullptr,"vs_tiles","vs_4_0",D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&tiles,&error),"Compile tile vertex shader");
        checked(device->CreateVertexShader(tiles->GetBufferPointer(),tiles->GetBufferSize(),nullptr,&tile_vertex),"Create tile vertex shader");
        D3D11_INPUT_ELEMENT_DESC elements[]{
            {"TILE_POSITION",0,DXGI_FORMAT_R32G32B32A32_FLOAT,0,0,D3D11_INPUT_PER_INSTANCE_DATA,1},
            {"TILE_SOURCE",0,DXGI_FORMAT_R32G32B32A32_FLOAT,0,16,D3D11_INPUT_PER_INSTANCE_DATA,1}};
        checked(device->CreateInputLayout(elements,2,tiles->GetBufferPointer(),tiles->GetBufferSize(),&tile_layout),"Create tile input layout");
        D3D11_BUFFER_DESC buffer_desc{};buffer_desc.ByteWidth=sizeof(Constants);buffer_desc.Usage=D3D11_USAGE_DYNAMIC;
        buffer_desc.BindFlags=D3D11_BIND_CONSTANT_BUFFER;buffer_desc.CPUAccessFlags=D3D11_CPU_ACCESS_WRITE;
        checked(device->CreateBuffer(&buffer_desc,nullptr,&constants),"Create quad constants");
        D3D11_SAMPLER_DESC sample{};sample.Filter=D3D11_FILTER_MIN_MAG_MIP_POINT;
        sample.AddressU=sample.AddressV=sample.AddressW=D3D11_TEXTURE_ADDRESS_CLAMP;sample.MaxLOD=D3D11_FLOAT32_MAX;
        checked(device->CreateSamplerState(&sample,&sampler),"Create sampler");
        D3D11_RASTERIZER_DESC raster_desc{};raster_desc.FillMode=D3D11_FILL_SOLID;raster_desc.CullMode=D3D11_CULL_NONE;
        raster_desc.ScissorEnable=TRUE;raster_desc.DepthClipEnable=TRUE;
        checked(device->CreateRasterizerState(&raster_desc,&raster),"Create rasterizer");
        for(int i=0;i<3;++i){
            D3D11_BLEND_DESC blend_desc{};auto& b=blend_desc.RenderTarget[0];b.BlendEnable=TRUE;
            b.SrcBlend=D3D11_BLEND_SRC_ALPHA;b.DestBlend=i==0?D3D11_BLEND_INV_SRC_ALPHA:D3D11_BLEND_ONE;
            b.BlendOp=i==2?D3D11_BLEND_OP_REV_SUBTRACT:D3D11_BLEND_OP_ADD;
            b.SrcBlendAlpha=D3D11_BLEND_ONE;b.DestBlendAlpha=D3D11_BLEND_INV_SRC_ALPHA;b.BlendOpAlpha=D3D11_BLEND_OP_ADD;
            b.RenderTargetWriteMask=D3D11_COLOR_WRITE_ENABLE_ALL;
            checked(device->CreateBlendState(&blend_desc,&blend[i]),"Create blend state");
        }
        D3D11_BLEND_DESC copy_desc{};copy_desc.RenderTarget[0].RenderTargetWriteMask=D3D11_COLOR_WRITE_ENABLE_ALL;
        checked(device->CreateBlendState(&copy_desc,&replace),"Create copy blend");
        surface(scene);surface(group);surface(frozen);
        const float transparent[4]{};context->ClearRenderTargetView(scene.target.Get(),transparent);
        context->ClearRenderTargetView(frozen.target.Get(),transparent);
        for(auto& q:queries){
            D3D11_QUERY_DESC query{};query.Query=D3D11_QUERY_TIMESTAMP_DISJOINT;
            checked(device->CreateQuery(&query,&q.disjoint),"Create disjoint query");
            query.Query=D3D11_QUERY_TIMESTAMP;
            checked(device->CreateQuery(&query,&q.start),"Create timestamp query");
            checked(device->CreateQuery(&query,&q.end),"Create timestamp query");
        }
        if(!timer){
            timer=CreateWaitableTimerExW(nullptr,nullptr,CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,TIMER_ALL_ACCESS);
            if(!timer) throw std::runtime_error("High resolution waitable timer unavailable");
            QueryPerformanceFrequency(&frequency);QueryPerformanceCounter(&deadline);last_end=deadline;
        }
        ready=true;
    }
    void upload(Canvas* canvas){
        if(canvas->generation!=generation){
            if(canvas->view){canvas->view->Release();canvas->view=nullptr;}
            if(canvas->texture){canvas->texture->Release();canvas->texture=nullptr;}
        }
        if(!canvas->texture){
            D3D11_TEXTURE2D_DESC desc{};desc.Width=canvas->width;desc.Height=canvas->height;
            desc.MipLevels=desc.ArraySize=1;desc.SampleDesc.Count=1;desc.Format=DXGI_FORMAT_R8G8B8A8_UNORM;
            desc.Usage=D3D11_USAGE_DEFAULT;desc.BindFlags=D3D11_BIND_SHADER_RESOURCE;
            D3D11_SUBRESOURCE_DATA initial{canvas->pixels,static_cast<UINT>(canvas->width*4),0};
            checked(device->CreateTexture2D(&desc,&initial,&canvas->texture),"Create bitmap texture");
            checked(device->CreateShaderResourceView(canvas->texture,nullptr,&canvas->view),"Create bitmap view");
            canvas->generation=generation;
            ++texture_creations;++upload_rects;upload_bytes+=static_cast<uint64_t>(canvas->width)*canvas->height*4;
        }else if(canvas->dirty){
            const auto& r=canvas->changed;
            D3D11_BOX box{static_cast<UINT>(r.left),static_cast<UINT>(r.top),0,static_cast<UINT>(r.right),static_cast<UINT>(r.bottom),1};
            context->UpdateSubresource(canvas->texture,0,&box,canvas->pixels+(static_cast<size_t>(r.top)*canvas->width+r.left)*4,canvas->width*4,0);
            ++upload_rects;upload_bytes+=static_cast<uint64_t>(r.right-r.left)*(r.bottom-r.top)*4;
        }
        canvas->dirty=false;
    }
    void target(ID3D11RenderTargetView* out){
        ID3D11ShaderResourceView* clear[3]{};context->PSSetShaderResources(0,3,clear);
        context->OMSetRenderTargets(1,&out,nullptr);
    }
    void resize_back(){
        RECT client{};GetClientRect(window,&client);
        UINT output_width=std::max<LONG>(client.right,1),output_height=std::max<LONG>(client.bottom,1);
        if(output_width==back_width&&output_height==back_height)return;
        context->OMSetRenderTargets(0,nullptr,nullptr);back.Reset();
        checked(swap->ResizeBuffers(0,output_width,output_height,DXGI_FORMAT_UNKNOWN,refresh.high()?DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT:0),"Resize window buffers");
        ComPtr<ID3D11Texture2D> buffer;checked(swap->GetBuffer(0,IID_PPV_ARGS(&buffer)),"Get resized buffer");
        checked(device->CreateRenderTargetView(buffer.Get(),nullptr,&back),"Resized window target");
        back_width=output_width;back_height=output_height;
    }
    void ensure_tile_cpu(UINT count){
        if(count>100000)throw std::length_error("Too many tile instances");
        if(count<=tile_cpu_capacity)return;
        UINT capacity=tile_cpu_capacity?tile_cpu_capacity:1024;
        while(capacity<count)capacity=std::min<UINT>(100000,capacity*2);
        auto data=std::make_unique<TileInstance[]>(capacity);
        tile_data=std::move(data);tile_cpu_capacity=capacity;
    }
    void ensure_tiles(UINT count){
        if(count<=tile_capacity)return;
        UINT capacity=tile_cpu_capacity;
        D3D11_BUFFER_DESC desc{};desc.ByteWidth=capacity*sizeof(TileInstance);desc.Usage=D3D11_USAGE_DYNAMIC;
        desc.BindFlags=D3D11_BIND_VERTEX_BUFFER;desc.CPUAccessFlags=D3D11_CPU_ACCESS_WRITE;
        ComPtr<ID3D11Buffer> buffer;checked(device->CreateBuffer(&desc,nullptr,&buffer),"Create tile instance buffer");
        tile_buffer=std::move(buffer);tile_capacity=capacity;tile_active=false;
    }
    void upload_tiles(UINT count){
        if(!count)return;
        D3D11_MAPPED_SUBRESOURCE mapped{};
        checked(context->Map(tile_buffer.Get(),0,D3D11_MAP_WRITE_DISCARD,0,&mapped),"Map tile instances");
        memcpy(mapped.pData,tile_data.get(),count*sizeof(TileInstance));context->Unmap(tile_buffer.Get(),0);
        ++batches.instance_maps;
    }
    void draw(ID3D11ShaderResourceView* image,Constants& values,const RECT& clip,int blend_mode=0,bool copy=false,UINT instances=0,UINT first_instance=0){
        if(instances&&!tile_active){
            context->VSSetShader(tile_vertex.Get(),nullptr,0);context->IASetInputLayout(tile_layout.Get());
            UINT stride=sizeof(TileInstance),offset=0;context->IASetVertexBuffers(0,1,tile_buffer.GetAddressOf(),&stride,&offset);
            tile_active=true;
        }else if(!instances&&tile_active){
            context->VSSetShader(vertex.Get(),nullptr,0);context->IASetInputLayout(nullptr);tile_active=false;
        }
        ++batches.constant_maps;
        D3D11_MAPPED_SUBRESOURCE mapped{};
        checked(context->Map(constants.Get(),0,D3D11_MAP_WRITE_DISCARD,0,&mapped),"Map quad constants");
        memcpy(mapped.pData,&values,sizeof(values));context->Unmap(constants.Get(),0);
        context->VSSetConstantBuffers(0,1,constants.GetAddressOf());context->PSSetConstantBuffers(0,1,constants.GetAddressOf());
        context->PSSetShaderResources(0,1,&image);context->RSSetScissorRects(1,&clip);
        context->OMSetBlendState(copy?replace.Get():blend[blend_mode].Get(),nullptr,0xffffffff);
        if(instances){context->DrawInstanced(6,instances,0,first_instance);++batches.tile_draws;}
        else{context->Draw(6,0);++batches.regular_draws;}
    }
    void query_result(Query& q){
        if(!q.pending)return;
        D3D11_QUERY_DATA_TIMESTAMP_DISJOINT status{};UINT64 start=0,end=0;
        HRESULT a=context->GetData(q.disjoint.Get(),&status,sizeof(status),D3D11_ASYNC_GETDATA_DONOTFLUSH);
        HRESULT b=context->GetData(q.start.Get(),&start,sizeof(start),D3D11_ASYNC_GETDATA_DONOTFLUSH);
        HRESULT c=context->GetData(q.end.Get(),&end,sizeof(end),D3D11_ASYNC_GETDATA_DONOTFLUSH);
        if(a==S_OK&&b==S_OK&&c==S_OK){
            q.pending=false;
            gpu_sequence=q.sequence;
            if(!status.Disjoint&&status.Frequency&&end>=start){gpu_ms=1000.0*(end-start)/status.Frequency;++gpu_valid;}
            else{gpu_ms=-1;++gpu_invalid;}
        }else if(FAILED(a)||FAILED(b)||FAILED(c)){q.pending=false;gpu_ms=-1;++gpu_invalid;}
    }
};
Renderer renderer;
LRESULT CALLBACK window_proc(HWND window,UINT message,WPARAM wparam,LPARAM lparam){
    if(message==WM_SIZE||message==WM_MOVE||message==WM_WINDOWPOSCHANGED||message==WM_DPICHANGED)browser_layout();
    if((message==WM_LBUTTONDOWN||message==WM_RBUTTONDOWN)&&browser_input_blocked())SetFocus(window);
    if(message==WM_DPICHANGED||message==WM_FONTCHANGE||message==WM_SETTINGCHANGE)bitmap_text_cache_invalidate();
    if(ui_input_message(window,message,wparam,lparam))return 0;
    input_message(message,wparam,lparam);
    if(message==WM_SYSKEYDOWN&&wparam==VK_RETURN&&(lparam&(1<<29))&&!(lparam&(1<<30))){
        auto& r=renderer;
        if(!r.fullscreen){
            r.window_style=static_cast<DWORD>(GetWindowLongPtrW(window,GWL_STYLE));GetWindowPlacement(window,&r.window_placement);
            MONITORINFO monitor{sizeof(MONITORINFO)};GetMonitorInfoW(MonitorFromWindow(window,MONITOR_DEFAULTTONEAREST),&monitor);
            if(!monitor.rcMonitor.right&&!monitor.rcMonitor.bottom)return 0;
            SetWindowLongPtrW(window,GWL_STYLE,(r.window_style&~(WS_OVERLAPPEDWINDOW|WS_MAXIMIZE|WS_MINIMIZE))|WS_POPUP);
            if(!SetWindowPos(window,nullptr,monitor.rcMonitor.left,monitor.rcMonitor.top,monitor.rcMonitor.right-monitor.rcMonitor.left,monitor.rcMonitor.bottom-monitor.rcMonitor.top,SWP_FRAMECHANGED|SWP_NOZORDER))return 0;
        }else{
            SetWindowLongPtrW(window,GWL_STYLE,r.window_style);
            SetWindowPlacement(window,&r.window_placement);
            SetWindowPos(window,nullptr,0,0,0,0,SWP_FRAMECHANGED|SWP_NOZORDER|SWP_NOMOVE|SWP_NOSIZE);
        }
        r.fullscreen=!r.fullscreen;return 0;
    }
    if(message==WM_DPICHANGED){
        auto* rect=reinterpret_cast<RECT*>(lparam);
        if(!renderer.fullscreen)SetWindowPos(window,nullptr,rect->left,rect->top,rect->right-rect->left,rect->bottom-rect->top,SWP_NOZORDER|SWP_NOACTIVATE);
        return 0;
    }
    // This engine owns geometry and fullscreen handling; restore the launcher procedure at teardown.
    return DefWindowProcW(window,message,wparam,lparam);
}
float number(VALUE array,long index){return static_cast<float>(NUM2DBL(rb_ary_entry(array,index)));}
float property(VALUE value,const char* name){return static_cast<float>(NUM2DBL(rb_funcall(value,rb_intern(name),0)));}
RECT rectangle(VALUE value){return {static_cast<LONG>(property(value,"x")),static_cast<LONG>(property(value,"y")),static_cast<LONG>(property(value,"x")+property(value,"width")),static_cast<LONG>(property(value,"y")+property(value,"height"))};}
void effect(Constants& state,VALUE color,VALUE tone){
    if(!NIL_P(color)){state.color[0]=property(color,"red")/255;state.color[1]=property(color,"green")/255;state.color[2]=property(color,"blue")/255;state.color[3]=property(color,"alpha")/255;}
    if(!NIL_P(tone)){state.tone[0]=property(tone,"red")/255;state.tone[1]=property(tone,"green")/255;state.tone[2]=property(tone,"blue")/255;state.tone[3]=property(tone,"gray")/255;}
}
Constants screen(){Constants s{};s.position[2]=static_cast<float>(renderer.width);s.position[3]=static_cast<float>(renderer.height);s.resolution[0]=static_cast<float>(renderer.width);s.resolution[1]=static_cast<float>(renderer.height);s.source[2]=s.source[3]=1;s.transform[0]=s.transform[1]=s.transform[2]=1;s.origin[2]=1;return s;}
#ifdef RGSS_VXA
VALUE tile_quads(VALUE,VALUE commands,VALUE bitmap,VALUE x,VALUE y,VALUE parts){
    Check_Type(commands,T_ARRAY);Check_Type(parts,T_ARRAY);
    if(RARRAY_LEN(parts)>8)rb_raise(rb_eArgError,"Too many tile quarters");
    canvas_get(bitmap);
    ID plus=rb_intern("+");
    for(long i=0;i<RARRAY_LEN(parts);++i){
        VALUE p=rb_ary_entry(parts,i);Check_Type(p,T_ARRAY);
        if(RARRAY_LEN(p)!=6)rb_raise(rb_eArgError,"Invalid tile quarter");
        VALUE px=rb_ary_entry(p,0),py=rb_ary_entry(p,1);
        VALUE dx=RB_FIXNUM_P(x)&&RB_FIXNUM_P(px)?LONG2NUM(FIX2LONG(x)+FIX2LONG(px)):rb_funcall(x,plus,1,px);
        VALUE dy=RB_FIXNUM_P(y)&&RB_FIXNUM_P(py)?LONG2NUM(FIX2LONG(y)+FIX2LONG(py)):rb_funcall(y,plus,1,py);
        VALUE w=rb_ary_entry(p,4),h=rb_ary_entry(p,5);
        VALUE values[22]={INT2FIX(0),bitmap,dx,dy,w,h,rb_ary_entry(p,2),rb_ary_entry(p,3),w,h,
            INT2FIX(1),INT2FIX(1),INT2FIX(0),INT2FIX(0),INT2FIX(0),INT2FIX(255),INT2FIX(0),Qnil,Qnil,INT2FIX(0),Qnil,Qfalse};
        rb_ary_push(commands,rb_ary_new_from_values(22,values));
    }
    return Qnil;
}
#endif
VALUE present(VALUE,VALUE commands,VALUE progress,VALUE mask_value,VALUE vague){
    LARGE_INTEGER parse_start{};QueryPerformanceCounter(&parse_start);
    Check_Type(commands,T_ARRAY);
    if(GetCurrentThreadId()!=renderer.owner)rb_raise(rb_eThreadError,"Graphics requires the game thread");
    // Parse Ruby objects before C++ resources are acquired; no exception crosses a C++ owner.
    struct Draw {int kind;Canvas* bitmap;Constants state;RECT clip;int blend;};
    struct Node {int kind;long index;};
    struct Run {Canvas* bitmap;RECT clip;UINT first,count;};
#ifdef RGSS_VXA
    constexpr int tile_kind=3;
#else
    constexpr int tile_kind=4;
#endif
    long top_count=RARRAY_LEN(commands),count=0,regular_count=0,tile_count=0;
    if(top_count>100000)rb_raise(rb_eArgError,"Too many rendering commands");
    for(long i=0;i<top_count;++i){
        VALUE command=rb_ary_entry(commands,i);Check_Type(command,T_ARRAY);
        int kind=NUM2INT(rb_ary_entry(command,0));size_t additional=1,flashes=0;
        if(kind==tile_kind){
#ifdef RGSS_VXA
            additional=vxa_batch_count(command);
#else
            additional=xp_batch_count(command,&flashes);
#endif
        }
        if(additional>static_cast<size_t>(100000-count))rb_raise(rb_eArgError,"Too many rendering commands");
        if(kind==tile_kind){tile_count+=static_cast<long>(additional-flashes);regular_count+=static_cast<long>(flashes);}else ++regular_count;
        count+=static_cast<long>(additional);
    }
    char allocation_error[192]{};
    try{renderer.ensure_tile_cpu(static_cast<UINT>(tile_count));}catch(const std::exception& e){strncpy_s(allocation_error,e.what(),_TRUNCATE);}
    if(*allocation_error)rb_raise(rb_path2class("RGSSError"),"%s",allocation_error);
    VALUE storage=rb_str_new(nullptr,regular_count*sizeof(Draw));
    VALUE order_storage=rb_str_new(nullptr,std::max<long>(64,count*sizeof(Node)));
    VALUE run_storage=rb_str_new(nullptr,std::max<long>(64,tile_count*sizeof(Run)));
    auto* nodes=reinterpret_cast<Node*>(RSTRING_PTR(order_storage));
    auto* runs=reinterpret_cast<Run*>(RSTRING_PTR(run_storage));
    long node_count=0,run_count=0;UINT tile_used=0;
    VALUE bitmap_roots=rb_ary_new();
    auto* draws=reinterpret_cast<Draw*>(RSTRING_PTR(storage));
    RECT viewport{0,0,static_cast<LONG>(renderer.width),static_cast<LONG>(renderer.height)};
    long used=0;
    struct Sink {
        Node* nodes;Run* runs;long nodes_used,runs_used;UINT used,capacity;RECT clip;Renderer::TileInstance* instances;bool boundary;
        static void emit(void* pointer,Canvas* bitmap,double x,double y,int sx,int sy,int w,int h){
            auto& out=*static_cast<Sink*>(pointer);
            if(out.used>=out.capacity)rb_raise(rb_eArgError,"Tile batch changed while parsing");
            auto& d=out.instances[out.used];
            d.position[0]=static_cast<float>(x);d.position[1]=static_cast<float>(y);d.position[2]=static_cast<float>(w);d.position[3]=static_cast<float>(h);
            d.source[0]=static_cast<float>(sx)/bitmap->width;d.source[1]=static_cast<float>(sy)/bitmap->height;
            d.source[2]=static_cast<float>(w)/bitmap->width;d.source[3]=static_cast<float>(h)/bitmap->height;
            if(out.boundary||out.runs[out.runs_used-1].bitmap!=bitmap){
                out.runs[out.runs_used]={bitmap,out.clip,out.used,0};out.nodes[out.nodes_used++]={3,out.runs_used++};out.boundary=false;
            }
            ++out.runs[out.runs_used-1].count;++out.used;
        }
    };
    for(long i=0;i<top_count;++i){
        VALUE command=rb_ary_entry(commands,i);Check_Type(command,T_ARRAY);
        int kind=NUM2INT(rb_ary_entry(command,0));
        if(kind==tile_kind){
            rb_ary_concat(bitmap_roots,rb_ary_entry(command,3));
            Sink sink{nodes,runs,node_count,run_count,tile_used,static_cast<UINT>(tile_count),viewport,renderer.tile_data.get(),true};
#ifdef RGSS_VXA
            vxa_batch_expand(command,&sink,Sink::emit);
#else
            struct XPSink {Sink* tiles;Draw* draws;long used,capacity;} xp{&sink,draws,used,regular_count};
            xp_batch_expand(command,&xp,[](void* pointer,Canvas* bitmap,double x,double y,int sx,int sy,int w,int h,int flash,int opacity){
                auto& out=*static_cast<XPSink*>(pointer);
                if(!flash){Sink::emit(out.tiles,bitmap,x,y,sx,sy,w,h);return;}
                if(out.used>=out.capacity)rb_raise(rb_eArgError,"Flash batch changed while parsing");
                out.tiles->nodes[out.tiles->nodes_used++]={0,out.used};out.tiles->boundary=true;
                Draw& d=out.draws[out.used++];memset(&d,0,sizeof(d));d.kind=0;d.bitmap=bitmap;d.state=screen();d.clip=out.tiles->clip;
                d.state.position[0]=static_cast<float>(x);d.state.position[1]=static_cast<float>(y);d.state.position[2]=static_cast<float>(w);d.state.position[3]=static_cast<float>(h);
                d.state.source[0]=static_cast<float>(sx)/bitmap->width;d.state.source[1]=static_cast<float>(sy)/bitmap->height;d.state.source[2]=static_cast<float>(w)/bitmap->width;d.state.source[3]=static_cast<float>(h)/bitmap->height;
                d.blend=1;d.state.origin[2]=opacity/255.0f;d.state.color[0]=(flash>>8&15)/15.0f;d.state.color[1]=(flash>>4&15)/15.0f;d.state.color[2]=(flash&15)/15.0f;d.state.color[3]=1;
            });used=xp.used;
#endif
            node_count=sink.nodes_used;run_count=sink.runs_used;tile_used=sink.used;continue;
        }
        if(used>=regular_count||node_count>=count)rb_raise(rb_eArgError,"Rendering commands changed while parsing");
        nodes[node_count++]={kind,used};
        Draw& d=draws[used++];memset(&d,0,sizeof(d));d.kind=kind;d.state=screen();d.clip=viewport;
        if(d.kind==0){
            if(RARRAY_LEN(command)!=22)rb_raise(rb_eArgError,"Invalid quad command");
            VALUE bitmap=rb_ary_entry(command,1);rb_ary_push(bitmap_roots,bitmap);
            d.bitmap=canvas_get(bitmap);
            d.state.position[0]=number(command,2);d.state.position[1]=number(command,3);d.state.position[2]=number(command,4);d.state.position[3]=number(command,5);
            d.state.source[0]=number(command,6)/d.bitmap->width;d.state.source[1]=number(command,7)/d.bitmap->height;
            d.state.source[2]=number(command,8)/d.bitmap->width;d.state.source[3]=number(command,9)/d.bitmap->height;
            d.state.transform[0]=number(command,10);d.state.transform[1]=number(command,11);
            double angle=-number(command,12)*3.141592653589793/180;
            d.state.transform[2]=static_cast<float>(cos(angle));d.state.transform[3]=static_cast<float>(sin(angle));
            d.state.origin[0]=number(command,13);d.state.origin[1]=number(command,14);d.state.origin[2]=number(command,15)/255;d.state.origin[3]=number(command,19);
            d.blend=NUM2INT(rb_ary_entry(command,16));if(d.blend<0||d.blend>2)rb_raise(rb_eArgError,"Invalid blend mode");
            effect(d.state,rb_ary_entry(command,17),rb_ary_entry(command,18));
            VALUE clip=rb_ary_entry(command,20);if(!NIL_P(clip)){RECT area=rectangle(clip);IntersectRect(&d.clip,&viewport,&area);}
            d.state.extra[1]=RTEST(rb_ary_entry(command,21))?1.0f:0.0f;
        }else if(d.kind==1){viewport=rectangle(rb_ary_entry(command,1));RECT full{0,0,static_cast<LONG>(renderer.width),static_cast<LONG>(renderer.height)};IntersectRect(&viewport,&viewport,&full);d.clip=viewport;}
        else if(d.kind==2){effect(d.state,rb_ary_entry(command,2),rb_ary_entry(command,3));d.clip=viewport;viewport={0,0,static_cast<LONG>(renderer.width),static_cast<LONG>(renderer.height)};}
        else rb_raise(rb_eArgError,"Unknown rendering command");
    }
    renderer.expanded=count;
    renderer.tile_scratch_used=run_count*(sizeof(Run)+sizeof(Node));
    renderer.tile_scratch_reserved=tile_count?RSTRING_LEN(run_storage)+RSTRING_LEN(order_storage)-regular_count*sizeof(Node):0;
    renderer.scratch_used=used*sizeof(Draw)+node_count*sizeof(Node)+run_count*sizeof(Run);
    renderer.scratch_reserved=RSTRING_LEN(storage)+RSTRING_LEN(order_storage)+RSTRING_LEN(run_storage);
    Canvas* mask=NIL_P(mask_value)?nullptr:canvas_get(mask_value);
    float fade=static_cast<float>(NUM2DBL(progress)),fuzz=static_cast<float>(NUM2DBL(vague));
    // Ruby color/rectangle hooks may dispose a bitmap parsed earlier in this frame.
    for(long i=0;i<used;++i)if(draws[i].bitmap&&(draws[i].bitmap->disposed||!draws[i].bitmap->pixels))rb_raise(rb_path2class("RGSSError"),"disposed bitmap while parsing");
    for(long i=0;i<run_count;++i)if(runs[i].bitmap->disposed||!runs[i].bitmap->pixels)rb_raise(rb_path2class("RGSSError"),"disposed tile bitmap while parsing");
    if(mask&&(mask->disposed||!mask->pixels))rb_raise(rb_path2class("RGSSError"),"disposed transition bitmap while parsing");
    char failure[256]{};
    {
        try{renderer.guarded([&]{
            auto& r=renderer;LARGE_INTEGER start{};QueryPerformanceCounter(&start);
            r.parse_ms=1000.0*(start.QuadPart-parse_start.QuadPart)/r.frequency.QuadPart;r.resize_back();
            r.batches={};r.batches.quads=tile_used;
            r.ensure_tiles(tile_used);r.upload_tiles(tile_used);
            Constants tile_state=screen();r.tile_active=false;
            HMONITOR monitor=MonitorFromWindow(r.window,MONITOR_DEFAULTTONEAREST);ULONGLONG now=GetTickCount64();
            if(monitor!=r.color_monitor||now-r.color_checked>=1000){r.white_scale=output_white_scale(monitor);r.color_monitor=monitor;r.color_checked=now;}
            r.query_result(r.queries[r.query_index]);auto& q=r.queries[r.query_index];bool queried=!q.pending;
            if(queried){q.sequence=r.sequence;r.context->Begin(q.disjoint.Get());r.context->End(q.start.Get());}
            r.context->IASetInputLayout(nullptr);r.context->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            r.context->VSSetShader(r.vertex.Get(),nullptr,0);r.context->PSSetShader(r.pixel.Get(),nullptr,0);
            r.context->PSSetSamplers(0,1,r.sampler.GetAddressOf());r.context->RSSetState(r.raster.Get());
            D3D11_VIEWPORT full{0,0,static_cast<float>(r.width),static_cast<float>(r.height),0,1};r.context->RSSetViewports(1,&full);
            r.target(r.scene.target.Get());const float black[4]={0,0,0,1};r.context->ClearRenderTargetView(r.scene.target.Get(),black);
            for(long i=0;i<node_count;++i){
                auto node=nodes[i];
                if(node.kind==3){auto& run=runs[node.index];r.upload(run.bitmap);r.draw(run.bitmap->view,tile_state,run.clip,0,false,run.count,run.first);continue;}
                auto& d=draws[node.index];
                if(d.kind==0){r.upload(d.bitmap);r.draw(d.bitmap->view,d.state,d.clip,d.blend);}
                else if(d.kind==2){
                    // Contents are already in the scene, blended with what lies behind the viewport. As in the original
                    // runtimes, its tone and then its color change everything inside its rectangle.
                    const auto* tone=d.state.tone;bool toned=tone[0]!=0||tone[1]!=0||tone[2]!=0||tone[3]!=0;
                    if(toned&&d.clip.right>d.clip.left&&d.clip.bottom>d.clip.top){
                        D3D11_BOX box{static_cast<UINT>(d.clip.left),static_cast<UINT>(d.clip.top),0,static_cast<UINT>(d.clip.right),static_cast<UINT>(d.clip.bottom),1};
                        ID3D11ShaderResourceView* none=nullptr;r.context->PSSetShaderResources(0,1,&none);
                        r.context->CopySubresourceRegion(r.group.texture.Get(),0,box.left,box.top,0,r.scene.texture.Get(),0,&box);
                        Constants contents=d.state;memset(contents.color,0,sizeof(contents.color));r.draw(r.group.view.Get(),contents,d.clip,0,true);
                    }
                    if(d.state.color[3]>0){Constants overlay=screen();memcpy(overlay.color,d.state.color,sizeof(overlay.color));overlay.extra[0]=3;r.draw(r.group.view.Get(),overlay,d.clip);}
                }
            }
            r.target(r.back.Get());r.context->ClearRenderTargetView(r.back.Get(),black);
            auto bounds=rgss_display::fit(static_cast<float>(r.width),static_cast<float>(r.height),static_cast<float>(r.back_width),static_cast<float>(r.back_height));
            D3D11_VIEWPORT fitted{bounds.x,bounds.y,bounds.width,bounds.height,0,1};r.context->RSSetViewports(1,&fitted);
            Constants copy=screen();copy.extra[0]=4;copy.color[0]=r.white_scale;RECT clip{0,0,static_cast<LONG>(r.back_width),static_cast<LONG>(r.back_height)};
            if(fade>=0&&r.frozen_valid){copy.extra[0]=2;copy.extra[2]=fade;copy.extra[3]=mask?fuzz:-1;
                ID3D11ShaderResourceView* resources[2]={r.frozen.view.Get(),nullptr};if(mask){r.upload(mask);resources[1]=mask->view;}
                r.context->PSSetShaderResources(1,2,resources);
            }
            r.draw(r.scene.view.Get(),copy,clip,0,true);
            if(queried){r.context->End(q.end.Get());r.context->End(q.disjoint.Get());q.pending=true;}
            r.query_index=(r.query_index+1)%r.queries.size();
            LARGE_INTEGER before_present{};QueryPerformanceCounter(&before_present);
            r.scene_ms=1000.0*(before_present.QuadPart-start.QuadPart)/r.frequency.QuadPart;
            r.batches.scene_ms=r.scene_ms;
            r.simulate(Renderer::AtPresent);
            HRESULT displayed=r.swap->Present(0,r.refresh.high()?DXGI_PRESENT_DO_NOT_WAIT:0);
            if(displayed==DXGI_ERROR_WAS_STILL_DRAWING||displayed==DXGI_STATUS_OCCLUDED)++r.refresh.dropped;
            else{checked(displayed,"Present");++r.refresh.presented;}
            LARGE_INTEGER end{};QueryPerformanceCounter(&end);
            r.present_ms=1000.0*(end.QuadPart-before_present.QuadPart)/r.frequency.QuadPart;
            r.batches.present_ms=r.present_ms;
            r.render_ms=1000.0*(end.QuadPart-start.QuadPart)/r.frequency.QuadPart;
            r.render_cpu_ms=r.cpu_begin?(thread_cpu()-r.cpu_begin)/10000.0:0;
            ++r.sequence;r.scene_lost=false;
        });}catch(const std::exception& e){strncpy_s(failure,e.what(),_TRUNCATE);}
    }
    RB_GC_GUARD(order_storage);RB_GC_GUARD(run_storage);
    RB_GC_GUARD(bitmap_roots);RB_GC_GUARD(storage);RB_GC_GUARD(commands);RB_GC_GUARD(mask_value);
    if(*failure)rb_raise(rb_path2class("RGSSError"),"%s",failure);
    return Qnil;
}
// Used while a lost device is being restored: no Ruby code may run and nothing may raise here.
bool dispatch_messages(){
    MSG message{};while(PeekMessageW(&message,nullptr,0,0,PM_REMOVE)){if(message.message==WM_QUIT)renderer.close=true;if(input_pretranslate(message))continue;TranslateMessage(&message);DispatchMessageW(&message);}
    return !renderer.close&&IsWindow(renderer.window);
}
bool pump(){
    MSG message{};while(PeekMessageW(&message,nullptr,0,0,PM_REMOVE)){if(message.message==WM_QUIT)renderer.close=true;if(browser_pretranslate(message)||input_pretranslate(message))continue;ui_input_pretranslate(message);TranslateMessage(&message);DispatchMessageW(&message);}
    browser_pump();
    if(renderer.close||!IsWindow(renderer.window))return false;
    if(input_take_reset()){
        ID name=rb_intern("Reset");VALUE klass=rb_const_defined_at(rb_cObject,name)?rb_const_get_at(rb_cObject,name):rb_define_class("Reset",rb_eException);
        rb_exc_raise(rb_exc_new_cstr(klass,""));
    }
    return true;
}
VALUE tick(VALUE){
    auto& r=renderer;
    if(GetCurrentThreadId()!=r.owner)rb_raise(rb_eThreadError,"Graphics requires the game thread");
    if(!pump())rb_exit(0);
    r.focus_pause_ms=0;
    if(!r.test_background&&!r.background_update&&GetForegroundWindow()!=r.window){
        LARGE_INTEGER paused{},resumed{};QueryPerformanceCounter(&paused);
        do{MsgWaitForMultipleObjectsEx(0,nullptr,100,QS_ALLINPUT,MWMO_INPUTAVAILABLE);if(!pump())rb_exit(0);}while(GetForegroundWindow()!=r.window);
        QueryPerformanceCounter(&resumed);
        if(r.frequency.QuadPart)r.focus_pause_ms=1000.0*(resumed.QuadPart-paused.QuadPart)/r.frequency.QuadPart;
        r.deadline=resumed;r.remainder=0;r.refresh.reset();
    }
    UINT64 cpu=thread_cpu();LARGE_INTEGER start{},now{};QueryPerformanceCounter(&start);
    if(!r.frequency.QuadPart){QueryPerformanceFrequency(&r.frequency);r.deadline=start;}
    LONGLONG interval=r.frequency.QuadPart/r.rate;
    if(start.QuadPart>r.deadline.QuadPart+interval)++r.refresh.late;
    if(start.QuadPart-r.deadline.QuadPart>r.frequency.QuadPart/4){r.deadline=start;r.refresh.reset();}
    r.deadline.QuadPart+=interval;
    r.remainder+=static_cast<int>(r.frequency.QuadPart%r.rate);
    if(r.remainder>=r.rate){++r.deadline.QuadPart;r.remainder-=r.rate;}
    for(;;){
        QueryPerformanceCounter(&now);LONGLONG remaining=r.deadline.QuadPart-now.QuadPart;if(remaining<=0)break;
        LARGE_INTEGER due{};due.QuadPart=-std::max<LONGLONG>(1,remaining*10000000/r.frequency.QuadPart);
        if(r.timer&&SetWaitableTimer(r.timer,&due,0,nullptr,nullptr,FALSE))MsgWaitForMultipleObjectsEx(1,&r.timer,INFINITE,QS_ALLINPUT,MWMO_INPUTAVAILABLE);
        else MsgWaitForMultipleObjectsEx(0,nullptr,static_cast<DWORD>(std::max<LONGLONG>(1,remaining*1000/r.frequency.QuadPart)),QS_ALLINPUT,MWMO_INPUTAVAILABLE);
        if(!pump())rb_exit(0);
    }
    r.wait_ms=1000.0*(now.QuadPart-start.QuadPart)/r.frequency.QuadPart;r.last_end=now;r.last_cpu=thread_cpu();r.wait_cpu_ms=(r.last_cpu-cpu)/10000.0;++r.frame;return Qnil;
}
VALUE freeze_frame(VALUE){char failure[256]{};{try{renderer.guarded([]{ID3D11ShaderResourceView* empty[3]{};renderer.context->PSSetShaderResources(0,3,empty);renderer.context->CopyResource(renderer.frozen.texture.Get(),renderer.scene.texture.Get());renderer.frozen_valid=!renderer.scene_lost;});}catch(const std::exception& e){strncpy_s(failure,e.what(),_TRUNCATE);}}if(*failure)rb_raise(rb_path2class("RGSSError"),"%s",failure);return Qnil;}
void fit_window(){
    auto& r=renderer;if(!r.window||r.fullscreen)return;
    MONITORINFO monitor{sizeof(MONITORINFO)};
    if(!GetMonitorInfoW(MonitorFromWindow(r.window,MONITOR_DEFAULTTONEAREST),&monitor))throw std::runtime_error("Monitor work area unavailable");
    DWORD style=static_cast<DWORD>(GetWindowLongPtrW(r.window,GWL_STYLE))|WS_THICKFRAME|WS_MAXIMIZEBOX;
    using GetDpi=UINT(WINAPI*)(HWND);using AdjustDpi=BOOL(WINAPI*)(LPRECT,DWORD,BOOL,DWORD,UINT);
    auto get_dpi=reinterpret_cast<GetDpi>(GetProcAddress(GetModuleHandleW(L"user32.dll"),"GetDpiForWindow"));
    auto adjust=reinterpret_cast<AdjustDpi>(GetProcAddress(GetModuleHandleW(L"user32.dll"),"AdjustWindowRectExForDpi"));
    UINT dpi=get_dpi?get_dpi(r.window):96;DWORD ex_style=static_cast<DWORD>(GetWindowLongPtrW(r.window,GWL_EXSTYLE));
    auto frame_rect=[&](RECT& rect){if(adjust)adjust(&rect,style,FALSE,ex_style,dpi);else AdjustWindowRectEx(&rect,style,FALSE,ex_style);};
    RECT frame{};frame_rect(frame);
    auto fit=rgss_display::fit(static_cast<float>(r.width),static_cast<float>(r.height),
        static_cast<float>(std::max<LONG>(1,monitor.rcWork.right-monitor.rcWork.left-(frame.right-frame.left))),
        static_cast<float>(std::max<LONG>(1,monitor.rcWork.bottom-monitor.rcWork.top-(frame.bottom-frame.top))));
    RECT rect{0,0,static_cast<LONG>(std::min<float>(static_cast<float>(r.width),fit.width)),static_cast<LONG>(std::min<float>(static_cast<float>(r.height),fit.height))};
    frame_rect(rect);
    int width=rect.right-rect.left,height=rect.bottom-rect.top;
    SetWindowLongPtrW(r.window,GWL_STYLE,style);
    if(!SetWindowPos(r.window,nullptr,monitor.rcWork.left+(monitor.rcWork.right-monitor.rcWork.left-width)/2,
        monitor.rcWork.top+(monitor.rcWork.bottom-monitor.rcWork.top-height)/2,width,height,SWP_FRAMECHANGED|SWP_NOZORDER))throw std::runtime_error("Resize game window failed");
}
VALUE screen_width(VALUE){return UINT2NUM(renderer.width);}
VALUE screen_height(VALUE){return UINT2NUM(renderer.height);}
VALUE resize_screen(VALUE,VALUE width,VALUE height){
    if(GetCurrentThreadId()!=renderer.owner)rb_raise(rb_eThreadError,"Graphics requires the game thread");
    int w=NUM2INT(width),h=NUM2INT(height);
    if(!rgss_display::valid(w,h))rb_raise(rb_eArgError,"Screen must be 1..4096 per axis and at most 8294400 pixels");
    char failure[256]{};
    {
        auto& r=renderer;UINT old_width=r.width,old_height=r.height;
        try{
            r.width=w;r.height=h;fit_window();browser_layout();
            // A device restored here already has surfaces of the new size; creating them again is harmless.
            if(r.ready)r.guarded([&]{
                Surface scene,group,frozen;r.surface(scene);r.surface(group);r.surface(frozen);
                r.target(nullptr);ID3D11ShaderResourceView* empty[3]{};r.context->PSSetShaderResources(0,3,empty);
                r.scene=std::move(scene);r.group=std::move(group);r.frozen=std::move(frozen);
                const float black[4]={0,0,0,1};r.context->ClearRenderTargetView(r.scene.target.Get(),black);
            });
            r.frozen_valid=false;
        }catch(const std::exception& e){r.width=old_width;r.height=old_height;strncpy_s(failure,e.what(),_TRUNCATE);}
    }
    if(*failure)rb_raise(rb_path2class("RGSSError"),"%s",failure);
    return Qnil;
}
VALUE frame_count(VALUE){return INT2NUM(renderer.frame);}
VALUE set_frame_count(VALUE,VALUE count){renderer.frame=NUM2INT(count);return count;}
VALUE stock120(VALUE){return renderer.refresh.high()?Qtrue:Qfalse;}
VALUE logic_rate(VALUE){return INT2NUM(renderer.refresh.high()?120:renderer.rate);}
VALUE render_rate(VALUE){return INT2NUM(renderer.refresh.high()?renderer.refresh.output:renderer.rate);}
VALUE set_render_rate(VALUE,VALUE value){
    if(GetCurrentThreadId()!=renderer.owner)rb_raise(rb_eThreadError,"Graphics requires the game thread");
    int rate=NUM2INT(value);
    if(!renderer.refresh.high()||!rgss_refresh::Clock::valid(rate))rb_raise(rb_eArgError,"Render rate requires stock120 and must be 40, 60 or 120");
    renderer.refresh.output=rate;renderer.refresh.reset();return value;
}
VALUE should_render(VALUE){
    if(GetCurrentThreadId()!=renderer.owner)rb_raise(rb_eThreadError,"Graphics requires the game thread");
    auto& r=renderer;if(!r.refresh.high())return Qtrue;
    if(!r.refresh.next())return Qfalse;
    // Catch up simulation ticks before spending more time on an overdue frame.
    LARGE_INTEGER now{};QueryPerformanceCounter(&now);
    if(r.frequency.QuadPart && now.QuadPart-r.deadline.QuadPart >= r.frequency.QuadPart/r.rate){
        ++r.refresh.dropped;
        return Qfalse;
    }
    char failure[256]{};bool ready=false;
    {try{
        r.guarded([&]{
            // Give the previous presentation a bounded chance to release its slot within this tick.
            DWORD budget=now.QuadPart-r.deadline.QuadPart<r.frequency.QuadPart/(r.rate*2)?1:0;
            ready=WaitForSingleObject(r.frame_latency,budget)==WAIT_OBJECT_0;
            // The slot of a removed device is never released, so nothing would reach Present again.
            if(!ready)checked(r.device->GetDeviceRemovedReason(),"Frame slot");
        });
    }catch(const std::exception& e){strncpy_s(failure,e.what(),_TRUNCATE);}}
    if(*failure)rb_raise(rb_path2class("RGSSError"),"%s",failure);
    if(!ready)++r.refresh.dropped;
    return ready?Qtrue:Qfalse;
}
VALUE refresh_stats(VALUE){auto& c=renderer.refresh;return rb_ary_new_from_args(4,ULL2NUM(c.due),ULL2NUM(c.presented),ULL2NUM(c.dropped),ULL2NUM(c.late));}
VALUE frame_rate(VALUE){return INT2NUM(renderer.rate);}
VALUE background_update(VALUE){return renderer.background_update?Qtrue:Qfalse;}
VALUE set_background_update(VALUE,VALUE enabled){renderer.background_update=RTEST(enabled);return enabled;}
VALUE set_frame_rate(VALUE,VALUE rate){int value=NUM2INT(rate);if(renderer.refresh.high()&&value!=120)rb_raise(rb_eArgError,"stock120 logic rate is fixed at 120");if(value<10||value>120)rb_raise(rb_eArgError,"Frame rate must be 10..120");renderer.rate=value;renderer.remainder=0;QueryPerformanceCounter(&renderer.deadline);return rate;}
VALUE reset_deadline(VALUE){QueryPerformanceCounter(&renderer.deadline);renderer.remainder=0;renderer.refresh.reset();return Qnil;}
VALUE begin_frame(VALUE){renderer.cpu_begin=thread_cpu();renderer.script_cpu_ms=renderer.last_cpu?(renderer.cpu_begin-renderer.last_cpu)/10000.0:0;return Qnil;}
VALUE stats(VALUE){return rb_ary_new_from_args(11,DBL2NUM(renderer.render_ms),DBL2NUM(renderer.wait_ms),renderer.gpu_ms>=0?DBL2NUM(renderer.gpu_ms):Qnil,ULL2NUM(renderer.gpu_valid),ULL2NUM(renderer.gpu_invalid),DBL2NUM(renderer.script_cpu_ms),DBL2NUM(renderer.render_cpu_ms),DBL2NUM(renderer.wait_cpu_ms),ULL2NUM(renderer.sequence),renderer.gpu_valid?ULL2NUM(renderer.gpu_sequence):Qnil,DBL2NUM(renderer.focus_pause_ms));}
VALUE render_parts(VALUE){return rb_ary_new_from_args(2,DBL2NUM(renderer.parse_ms),DBL2NUM(renderer.render_ms));}
VALUE upload_stats(VALUE){return rb_ary_new_from_args(3,ULL2NUM(renderer.upload_rects),ULL2NUM(renderer.upload_bytes),ULL2NUM(renderer.texture_creations));}
VALUE plain_display_class(VALUE,VALUE object){if(RB_SPECIAL_CONST_P(object))return Qnil;VALUE klass=rb_obj_class(object);return RBASIC_CLASS(object)==klass?klass:Qnil;}
VALUE order_display(VALUE,VALUE nodes){
    Check_Type(nodes,T_ARRAY);long count=RARRAY_LEN(nodes);
    if(count>100000)return Qnil;
    struct Key { long z,y,serial,index; };
    VALUE storage=rb_str_new(nullptr,count*sizeof(Key));auto* keys=reinterpret_cast<Key*>(RSTRING_PTR(storage));
    VALUE sprite=rb_path2class("Sprite"),layer=rb_path2class("Tilemap::Layer");
    ID z_id=rb_intern("@__z"),y_id=rb_intern("@__y"),serial_id=rb_intern("@__serial"),disposed_id=rb_intern("@__disposed");
    for(long i=0;i<count;++i){
        VALUE node=rb_ary_entry(nodes,i),z,y=INT2FIX(0),serial;
        if(rb_obj_is_kind_of(node,layer)){
            z=rb_funcall(node,rb_intern("z"),0);serial=rb_funcall(node,rb_intern("serial"),0);
        }else{
            if(RTEST(rb_ivar_get(node,disposed_id)))rb_funcall(node,rb_intern("check_live"),0);
            z=rb_ivar_get(node,z_id);serial=rb_ivar_get(node,serial_id);
            if(rb_obj_is_kind_of(node,sprite))y=rb_ivar_get(node,y_id);
        }
        if(!RB_FIXNUM_P(z)||!RB_FIXNUM_P(y)||!RB_FIXNUM_P(serial))return Qnil;
        keys[i]={FIX2LONG(z),FIX2LONG(y),FIX2LONG(serial),i};
    }
    std::sort(keys,keys+count,[](const Key& a,const Key& b){
        if(a.z!=b.z)return a.z<b.z;if(a.y!=b.y)return a.y<b.y;
        if(a.serial!=b.serial)return a.serial<b.serial;return a.index<b.index;
    });
    VALUE result=rb_ary_new_capa(count);
    for(long i=0;i<count;++i)rb_ary_push(result,rb_ary_entry(nodes,keys[i].index));
    RB_GC_GUARD(storage);RB_GC_GUARD(nodes);return result;
}
VALUE tile_parse_stats(VALUE){auto& r=renderer;return rb_ary_new_from_args(7,SIZET2NUM(r.scratch_used),SIZET2NUM(r.scratch_reserved),SIZET2NUM(r.tile_scratch_used),SIZET2NUM(r.tile_scratch_reserved),SIZET2NUM(r.expanded),DBL2NUM(r.scene_ms),DBL2NUM(r.present_ms));}
VALUE tile_batches(VALUE){auto& r=renderer;auto& b=r.batches;return rb_ary_new_from_args(8,UINT2NUM(b.quads),UINT2NUM(b.tile_draws),UINT2NUM(b.regular_draws),UINT2NUM(b.constant_maps),UINT2NUM(b.instance_maps),UINT2NUM(r.tile_capacity*sizeof(Renderer::TileInstance)),DBL2NUM(b.scene_ms),DBL2NUM(b.present_ms));}

#ifdef RGSS_VXA
VALUE reset_graphics(VALUE){graphics_reset();return Qnil;}
#endif
VALUE scene_pixel(VALUE,VALUE vx,VALUE vy){
    int x=NUM2INT(vx),y=NUM2INT(vy);if(x<0||y<0||x>=static_cast<int>(renderer.width)||y>=static_cast<int>(renderer.height))rb_raise(rb_eArgError,"Pixel is outside the scene");
    unsigned char bytes[4]{};char failure[256]{};
    {
        try{renderer.guarded([&]{
            auto& r=renderer;ComPtr<ID3D11Texture2D> staging;
            D3D11_TEXTURE2D_DESC desc{};desc.Width=desc.Height=desc.MipLevels=desc.ArraySize=1;
            desc.Format=DXGI_FORMAT_R8G8B8A8_UNORM;desc.SampleDesc.Count=1;desc.Usage=D3D11_USAGE_STAGING;desc.CPUAccessFlags=D3D11_CPU_ACCESS_READ;
            checked(r.device->CreateTexture2D(&desc,nullptr,&staging),"Create diagnostic readback");
            D3D11_BOX box{static_cast<UINT>(x),static_cast<UINT>(y),0,static_cast<UINT>(x+1),static_cast<UINT>(y+1),1};
            r.context->CopySubresourceRegion(staging.Get(),0,0,0,0,r.scene.texture.Get(),0,&box);
            D3D11_MAPPED_SUBRESOURCE data{};checked(r.context->Map(staging.Get(),0,D3D11_MAP_READ,0,&data),"Read scene pixel");
            memcpy(bytes,data.pData,4);r.context->Unmap(staging.Get(),0);
        });}catch(const std::exception& e){strncpy_s(failure,e.what(),_TRUNCATE);}
    }
    if(*failure)rb_raise(rb_path2class("RGSSError"),"%s",failure);
    return rb_ary_new_from_args(4,INT2NUM(bytes[0]),INT2NUM(bytes[1]),INT2NUM(bytes[2]),INT2NUM(bytes[3]));
}
// Restores a lost device now; true means the scene must be drawn again before it is copied.
VALUE restore(VALUE){
    char failure[256]{};
    {try{renderer.guarded([]{checked(renderer.device->GetDeviceRemovedReason(),"Graphics device");});}catch(const std::exception& e){strncpy_s(failure,e.what(),_TRUNCATE);}}
    if(*failure)rb_raise(rb_path2class("RGSSError"),"%s",failure);
    return renderer.scene_lost?Qtrue:Qfalse;
}
// Diagnostic: 1 loses the device at its next use, 2 after the next frame is drawn.
VALUE simulate_loss(VALUE,VALUE point){int value=NUM2INT(point);if(value!=1&&value!=2)rb_raise(rb_eArgError,"Loss point must be 1 or 2");renderer.fault=value;return point;}
VALUE simulate_no_gpu(VALUE,VALUE value){renderer.no_gpu=RTEST(value);return value;}
VALUE snapshot(VALUE) {
    VALUE args[]{INT2NUM(renderer.width),INT2NUM(renderer.height)};
    VALUE bitmap=rb_class_new_instance(2,args,rb_path2class("Bitmap"));
    Canvas* canvas=canvas_get(bitmap);
    char failure[256]{};
    {
        try {renderer.guarded([&]{
            auto& r=renderer;
            ComPtr<ID3D11Texture2D> staging;
            D3D11_TEXTURE2D_DESC desc{};r.scene.texture->GetDesc(&desc);
            desc.Usage=D3D11_USAGE_STAGING;desc.BindFlags=0;desc.CPUAccessFlags=D3D11_CPU_ACCESS_READ;desc.MiscFlags=0;
            checked(r.device->CreateTexture2D(&desc,nullptr,&staging),"Create scene snapshot");
            r.context->CopyResource(staging.Get(),r.scene.texture.Get());
            D3D11_MAPPED_SUBRESOURCE data{};
            checked(r.context->Map(staging.Get(),0,D3D11_MAP_READ,0,&data),"Read scene snapshot");
            for(int y=0;y<canvas->height;++y)
                memcpy(canvas->pixels+static_cast<size_t>(y)*canvas->width*4,static_cast<unsigned char*>(data.pData)+static_cast<size_t>(y)*data.RowPitch,canvas->width*4);
            r.context->Unmap(staging.Get(),0);
            canvas_changed(canvas,0,0,canvas->width,canvas->height);
        });} catch(const std::exception& e) {strncpy_s(failure,e.what(),_TRUNCATE);}
    }
    if(*failure)rb_raise(rb_path2class("RGSSError"),"%s",failure);
    return bitmap;
}
}

void graphics_prepare(){
    // Set the process default before the launcher creates its game window.
    using SetDpi=BOOL(WINAPI*)(HANDLE);
    auto dpi=reinterpret_cast<SetDpi>(GetProcAddress(GetModuleHandleW(L"user32.dll"),"SetProcessDpiAwarenessContext"));
    if(dpi)dpi(reinterpret_cast<HANDLE>(-4));
}
void graphics_attach(HWND window){
    renderer.window=window;renderer.owner=GetCurrentThreadId();
    browser_attach(window);
    // Background pacing is test-only; normal games retain inactive-window pausing.
    wchar_t background[2]{};renderer.test_background=GetEnvironmentVariableW(L"LUNETILE_TEST_BACKGROUND",background,2)==1&&background[0]==L'1';
    wchar_t no_gpu[2]{};renderer.no_gpu=GetEnvironmentVariableW(L"LUNETILE_TEST_NO_GPU",no_gpu,2)==1&&no_gpu[0]==L'1';
    using SetDpi=HANDLE(WINAPI*)(HANDLE);
    auto dpi=reinterpret_cast<SetDpi>(GetProcAddress(GetModuleHandleW(L"user32.dll"),"SetThreadDpiAwarenessContext"));
    if(dpi)renderer.previous_dpi=dpi(reinterpret_cast<HANDLE>(-4));
    wchar_t path[MAX_PATH]{};GetFullPathNameW(L"Game.ini",MAX_PATH,path,nullptr);
    int width=GetPrivateProfileIntW(L"Lunetile",L"Width",engine_width,path),height=GetPrivateProfileIntW(L"Lunetile",L"Height",engine_height,path);
    renderer.refresh.logic=renderer.refresh.output=engine_rate;
    if(!rgss_display::valid(width,height))throw std::runtime_error("Invalid Lunetile screen dimensions in Game.ini");
    wchar_t profile[32]{};GetPrivateProfileStringW(L"Lunetile",L"TimingProfile",L"legacy",profile,32,path);
    if(_wcsicmp(profile,L"legacy")&&_wcsicmp(profile,L"stock120"))throw std::runtime_error("Unknown Lunetile timing profile");
    if(!_wcsicmp(profile,L"stock120")){
        int output=GetPrivateProfileIntW(L"Lunetile",L"RenderRate",60,path);
        if(!rgss_refresh::Clock::valid(output))throw std::runtime_error("Invalid Lunetile RenderRate");
        renderer.refresh.logic=renderer.rate=120;renderer.refresh.output=output;
    }
    renderer.width=width;renderer.height=height;fit_window();input_attach(window);renderer.previous_proc=reinterpret_cast<WNDPROC>(SetWindowLongPtrW(window,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(window_proc)));if(!renderer.test_background)SetForegroundWindow(window);}
void graphics_shutdown(){input_reset();if(renderer.window&&IsWindow(renderer.window)&&renderer.previous_proc)SetWindowLongPtrW(renderer.window,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(renderer.previous_proc));if(renderer.timer){CloseHandle(renderer.timer);renderer.timer=nullptr;}if(renderer.frame_latency){CloseHandle(renderer.frame_latency);renderer.frame_latency=nullptr;}renderer.context.Reset();
    bitmap_text_cache_clear(false);
    using SetDpi=HANDLE(WINAPI*)(HANDLE);auto dpi=reinterpret_cast<SetDpi>(GetProcAddress(GetModuleHandleW(L"user32.dll"),"SetThreadDpiAwarenessContext"));
    if(dpi&&renderer.previous_dpi)dpi(renderer.previous_dpi);
    renderer=Renderer{};}
void graphics_reset(){
    browser_reset();
    bitmap_text_cache_clear();
    renderer.scratch_used=renderer.scratch_reserved=renderer.tile_scratch_used=renderer.tile_scratch_reserved=renderer.expanded=0;
    renderer.scene_ms=renderer.present_ms=0;
    renderer.upload_rects=renderer.upload_bytes=renderer.texture_creations=0;
    auto& r=renderer;r.rate=r.refresh.high()?120:engine_rate;r.remainder=0;r.refresh.reset();r.frozen_valid=false;QueryPerformanceCounter(&r.deadline);
    r.batches={};r.tile_active=false;
    if(r.context){float black[4]={0,0,0,1};if(r.scene.target)r.context->ClearRenderTargetView(r.scene.target.Get(),black);if(r.frozen.target)r.context->ClearRenderTargetView(r.frozen.target.Get(),black);}
    input_reset();
}
void init_graphics(){
    VALUE graphics=rb_define_module("Graphics");
    rb_define_singleton_method(graphics,"__present",RUBY_METHOD_FUNC(present),4);
    rb_define_singleton_method(graphics,"__begin",RUBY_METHOD_FUNC(begin_frame),0);
    rb_define_singleton_method(graphics,"__tick",RUBY_METHOD_FUNC(tick),0);
    rb_define_singleton_method(graphics,"width",RUBY_METHOD_FUNC(screen_width),0);
    rb_define_singleton_method(graphics,"height",RUBY_METHOD_FUNC(screen_height),0);
    rb_define_singleton_method(graphics,"resize_screen",RUBY_METHOD_FUNC(resize_screen),2);
    rb_define_singleton_method(graphics,"__freeze",RUBY_METHOD_FUNC(freeze_frame),0);
    rb_define_singleton_method(graphics,"frame_count",RUBY_METHOD_FUNC(frame_count),0);
    rb_define_singleton_method(graphics,"frame_count=",RUBY_METHOD_FUNC(set_frame_count),1);
    rb_define_singleton_method(graphics,"__stock120",RUBY_METHOD_FUNC(stock120),0);
    rb_define_singleton_method(graphics,"logic_rate",RUBY_METHOD_FUNC(logic_rate),0);
    rb_define_singleton_method(graphics,"render_rate",RUBY_METHOD_FUNC(render_rate),0);
    rb_define_singleton_method(graphics,"render_rate=",RUBY_METHOD_FUNC(set_render_rate),1);
    rb_define_singleton_method(graphics,"__should_render",RUBY_METHOD_FUNC(should_render),0);
    rb_define_singleton_method(graphics,"__refresh_stats",RUBY_METHOD_FUNC(refresh_stats),0);
    rb_define_singleton_method(graphics,"frame_rate",RUBY_METHOD_FUNC(frame_rate),0);
    rb_define_singleton_method(graphics,"background_update",RUBY_METHOD_FUNC(background_update),0);
    rb_define_singleton_method(graphics,"background_update=",RUBY_METHOD_FUNC(set_background_update),1);
    rb_define_singleton_method(graphics,"frame_rate=",RUBY_METHOD_FUNC(set_frame_rate),1);
    rb_define_singleton_method(graphics,"frame_reset",RUBY_METHOD_FUNC(reset_deadline),0);
    rb_define_singleton_method(graphics,"__timings",RUBY_METHOD_FUNC(stats),0);
    rb_define_singleton_method(graphics,"__render_parts",RUBY_METHOD_FUNC(render_parts),0);
    rb_define_singleton_method(graphics,"__tile_batches",RUBY_METHOD_FUNC(tile_batches),0);
    rb_define_singleton_method(graphics,"__tile_parse_stats",RUBY_METHOD_FUNC(tile_parse_stats),0);
    rb_define_singleton_method(graphics,"__upload_stats",RUBY_METHOD_FUNC(upload_stats),0);
    rb_define_singleton_method(rb_const_get(rb_cObject,rb_intern("RGSSXP")),"__plain_display_class",RUBY_METHOD_FUNC(plain_display_class),1);
    rb_define_singleton_method(rb_const_get(rb_cObject,rb_intern("RGSSXP")),"__order_display",RUBY_METHOD_FUNC(order_display),1);
    rb_define_singleton_method(graphics,"__scene_pixel",RUBY_METHOD_FUNC(scene_pixel),2);
    rb_define_singleton_method(graphics,"__snapshot",RUBY_METHOD_FUNC(snapshot),0);
    rb_define_singleton_method(graphics,"__restore",RUBY_METHOD_FUNC(restore),0);
    rb_define_singleton_method(graphics,"__simulate_device_loss",RUBY_METHOD_FUNC(simulate_loss),1);
    rb_define_singleton_method(graphics,"__simulate_no_gpu",RUBY_METHOD_FUNC(simulate_no_gpu),1);
#ifdef RGSS_VXA
    init_vxa_tile_cache();
    rb_define_singleton_method(graphics,"__reset",RUBY_METHOD_FUNC(reset_graphics),0);
    rb_define_singleton_method(rb_define_module("RGSSXP"),"__tile_quads",RUBY_METHOD_FUNC(tile_quads),5);
#else
    init_xp_tile_cache();
#endif
}

std::string graphics_summary(){
    return std::to_string(renderer.width)+"x"+std::to_string(renderer.height)+", "+(renderer.refresh.high()?"stock120":"legacy")+" timing, "+std::to_string(renderer.refresh.output)+" FPS output";
}
int graphics_time_scale(){return renderer.refresh.high()?120/engine_rate:1;}
void graphics_input_size(int& width,int& height){width=renderer.width;height=renderer.height;}
