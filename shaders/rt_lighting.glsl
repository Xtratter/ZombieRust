// Восстановление по материалу, глубине и геометрической нормали.
layout(set=2,binding=7) uniform sampler2D rtGuide;
layout(set=2,binding=8) uniform sampler2D rtDiffuse;
layout(set=2,binding=9) uniform sampler2D rtReflect;
#define RT_RESOLVE
#include "rt.glsl"
#undef RT_RESOLVE

vec3 decodeOct(vec2 p) {
    vec3 n=vec3(p,1.0-abs(p.x)-abs(p.y));
    if(n.z<0.0)
        n.xy=(1.0-abs(n.yx))*mix(vec2(-1),vec2(1),greaterThanEqual(p,vec2(0)));
    return normalize(n);
}

void resolveRays(vec3 normal, out vec4 diffuse, out vec4 reflection, out vec3 audit) {
    audit=vec3(0);
    diffuse=vec4(0);
    reflection=vec4(0);
    float depth=length(world-eye);
    float tolerance=0.01+0.05*depth;
    bool useDiffuse=((effects & 3670016u)!=0u && depth-16.0<=tolerance) ||
                    ((effects & 234881024u)!=0u && depth-15.0<=tolerance);
    bool reflective=surface==18u || surface==19u || surface==20u;
    bool useReflect=reflective && (effects & 29360128u)!=0u && depth-22.0<=tolerance;
    // Дальняя граница лучевого прохода плюс допуск bilateralWeight.
    // За ней ни один совместимый отсчёт не даёт ненулевого вклада.
    if(!useDiffuse && !useReflect) return;
    vec2 uv=clipPosition.xy/clipPosition.w*0.5+0.5;
    ivec2 size=textureSize(rtGuide,0);
    vec2 position=uv*vec2(size)-0.5;
    ivec2 base=ivec2(floor(position));
    vec2 f=fract(position);
    float amount=0.0;
    for(int i=0;i<4;i++) {
        ivec2 offset=ivec2(i&1,i>>1);
        ivec2 p=clamp(base+offset,ivec2(0),size-1);
        vec4 guide=texelFetch(rtGuide,p,0);
        vec2 tap=vec2(1)-abs(vec2(offset)-f);
        float weight=bilateralWeight(tap.x*tap.y,normal,depth,surface,decodeOct(guide.yz),guide.x,uint(guide.w));
        if(weight<=0.0) continue;
        if(useDiffuse) diffuse+=texelFetch(rtDiffuse,p,0)*weight;
        if(useReflect) {
            vec4 value=texelFetch(rtReflect,p,0);
            reflection+=vec4(value.rgb*value.a,value.a)*weight;
        }
        amount+=weight;
    }
    if(amount<0.00001 && useDiffuse) {
        // Ближайший совместимый отсчёт за пределами исходной четвёрки.
        // Сохраняем исходный свет, если на сходной поверхности ничего нет.
        const ivec2 ring[8]=ivec2[8](
            ivec2(-1,0),ivec2(-1,1),ivec2(2,0),ivec2(2,1),
            ivec2(0,-1),ivec2(1,-1),ivec2(0,2),ivec2(1,2));
        for(int i=0;i<8;i++) {
            ivec2 p=clamp(base+ring[i],ivec2(0),size-1);
            vec4 guide=texelFetch(rtGuide,p,0);
            float w=bilateralWeight(0.25,normal,depth,surface,decodeOct(guide.yz),guide.x,uint(guide.w));
            if(w<=0.0) continue;
            diffuse+=texelFetch(rtDiffuse,p,0)*w;
            amount+=w;
        }
    }
    if((effects&1610612736u)!=0u) {
        ivec2 nearest=clamp(ivec2(floor(position+0.5)),ivec2(0),size-1);
        uint kind=(effects>>29u)&3u;
        if(kind==1u) audit=texelFetch(rtDiffuse,nearest,0).rgb*5.0;
        if(kind==2u) audit=vec3(amount, texelFetch(rtReflect,nearest,0).g, float(amount<0.00001));
        if(kind==3u && amount>0.00001) audit=diffuse.rgb/amount*5.0;
    }
    if(amount>0.00001) {
        diffuse/=amount;
        reflection/=amount;
    }
}
