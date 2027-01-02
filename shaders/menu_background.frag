#version 450
layout(set = 0, binding = 0) uniform sampler2D first_image;
layout(set = 1, binding = 0) uniform sampler2D second_image;
layout(push_constant) uniform Display {
    vec4 extent_axis;
    vec4 effects;
} display;
layout(location = 0) out vec4 color;

vec3 snapshot(sampler2D source, vec2 uv) {
    if (all(equal(textureSize(source, 0), ivec2(display.extent_axis.xy)))) {
        return texelFetch(source, ivec2(gl_FragCoord.xy), 0).rgb;
    }
    return texture(source, uv).rgb;
}

void main() {
    vec2 uv = gl_FragCoord.xy / display.extent_axis.xy;
    float x = dot(uv - 0.5, display.extent_axis.zw) + 0.5;
    float radius = display.effects.w;
    vec3 rgb;
    if (radius > 0.0) {
        vec2 d = radius / vec2(textureSize(first_image, 0));
        rgb = texture(first_image, uv).rgb * 0.16;
        for (int i = 0; i < 4; ++i) {
            vec2 dir = vec2((i == 0 ? 1 : 0) - (i == 1 ? 1 : 0),
                            (i == 2 ? 1 : 0) - (i == 3 ? 1 : 0));
            rgb += texture(first_image, uv + dir * d * 0.62).rgb * 0.12;
            rgb += texture(first_image, uv + (dir + vec2(dir.y, -dir.x)) * d * 0.61).rgb * 0.064;
            rgb += texture(first_image, uv + dir * d * 1.55).rgb * 0.026;
        }
    } else {
        rgb = x < display.effects.z ? snapshot(first_image, uv) : snapshot(second_image, uv);
    }
    if (display.effects.x > 0.0) {
        uvec2 p = uvec2(gl_FragCoord.xy);
        uint z = (p.x * 1597334677u) ^ (p.y * 3812015801u) ^ (uint(display.effects.y) * 2798796415u);
        z = (z ^ (z >> 16)) * 0x7feb352du;
        z = (z ^ (z >> 15)) * 0x846ca68bu;
        rgb += (float(z & 0x3ffu) / 1023.0 - 0.5) * display.effects.x;
    }
    color = vec4(clamp(rgb, 0.0, 1.0), 1.0);
}
