#version 450
layout(push_constant) uniform Hud {vec2 rotation;} view;
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec3 color;
layout(location=3) in uint material;
layout(location=0) out vec3 tint;
layout(location=1) out vec3 coord;
layout(location=2) flat out uint surface;
layout(location=3) out float opacity;
layout(location=4) flat out vec2 halfSize;
void main(){
    vec2 r=view.rotation;
    gl_Position=vec4(mat2(r.x,r.y,-r.y,r.x)*position.xy,0.0,1.0);
    tint=color;
    coord=normal;
    if(material==11u){
        const vec2 quad[6]=vec2[](vec2(-1,-1),vec2(1,-1),vec2(1,1),vec2(-1,-1),vec2(1,1),vec2(-1,1));
        coord.xy=quad[gl_VertexIndex%6]*normal.xy;
    }
    surface=material;
    opacity=position.z;
    halfSize=normal.xy;
}
