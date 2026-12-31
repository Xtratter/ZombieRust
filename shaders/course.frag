#version 450
#ifdef EARLY
layout(early_fragment_tests) in;
#endif
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"
layout(location=0) in vec3 tint;
layout(location=1) in vec3 world;
layout(location=2) in vec3 axis;
layout(location=3) flat in uint surface;
layout(location=4) in vec3 eye;
layout(location=0) out vec4 pixel;
#ifdef PBR
layout(set=2,binding=2) uniform sampler2DArray surfaces;
#endif
#include "atmosphere.glsl"
#if defined(PBR) || defined(HYBRID)
layout(location=7) in vec4 clipPosition;
#endif
#ifdef PBR
#include "materials.glsl"
#endif

float joint(float x, float width) {
    float edge = abs(fract(x + 0.5) - 0.5);
    float filterWidth = max(fwidth(x), 0.0001);
    return (1.0 - smoothstep(width, width + filterWidth, edge)) *
        (1.0 - smoothstep(0.015, 0.09, filterWidth));
}

float glyph(vec2 point) {
    ivec2 cell = ivec2(floor(point));
    if (cell.x < 0 || cell.x >= 5 || cell.y < 0 || cell.y >= 7) return 0.0;
    int bit = cell.y * 5 + 4 - cell.x;
    uint mask = uint(bit < 15 ? tint.x : tint.y);
    return float((mask >> uint(bit < 15 ? bit : bit - 15)) & 1u);
}

#ifdef SHADOWS
layout(set=0, binding=0) uniform sampler2D shadowMap;
layout(location=5) in vec3 lightPoint;
layout(location=6) flat in vec2 slope;

#ifdef PCSS
float softVisibility() {
    vec2 p=lightPoint.xy;
    vec2 fraction=fract(p);
    ivec2 base=ivec2(floor(p));
    float z=lightPoint.z-dot(slope,fraction);
    vec4 depth=vec4(texelFetch(shadowMap,base,0).r,texelFetch(shadowMap,base+ivec2(1,0),0).r,
        texelFetch(shadowMap,base+ivec2(0,1),0).r,texelFetch(shadowMap,base+ivec2(1,1),0).r);
    vec4 gap=z+vec4(0,slope.x,slope.y,slope.x+slope.y)-depth;
    vec4 hits=step(vec4(0.0),gap);
    float count=dot(hits,vec4(1.0));
    float radius=dot(max(gap,vec4(0.0)),vec4(1.0))*view.map.z / (max(1.0,count)*view.sun.w*view.map.y);
    vec2 rows=mix(hits.xz,hits.yw,fraction.x);
    float center=1.0-mix(rows.x,rows.y,fraction.y);
    if(radius < 0.5 || count==0.0) return center;
    float spread=min(radius,3.0)*0.707;
    float outside=0.0;
    for(int i=0;i<4;i++){
        vec2 sign=vec2((i&1)==0?-1.0:1.0,(i&2)==0?-1.0:1.0);
        ivec2 tap=ivec2(round(p+spread*sign));
        outside+=step(lightPoint.z+dot(slope,vec2(tap)-p),texelFetch(shadowMap,tap,0).r);
    }
    return mix(center,outside*0.25,smoothstep(0.5,1.5,radius));
}
#endif
#ifdef HYBRID
layout(set=1,binding=1) uniform sampler2D visibilityMask;
float hybridVisibility() {
    float distanceToPlayer=distance(world.xz,view.focus);
    float nearLimit=3.5;
#ifdef ADAPTIVE
    if(view.map.w==0.0) nearLimit=2.5;
#endif
    if(distanceToPlayer>=nearLimit+2.0) return softVisibility();
    ivec2 size=textureSize(visibilityMask,0);
#ifdef ADAPTIVE
    int div=(view.map.w==3.0 || view.map.w==4.0)?3:(view.map.w==2.0?4:5);
    size=ivec2(ceil(vec2(size)*3.0/float(div)));
#endif
    vec2 p=(clipPosition.xy/clipPosition.w*0.5+0.5)*vec2(size)-0.5;
    ivec2 base=ivec2(floor(p));
    vec2 f=fract(p);
    vec2 normal=encodeNormal(axis);
    float z=length(world-eye);
    float weight=0.0;
    float value=0.0;
    for(int j=0;j<4;j++){
        ivec2 offset=ivec2(j%2,j/2);
        vec4 m=texelFetch(visibilityMask,clamp(base+offset,ivec2(0),size-1),0);
        vec2 w=1.0-abs(vec2(offset)-f);
        float depthWeight=1.0-smoothstep(0.025,0.10,abs(m.y-z));
        float normalWeight=1.0-smoothstep(0.06,0.18,length(normal-m.zw));
        float v=w.x*w.y*depthWeight*normalWeight;
        weight+=v; value+=v*m.x;
    }
    if(weight<0.001) return softVisibility();
    float visibility=value/weight;
    if(distanceToPlayer<=nearLimit) return visibility;
    return mix(visibility,softVisibility(),smoothstep(nearLimit,nearLimit+2.0,distanceToPlayer));
}
#endif
float visibility() {
    // Углы одного texel-квадрата. Смещение учитывает наклон плоскости.
    vec2 fraction = fract(lightPoint.xy);
    ivec2 base = ivec2(floor(lightPoint.xy));
    float z = lightPoint.z - dot(slope, fraction);
    vec4 depth = vec4(
        texelFetch(shadowMap, base, 0).r,
        texelFetch(shadowMap, base + ivec2(1,0), 0).r,
        texelFetch(shadowMap, base + ivec2(0,1), 0).r,
        texelFetch(shadowMap, base + ivec2(1,1), 0).r);
    vec4 test = step(z + vec4(0, slope.x, slope.y, slope.x + slope.y), depth);
    vec2 rows = mix(test.xz, test.yw, fraction.x);
    return mix(rows.x, rows.y, fraction.y);
}
#endif

void main() {
    if (surface == 10u) {
        vec2 point = axis.xy * vec2(6.0, 9.0) - vec2(0.0, 1.0);
        vec2 offset = min(fwidth(point), vec2(0.48));
        float ink = glyph(point);
        float shadow = glyph(point - offset);
        if (ink + shadow == 0.0) discard;
        pixel = vec4(vec3(ink), axis.z);
        return;
    }
    if (surface == 11u || surface == 0u) {
        pixel = vec4(tint, 1.0);
        return;
    }
    vec3 haze = vec3(0.80, 0.86, 0.88);
    if (surface == 6u) {
        if (daylight()) {
            vec3 sky=daylightSky(normalize(world));
            pixel=vec4(clamp(sky,0.0,1.0),1.0);
            return;
        }
        vec3 sky = mix(vec3(0.22, 0.52, 0.79), haze, smoothstep(-1.0, 0.45, world.y));
        pixel = vec4(sky, 1.0);
        return;
    }
    vec3 sun = view.sun.xyz;
    vec3 viewDir = normalize(eye - world);
    float distanceToEye = length(eye - world);
    vec3 material = tint;
    float reflection = 0.0;
    if (surface == 2u) {
        vec2 tile = (world.xz + vec2(0.0, 2.0)) * 0.25;
        float seam = max(joint(tile.x, 0.003), joint(tile.y, 0.003));
        float variation = sin(world.x*0.81 + world.z*0.27) * sin(world.z*0.63 - world.x*0.35);
        material *= 1.0 + 0.035 * variation - 0.28 * seam;
    } else if (surface == 3u) {
        float wear = sin(world.x*5.0 + world.z*3.1) * sin(world.z*7.0 - world.x*1.7);
        float fade = 1.0 - smoothstep(9.0, 28.0, distanceToEye);
        material *= 0.98 - 0.22 * smoothstep(0.57, 1.0, wear) * fade;
    } else if (surface == 4u || surface == 5u) {
        vec2 local = abs(world.xz - vec2(-10.0, surface == 4u ? -8.0 : -17.0));
        float edge = min(2.5-local.x, 3.0-local.y);
        float border = 1.0-smoothstep(0.07, 0.09+fwidth(edge),edge);
        float line = surface == 4u ? joint(world.z*1.25, 0.045) : joint((world.x+world.z)*0.63, 0.038);
#ifndef PBR
        float glint = pow(max(dot(reflect(-sun,axis),viewDir),0.0),12.0);
        float grazing = 1.0-abs(dot(viewDir,axis));
        reflection = (surface == 4u ? 0.035 : 0.23) * glint;
        if (surface == 5u) material += vec3(0.09,0.12,0.15) * grazing*grazing;
#endif
        vec3 paint = vec3(0.83,0.9,0.91);
#ifdef PBR
        paint = linearColor(paint);
#endif
        material = mix(material, paint, max(border,0.33*line));
    } else if (surface == 1u || surface == 7u) {
        if (axis.y < -0.9 && tint.r > 0.9) {
            material = vec3(0.91,0.94,0.90);
#ifdef PBR
            material = linearColor(material);
#endif
        }
    }
    float facing = max(dot(axis, sun), 0.0);
    float visible = 1.0;
#ifdef SHADOWS
    if (facing > 0.0) {
#ifdef HYBRID
        visible = hybridVisibility();
#elif defined(PCSS)
        visible = softVisibility();
#else
        visible = visibility();
#endif
    }
#endif
#ifdef WALL_AUDIT
    float auditAlpha = visible;
#else
    float auditAlpha = 1.0;
#endif
    vec3 ambient = surface == 9u ? vec3(0.54,0.58,0.64) : vec3(0.36,0.41,0.48);
    vec3 direct = surface == 9u ? vec3(0.55) : vec3(0.69, 0.62, 0.51);
    float fog = smoothstep(24.0, 85.0, distanceToEye) * 0.46;
    if(daylight()) {
        fog=airAmount(distanceToEye);
        haze=horizon(dot(-viewDir,sun));
        ambient=vec3(0.42,0.48,0.53)*ambientStrength();
    }
#ifdef PBR
    if(surface==1u || (surface>=2u && surface<=5u) || surface==7u || surface>=12u) {
        pixel=vec4(shadeMaterial(material,axis,viewDir,visible,fog,haze),auditAlpha);
        return;
    }
#endif
    vec3 rgb = material * ambient + visible * (material * direct * facing + reflection);
    pixel = vec4(mix(rgb, haze, fog),auditAlpha);
}
