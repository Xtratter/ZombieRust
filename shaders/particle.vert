#version 450
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec3 color;
layout(location = 3) in uint material;
layout(push_constant) uniform View { mat4 vp; vec2 rotation; } view;
layout(location = 0) out vec3 puff;
layout(location = 1) out vec3 tint;
layout(location = 2) flat out uint info;
void main() {
    gl_Position = view.vp * vec4(position, 1.0);
    gl_Position.xy = mat2(view.rotation.x, view.rotation.y, -view.rotation.y, view.rotation.x) * gl_Position.xy;
    puff = normal;
    tint = color;
    info = material >> 8u;
}
