#version 450
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec3 color;
layout(push_constant) uniform View { mat4 transform; vec2 rotation; } view;
layout(location=0) out vec3 tint;
void main() {
    if (dot(normal, normal) == 0.0) {
        gl_Position = vec4(position.xy, 0.0, 1.0);
        tint = color;
    } else {
        gl_Position = view.transform * vec4(position, 1.0);
        vec3 sun = normalize(vec3(0.55, 1.0, -0.36));
        tint = color * (0.48 + 0.52 * max(dot(normal, sun), 0.0));
    }
    vec2 r = view.rotation;
    gl_Position.xy = mat2(r.x, r.y, -r.y, r.x) * gl_Position.xy;
}
