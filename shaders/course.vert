#version 450
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec3 color;
layout(location=3) in uint material;
layout(push_constant) uniform View { mat4 transform; vec2 rotation; vec4 camera; } view;
layout(location=0) out vec3 tint;
layout(location=1) out vec3 world;
layout(location=2) out vec3 axis;
layout(location=3) flat out uint surface;
layout(location=4) out vec3 eye;
void main() {
    surface = material;
    world = position;
    axis = normal;
    eye = view.camera.xyz;
    tint = color;
    if (material == 10u || material == 11u) {
        gl_Position = vec4(position.xy, 0.0, 1.0);
    } else if (material == 6u) {
        gl_Position = vec4(position.xy, 1.0, 1.0);
        world.y = position.y + view.camera.w;
    } else if (dot(normal, normal) == 0.0) {
        gl_Position = vec4(position.xy, 0.0, 1.0);
    } else {
        gl_Position = view.transform * vec4(position, 1.0);
        if (material == 0u) {
            vec3 sun = normalize(vec3(0.55, 1.0, -0.36));
            tint = color * (0.48 + 0.52 * max(dot(normal, sun), 0.0));
        }
    }
    vec2 r = view.rotation;
    gl_Position.xy = mat2(r.x, r.y, -r.y, r.x) * gl_Position.xy;
}
