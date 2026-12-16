// Portable, off-screen C++17 renderer for the same Sample interface as Direct3D.
// Only the CPU and a pipe to FFmpeg are needed. Coordinates match preview.hlsl.
#include "api.hpp"
#include <algorithm>
#include <cmath>
#include <condition_variable>
#include <cstdio>
#include <exception>
#include <mutex>
#include <stdexcept>
#include <thread>
#include <vector>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

namespace {
constexpr int width = 1920, height = 1080;
constexpr int pixels = width * height;
struct V {
    double x, y, z;
    V operator+(V b) const { return {x+b.x, y+b.y, z+b.z}; }
    V operator-(V b) const { return {x-b.x, y-b.y, z-b.z}; }
    V operator*(double f) const { return {x*f, y*f, z*f}; }
    double dot(V b) const { return x*b.x+y*b.y+z*b.z; }
    V cross(V b) const { return {y*b.z-z*b.y, z*b.x-x*b.z, x*b.y-y*b.x}; }
};
V vec(Float3 p) { return {p.x,p.y,p.z}; }
double sat(double x) { return std::clamp(x, 0., 1.); }
double smooth(double a, double b, double x) {
    const double t = sat((x-a)/(b-a));
    return t*t*(3-2*t);
}
V mix(V a, V b, double t) { return a+(b-a)*t; }
V matte(unsigned g) {
    // Flat object labels use the same palette as the GPU ID pass.
    switch(g) {
        case 0: case 11: return {0,0,0};
        case 1: return {26,38,51};
        case 2: case 3: return {219,71,43};
        case 4: case 5: case 6: case 7: return {255,203,108};
        case 8: return {41,217,212};
        case 9: return {46,120,189};
        case 10: case 14: return {130,76,163};
        case 12: return {82,148,171};
        default: return {240,117,33};
    }
}
unsigned char channel(double x) {
    return static_cast<unsigned char>(std::min(255.,std::max(0.,x)));
}

class Raster {
    Constants cam{};
    V eye{}, right{}, up{}, forward{}, sun{}, sky{}, horizon{};
    std::vector<float> invDepth = std::vector<float>(pixels);
    std::vector<unsigned char> rgb = std::vector<unsigned char>(pixels*3);

    void put(int i, V color) {
        auto* p = rgb.data() + 3*i;
        p[0]=channel(color.x); p[1]=channel(color.y); p[2]=channel(color.z);
    }

    void clear() {
        std::fill(invDepth.begin(), invDepth.end(), 0.f);
        if(cam.layer>=2) {
            std::fill(rgb.begin(),rgb.end(),static_cast<unsigned char>(0));
            return;
        }
        for(int y=0;y<height;++y) {
            const double a = forward.y + up.y*(height*.5-y)/cam.horizontal.w;
            const double dx = right.y/cam.horizontal.w;
            if(cam.layer==1 || dx==0) {
                V row = cam.layer==1 ? V{11,16,21} : mix(horizon,sky,sat(a*1.8));
                for(int x=0;x<width;++x) put(y*width+x,row);
            } else {
                for(int x=0;x<width;++x)
                    put(y*width+x,mix(horizon,sky,sat((a+dx*(x-width*.5))*1.8)));
            }
        }
    }

    V camera(V world) const {
        const V p=world-eye;
        return {p.dot(right),p.dot(up),p.dot(forward)};
    }
    V project(V p) const {
        const double f=cam.horizontal.w/p.z;
        return {width*.5+f*p.x, height*.5-f*p.y, 1./p.z};
    }

    // Interpolate reciprocal depth at integer screen samples. Clamp before
    // integer conversion so a triangle crossing the lens can fill the frame.
    void triangle(V a, V b, V c, const V& color, unsigned g, bool splitA, bool splitC, bool behindEye=false) {
        a=project(a); b=project(b); c=project(c);
        V e=b-a, f=c-a;
        const double det=e.x*f.y-e.y*f.x;
        if(!std::isfinite(det) || std::abs(det)<1e-10) return;
        const double left=std::max(0.,std::min({a.x,b.x,c.x}));
        const double top=std::max(0.,std::min({a.y,b.y,c.y}));
        const double rightmost=std::min(width-1.,std::max({a.x,b.x,c.x}));
        const double bottom=std::min(height-1.,std::max({a.y,b.y,c.y}));
        if(left>rightmost || top>bottom) return;
        const int x0=int(std::ceil(left)), x1=int(rightmost);
        const int y0=int(std::ceil(top)), y1=int(bottom);
        const double ux=f.y/det, uy=-f.x/det, vx=-e.y/det, vy=e.x/det;
        const double du=std::max(1e-6,std::abs(ux)+std::abs(uy));
        const double dv=std::max(1e-6,std::abs(vx)+std::abs(vy));
        const double dw=std::max(1e-6,std::abs(ux+vx)+std::abs(uy+vy));
        const bool actor=g>=2 && g<=9;
        const V ink=mix({.025,.049,.059},{.063,.109,.125},sat(color.x/235))*255;
        const V line=actor ? mix(matte(g),V{.93,.96,1}*255,.47) : V{.28,.46,.53}*255;
        for(int y=y0;y<=y1;++y) {
            double u=ux*(x0-a.x)+uy*(y-a.y), v=vx*(x0-a.x)+vy*(y-a.y);
            for(int x=x0;x<=x1;++x,u+=ux,v+=vx) {
                if(u< -1.e-9 || v< -1.e-9 || u+v>1.000000001) continue;
                const int i=y*width+x;
                const float inv=float(a.z+e.z*u+f.z*v);
                if(!(inv>invDepth[i])) continue;
                invDepth[i]=inv;
                if(cam.layer==0) {
                    double m=1/(1+double(cam.vertical.w)*inv);
                    m=m*m*(2-m);
                    if(g==0) m=sat(m*1.7);
                    put(i,mix(color,horizon,m));
                } else if(cam.layer==1) {
                    // A clipped quad has no line along its internal diagonal.
                    double distance=(1-u-v)/dw;
                    if(!splitA) distance=std::min(distance,u/du);
                    if(!splitC) distance=std::min(distance,v/dv);
                    // A behind-camera vertex has a nonpositive screen-space weight in the shader.
                    if(behindEye) distance=0;
                    const double fade=1-.94*smooth(1.5,6,1/(inv*double(cam.origin.w)));
                    double weight=(1-smooth(.10,actor?1.15:.72,distance))*fade;
                    put(i,mix(ink,line,weight*(actor?.87:.58))+V{.5,.5,.5});
                } else if(cam.layer==2) {
                    const double k=255/(1+std::pow(1/(1.07*cam.origin.w*inv),2.4));
                    put(i,{k+.5,k+.5,k+.5});
                } else put(i,matte(g));
            }
        }
    }

    void draw(const Triangle& t, bool shadow) {
        V a=vec(t.a), b=vec(t.b), c=vec(t.c);
        unsigned group=t.group;
        const double nearZ=cam.forward.w;
        V color;
        if(shadow) {
            if(group<=1 || group==10 || group==11 || group==13 || a.y>9 || a.y<.015) return;
            auto cast=[&](V p){return camera(p-sun*(p.y/sun.y)+V{0,.004,0});};
            a=cast(a); b=cast(b); c=cast(c);
            if(std::min({a.z,b.z,c.z})<nearZ) return;
            color={74,73,76}; group=0;
        } else {
            color={double((t.color>>16)&255),double((t.color>>8)&255),double(t.color&255)};
            if(t.color<0x1000000 && cam.layer<2) {
                V n=(b-a).cross(c-a);
                n=n*((n.dot(a-eye)>0?-1.:1.)/std::max(1.e-10,std::sqrt(n.dot(n))));
                color=color*(.52+.14*n.y+.47*std::max(0.,n.dot(sun)))+V{3,5,8};
            }
            a=camera(a); b=camera(b); c=camera(c);
        }
        if(a.z>=nearZ && b.z>=nearZ && c.z>=nearZ) {
            triangle(a,b,c,color,group,false,false);
            return;
        }
        // Clip in camera space before the perspective divide.
        V points[4], prev=c;
        int count=0;
        for(V p:{a,b,c}) {
            if((prev.z>=nearZ)!=(p.z>=nearZ))
                points[count++]=mix(prev,p,(nearZ-prev.z)/(p.z-prev.z));
            if(p.z>=nearZ) points[count++]=p;
            prev=p;
        }
        for(int k=2;k<count;++k)
            triangle(points[0],points[k-1],points[k],color,group,k+1<count,k>2,std::min({a.z,b.z,c.z})<=0);
    }
public:
    void frame(int index, Sample sample) {
        const Triangle* triangles=nullptr;
        const int count=sample(index,&cam,&triangles);
        if(count<0 || (count>0 && !triangles)) throw std::runtime_error("Scene sampling failed");
        eye=vec(cam.origin.v); right=vec(cam.horizontal.v); up=vec(cam.vertical.v);
        forward=vec(cam.forward.v); sun=vec(cam.sun.v);
        horizon=vec(cam.low.v); sky=vec(cam.high.v);
        clear();
        if(cam.layer==0 && cam.sun.w>0)
            for(int i=0;i<count;++i) draw(triangles[i],true);
        for(int i=0;i<count;++i) draw(triangles[i],false);
    }
    bool write() const {
        return std::fwrite(rgb.data(),1,rgb.size(),stdout)==rgb.size();
    }
};
} // namespace

extern "C" GUIDE_LINK int renderGuide(int count,Sample sample) {
#ifdef _WIN32
    _setmode(_fileno(stdout),_O_BINARY);
#endif
    const int workers=std::min(count,int(std::clamp(std::thread::hardware_concurrency(),1u,4u)));
    std::fprintf(stderr,"Hardware adapter: CPU (C++ software renderer, %d workers)\n",workers);
    // Each worker owns one color/depth pair. Never buffer a whole movie.
    std::mutex lock;
    std::condition_variable ready;
    bool failed=false;
    int next=0;
    auto fail=[&](const char* message) {
        std::lock_guard<std::mutex> guard(lock);
        if(!failed) std::fprintf(stderr,"%s\n",message);
        failed=true;
        ready.notify_all();
    };
    auto worker=[&](int id) {
        try {
            Raster image;
            for(int i=id;i<count;i+=workers) {
                image.frame(i,sample);
                std::unique_lock<std::mutex> guard(lock);
                ready.wait(guard,[&]{ return failed || next==i; });
                if(failed) return;
                if(!image.write()) throw std::runtime_error("Could not pipe frame to FFmpeg");
                ++next;
                ready.notify_all();
            }
        } catch(const std::exception& ex) { fail(ex.what()); }
    };
    std::vector<std::thread> pool;
    try {
        pool.reserve(workers);
        for(int id=0;id<workers;++id) pool.emplace_back(worker,id);
    } catch(const std::exception& ex) { fail(ex.what()); }
    for(auto& thread:pool) thread.join();
    return failed || std::fflush(stdout)!=0 ? 1 : 0;
}
