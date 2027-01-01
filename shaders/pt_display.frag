#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
#include "pt_common.glsl"
layout(location=0) out vec4 pixel;
void main() {
    vec2 full=view.focus;
    ivec2 internal=ptExtent();
    vec2 p=gl_FragCoord.xy;
    if((ptFlags()&2u)!=0u) {
        p-=(full-vec2(internal))*0.5;
        if(any(lessThan(p,vec2(0))) || any(greaterThanEqual(p,vec2(internal)))) {
            pixel=vec4(0.026,0.032,0.041,1.0);
            return;
        }
    } else {
        p*=vec2(internal)/full;
    }
    int index=ptIndex(clamp(ivec2(p),ivec2(0),internal-1));
    vec3 result=(ptFlags()&1u)!=0u ? filtered[index].rgb : ptMean(index);
    vec3 excess=max(result-0.72,vec3(0));
    result=min(result,vec3(0.72))+0.28*excess/(0.28+excess);
    vec3 rgb=mix(1.055*pow(clamp(result,0.0,1.0),vec3(1.0/2.4))-0.055,
                 result*12.92,lessThanEqual(result,vec3(0.0031308)));
    pixel=vec4(rgb,1.0);
}
