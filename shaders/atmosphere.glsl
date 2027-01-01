// Параметры передаются только основному проходу. Солнце общее для всех проходов.
bool daylight() { return view.camera.w >= 2.0; }

vec3 horizon(float toward) {
    float low=1.0-smoothstep(0.55,0.82,view.sun.y);
    return mix(vec3(0.55,0.69,0.79),vec3(0.78,0.65,0.51),low*0.68)
        +vec3(0.15,0.095,0.04)*max(0.0,toward);
}

vec3 skyLight(vec3 ray) {
    float h=max(ray.y,0.0);
    float toward=dot(ray,view.sun.xyz);
    float beam=max(toward,0.0);
    float low=1.0-smoothstep(0.55,0.82,view.sun.y);
    vec3 zenith=mix(vec3(0.085,0.275,0.60),vec3(0.11,0.235,0.42),low);
    vec3 base=mix(horizon(toward),zenith,smoothstep(0.0,0.91,h));
    float glow=beam*beam;
    glow*=glow;
    return base+vec3(0.29,0.23,0.12)*glow;
}

#ifndef SKY_LIGHT_ONLY
vec3 daylightSky(vec3 ray) {
    vec3 base=skyLight(ray);
    float mu=dot(ray,view.sun.xyz);
    float dist=length(ray-view.sun.xyz);
    float radius=max(0.0047,view.map.z);
    float softness=max(0.0001,fwidth(dist)*0.55);
    float disk=1.0-smoothstep(radius-softness,radius+softness,dist);
    float glow=0.31/(1.0+dist*dist*110.0);
    base+=vec3(1.0,0.89,0.66)*glow;
    float coverage=mod(floor(view.camera.w)-2.0,5.0);
    if(coverage>0.0) {
        vec2 plane=ray.xz/max(ray.y,0.11);
        vec2 uv=plane*vec2(0.135,0.19)+vec2(fract(view.camera.w),0.0);
#ifdef PBR
        vec2 field=texture(surfaces,vec3(uv,9.0)).rg;
        float value=0.78*field.r+0.22*field.g;
#else
        float value=0.5+0.16*sin(uv.x*25.13+sin(uv.y*18.85))+0.12*sin(uv.y*31.416+uv.x*12.566);
#endif
        float edge=0.77-coverage*0.077;
        float density=smoothstep(edge-0.085,edge+0.105,value)*smoothstep(0.08,0.32,ray.y);
        vec3 cloud=mix(vec3(0.53,0.62,0.71),vec3(0.96,0.96,0.92),smoothstep(edge,edge+0.24,value));
        base=mix(base,cloud+vec3(0.08,0.07,0.05)*max(0.0,mu),density*0.83);
        disk*=1.0-0.72*density;
    }
    return mix(base,vec3(1.0,0.97,0.88),disk);
}

// Перенос в линейном свете. Ближние цели сохраняют полный локальный контраст.
float airAmount(float distanceToEye) {
    float density=mod(floor((view.camera.w-2.0)*0.2),5.0)*0.25;
    return density*0.60*smoothstep(14.0,66.0,distanceToEye);
}

#endif

float ambientStrength() {return 0.5+0.25*floor((view.camera.w-2.0)*0.04);}
