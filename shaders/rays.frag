#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
layout(location=1) in vec3 world;
layout(location=2) in vec3 axis;
layout(location=3) flat in uint surface;
layout(location=0) out vec4 mask;

struct Node { vec4 lo; vec4 hi; vec4 a; vec4 b; vec4 c; };
layout(std430,set=1,binding=0) readonly buffer Geometry { Node nodes[]; };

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

bool hitBox(Node node, vec3 origin, vec3 d) {
    vec3 x = node.c.xyz;
    vec3 z = vec3(-x.z,0,x.x);
    vec3 local = origin-node.a.xyz;
    vec3 p = vec3(dot(local,x),local.y,dot(local,z));
    vec3 r = vec3(dot(d,x),d.y,dot(d,z));
    vec2 span = intersection(-node.b.xyz,node.b.xyz,p,reciprocal(r));
    return span.x > 0.0001 && span.x <= span.y;
}

bool hitTriangle(Node node, vec3 origin, vec3 d) {
    vec3 p = cross(d,node.c.xyz);
    float det = dot(node.b.xyz,p);
    if(abs(det)<0.0000001) return false;
    vec3 t = origin-node.a.xyz;
    float u = dot(t,p)/det;
    if(u<0.0 || u>1.0) return false;
    vec3 q = cross(t,node.b.xyz);
    float v = dot(d,q)/det;
    return v>=0.0 && u+v<=1.0 && dot(node.c.xyz,q)/det>0.0001;
}

bool blocked(vec3 origin, vec3 direction) {
    vec3 inverse = reciprocal(direction);
    int end = int(nodes[0].lo.w);
    for(int i=1;i<end;) {
        Node node=nodes[i];
        vec2 span=intersection(node.lo.xyz,node.hi.xyz,origin,inverse);
        if(span.y < max(0.0001,span.x)) {
            i = node.hi.w == 0.0 ? int(node.lo.w) : i+1;
        } else {
            if(node.hi.w==1.0 && hitBox(node,origin,direction)) return true;
            if(node.hi.w==2.0 && hitTriangle(node,origin,direction)) return true;
            ++i;
        }
    }
    return false;
}

// Симметричные пары с равной площадью кольца, без экранного шума.
const vec2 disk[8] = vec2[8](
    vec2(0.354,0),vec2(-0.354,0),vec2(0,0.612),vec2(0,-0.612),
    vec2(0.559,0.559),vec2(-0.559,-0.559),vec2(-0.661,0.661),vec2(0.661,-0.661)
);

float traceSun(vec3 p, vec3 normal) {
    vec3 start = p + normal * 0.002;
    if(view.map.z==0.0) return blocked(start,view.sun.xyz) ? 0.0 : 1.0;
    mat3 basis=lightBasis();
    float visible=0.0;
    for(int i=0;i<8;i++){
        vec3 direction = view.sun.xyz + view.map.z * (basis[0]*disk[i].x + basis[1]*disk[i].y);
        if(!blocked(start,direction)) visible+=1.0;
    }
    return visible * 0.125;
}

void main() {
    if(surface==0u || surface==6u || surface>=10u || dot(axis,view.sun.xyz)<=0.0 ||
       distance(world.xz,view.focus)>6.0) discard;
    mask = vec4(traceSun(world,axis),length(world-view.camera.xyz),encodeNormal(axis));
}
