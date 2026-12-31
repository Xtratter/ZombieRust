#version 450
layout(early_fragment_tests) in;
layout(location = 0) in vec3 puff;
layout(location = 1) in vec3 tint;
layout(location = 2) flat in uint info;
layout(location = 0) out vec4 pixel;

void main() {
    // Только визуальная маска. Движение и затухание рассчитывает исходная CPU-модель.
    float seed = float(info & 65535u) * (1.0 / 65535.0);
    float shape = dot(puff.xy, puff.xy);
    float skew = (puff.x + puff.y) * (seed - 0.5);
    float edge = 0.88 + 0.13 * puff.x * puff.y + 0.15 * skew;
    float mask = 1.0 - smoothstep(0.08, edge, shape);
    float alpha = puff.z * mask * mask;
    if (alpha < 0.001) discard;
    pixel = vec4(tint, alpha);
}
