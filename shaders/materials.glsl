// Идентификаторы совпадают с Material. Для открытого металла используется
// отдельный профиль крепежа. Цвета таблицы заданы в sRGB, параметры линейны.
vec3 linearColor(vec3 c) {
    c=clamp(c,0.0,1.0);
    return mix(pow((c+0.055)/1.055,vec3(2.4)),c/12.92,lessThanEqual(c,vec3(0.04045)));
}

layout(constant_id=1) const uint effects = 15u;
#ifdef MATERIAL_VERTEX
layout(location=8) flat out vec4 params;
layout(location=9) out vec2 uv;
layout(location=10) flat out vec3 tangent;
layout(location=11) flat out vec3 bitangent;
layout(location=12) flat out float layer;
struct MaterialProfile {
    vec3 base;
    float metal;
    float rough;
    float relief;
    float scale;
};
const MaterialProfile profiles[18] = MaterialProfile[](
    MaterialProfile(vec3(0.52,0.57,0.61),0.0,0.46,0.055,1.55), // 1 окрашенная сталь
    MaterialProfile(vec3(0.53,0.54,0.52),0.0,0.82,0.18,1.12),  // 2 бетон
    MaterialProfile(vec3(1.0,0.79,0.15),0.0,0.66,0.026,1.70),  // 3 разметка
    MaterialProfile(vec3(0.20,0.55,0.42),0.0,0.62,0.075,1.36), // 4 сухая площадка
    MaterialProfile(vec3(0.16,0.41,0.75),0.0,0.29,0.028,1.80), // 5 скользкая
    MaterialProfile(vec3(1.0),0.0,1.0,0.0,1.0),                // 6 небо
    MaterialProfile(vec3(1.0,0.79,0.15),0.0,0.56,0.036,1.40),  // 7 окрашенный кант
    MaterialProfile(vec3(0.56,0.63,0.69),1.0,0.34,0.075,0.72), // 8 открытая сталь
    MaterialProfile(vec3(0.25),0.0,0.89,0.22,1.3), // асфальт
    MaterialProfile(vec3(0.6),1.0,0.44,0.26,0.8), // рифление
    MaterialProfile(vec3(0.7),1.0,0.27,0.09,0.65), // шлифовка
    MaterialProfile(vec3(0.14),0.0,0.80,0.24,0.5), // резина
    MaterialProfile(vec3(0.6),0.0,0.68,0.15,0.72), // дерево
    MaterialProfile(vec3(0.6),0.0,0.84,0.18,0.75), // кирпич
    MaterialProfile(vec3(0.4),0.0,0.24,0.05,3.8), // влажный бетон
    MaterialProfile(vec3(0.7),1.0,0.16,0.02,0.7),
    MaterialProfile(vec3(0.7),1.0,0.40,0.02,0.7),
    MaterialProfile(vec3(0.7),1.0,0.78,0.02,0.7)
);

void materialInputs() {
    if(surface==0u || surface==6u || (surface>=8u && surface<12u)) return;
    uint detailId = material >> 8u;
    bool bare = (surface==7u || surface==1u) && detailId==1u;
    MaterialProfile profile=profiles[bare ? 7u : (surface>=12u ? surface-4u : surface-1u)];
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
    layer=1.0;
    uv=p/profile.scale;
    if(surface==2u || surface==18u) {
        layer=detailId%5u==0u && detailId>1u ? 8.0 : 0.0;
        uint turns=detailId&3u;
        if(turns>=2u) { uv=-uv; tangent=-tangent; bitangent=-bitangent; }
        if((turns&1u)!=0u) {
            uv=vec2(uv.y,-uv.x);
            vec3 t=tangent;
            tangent=bitangent;
            bitangent=-t;
        }
        uv=uv/3.6+vec2(float(detailId)*0.317,float(detailId)*0.731);
        params.w=0.36;
    } else if(bare || surface==14u || surface>=19u) {
        layer=2.0;
        params.w=0.23;
    } else if(surface>=12u) {
        layer=surface==12u ? 3.0 : (surface==13u ? 4.0 : float(surface-10u));
        params.w=0.44;
    } else {
        uv=uv*0.56;
        if(surface==1u || surface==7u) uv+=vec2(dot(world,n)*0.193,dot(world,n)*0.47);
    }
}
#else
layout(set=2,binding=3) uniform samplerCube yard;
layout(set=2,binding=4) uniform samplerCube workshop;
layout(location=12) flat in float layer;
layout(constant_id=0) const bool microNormals = true;
layout(location=8) flat in vec4 params;
layout(location=9) in vec2 uv;
layout(location=10) flat in vec3 tangent;
layout(location=11) flat in vec3 bitangent;

vec3 displayColor(vec3 c) {
    c=clamp(c,0.0,1.0);
    return mix(1.055*pow(c,vec3(1.0/2.4))-0.055,c*12.92,lessThanEqual(c,vec3(0.0031308)));
}

// Параллакс по объёму мастерской. Условие специализации убирает
// выборку локальной карты из варианта К3.011.
vec3 localReflection(vec3 old,vec3 ray,float rough,float nv, vec3 sky) {
    const vec3 lo=vec3(3.0,0.0,-29.7),hi=vec3(16.0,2.55,-22.0);
    const vec3 center=vec3(7.5,1.35,-26.5);
    vec3 edge=min(world-lo,hi-world);
    float bound=min(edge.x,edge.z);
    if(bound<=0.0 || edge.y<0.0) return old;
    float strength=float((effects>>10u)&7u)*0.25;
    float weight=smoothstep(0.0,1.2,bound)*strength;
    if(surface==18u) weight*=1.0-0.42*nv;
    else if(surface==21u) weight*=0.52;
    vec3 toWall=mix(world-lo,hi-world,greaterThanEqual(ray,vec3(0)));
    vec3 distance=toWall/max(abs(ray),vec3(0.00001));
    float t=min(distance.x,min(distance.y,distance.z));
    vec3 corrected=world+ray*t-center;
    float lod=rough*rough*5.0;
    vec4 probe=textureLod(workshop,corrected,lod);
    // Смешивание уже вычисленного неба и статической геометрии.
    vec3 local=probe.rgb+sky*probe.a;
    return mix(old,local,weight);
}

// Сетка мастерской. R и G задают долю закрытого неба на высотах 0 и 1,6 м.
layout(set=2,binding=5) uniform sampler2DArray indirectGrid;

vec3 reflectedLight(vec3 ambient, vec3 albedo, float metal, vec3 normal) {
    if (world.x < 0.0 || world.x >= 16.0 || world.z < -32.0 ||
        world.z >= -16.0 || world.y >= 2.55) return ambient;
    vec2 uvGrid = (world.xz - vec2(0.0, -32.0)) * (1.0 / 16.0);
    vec2 cover = textureLod(indirectGrid, vec3(uvGrid, 0.0), 0.0).rg;
    float blocked = mix(cover.x, cover.y, clamp(world.y / 1.6, 0.0, 1.0));
    blocked *= 1.0 - smoothstep(2.35, 2.55, world.y);
    float strength = float((effects >> 13u) & 7u) * 0.25;
    // Часть неба заменяем мягким светом от бетона и стены. Сохраняем
    // нулевую диффузную составляющую у металла и не прибавляем второе GGX.
    float floorLight = 0.5 - 0.5 * normal.y;
    vec3 fill = mix(vec3(0.095, 0.091, 0.084), vec3(0.55, 0.48, 0.39), floorLight);
    vec3 bounce = albedo * (1.0 - metal) * fill * ambientStrength();
    return ambient + (bounce - ambient * 0.24) * (blocked * strength);
}

layout(set=2,binding=6,std140) uniform FootContact {
    vec4 sole[2];
    vec4 frame[2];
} feet;

float contactOcclusion(vec3 normal) {
    float contact = 0.0;
    if (world.y < 0.25 && world.x > 0.0 && world.x < 16.0 &&
        world.z > -32.0 && world.z < -16.0) {
        vec2 uvGrid = (world.xz - vec2(0.0, -32.0)) * (1.0 / 16.0);
        contact = textureLod(indirectGrid, vec3(uvGrid, 0.0), 0.0).b;
        contact *= 1.0 - smoothstep(0.025, 0.25, world.y);
    }
    if (normal.y > 0.45 && distance(world.xz, view.focus) < 0.65) {
        for (int i = 0; i < 2; ++i) {
            vec2 forward = feet.frame[i].xy;
            vec2 right = vec2(forward.y, -forward.x);
            vec4 shoe = feet.sole[i];
            vec2 delta = world.xz - shoe.xy;
            float height = shoe.z + dot(feet.frame[i].zw, delta);
            float support = 1.0 - smoothstep(0.025, 0.065, abs(world.y - height));
            vec2 local = abs(vec2(dot(delta, right), dot(delta, forward)));
            vec2 outside = max(local - vec2(0.095, 0.18), vec2(0.0));
            float sole = 1.0 - smoothstep(0.0, 0.135, length(outside));
            contact = max(contact, sole * support * shoe.w);
        }
    }
    return contact * (float((effects >> 16u) & 7u) * 0.25);
}

#include "rt_lighting.glsl"

// Ортонормированный базис сохраняет метрический масштаб на склоне.
vec3 shadeMaterial(vec3 paint, vec3 normal, vec3 toEye, float visible, float fog, vec3 haze) {
    vec3 n=normal;
    vec4 detail=texture(surfaces,vec3(uv,layer))*2.0-1.0;
    float metal=params.x;
    vec3 albedo=paint;
    if((effects&1u)!=0u) {
        float worn=clamp((-detail.a-0.40)*2.1,0.0,1.0);
        albedo=clamp(paint*(1.0+params.w*detail.a),0.0,1.0);
        if((surface==1u || surface==7u) && metal==0.0) {
                float chip=smoothstep(0.35,0.8,-detail.a);
                albedo=mix(albedo,vec3(0.31,0.37,0.43),chip);
                metal=chip;
        } else if(surface==3u) {
            albedo=mix(albedo,vec3(0.22,0.23,0.21),worn*0.44);
        }
    }
    if(surface==17u) albedo=mix(albedo,vec3(0.43,0.40,0.36),smoothstep(0.6,0.95,-detail.a));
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
    vec3 f0=mix(vec3(0.04),albedo,metal);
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
    vec3 diffuse=(1.0-fresnel)*(1.0-metal)*albedo;
    vec3 specular=fresnel*(ggx*smith);
    vec3 ambient=albedo*vec3(0.145,0.18,0.225)*(1.0-metal);
    if(daylight()) {
        float upward=clamp(0.5+0.5*n.y,0.0,1.0);
        vec3 sky=mix(vec3(0.13,0.12,0.11),vec3(0.19,0.245,0.31),upward);
        sky+=vec3(0.08,0.01,-0.05)*max(0.0,0.79-light.y);
        ambient=albedo*sky*(1.0-metal)*ambientStrength();
    }
    if ((effects & 57344u) != 0u && daylight()) {
        ambient = reflectedLight(ambient, albedo, metal, normal);
    }
    if ((effects & 458752u) != 0u) {
        // Только рассеянный свет. Износ материала применяется ниже один раз.
        ambient *= 1.0 - 0.62 * contactOcclusion(normal);
    }
    vec4 rayDiffuse=vec4(0);
    vec4 rayReflection=vec4(0);
    if((effects&267911168u)!=0u) {
        vec3 audit;
        resolveRays(normal,rayDiffuse,rayReflection,audit);
        if((effects&1610612736u)!=0u) return audit;
        ambient += (albedo*(1.0-metal))*rayDiffuse.rgb*(float((effects>>25u)&7u)*0.25);
        ambient *= 1.0-0.64*rayDiffuse.a*(float((effects>>19u)&7u)*0.25);
    }
    if((effects&8u)!=0u) {
        // Приближение отражения неба и земли по высоте отражённого луча.
        float height=2.0*nv*n.y-toEye.y;
        float sky=clamp(0.5+height/(0.38+rough),0.0,1.0);
        vec3 environment=mix(vec3(0.13,0.11,0.09),vec3(0.22,0.35,0.50),sky);
        vec3 reflectedRay=reflect(-toEye,n);
        bool hasProbe=(effects&256u)==0u && distance(light,normalize(vec3(0.65,1.0,-0.43)))<0.001;
        if(hasProbe) {
            environment=textureLod(yard,reflectedRay,rough*6.0).rgb;
        }
        vec3 ambientSky=vec3(0.44,0.61,0.74);
        if(daylight()) {
            // Сглажённое небо без солнечного диска. При другом положении
            // солнца статическая проба с исходным светом не используется.
            float beam=max(dot(reflectedRay,light),0.0);
            float glow=beam*beam*(1.0-0.65*rough);
            vec3 indirect=mix(vec3(0.54,0.67,0.76),vec3(0.10,0.27,0.58),max(height,0.0));
            indirect+=vec3(0.19,0.135,0.065)*glow;
            indirect+=vec3(0.23,0.02,-0.15)*max(0.0,0.79-light.y);
            ambientSky=indirect*ambientStrength();
            environment=mix(environment,indirect,sky*(hasProbe ? 0.48 : 1.0))*ambientStrength();
        }
        if((effects&7168u)!=0u && surface>=18u){
            environment=localReflection(environment,reflectedRay,rough,nv,ambientSky);
        }
        if((effects&29360128u)!=0u && rayReflection.a>0.00001) {
            float strength=float((effects>>22u)&7u)*0.25;
            environment=mix(environment,rayReflection.rgb/rayReflection.a,rayReflection.a*strength);
        }
        float edge=1.0-nv;
        float edge2=edge*edge;
        vec3 reflected=f0+(1.0-f0)*(edge2*edge2*edge);
        ambient+=environment*reflected*(1.0-0.65*rough);
    } else {
        ambient+=f0*vec3(0.19,0.22,0.25)*(daylight() ? ambientStrength() : 1.0);
    }
    if((effects&4u)!=0u) ambient*=1.0-0.42*max(-detail.a,0.0);
    vec3 direct=(diffuse+specular)*vec3(0.85,0.77,0.65)*nl*visible;
    if((effects&32u)!=0u) {
        vec3 base=albedo*(1.0-metal);
        direct=(base+fresnel*(ggx*smith-base))*vec3(0.85,0.77,0.65)*(nl*visible);
    }
    vec3 result=ambient+direct;
    // Плавное ограничение бликов, одинаковое для всех материалов.
    vec3 excess=max(result-0.72,vec3(0));
    result=min(result,vec3(0.72))+0.28*excess/(0.28+excess);
    return displayColor(mix(result,daylight() ? haze : linearColor(haze),fog));
}
#endif
