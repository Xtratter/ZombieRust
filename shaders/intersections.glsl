struct Node { vec4 lo; vec4 hi; vec4 a; vec4 b; vec4 c; };

vec3 reciprocal(vec3 d) {
    return mix(vec3(-1),vec3(1),greaterThanEqual(d,vec3(0))) / max(abs(d),vec3(0.000001));
}

vec2 intersection(vec3 lo, vec3 hi, vec3 origin, vec3 inverse) {
    vec3 a = (lo-origin)*inverse;
    vec3 b = (hi-origin)*inverse;
    vec3 entry = min(a,b);
    vec3 exit = max(a,b);
    return vec2(max(max(entry.x,entry.y),entry.z),min(min(exit.x,exit.y),exit.z));
}

float boxDistance(Node node, vec3 origin, vec3 d) {
    vec3 x = node.c.xyz;
    vec3 z = vec3(-x.z,0,x.x);
    vec3 local = origin-node.a.xyz;
    vec3 p = vec3(dot(local,x),local.y,dot(local,z));
    vec3 r = vec3(dot(d,x),d.y,dot(d,z));
    vec2 span = intersection(-node.b.xyz,node.b.xyz,p,reciprocal(r));
    return span.x <= span.y ? span.x : -1.0;
}

float triangleDistance(Node node, vec3 origin, vec3 d) {
    vec3 p = cross(d,node.c.xyz);
    float det = dot(node.b.xyz,p);
    if(abs(det)<0.0000001) return -1.0;
    vec3 t = origin-node.a.xyz;
    float u = dot(t,p)/det;
    if(u<0.0 || u>1.0) return -1.0;
    vec3 q = cross(t,node.b.xyz);
    float v = dot(d,q)/det;
    return v>=0.0 && u+v<=1.0 ? dot(node.c.xyz,q)/det : -1.0;
}
