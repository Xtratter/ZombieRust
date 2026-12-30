#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
layout(location=0) in vec3 position;
layout(location=3) in uint material;
#ifdef CLUSTER
layout(location=4) in vec3 offset;
#endif
void main() {
    // Только объекты двора и полная модель, включая скрытую камерой голову.
    uint id = material & 255u;
    if (id == 1u || id == 8u || id == 9u || id >= 12u) {
        vec3 p = lightSpace(position);
#ifdef CLUSTER
        p = lightSpace(position+offset);
#endif
        gl_Position = vec4(p.xy * 2.0 - 1.0, p.z, 1.0);
    } else {
        gl_Position = vec4(0, 0, -1, 1);
    }
}
