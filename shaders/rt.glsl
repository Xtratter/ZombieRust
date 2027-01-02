// Адаптация RallyNVX (Apache-2.0), rust/src/shaders/{scene,common,trace,composite}.wgsl.
// Изменено для GLSL/Vulkan. Вместо SDF используем дерево треугольников ZombieRust.
// Источник и условия распространения описаны в licenses/RallyNVX/README.md.
struct Query {
    vec4 point;
    vec4 normal;
    vec4 direction;
    vec4 outputData;
    vec4 facts;
};

#ifndef RT_RESOLVE
#include "intersections.glsl"
layout(std430,set=0,binding=0) readonly buffer Geometry { Node nodes[]; };

uint pcg(uint v) {
    uint s = v * 747796405u + 2891336453u;
    uint w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

float random01(inout uint state) {
    state = pcg(state);
    return float(state >> 8u) * (1.0 / 16777216.0);
}

mat3 basis(vec3 n) {
    float s = n.z >= 0.0 ? 1.0 : -1.0;
    float a = -1.0 / (s + n.z);
    float b = n.x * n.y * a;
    return mat3(vec3(1.0 + s*n.x*n.x*a, s*b, -s*n.x),
                vec3(b, s + n.y*n.y*a, -n.y), n);
}

vec3 cosineHemisphere(vec3 n, inout uint state) {
    float u = random01(state);
    float angle = 6.28318530718 * random01(state);
    return basis(n) * vec3(sqrt(u)*vec2(cos(angle),sin(angle)), sqrt(1.0-u));
}

vec3 reflectionDirection(vec3 incident, vec3 normal, float roughness, inout uint state) {
    vec3 r = reflect(incident, normal);
    vec3 perturbed = normalize(r + roughness*roughness*cosineHemisphere(r,state));
    return dot(perturbed,normal) > 0.0 ? perturbed : r;
}

vec3 fresnel(float cosine, vec3 f0) {
    float x = 1.0 - clamp(cosine,0.0,1.0);
    return f0 + (1.0-f0)*(x*x*x*x*x);
}

#endif

// Веса восстановления отражают границы геометрии, а не только цвет.
// При отсутствии совместимого отсчёта вызывающий код сохраняет исходный свет.
float bilateralWeight(float blend, vec3 normal, float depth, uint id,
                      vec3 otherNormal, float otherDepth, uint otherId) {
    if (id != otherId) return 0.0;
    float cosine = max(dot(normal,otherNormal),0.0);
    float dz = abs(depth-otherDepth);
    float tolerance = 0.01 + 0.05*depth;
    if (cosine < 0.85 || dz > tolerance) return 0.0;
    return blend * pow(cosine,16.0) * exp(-dz/tolerance);
}

#ifndef RT_RESOLVE
struct Hit {
    float distance;
    uint material;
    vec3 normal;
    vec3 color;
};

Hit traceSegment(vec3 origin, vec3 direction, float limit, bool anyHit, bool primary) {
    Hit hit = Hit(limit, 0u, vec3(0), vec3(0));
    vec3 inverse = reciprocal(direction);
    int end = int(nodes[0].lo.w);
    int nearest = 0;
    for (int i=1; i<end;) {
        // Загружаем данные треугольника только для прошедшего AABB листа.
        vec4 lo = nodes[i].lo;
        vec4 hi = nodes[i].hi;
        vec2 span = intersection(lo.xyz, hi.xyz, origin, inverse);
        bool inside = span.y >= max(0.0,span.x) && span.x < hit.distance;
        if (hi.w == 0.0) {
            i = inside ? i+1 : int(lo.w);
            continue;
        }
        int leaf = i++;
        if (!inside || (primary && hi.w == 4.0)) continue;
        float t = triangleDistance(nodes[leaf],origin,direction);
        if (t <= 0.0001 || t >= hit.distance) continue;
        hit.distance = t;
        hit.material = uint(lo.w) & 31u;
        nearest = leaf;
        if (anyHit) break;
    }
    if (!anyHit && nearest != 0) {
        Node node = nodes[nearest];
        vec3 n = normalize(cross(node.b.xyz,node.c.xyz));
        hit.normal = dot(n,direction) < 0.0 ? n : -n;
        hit.color = vec3(node.a.w,node.b.w,node.c.w);
    }
    return hit;
}

Hit traceSegment(vec3 origin, vec3 direction, float limit, bool anyHit) {
    return traceSegment(origin, direction, limit, anyHit, false);
}

vec3 secondaryLight(Hit hit, vec3 point, vec3 sun) {
    float nl = max(dot(hit.normal,sun),0.0);
    if (nl > 0.0 && traceSegment(point + hit.normal*0.004,sun,60.0,true).material != 0u)
        nl = 0.0;
    return hit.color * (vec3(0.15,0.18,0.21) + vec3(0.85,0.77,0.65)*nl);
}

#endif
