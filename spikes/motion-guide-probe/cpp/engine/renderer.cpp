// Direct3D 11 motion-guide library. The original BREAKFALL render path is shared by all films.
#define BUILD_GUIDE
#define UNICODE
#define _UNICODE
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#define _CRT_SECURE_NO_WARNINGS
#include <windows.h>
#include <d3d11.h>
#include <d3dcompiler.h>
#include <wrl/client.h>
#include <io.h>
#include <fcntl.h>
#include <intrin.h>
#include <filesystem>
#include <iomanip>
#include <mutex>
#include <condition_variable>
#include <thread>
#include <atomic>
#include <stdexcept>
#include <algorithm>
#include <cstdio>
#include <cstdint>
#include <cstring>
#include <vector>
#include <chrono>
#include "api.hpp"
using namespace std;
template<class T> using Ptr=Microsoft::WRL::ComPtr<T>;
#define CHECK(H) do{auto checkHr=(H);if(FAILED(checkHr)){fprintf(stderr,"Direct3D error 0x%08X, line %d\n",unsigned(checkHr),__LINE__);throw runtime_error("See Direct3D failure above.");}}while(0)
constexpr UINT W=1920,H=1080,Ring=4;
struct FramePacket {
    Constants constants{};
    vector<Triangle> data;
    void build(int n,Sample sample){
        const Triangle* triangles=nullptr;
        const int len=sample(n,&constants,&triangles);
        if(len<0||len>4000000||(len&&!triangles))throw runtime_error("Invalid geometry");
        if(len)data.assign(triangles,triangles+len);else data.clear();
    }
};
struct Renderer{
    Ptr<ID3D11Device> gpu;
    Ptr<ID3D11DeviceContext> dx;
    Ptr<ID3D11Texture2D> image,staging[Ring];
    Ptr<ID3D11RenderTargetView> target;
    Ptr<ID3D11DepthStencilView> depth;
    Ptr<ID3D11DepthStencilState> writeZ,ignoreZ;
    Ptr<ID3D11RasterizerState> raster;
    Ptr<ID3D11Buffer> camera,mesh;
    Ptr<ID3D11InputLayout> layout;
    Ptr<ID3D11VertexShader> project,screen;
    Ptr<ID3D11PixelShader> shade,sky;
    size_t capacity=0;
    Ptr<ID3DBlob> code(const char *fn,const char *type){
        Ptr<ID3DBlob> output,err;
        HRESULT hr=D3DCompileFromFile(L"preview.hlsl",nullptr,nullptr,fn,type,
                  D3DCOMPILE_OPTIMIZATION_LEVEL3|D3DCOMPILE_ENABLE_STRICTNESS,0,&output,&err);
        if(err)fprintf(stderr,"%s\n",(const char*)err->GetBufferPointer());
        CHECK(hr);return output;
    }
    Ptr<ID3D11Buffer> alloc(UINT len,UINT kind){
        D3D11_BUFFER_DESC d{};
        d.ByteWidth=len;d.Usage=D3D11_USAGE_DYNAMIC;d.CPUAccessFlags=D3D11_CPU_ACCESS_WRITE;d.BindFlags=kind;
        Ptr<ID3D11Buffer> b;CHECK(gpu->CreateBuffer(&d,nullptr,&b));return b;
    }
    void send(ID3D11Buffer* obj,const void* start,size_t bytes){
        D3D11_MAPPED_SUBRESOURCE dst{};CHECK(dx->Map(obj,0,D3D11_MAP_WRITE_DISCARD,0,&dst));
        memcpy(dst.pData,start,bytes);dx->Unmap(obj,0);
    }
    Renderer(){
        D3D_FEATURE_LEVEL level;
        CHECK(D3D11CreateDevice(nullptr,D3D_DRIVER_TYPE_HARDWARE,nullptr,D3D11_CREATE_DEVICE_SINGLETHREADED,nullptr,0,
                                D3D11_SDK_VERSION,&gpu,&level,&dx));
        if(level<D3D_FEATURE_LEVEL_11_0)throw runtime_error("D3D 11 required.");
        Ptr<IDXGIDevice> query;Ptr<IDXGIAdapter> adapter;DXGI_ADAPTER_DESC info{};
        CHECK(gpu.As(&query));CHECK(query->GetAdapter(&adapter));CHECK(adapter->GetDesc(&info));
        fprintf(stderr,"Hardware adapter: %ls\n",info.Description);
        D3D11_TEXTURE2D_DESC td{};td.Width=W;td.Height=H;td.ArraySize=td.MipLevels=td.SampleDesc.Count=1;
        td.Format=DXGI_FORMAT_R8G8B8A8_UNORM;td.BindFlags=D3D11_BIND_RENDER_TARGET;
        CHECK(gpu->CreateTexture2D(&td,nullptr,&image));CHECK(gpu->CreateRenderTargetView(image.Get(),nullptr,&target));
        td.Format=DXGI_FORMAT_D32_FLOAT;td.BindFlags=D3D11_BIND_DEPTH_STENCIL;
        Ptr<ID3D11Texture2D> z;CHECK(gpu->CreateTexture2D(&td,nullptr,&z));
        CHECK(gpu->CreateDepthStencilView(z.Get(),nullptr,&depth));
        td.Format=DXGI_FORMAT_R8G8B8A8_UNORM;td.BindFlags=0;td.Usage=D3D11_USAGE_STAGING;td.CPUAccessFlags=D3D11_CPU_ACCESS_READ;
        for(auto& t:staging)CHECK(gpu->CreateTexture2D(&td,nullptr,&t));
        D3D11_DEPTH_STENCIL_DESC state{};state.DepthEnable=TRUE;state.DepthWriteMask=D3D11_DEPTH_WRITE_MASK_ALL;state.DepthFunc=D3D11_COMPARISON_GREATER;
        CHECK(gpu->CreateDepthStencilState(&state,&writeZ));state.DepthEnable=FALSE;state.DepthWriteMask=D3D11_DEPTH_WRITE_MASK_ZERO;
        CHECK(gpu->CreateDepthStencilState(&state,&ignoreZ));
        D3D11_RASTERIZER_DESC rs{};rs.FillMode=D3D11_FILL_SOLID;rs.CullMode=D3D11_CULL_NONE;rs.DepthClipEnable=TRUE;
        CHECK(gpu->CreateRasterizerState(&rs,&raster));dx->RSSetState(raster.Get());
        D3D11_VIEWPORT vp{0,0,W,H,0,1};dx->RSSetViewports(1,&vp);
        auto vs=code("Draw","vs_5_0");CHECK(gpu->CreateVertexShader(vs->GetBufferPointer(),vs->GetBufferSize(),nullptr,&project));
        const auto tri=D3D11_INPUT_PER_INSTANCE_DATA;
        D3D11_INPUT_ELEMENT_DESC attr[]={
          {"A",0,DXGI_FORMAT_R32G32B32_FLOAT,0,0,tri,1},{"PAINT",0,DXGI_FORMAT_R32_UINT,0,12,tri,1},
          {"B",0,DXGI_FORMAT_R32G32B32_FLOAT,0,16,tri,1},{"GROUP",0,DXGI_FORMAT_R32_UINT,0,28,tri,1},
          {"C",0,DXGI_FORMAT_R32G32B32_FLOAT,0,32,tri,1}};
        CHECK(gpu->CreateInputLayout(attr,5,vs->GetBufferPointer(),vs->GetBufferSize(),&layout));
        vs=code("Screen","vs_5_0");CHECK(gpu->CreateVertexShader(vs->GetBufferPointer(),vs->GetBufferSize(),nullptr,&screen));
        auto ps=code("Surface","ps_5_0");CHECK(gpu->CreatePixelShader(ps->GetBufferPointer(),ps->GetBufferSize(),nullptr,&shade));
        ps=code("Sky","ps_5_0");CHECK(gpu->CreatePixelShader(ps->GetBufferPointer(),ps->GetBufferSize(),nullptr,&sky));
        camera=alloc(sizeof(Constants),D3D11_BIND_CONSTANT_BUFFER);
        dx->OMSetRenderTargets(1,target.GetAddressOf(),depth.Get());
        dx->VSSetConstantBuffers(0,1,camera.GetAddressOf());dx->PSSetConstantBuffers(0,1,camera.GetAddressOf());
        dx->IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    }
    void draw(const FramePacket& p,int slot){
        auto c=p.constants;
        send(camera.Get(),&c,sizeof(c));
        dx->OMSetDepthStencilState(ignoreZ.Get(),0);
        dx->IASetInputLayout(nullptr);dx->VSSetShader(screen.Get(),nullptr,0);dx->PSSetShader(sky.Get(),nullptr,0);
        dx->Draw(3,0);
        dx->ClearDepthStencilView(depth.Get(),D3D11_CLEAR_DEPTH,0,0);dx->OMSetDepthStencilState(writeZ.Get(),0);
        const UINT bytes=UINT(p.data.size()*sizeof(Triangle));
        if(bytes){
            if(capacity<bytes){capacity=max<size_t>(bytes,4*1024*1024);mesh=alloc(UINT(capacity),D3D11_BIND_VERTEX_BUFFER);}
            send(mesh.Get(),p.data.data(),bytes);
            UINT stride=sizeof(Triangle),offset=0;
            dx->IASetInputLayout(layout.Get());dx->IASetVertexBuffers(0,1,mesh.GetAddressOf(),&stride,&offset);
            dx->VSSetShader(project.Get(),nullptr,0);dx->PSSetShader(shade.Get(),nullptr,0);
            if(c.sun.w>0&&c.layer==0){
                c.shadow=1;send(camera.Get(),&c,sizeof(c));dx->DrawInstanced(3,UINT(p.data.size()),0,0);
                c.shadow=0;send(camera.Get(),&c,sizeof(c));
            }
            dx->DrawInstanced(3,UINT(p.data.size()),0,0);
        }
        dx->CopyResource(staging[slot].Get(),image.Get());
    }
    void read(int slot,vector<unsigned char>& out){
        D3D11_MAPPED_SUBRESOURCE m{};
        out.resize(W*H*3);CHECK(dx->Map(staging[slot].Get(),0,D3D11_MAP_READ,0,&m));
        const __m128i shuf=_mm_setr_epi8(0,1,2,4,5,6,8,9,10,12,13,14,-1,-1,-1,-1);
        for(UINT y=0;y<H;y++){
            const uint8_t* src=(const uint8_t*)m.pData+y*m.RowPitch;
            uint8_t* dst=out.data()+y*W*3;
            for(UINT x=0;x<W;x+=16){
                auto compact=[&](int i){return _mm_shuffle_epi8(_mm_loadu_si128((const __m128i*)(src+i)),shuf);};
                auto a=compact(0),b=compact(16),c=compact(32),d=compact(48);
                _mm_storeu_si128((__m128i*)dst,_mm_or_si128(a,_mm_slli_si128(b,12)));
                _mm_storeu_si128((__m128i*)(dst+16),_mm_or_si128(_mm_srli_si128(b,4),_mm_slli_si128(c,8)));
                _mm_storeu_si128((__m128i*)(dst+32),_mm_or_si128(_mm_srli_si128(c,8),_mm_slli_si128(d,4)));
                dst+=48;src+=64;
            }
        }
        dx->Unmap(staging[slot].Get(),0);
    }
};

// Tiny bounded queues. Scene sampling, graphics and writing to disk/FFmpeg overlap.
// A blocked writer deliberately limits memory instead of dropping frames.
struct Pipeline{
    static constexpr int producers=4;
    FramePacket slots[producers];
    vector<unsigned char> frames[Ring];
    mutex mu;
    condition_variable cv;
    bool exitNow=false,filled[producers]{},encoded[Ring]{};
    void stop(){lock_guard<mutex> lk(mu);exitNow=true;cv.notify_all();}
    bool wait(bool& state,bool value){
        unique_lock<mutex> lk(mu);cv.wait(lk,[&](){return exitNow||state==value;});return !exitNow;
    }
    void publish(bool& state,bool value){lock_guard<mutex> lk(mu);state=value;cv.notify_all();}
    int run(int count,Sample sample){
        Renderer engine;
        vector<thread> team;
        team.reserve(producers+1);
        try{
            for(int j=0;j<producers;j++)team.emplace_back([&,j](){
                try{
                    for(int i=j;i<count;i+=producers){
                        if(!wait(filled[j],false))return;
                        slots[j].build(i,sample);
                        publish(filled[j],true);
                    }
                }catch(const exception& e){fprintf(stderr,"Geometry failed: %s\n",e.what());stop();}catch(...){stop();}
            });
            team.emplace_back([&](){
                for(int i=0;i<count;++i){
                    int j=i%Ring;
                    if(!wait(encoded[j],true))return;
                    auto& v=frames[j];
                    if(fwrite(v.data(),1,v.size(),stdout)!=v.size()){stop();return;}
                    publish(encoded[j],false);
                }
                if(fflush(stdout)!=0)stop();
            });
            for(int i=0;i<count+int(Ring)-1;i++){
                if(i<count){
                    int k=i%producers;
                    if(!wait(filled[k],true))break;
                    engine.draw(slots[k],i%Ring);publish(filled[k],false);
                }
                int old=i-int(Ring)+1;
                if(old<0)continue;
                int j=old%Ring;
                if(!wait(encoded[j],false))break;
                engine.read(j,frames[j]);publish(encoded[j],true);
            }
        }catch(...){stop();}
        for(auto& t:team)t.join();
        return exitNow?1:0;
    }
};
extern "C" GUIDE_LINK int renderGuide(int count,Sample makeFrame){
    try{
        if(count<1||!makeFrame||_isatty(_fileno(stdout)))throw runtime_error("Run via guide.py");
        if(_setmode(_fileno(stdout),_O_BINARY)==-1)throw runtime_error("Cannot open frame output");
        Pipeline stream;
        return stream.run(count,makeFrame);
    }catch(const exception& e){fprintf(stderr,"%s\n",e.what());return 3;}
}
