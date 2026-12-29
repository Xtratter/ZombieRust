#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
layout(location=0) in vec3 position;
layout(location=3) in uint material;
void main() {
    // Только объекты двора и полная модель, включая скрытую камерой голову.
    if (material == 1u || material == 8u || material == 9u) {
        vec3 p = lightSpace(position);
        gl_Position = vec4(p.xy * 2.0 - 1.0, p.z, 1.0);
    } else {
        gl_Position = vec4(0, 0, -1, 1);
    }
}
