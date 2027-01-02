#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
#include "pt_common.glsl"
layout(location=0) out vec4 pixel;
vec4 pixelAt(ivec2 p, ivec2 extent) {
    int index=ptIndex(clamp(p,ivec2(0),extent-1));
    return unpackUnorm4x8(frames[ptFrameIndex(index)]);
}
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
    if ((ptFlags() & 18u) == 16u) {
        vec2 center=p-0.5;
        ivec2 base=ivec2(floor(center));
        vec2 delta=fract(center);
        pixel=mix(mix(pixelAt(base,internal),pixelAt(base+ivec2(1,0),internal),delta.x),
                  mix(pixelAt(base+ivec2(0,1),internal),pixelAt(base+ivec2(1,1),internal),delta.x),delta.y);
    } else {
        pixel=pixelAt(ivec2(p),internal);
    }
}
