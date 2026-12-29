layout(push_constant) uniform View {
    mat4 transform;
    vec2 rotation;
    vec4 camera;
    vec4 sun;
    vec4 map;
} view;

// Координаты фиксированы относительно двора, направление sun указывает на солнце.
mat3 lightBasis() {
    vec3 x = normalize(cross(view.sun.xyz, vec3(0, 1, 0)));
    return mat3(x, cross(x, view.sun.xyz), -view.sun.xyz);
}

vec3 lightSpace(vec3 p) {
    vec3 local = (p - vec3(0, 6, 3)) * lightBasis();
    return local * vec3(view.map.w, view.map.w, view.sun.w) + 0.5;
}
