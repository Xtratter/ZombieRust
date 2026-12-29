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

// Симметричные пары с равной площадью кольца, без экранного шума.
const vec2 disk[8] = vec2[8](
    vec2(0.354,0),vec2(-0.354,0),vec2(0,0.612),vec2(0,-0.612),
    vec2(0.559,0.559),vec2(-0.559,-0.559),vec2(-0.661,0.661),vec2(0.661,-0.661)
);

float traceSun(vec3 p, vec3 normal) {
    vec3 origin=p+normal*0.002;
    vec3 direction=view.sun.xyz;
    vec3 inverse=reciprocal(direction);
    mat3 basis=lightBasis();
    float radius=view.map.z;
    int samples=radius==0.0 ? 1 : 8;
    uint hits=0u;
    int end=int(nodes[0].lo.w);
    // Один обход дерева для всего диска. Верхняя граница расширения
    // зависит от высоты узла и минимальной вертикальной компоненты луча.
    float spread=radius/max(0.01,direction.y-radius);
    for(int i=1;i<end;) {
        vec4 lo=nodes[i].lo;
        vec4 hi=nodes[i].hi;
        float expand=max(0.0,hi.y-origin.y)*spread;
        vec2 span=intersection(lo.xyz-expand,hi.xyz+expand,origin,inverse);
        if(hi.y<origin.y || span.y<max(0.0,span.x)) {
            i=hi.w==0.0 ? int(lo.w) : i+1;
            continue;
        }
        if(hi.w!=0.0) {
            Node leaf=nodes[i];
            for(int j=0;j<samples;j++) {
                uint bit=1u<<uint(j);
                if((hits & bit)!=0u) continue;
                vec3 ray=direction+radius*(basis[0]*disk[j].x+basis[1]*disk[j].y);
                bool hit=hi.w==1.0 ? hitBox(leaf,origin,ray) : hitTriangle(leaf,origin,ray);
                if(hit) hits|=bit;
            }
            if(hits==255u || (samples==1 && hits!=0u)) return 0.0;
        }
        ++i;
    }
    return 1.0 - float(bitCount(hits))/float(samples);
}

void main() {
    if(surface==0u || surface==6u || surface>=10u || dot(axis,view.sun.xyz)<=0.0 ||
       distance(world.xz,view.focus)>6.0) discard;
    mask = vec4(traceSun(world,axis),length(world-view.camera.xyz),encodeNormal(axis));
}
