#pragma once
// Scene primitives. Metres, Y up, right-handed transforms.
#define _CRT_SECURE_NO_WARNINGS
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <cstdint>
#include <cstring>
#include <string>
#include <vector>
#include <fstream>
#include <chrono>
using namespace std;
constexpr double pi=3.141592653589793;
double sat(double x){return clamp(x,0.,1.);}
double smooth(double a,double b,double x){x=sat((x-a)/(b-a));return x*x*(3-2*x);}
double mix(double a,double b,double t){return a+(b-a)*t;}
double noise(unsigned i){i^=i>>16;i*=0x7feb352d;i^=i>>15;i*=0x846ca68b;i^=i>>16;return i/4294967296.;}
struct V{
 double x=0,y=0,z=0;
 V operator-()const{return {-x,-y,-z};}
 V operator+(V b)const{return {x+b.x,y+b.y,z+b.z};}
 V operator-(V b)const{return {x-b.x,y-b.y,z-b.z};}
 V operator*(double k)const{return {x*k,y*k,z*k};}
 V times(V b)const{return {x*b.x,y*b.y,z*b.z};}
 double dot(V b)const{return x*b.x+y*b.y+z*b.z;}
 V cross(V b)const{return {y*b.z-z*b.y,z*b.x-x*b.z,x*b.y-y*b.x};}
 double len()const{return sqrt(dot(*this));}
 V unit()const{return *this*(1/max(len(),1.e-10));}
};
V mix(V a,V b,double t){return a+(b-a)*t;}
const V X{1,0,0},Y{0,1,0},Z{0,0,1},O{};
struct Basis{
 V x=X,y=Y,z=Z;
 V operator*(V p)const{return x*p.x+y*p.y+z*p.z;}
 Basis operator*(Basis b)const{return {*this*b.x,*this*b.y,*this*b.z};}
};
Basis rx(double a){return {X,{0,cos(a),sin(a)},{0,-sin(a),cos(a)}};}
Basis ry(double a){return {{cos(a),0,-sin(a)},Y,{sin(a),0,cos(a)}};}
Basis rz(double a){return {{cos(a),sin(a),0},{-sin(a),cos(a),0},Z};}
struct Frame{
 V o{}; Basis b{};
 V operator()(V p)const{return o+b*p;}
 Frame at(V p,Basis r={})const{return {(*this)(p),b*r};}
};
using C=uint32_t;
V rgb(C c){return {double(c>>16&255),double(c>>8&255),double(c&255)};}
struct Face{V a,b,c; C col; int group;};
enum {GROUND=0,SET=1,PROP=2,LEAD=4,SECOND=8,CROWD=9,FX=10,BACKDROP=11};
struct Scene{
 vector<Face> triangles;
 V cam,look; double lens=35,roll=0,farFog=90;
 V high{117,133,150},low{232,225,206},sun{.65,.83,.42};
 int group=GROUND;
 bool empty=false;
 void camera(V c,V l,double mm,double r=0){cam=c;look=l;lens=mm;roll=r;}
 void tri(V a,V b,V c,C color){triangles.push_back({a,b,c,color,group});}
 void quad(V a,V b,V c,V d,C k){tri(a,b,c,k);tri(a,c,d,k);}
 void box(Frame t,V p,V whd,C col,Basis r={},V top={1,1,1},double shear=0){
    t=t.at(p,r);V pts[8];
    for(int i=0;i<8;i++){
        V v=V{(i&1)?.5:-.5,(i&2)?.5:-.5,(i&4)?.5:-.5}.times(whd);
        if(i&2){v=v.times(top);v.z+=shear;}
        pts[i]=t(v);
    }
    for(auto q: {array<int,4>{0,1,3,2},{4,6,7,5},{0,4,5,1},{2,3,7,6},{0,2,6,4},{1,5,7,3}})
        quad(pts[q[0]],pts[q[1]],pts[q[2]],pts[q[3]],col);
 }
 void tube(V a,V b,double r,double s,C col,int n=8,double flat=1){
    V u=(b-a).unit(),v=(abs(u.x)<.96?X:Y).cross(u).unit(),w=u.cross(v);
    V prev=v*flat;
    for(int i=1;i<=n;i++){
      double th=2*pi*i/n;V q=v*(cos(th)*flat)+w*sin(th);
      quad(a+prev*r,b+prev*s,b+q*s,a+q*r,col);
      if(r>0)tri(a,a+prev*r,a+q*r,col);
      if(s>0)tri(b,b+q*s,b+prev*s,col);
      prev=q;
    }
 }
 void ball(Frame t,V p,V size,C col,Basis r={},int n=10){
    t=t.at(p,r);
    n=clamp(n,4,32); V ring[33];
    for(int j=0;j<=n/2;j++){
       double a=pi*(double(j)/(n/2)-.5);
       V prev{},last{};
       for(int i=0;i<=n;i++){
          double b=2*pi*i/n;
          V v=t(V{cos(a)*sin(b),sin(a),cos(a)*cos(b)}.times(size));
          if(i&&j){if(j>1)tri(prev,ring[i],v,col);if(j<n/2)tri(prev,v,last,col);}
          prev=ring[i];last=ring[i]=v;
       }
    }
 }
 void beam(Frame f,V a,V b,double r,double s,C k,int n=8,double d=1){tube(f(a),f(b),r,s,k,n,d);}
};
