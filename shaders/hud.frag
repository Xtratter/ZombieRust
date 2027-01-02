#version 450
layout(set=0,binding=0) uniform sampler2D atlas;
layout(location=0) in vec3 tint;
layout(location=1) in vec3 coord;
layout(location=2) flat in uint surface;
layout(location=3) in float opacity;
layout(location=4) flat in vec2 halfSize;
layout(location=0) out vec4 pixel;
void main(){
    float alpha=1.0;
    if(surface==10u) {
        alpha=texture(atlas,coord.xy).r*coord.z;
    } else if(surface==11u) {
        vec2 q=abs(coord.xy)-halfSize+coord.z;
        float distance=length(max(q,vec2(0.0)))+min(max(q.x,q.y),0.0)-coord.z;
        alpha=opacity*(1.0-smoothstep(-0.75,0.75,distance));
    } else if(surface==12u) {
        alpha=opacity;
    }
    pixel=vec4(tint,alpha);
}
