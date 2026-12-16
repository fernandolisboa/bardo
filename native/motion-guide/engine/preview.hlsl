// The projection evaluates the same integer-centred samples as the original guide.
// One instance is one triangle. Changing the viewing pass does not change poses.
cbuffer CameraConstants : register(b0) {
    float4 origin;        // point.xyz, neutral depth
    float4 forward;       // direction.xyz, near
    float4 horizontal;    // right.xyz, focal length in pixels
    float4 vertical;      // up.xyz, fog distance
    float4 light;         // normalized light.xyz, shadow flag
    float4 horizon;       // low.rgb, width
    float4 zenith;        // high.rgb, height
    uint4 settings;           // pass, shadow, reserved ...
};
struct TriInput {
    float3 a : A;
    uint paint : PAINT;
    float3 b : B;
    uint group : GROUP;
    float3 c : C;
    uint index : SV_VertexID;
};
struct Vertex {
    float4 position : SV_POSITION;
    nointerpolation float3 rgb : COLOR0;
    nointerpolation uint group : GROUP;
    noperspective float3 weights : WEIGHT;
};
float3 paint(uint k){
    return float3((k>>16)&255,(k>>8)&255,k&255);
}
float4 project(float3 p) {
    float3 delta=p-origin.xyz;
    float z=dot(delta,forward.xyz);
    float2 pxy=float2(dot(delta,horizontal.xyz),dot(delta,vertical.xyz))*horizontal.w;
    pxy+=float2(.5,-.5)*z;
    return float4(pxy*2/float2(horizon.w,zenith.w),forward.w,z);
}
float3 castShadow(float3 p) {
    return p-light.xyz*(p.y/light.y)+float3(0,.004,0);
}
Vertex Draw(TriInput v) {
    Vertex o;
    o.weights=v.index==0?float3(1,0,0):v.index==1?float3(0,1,0):float3(0,0,1);
    float3 p=v.index==0?v.a:v.index==1?v.b:v.c;
    o.group=v.group;
    if(settings.y!=0){
        o.group=0;
        o.rgb=float3(74,73,76);
        bool reject=v.group<=1||v.group==11||v.group==10||v.group==13||v.a.y>9||v.a.y<.015;
        reject=reject||dot(castShadow(v.a)-origin.xyz,forward.xyz)<forward.w
                     ||dot(castShadow(v.b)-origin.xyz,forward.xyz)<forward.w
                     ||dot(castShadow(v.c)-origin.xyz,forward.xyz)<forward.w;
        o.position=reject?float4(0,0,0,-1):project(castShadow(p));
    }else{
        o.position=project(p);
        o.rgb=paint(v.paint);
        if(v.paint<0x1000000){
            float3 n=cross(v.b-v.a,v.c-v.a);
            n/=max(length(n),1.e-10);
            if(dot(n,v.a-origin.xyz)>0)n=-n;
            o.rgb=o.rgb*(.52+.14*n.y+.47*max(0.,dot(n,light.xyz)))+float3(3,5,8);
        }
    }
    return o;
}
float4 Screen(uint i:SV_VertexID):SV_POSITION {
    return float4(i==2?3:-1,i==1?3:-1,0,1);
}
float4 Sky(float4 p:SV_POSITION):SV_TARGET {
    if(settings.x==1)return float4(.043,.064,.081,1);
    if(settings.x>1)return float4(0,0,0,1);
    float2 pix=p.xy-.5-.5*float2(horizon.w,zenith.w);
    float a=forward.y+(horizontal.y*pix.x-vertical.y*pix.y)/horizontal.w;
    return float4(floor(lerp(horizon.rgb,zenith.rgb,saturate(a*1.8)))/255,1);
}
float3 matte(uint g){
    // Distinct flat labels for the visible surfaces in the native guide.
    if(g==0||g==11)return 0;
    if(g==1)return float3(.10,.15,.2);
    if(g==2||g==3)return float3(.86,.28,.17);
    if(g==4||g==5||g==6||g==7)return float3(1,.795,.425);
    if(g==8)return float3(.16,.85,.83);
    if(g==9)return float3(.18,.47,.74);
    if(g==10||g==14)return float3(.51,.30,.64);
    if(g==12)return float3(.32,.58,.67);
    return float3(.94,.46,.13);
}
float4 Surface(Vertex v):SV_TARGET {
    float z=forward.w/max(v.position.z,1.e-12);
    float haze=z/(z+vertical.w);
    haze=haze*haze*(2-haze);
    if(v.group==0)haze=saturate(1.7*haze);
    if(settings.x==1) {
        // Anti-aliased wire edges measured in screen pixels with hidden lines removed.
        float3 w=v.weights/max(fwidth(v.weights),.000001);
        float d=min(w.x,min(w.y,w.z));
        bool actor=v.group>=2&&v.group<=9;
        float nearFade=1-smoothstep(1.5,6,z/origin.w);
        float a=(1-smoothstep(.10,actor?1.15:.72,d))*(.06+.94*nearFade);
        float3 ink=lerp(float3(.025,.049,.059),float3(.063,.109,.125),saturate(v.rgb.r/235));
        float3 lines=actor?lerp(matte(v.group),float3(.93,.96,1),.47):float3(.28,.46,.53);
        return float4(lerp(ink,lines,(actor?.87:.58)*a),1);
    }
    if(settings.x==2) {
        float k=1/(1+pow(abs(z/(origin.w*1.07)),2.4));
        return float4(k.xxx,1);
    }
    if(settings.x==3)return float4(matte(v.group),1);
    return float4(floor(lerp(v.rgb,horizon.rgb,haze))/255,1);
}
