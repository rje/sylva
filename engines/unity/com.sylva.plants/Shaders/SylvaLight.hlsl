// The light on a Sylva plant: the same sums as `shade` in crates/sylva-render/src/shader.wgsl, for all of URP's lights.
// The sky is the scene's ambient light. Its reflection comes from there too and not from reflection probes, as in Sylva.
#ifndef SYLVA_LIGHT_INCLUDED
#define SYLVA_LIGHT_INCLUDED

#include "Packages/com.unity.render-pipelines.universal/ShaderLibrary/Core.hlsl"
#include "Packages/com.unity.render-pipelines.universal/ShaderLibrary/Lighting.hlsl"

struct SylvaSurface
{
    float3 albedo;
    float3 normal;  // Its length says how far the surfaces under this pixel agree. Do not normalise it.
    float3 view;
    float occlusion;
    float roughness;
    float3 through; // Light passed, as a multiple of albedo. Zero except for leaves.
    float2 sky;     // Share of the open sky that reaches this side and the other one.
    float4 sun;     // Share of an additional light that arrives from direction d: saturate(w + dot(xyz, d)). (0, 0, 0, 1) for all of it.
};

// Mean of max(n.l, 0) over surfaces whose directions average to n.
float SylvaMeanSun(float3 n, float3 l)
{
    float size = length(n), c = min(size, 1.0);
    float x = dot(n, l) / max(size, 1e-4);
    float hemi = 0.25 * (1.0 + x);
    return c > 0.5 ? lerp(hemi, max(x, 0.0), 2.0 * c - 1.0) : lerp(0.25, hemi, 2.0 * c);
}

float3 SylvaSky(float3 n)
{
    return max(SampleSH(n), 0.0);
}

struct SylvaGloss { float3 dir; float agree, nv, a2, skin; };

SylvaGloss SylvaGlossOf(SylvaSurface s)
{
    SylvaGloss g;
    float size = length(s.normal);
    g.agree = min(size, 1.0);
    g.dir = s.normal / max(size, 1e-4);
    g.nv = lerp(0.5, max(abs(dot(g.dir, s.view)), 1e-3), g.agree);
    // Surfaces that disagree spread a sharp highlight into a wide, faint one (Toksvig).
    g.a2 = min(pow(max(s.roughness, 0.05), 4.0) + 2.0 * (1.0 - g.agree) / max(g.agree, 0.05), 1.0);
    // Share of the sky that is reflected (Karis, "Physically Based Shading on Mobile").
    float4 r = s.roughness * float4(-1.0, -0.0275, -0.572, 0.022) + float4(1.0, 0.0425, 1.04, -0.04);
    float a004 = min(r.x * r.x, exp2(-9.28 * g.nv)) * r.x + r.y;
    g.skin = 0.04 * (-1.04 * a004 + r.z) + 1.04 * a004 + r.w;
    return g;
}

float3 SylvaOneLight(SylvaSurface s, SylvaGloss g, float3 l, float3 light)
{
    float3 h = SafeNormalize(l + s.view);
    float nl = max(dot(g.dir, l), 0.0), nh = max(dot(g.dir, h), 0.0);
    float lobe = nh * nh * (g.a2 - 1.0) + 1.0;
    float vis = 0.5 / max(nl * sqrt(g.nv * g.nv * (1.0 - g.a2) + g.a2) + g.nv * sqrt(nl * nl * (1.0 - g.a2) + g.a2), 1e-4);
    float fresnel = 0.04 + 0.96 * pow(1.0 - max(dot(s.view, h), 0.0), 5.0);
    float glint = g.a2 / (lobe * lobe) * vis * fresnel * nl;
    float3 matte = s.albedo * ((1.0 - g.skin) * SylvaMeanSun(s.normal, l) + s.through * SylvaMeanSun(-s.normal, l));
    return light * (matte + glint);
}

float3 SylvaMoreLight(SylvaSurface s, SylvaGloss g, Light light)
{
    float arrives = light.distanceAttenuation * light.shadowAttenuation * saturate(s.sun.w + dot(s.sun.xyz, light.direction));
    return SylvaOneLight(s, g, light.direction, light.color * arrives);
}

// The shadow on mainLight is the whole of it: `sun` is not applied to that one.
float3 SylvaLit(SylvaSurface s, float3 positionWS, float4 positionCS, Light mainLight)
{
    SylvaGloss g = SylvaGlossOf(s);
    float open = s.occlusion * s.sky.x;
    float3 mirrored = reflect(-s.view, g.dir) * (lerp(1.5, 1.0, s.roughness) * g.agree);
    float3 lit = s.albedo * ((1.0 - g.skin) * open * SylvaSky(s.normal) + s.through * (s.occlusion * s.sky.y) * SylvaSky(-s.normal));
    lit += SylvaSky(mirrored) * g.skin * open;
    lit += SylvaOneLight(s, g, mainLight.direction, mainLight.color * (mainLight.distanceAttenuation * mainLight.shadowAttenuation));

#if defined(_ADDITIONAL_LIGHTS)
    // The loop macros read these names.
    InputData inputData = (InputData)0;
    inputData.positionWS = positionWS;
    inputData.normalizedScreenSpaceUV = GetNormalizedScreenSpaceUV(positionCS);
    uint count = GetAdditionalLightsCount();
    #if USE_CLUSTER_LIGHT_LOOP
    for (uint k = 0; k < min(URP_FP_DIRECTIONAL_LIGHTS_COUNT, MAX_VISIBLE_LIGHTS); k++)
    {
        lit += SylvaMoreLight(s, g, GetAdditionalLight(k, positionWS, half4(1, 1, 1, 1)));
    }
    #endif
    LIGHT_LOOP_BEGIN(count)
        lit += SylvaMoreLight(s, g, GetAdditionalLight(lightIndex, positionWS, half4(1, 1, 1, 1)));
    LIGHT_LOOP_END
#endif
    float fog = InitializeInputDataFog(float4(positionWS, 1.0), 0.0);
    return MixFog(lit, fog);
}

#endif
