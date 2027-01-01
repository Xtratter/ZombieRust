vec3 linearColor(vec3 c) {
    c=clamp(c,0.0,1.0);
    return mix(pow((c+0.055)/1.055,vec3(2.4)),c/12.92,lessThanEqual(c,vec3(0.04045)));
}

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

uint materialProfileIndex(uint id, bool bare) {
    return bare ? 7u : (id>=12u ? id-4u : id-1u);
}
