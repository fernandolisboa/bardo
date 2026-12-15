#pragma once
#ifndef CUSTOM_SCENE
#include "scene.hpp"
#endif
#include "api.hpp"
#include <stdexcept>
#include <limits>

struct Beat {
    int frame, shot, local, length, fps;
    double seconds, time, u;   // Elapsed in film, elapsed in shot, progress 0..1.
    bool shadows=true;         // Project onto y=0 in the shaded pass.
};
using Stage = void (*)(Scene&, Beat&);
struct Shot { const char* name; int length; Stage stage; };
struct Film { int fps; vector<Shot> shots; };
extern const Film film;

// Each worker owns its list until the renderer has copied it into a bounded queue.
namespace production {
int first=0;
unsigned pass=0;
bool clean=false;
int sample(int index, Constants* constants, const Triangle** triangles) {
    try {
        const int f=index+first;
        int k=0,local=f;
        while(local>=film.shots.at(k).length){local-=film.shots[k].length;k++;}
        const auto& shot=film.shots[k];
        Beat t{f,k,local,shot.length,film.fps,double(f)/film.fps,double(local)/film.fps,double(local)/max(1,shot.length-1)};
        Scene s;
        s.empty=clean;
        s.triangles.reserve(30000);
        shot.stage(s,t);
        V forward=(s.look-s.cam).unit(),right=forward.cross(Y).unit(),up=right.cross(forward);
        if(!(right.len()>.99 && s.lens>0 && s.farFog>0 && s.sun.len()>1e-6 && isfinite(s.roll)))
            throw runtime_error("Choose a valid lens, sun and camera. Avoid looking straight up or down.");
        right=right*cos(s.roll)+up*sin(s.roll);up=right.cross(forward);
        *constants={{s.cam,(s.look-s.cam).len()},{forward,.035},{right,s.lens*1920/36.},
            {up,s.farFog},{s.sun.unit(),t.shadows&&s.sun.y>.0001?1.:0.},{s.low,1920},{s.high,1080},
            pass,0,{0,0}};
        if(s.triangles.size()>4000000)throw runtime_error("Too many triangles.");
        thread_local vector<Triangle> buffer;
        buffer.clear();buffer.reserve(s.triangles.size());
        for(const auto& q:s.triangles)buffer.push_back({q.a,q.col,q.b,unsigned(q.group),q.c});
        *triangles=buffer.data();
        return int(buffer.size());
    }catch(const exception& e){fprintf(stderr,"Frame %d: %s\n",index+first,e.what());return -1;}
    catch(...){fprintf(stderr,"Unknown error at frame %d\n",index+first);return -1;}
}
}
int main(int argc, char** argv){
    try{
        if(film.fps<1||film.fps>240||film.shots.empty())throw runtime_error("Check film FPS or shots");
        int frames=0;
        for(const Shot& shot:film.shots){
            if(!shot.stage||shot.length<1||shot.length>10000000-frames||!shot.name||!*shot.name||strpbrk(shot.name,"\r\n\t"))
                throw runtime_error("Check shot title, length or function");
            frames+=shot.length;
        }
        if(argc==1){
            printf("%d\n",film.fps);
            for(const auto& shot:film.shots)printf("%d\t%s\n",shot.length,shot.name);
            return 0;
        }
        if(argc!=5)throw runtime_error("Use guide.py");
        production::first=stoi(argv[1]);
        const int count=stoi(argv[2]);
        production::pass=stoul(argv[3]);production::clean=stoi(argv[4])!=0;
        if(production::first<0||production::first>=frames||count<1||count>frames-production::first||production::pass>3)
            throw runtime_error("Check frame range and pass");
        return renderGuide(count,production::sample);
    }catch(const exception& e){fprintf(stderr,"%s\n",e.what());return 1;}
}
