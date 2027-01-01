#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
#include "pt_common.glsl"
layout(location=0) out vec4 pixel;
void main() {
    if((ptFlags()&8u)==0u) {
        pixel=vec4(0.026,0.032,0.041,1.0);
        return;
    }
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
    pixel=unpackUnorm4x8(frames[ptFrameIndex(index)]);
}
