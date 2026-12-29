#version 450
layout(location=0) in vec3 tint;
layout(location=1) in vec3 world;
layout(location=2) in vec3 axis;
layout(location=3) flat in uint surface;
layout(location=4) in vec3 eye;
layout(location=0) out vec4 pixel;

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
    if (surface == 11u) {
        pixel = vec4(tint, 1.0);
        return;
    }
    if (surface == 0u) {
        pixel = vec4(tint, 1.0);
        return;
    }
    vec3 haze = vec3(0.80, 0.86, 0.88);
    if (surface == 6u) {
        vec3 sky = mix(vec3(0.22, 0.52, 0.79), haze, smoothstep(-1.0, 0.45, world.y));
        pixel = vec4(sky, 1.0);
        return;
    }
    vec3 sun = normalize(vec3(0.65, 1.0, -0.43));
    vec3 viewDir = normalize(eye - world);
    float distanceToEye = length(eye - world);
    vec3 light = vec3(0.36, 0.41, 0.48) + vec3(0.69, 0.62, 0.51) * max(dot(axis, sun), 0.0);
    vec3 rgb = tint * light;
    if (surface == 2u || surface == 7u) {
        vec2 tile = (world.xz + vec2(0.0, 2.0)) * 0.25;
        float seam = max(joint(tile.x, 0.003), joint(tile.y, 0.003));
        float variation = sin(world.x*0.81 + world.z*0.27) * sin(world.z*0.63 - world.x*0.35);
        if (surface == 7u) rgb = tint * vec3(0.57, 0.62, 0.68);
        rgb *= 1.0 + 0.035 * variation - 0.28 * seam;
    } else if (surface == 3u) {
        float wear = sin(world.x*5.0 + world.z*3.1) * sin(world.z*7.0 - world.x*1.7);
        float fade = 1.0 - smoothstep(9.0, 28.0, distanceToEye);
        rgb = tint * (0.98 - 0.22 * smoothstep(0.57, 1.0, wear) * fade);
    } else if (surface == 4u || surface == 5u) {
        vec2 local = abs(world.xz - vec2(-10.0, surface == 4u ? -8.0 : -17.0));
        float edge = min(2.5-local.x, 3.0-local.y);
        float border = 1.0-smoothstep(0.07, 0.09+fwidth(edge),edge);
        float line = surface == 4u ? joint(world.z*1.25, 0.045) : joint((world.x+world.z)*0.63, 0.038);
        float glint = pow(max(dot(reflect(-sun,axis),viewDir),0.0),12.0);
        float grazing = 1.0-abs(dot(viewDir,axis));
        rgb += (surface == 4u ? 0.035 : 0.23) * glint;
        if (surface == 5u) rgb += vec3(0.09,0.12,0.15) * grazing*grazing;
        rgb = mix(rgb, vec3(0.83,0.9,0.91), max(border,0.33*line));
    } else if (surface == 8u) {
        float radius = length(axis.xy);
        if (radius >= 1.0) discard;
        float strength = (1.0-smoothstep(0.10,1.0,radius))*axis.z;
        vec3 groundLight = vec3(0.36, 0.41, 0.48) + vec3(0.69, 0.62, 0.51) * sun.y;
        rgb = tint * groundLight * (1.0 - 0.62 * strength);
    } else if (surface == 1u) {
        float base = 1.0-smoothstep(0.0,0.46,world.y);
        rgb *= 1.0-0.18*base;
        rgb += 0.12 * pow(max(dot(reflect(-sun,axis),viewDir),0.0),16.0);
        if (axis.y < -0.9 && tint.r > 0.9) rgb = vec3(0.91,0.94,0.90);
    } else if (surface == 9u) {
        rgb = tint * (vec3(0.54,0.58,0.64) + 0.55 * max(dot(axis,sun),0.0));
    }
    float fog = smoothstep(24.0, 85.0, distanceToEye) * 0.46;
    pixel = vec4(mix(rgb, haze, fog),1.0);
}
