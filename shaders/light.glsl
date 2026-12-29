layout(push_constant) uniform View {
    mat4 transform;
    vec2 rotation;
    vec2 focus;
    vec4 camera;
    vec4 sun;
    vec4 map;
} view;

// Координаты фиксированы относительно двора, направление sun указывает на солнце.
mat3 lightBasis() {
    vec3 x = abs(view.sun.y)>0.99999 ? vec3(1,0,0) : normalize(cross(view.sun.xyz, vec3(0, 1, 0)));
    return mat3(x, cross(x, view.sun.xyz), -view.sun.xyz);
}

vec3 lightSpace(vec3 p) {
    vec3 local = (p - vec3(0, 6, 3)) * lightBasis();
#ifdef ADAPTIVE
    return local * vec3(1.0/96.0, 1.0/96.0, view.sun.w) + 0.5;
#else
    return local * vec3(view.map.w, view.map.w, view.sun.w) + 0.5;
#endif
}

vec2 encodeNormal(vec3 n) {
    n /= abs(n.x)+abs(n.y)+abs(n.z);
    vec2 signs=mix(vec2(-1),vec2(1),greaterThanEqual(n.xy,vec2(0)));
    return n.z < 0.0 ? (1.0-abs(n.yx))*signs : n.xy;
}
