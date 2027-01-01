// Размеры и управление интегратором в одной push-структуре View.
// transform содержит обратную проекцию; focus хранит размер вывода.
struct Pixel {
    vec4 sum;
    vec4 guide;
};
layout(std430,set=0,binding=1) buffer Samples { Pixel pixels[]; };
layout(std430,set=0,binding=2) buffer Frames { uint frames[]; };
layout(std430,set=0,binding=3) buffer Counts { uint rays; uint depth; uint primary; } counts;
ivec2 ptExtent() { return ivec2(view.map.xy); }
uint ptFlags() { return floatBitsToUint(view.sun.w)&0x007fffffu; }
int ptIndex(ivec2 p) { return p.y*ptExtent().x+p.x; }
vec3 ptMean(int index) {
    return pixels[index].sum.rgb / max(pixels[index].sum.a,1.0);
}

int ptFrameIndex(int index) {
    return index+int((ptFlags()>>2u)&1u)*int(view.map.z);
}
#ifdef PT_COMPUTE
ivec2 ptGroupOrigin() {
    uint group=gl_WorkGroupID.x+(ptFlags()>>4u);
    uint stride=uint(ptExtent().x+7)/8u;
    return ivec2(group%stride,group/stride)*8;
}
vec4 ptDisplayColor(vec3 result) {
    vec3 excess=max(result-0.72,vec3(0));
    result=min(result,vec3(0.72))+0.28*excess/(0.28+excess);
    vec3 rgb=mix(1.055*pow(clamp(result,0.0,1.0),vec3(1.0/2.4))-0.055,
                 result*12.92,lessThanEqual(result,vec3(0.0031308)));
    return vec4(rgb,1.0);
}
#endif
