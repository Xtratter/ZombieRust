// Идентификаторы совпадают с Material. Для открытого металла используется
// отдельный профиль крепежа. Цвета таблицы заданы в sRGB, параметры линейны.
vec3 linearColor(vec3 c) {
    c=clamp(c,0.0,1.0);
    return mix(pow((c+0.055)/1.055,vec3(2.4)),c/12.92,lessThanEqual(c,vec3(0.04045)));
}

#ifdef MATERIAL_VERTEX
layout(location=8) flat out vec4 params;
layout(location=9) out vec2 uv;
layout(location=10) flat out vec3 tangent;
layout(location=11) flat out vec3 bitangent;
struct MaterialProfile {
    vec3 base;
    float metal;
    float rough;
    float relief;
    float scale;
};
const MaterialProfile profiles[8] = MaterialProfile[](
    MaterialProfile(vec3(0.52,0.57,0.61),0.0,0.46,0.055,1.55), // 1 окрашенная сталь
    MaterialProfile(vec3(0.53,0.54,0.52),0.0,0.82,0.18,1.12),  // 2 бетон
    MaterialProfile(vec3(1.0,0.79,0.15),0.0,0.66,0.026,1.70),  // 3 разметка
    MaterialProfile(vec3(0.20,0.55,0.42),0.0,0.62,0.075,1.36), // 4 сухая площадка
    MaterialProfile(vec3(0.16,0.41,0.75),0.0,0.29,0.028,1.80), // 5 скользкая
    MaterialProfile(vec3(1.0),0.0,1.0,0.0,1.0),                // 6 небо
    MaterialProfile(vec3(1.0,0.79,0.15),0.0,0.56,0.036,1.40),  // 7 окрашенный кант
    MaterialProfile(vec3(0.56,0.63,0.69),1.0,0.34,0.075,0.72)  // 8 открытая сталь
);

void materialInputs() {
    if(surface==0u || surface==6u || surface>7u) return;
    bool bare = (surface==7u || surface==1u) && all(lessThan(abs(tint-vec3(0.32,0.40,0.46)),vec3(0.001)));
    MaterialProfile profile=profiles[bare ? 7u : surface-1u];
    if(bare) tint=profile.base;
    float rough=profile.rough;
    if(surface==2u) rough=clamp(rough+(tint.r-profile.base.r)*1.8,0.6,1.0);
    // Цвет каждой грани постоянен. Переводим его в линейное пространство
    // один раз на вершину, а вариацию материала применяем в линейном свете.
    tint=linearColor(tint);
    params=vec4(profile.metal,rough,profile.relief,surface==2u ? 0.48 : (surface==3u ? 0.20 : 0.27));
    vec3 n=normalize(axis);
    vec3 u=abs(n.x)>0.8 ? vec3(0,0,1) : vec3(1,0,0);
    bitangent=normalize(cross(n,u));
    tangent=cross(bitangent,n);
    vec2 p=vec2(dot(world,tangent),dot(world,bitangent));
    uv=vec2(0.94*p.x+0.34*p.y,0.94*p.y-0.34*p.x)/(profile.scale*2.7);
}
#else
layout(set=2,binding=1) uniform sampler2D detailMap;
layout(constant_id=0) const bool microNormals = true;
layout(constant_id=1) const uint effects = 15u;
layout(location=8) flat in vec4 params;
layout(location=9) in vec2 uv;
layout(location=10) flat in vec3 tangent;
layout(location=11) flat in vec3 bitangent;

vec3 displayColor(vec3 c) {
    c=clamp(c,0.0,1.0);
    return mix(1.055*pow(c,vec3(1.0/2.4))-0.055,c*12.92,lessThanEqual(c,vec3(0.0031308)));
}

// Ортонормированный базис сохраняет метрический масштаб на склоне.
vec3 shadeMaterial(vec3 paint, vec3 normal, vec3 toEye, float visible, float fog, vec3 haze) {
    vec3 n=normal;
    vec4 detail=texture(detailMap,uv)*2.0-1.0;
    vec3 albedo=paint;
    if((effects&1u)!=0u) {
        float worn=clamp((-detail.a-0.40)*2.1,0.0,1.0);
        albedo=clamp(paint*(1.0+params.w*detail.a),0.0,1.0);
        if(surface==1u || surface==7u) {
            albedo=mix(albedo,vec3(0.20,0.22,0.24),worn*0.68);
        } else if(surface==3u) {
            albedo=mix(albedo,vec3(0.22,0.23,0.21),worn*0.44);
        }
    }
    float rough=params.y;
    if((effects&2u)!=0u) rough=clamp(rough+detail.b*0.19,0.22,1.0);
    if(microNormals) n=normalize(n+params.z*(detail.r*tangent+detail.g*bitangent));
    vec3 light=view.sun.xyz;
    vec3 halfVector=light+toEye;
    halfVector*=inversesqrt(max(dot(halfVector,halfVector),0.00001));
    float nv=max(dot(n,toEye),0.001);
    float nl=max(dot(n,light),0.0);
    float nh=clamp(dot(n,halfVector),0.0,1.0);
    float vh=clamp(dot(toEye,halfVector),0.0,1.0);
    vec3 f0=mix(vec3(0.04),albedo,params.x);
    float fifth=1.0-vh;
    float squared=fifth*fifth;
    vec3 fresnel=f0+(1.0-f0)*(squared*squared*fifth);
    float a=rough*rough;
    float a2=a*a;
    float d=nh*nh*(a2-1.0)+1.0;
    float ggx=a2/max(d*d,0.000001);
    // Smith GGX, коррелированная видимость G/(4 N·L N·V).
    float smith;
    if((effects&16u)!=0u && rough>0.60) {
        smith=0.5/max(nl*mix(nv,1.0,a)+nv*mix(nl,1.0,a),0.0001);
    } else {
        smith=0.5/max(nl*sqrt(nv*nv*(1.0-a2)+a2)+nv*sqrt(nl*nl*(1.0-a2)+a2),0.0001);
    }
    vec3 diffuse=(1.0-fresnel)*(1.0-params.x)*albedo;
    vec3 specular=fresnel*(ggx*smith);
    vec3 ambient=albedo*vec3(0.145,0.18,0.225)*(1.0-params.x);
    if((effects&8u)!=0u) {
        // Приближение отражения неба и земли по высоте отражённого луча.
        float height=2.0*nv*n.y-toEye.y;
        float sky=clamp(0.5+height/(0.38+rough),0.0,1.0);
        vec3 environment=mix(vec3(0.13,0.11,0.09),vec3(0.22,0.35,0.50),sky);
        float edge=1.0-nv;
        float edge2=edge*edge;
        vec3 reflected=f0+(1.0-f0)*(edge2*edge2*edge);
        ambient+=environment*reflected*(1.0-0.65*rough);
    } else {
        ambient+=f0*vec3(0.19,0.22,0.25);
    }
    if((effects&4u)!=0u) ambient*=1.0-0.42*max(-detail.a,0.0);
    vec3 direct=(diffuse+specular)*vec3(0.85,0.77,0.65)*nl*visible;
    if((effects&32u)!=0u) {
        vec3 base=albedo*(1.0-params.x);
        direct=(base+fresnel*(ggx*smith-base))*vec3(0.85,0.77,0.65)*(nl*visible);
    }
    vec3 result=ambient+direct;
    // Плавное ограничение бликов, одинаковое для всех материалов.
    vec3 excess=max(result-0.72,vec3(0));
    result=min(result,vec3(0.72))+0.28*excess/(0.28+excess);
    return displayColor(mix(result,linearColor(haze),fog));
}
#endif
