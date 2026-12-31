#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
layout(location=1) in vec3 world;
layout(location=2) in vec3 axis;
layout(location=3) flat in uint surface;
layout(location=0) out vec4 mask;

struct Node { vec4 lo; vec4 hi; vec4 a; vec4 b; vec4 c; };
layout(std430,set=1,binding=0) readonly buffer Geometry { Node nodes[]; };
#ifdef ADAPTIVE
layout(set=1,binding=2) uniform sampler2D historyMask;
#endif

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

vec3 rotateByQuaternion(vec4 q, vec3 v) {
    vec3 t = 2.0 * cross(q.xyz,v);
    return v + q.w*t + cross(q.xyz,t);
}

bool hitOrientedBox(Node node, vec3 origin, vec3 d) {
    vec4 inverse = vec4(-node.c.xyz,node.c.w);
    vec3 p = rotateByQuaternion(inverse,origin-node.a.xyz);
    vec3 ray = rotateByQuaternion(inverse,d);
    vec2 span = intersection(-node.b.xyz,node.b.xyz,p,reciprocal(ray));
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
#ifdef ADAPTIVE
    int tier=int(view.map.w);
    if(radius>0.0) samples=tier==3?8:((tier==0 || tier==5)?2:4);
#endif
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
#ifdef ADAPTIVE
            // Если ось конуса попадает в сжатую коробку, все лучи перекрыты.
            if(hi.w==1.0 && all(greaterThan(leaf.b.xyz,vec3(expand)))) {
                Node inner=leaf;
                inner.b.xyz-=expand;
                if(hitBox(inner,origin,direction)) return 0.0;
            }
#endif
            for(int j=0;j<samples;j++) {
                uint bit=1u<<uint(j);
                if((hits & bit)!=0u) continue;
                vec3 ray=direction+radius*(basis[0]*disk[j].x+basis[1]*disk[j].y);
#ifdef ADAPTIVE
                if(samples==4) {
                    vec2 offset=vec2((j&1)==0?-0.5:0.5,(j&2)==0?-0.5:0.5);
                    ray=direction+radius*(basis[0]*offset.x+basis[1]*offset.y);
                }
                if(samples==2) ray=direction+radius*(basis[0]+basis[1])*(j==0?-0.5:0.5);
#endif
                bool hit=hi.w==1.0 ? hitBox(leaf,origin,ray) :
                    (hi.w==3.0 ? hitOrientedBox(leaf,origin,ray) : hitTriangle(leaf,origin,ray));
                if(hit) hits|=bit;
            }
            if(hits==((1u<<uint(samples))-1u)) return 0.0;
        }
        ++i;
    }
    return 1.0 - float(bitCount(hits))/float(samples);
}

void main() {
    if(surface==0u || surface==6u || surface>=10u || dot(axis,view.sun.xyz)<=0.0 ||
       distance(world.xz,view.focus)>6.0) discard;
#ifdef ADAPTIVE
    if(view.map.w==0.0 && distance(world.xz,view.focus)>5.0) discard;
#endif
    mask = vec4(traceSun(world,axis),length(world-view.camera.xyz),encodeNormal(axis));
#ifdef ADAPTIVE
    if(fract(view.map.w)>0.0){
        mat4 previous=mat4(nodes[0].hi,nodes[0].a,nodes[0].b,nodes[0].c);
        vec4 clip=previous*vec4(world,1.0);
        vec2 r=view.rotation;
        vec2 p=mat2(r.x,r.y,-r.y,r.x)*clip.xy/clip.w;
        if(clip.w>0.0 && all(lessThan(abs(p),vec2(1.0)))) {
            int tier=int(view.map.w);
            int div=(tier==3 || tier==4)?3:(tier==2?4:5);
            vec2 size=ceil(vec2(textureSize(historyMask,0))*3.0/float(div));
            vec4 old=texelFetch(historyMask,ivec2((p*0.5+0.5)*size),0);
            if(abs(old.y-mask.y)<0.035 && length(old.zw-mask.zw)<0.06 && abs(old.x-mask.x)<0.35) {
                mask.x=mix(mask.x,old.x,0.25);
            }
        }
    }
#endif
}
