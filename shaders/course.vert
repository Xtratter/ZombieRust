#version 450
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec3 color;
layout(location=3) in uint material;
#ifdef CLUSTER
layout(location=4) in vec3 offset;
#endif
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
layout(location=0) out vec3 tint;
layout(location=1) out vec3 world;
layout(location=2) out vec3 axis;
layout(location=3) flat out uint surface;
layout(location=4) out vec3 eye;
#ifdef PBR
#define MATERIAL_VERTEX
#include "materials.glsl"
#endif
#if defined(HYBRID) || defined(PBR)
layout(location=7) out vec4 clipPosition;
#endif
#ifdef SHADOWS
layout(location=5) out vec3 lightPoint;
layout(location=6) flat out vec2 slope;
#endif
void main() {
    surface = material & 255u;
    world = position;
#ifdef CLUSTER
    world += offset;
#endif
    axis = normal;
    eye = view.camera.xyz;
    tint = color;
#ifdef PBR
    materialInputs();
#endif
    if (material == 8u || (material & 0x80000000u) != 0u) {
        gl_Position = vec4(0, 0, -1, 1);
        return;
    } else if (material == 10u || material == 11u) {
        gl_Position = vec4(position.xy, 0.0, 1.0);
    } else if (material == 6u) {
        gl_Position = vec4(position.xy, 1.0, 1.0);
        if (view.camera.w >= 2.0) {
            // Для симметричной перспективы достаточно трёх осей.
            // Ненормированный луч линейно интерполируется по фону.
            mat3 rows=transpose(mat3(view.transform));
            vec3 forward=vec3(view.transform[0].w,view.transform[1].w,view.transform[2].w);
            world=forward+rows[0]*(position.x/dot(rows[0],rows[0]))
                         +rows[1]*(position.y/dot(rows[1],rows[1]));
        } else {
            world.y = position.y + view.camera.w;
        }
    } else if (dot(normal, normal) == 0.0) {
        gl_Position = vec4(position.xy, 0.0, 1.0);
    } else {
        gl_Position = view.transform * vec4(world, 1.0);
#ifdef SHADOWS
        float facing = max(dot(normal, view.sun.xyz), 0.0);
        lightPoint = lightSpace(world);
        lightPoint.xy = lightPoint.xy / view.map.x - 0.5;
        lightPoint.z -= (0.0025 + view.map.y * (0.035 + 0.08 * (1.0 - facing))) * view.sun.w;
        slope = (normal * lightBasis()).xy * (view.map.y * view.sun.w / max(facing, 0.12));
#endif
        if (material == 0u) {
            vec3 sun = normalize(vec3(0.55, 1.0, -0.36));
            tint = color * (0.48 + 0.52 * max(dot(normal, sun), 0.0));
        }
    }
    vec2 r = view.rotation;
    gl_Position.xy = mat2(r.x, r.y, -r.y, r.x) * gl_Position.xy;
#if defined(HYBRID) || defined(PBR)
    clipPosition=gl_Position;
#endif
}
