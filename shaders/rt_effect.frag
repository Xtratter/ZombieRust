#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
#include "rt.glsl"
layout(early_fragment_tests) in;
layout(location=1) in vec3 world;
layout(location=2) in vec3 axis;
layout(location=3) flat in uint surface;
layout(location=4) in vec3 eye;
layout(location=0) out vec4 geometry;
layout(location=1) out vec4 diffuseLight;
layout(location=2) out vec4 reflectedLight;

void main() {
    geometry=vec4(0);
    diffuseLight=vec4(0);
    reflectedLight=vec4(0);
    if(surface==0u || surface==6u || surface==8u || surface==9u) return;
    vec3 n=normalize(axis);
    vec3 toEye=eye-world;
    float depth=length(toEye);
    geometry=vec4(depth,encodeNormal(n),float(surface));
    uint flags=uint(view.map.x);
    vec3 origin=world+n*0.008;
    // Фиксированный seed по миру. История отключена и при смене ракурса
    // не сохраняется старая видимость отражённого персонажа.
    int debug=int(-min(view.map.z,0.0));
    bool legacy=(debug&2)!=0;
    ivec3 cell=(debug&1)!=0 ? ivec3(0) : ivec3(floor(world*32.0));
    uint seed=pcg(uint(cell.x)*73856093u ^ uint(cell.y)*83492791u ^ uint(cell.z)*19349663u);
    bool near=(distance(world.xz,view.focus)<1.9 && abs(world.y-view.map.y)<1.5);
    bool workshop=world.x>3.0 && world.x<16.0 && world.z>-30.0 && world.z< -24.8 && world.y<2.7;
    bool ao=(flags&1u)!=0u && depth<16.0 && (near || workshop);
    // Охват включает напольные образцы и обе тумбы мастерской.
    float right=legacy ? 9.9 : 13.2;
    bool gi=(flags&4u)!=0u && view.camera.w>=2.0 && world.x>3.1 && world.x<right &&
        world.z>-30.0 && world.z< -24.8 && world.y<2.48 && depth<15.0;
    if(legacy && (ao || gi)) {
        vec3 ray=cosineHemisphere(n,seed);
        if(ao) {
            Hit shadow=traceSegment(origin,ray,0.65,false);
            diffuseLight.a=shadow.material!=0u ? 1.0-smoothstep(0.0,0.65,shadow.distance) : 0.0;
        }
        if(gi) {
            float edge=min(min(world.x-3.1,right-world.x),min(world.z+30.0,-24.8-world.z));
            float fade=smoothstep(0.0,0.80,edge)*(1.0-smoothstep(1.9,2.48,world.y));
            Hit hit=traceSegment(origin,ray,5.0,false);
            if(hit.material!=0u) {
                vec3 light=secondaryLight(hit,origin+hit.distance*ray,view.sun.xyz);
                diffuseLight.rgb=min(light,vec3(0.65))*fade*0.28/(1.0+0.25*hit.distance);
                if(view.map.w>0.0) reflectedLight.g=1.0;
            }
        }
    } else if(ao || gi) {
        float edge=min(min(world.x-3.1,right-world.x),min(world.z+30.0,-24.8-world.z));
        float fade=smoothstep(0.0,0.80,edge)*(1.0-smoothstep(1.9,2.48,world.y));
        int samples=view.map.w>=2.0 ? int(view.map.w) : 4;
        int diffuseSamples=view.map.w>=2.0 ? samples : 2;
        mat3 frame=basis(n);
        // Поворот сетки общий для одной плоскости. При параллаксе следуют
        // физические границы попаданий, исчезает скачок seed на 1/32 м.
        for(int i=0;i<samples;i++) {
            float u=(float(i)+0.5)/float(samples);
            float phi=6.28318530718*fract(0.143+float(i)*0.61803398875);
            vec3 ray=frame*vec3(sqrt(u)*vec2(cos(phi),sin(phi)),sqrt(1.0-u));
            bool bounce=gi && (samples==diffuseSamples || (i&1)==0);
            if(!bounce && !ao) continue;
            Hit hit=traceSegment(origin,ray,bounce ? 5.0 : 0.65,false);
            if(hit.material==0u) continue;
            if(ao && hit.distance<0.65)
                diffuseLight.a+=1.0-smoothstep(0.0,0.65,hit.distance);
            if(bounce) {
                vec3 light=secondaryLight(hit,origin+hit.distance*ray,view.sun.xyz);
                diffuseLight.rgb+=min(light,vec3(0.65))*fade*0.28/(1.0+0.25*hit.distance);
                if(view.map.w>0.0) reflectedLight.g+=1.0;
            }
        }
        diffuseLight.a/=float(samples);
        diffuseLight.rgb/=float(diffuseSamples);
        if(view.map.w>0.0) reflectedLight.g/=float(diffuseSamples);
        // Отражения сохраняют прежнюю последовательность после AO/GI.
        random01(seed);
        random01(seed);
    }
    if((flags&2u)!=0u && depth<22.0 && (surface==18u || surface==19u || surface==20u)) {
        float roughness=surface==18u ? 0.24 : (surface==19u ? 0.16 : 0.40);
        vec3 ray=reflectionDirection(-toEye/depth,n,roughness,seed);
        if(dot(n,ray)>0.0) {
            Hit hit=traceSegment(origin,ray,13.0,false);
            if(hit.material!=0u)
                reflectedLight=vec4(secondaryLight(hit,origin+ray*hit.distance,view.sun.xyz),1.0);
        }
    }
}
