// Размеры и управление интегратором в одной push-структуре View.
// transform содержит обратную проекцию; focus хранит размер вывода.
struct Pixel {
    vec4 sum;
    vec4 guide;
};
layout(std430,set=0,binding=1) buffer Samples { Pixel pixels[]; };
layout(std430,set=0,binding=2) buffer Denoised { vec4 filtered[]; };
layout(std430,set=0,binding=3) buffer Counts { uint rays; uint depth; } counts;
ivec2 ptExtent() { return ivec2(view.map.xy); }
uint ptFlags() { return uint(view.sun.w); }
int ptIndex(ivec2 p) { return p.y*ptExtent().x+p.x; }
vec3 ptMean(int index) {
    return pixels[index].sum.rgb / max(pixels[index].sum.a,1.0);
}
