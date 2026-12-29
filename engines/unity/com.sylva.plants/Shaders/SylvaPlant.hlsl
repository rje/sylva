// Bark, leaves, flowers and fruit. Every pass uses this file, so that all of them move and cut out the plant alike.
#ifndef SYLVA_PLANT_INCLUDED
#define SYLVA_PLANT_INCLUDED

#include "SylvaLight.hlsl"
#include "SylvaWind.hlsl"

TEXTURE2D(_BaseMap);
SAMPLER(sampler_BaseMap);
TEXTURE2D(_NormalMap);
TEXTURE2D(_SurfaceMap); // Occlusion, roughness, transmission.

CBUFFER_START(UnityPerMaterial)
float4 _Through;
float4 _Middle;
float _Cutoff;
CBUFFER_END

// Open sky around a placed part, set by SylvaPlant.cs: xyz more of it in that direction, w on average, less 1 so that
// an object without it, which reads zeros, stands under an open sky. The part's own shade is less 1 for the same reason.
// What carries the part in the wind: its limb plus 1, the place on the limb, the twig's share at its foot and what its far end adds.
#if defined(UNITY_INSTANCING_ENABLED)
UNITY_INSTANCING_BUFFER_START(SylvaPart)
    UNITY_DEFINE_INSTANCED_PROP(float4, _SylvaPartSky)
    UNITY_DEFINE_INSTANCED_PROP(float4, _SylvaPartTint)
    UNITY_DEFINE_INSTANCED_PROP(float4, _SylvaPartWind)
UNITY_INSTANCING_BUFFER_END(SylvaPart)
#define SYLVA_PART_SKY UNITY_ACCESS_INSTANCED_PROP(SylvaPart, _SylvaPartSky)
#define SYLVA_PART_TINT UNITY_ACCESS_INSTANCED_PROP(SylvaPart, _SylvaPartTint)
#define SYLVA_PART_WIND UNITY_ACCESS_INSTANCED_PROP(SylvaPart, _SylvaPartWind)
float4x4 _SylvaPlantToWorld; // Of the plant that the parts belong to.
float4x4 _SylvaWorldToPlant;
#else
#define SYLVA_PART_SKY float4(0, 0, 0, 0)
#define SYLVA_PART_TINT float4(0, 0, 0, 0)
#endif

struct Attributes
{
    float4 positionOS : POSITION;
    float3 normalOS : NORMAL;
    float4 tangentOS : TANGENT;
    float4 color : COLOR;
    float2 uv : TEXCOORD0;
    float2 sky : TEXCOORD1; // Share of the open sky that reaches the front and the back.
    float2 carry : TEXCOORD2; // Limb / 65535, the place on it.
    float2 fine : TEXCOORD3; // Share of the twig's turn; which way the leaf flutters and how far.
    UNITY_VERTEX_INPUT_INSTANCE_ID
};

struct Varyings
{
    float4 positionCS : SV_POSITION;
    float3 positionWS : TEXCOORD0;
    float3 normalWS : TEXCOORD1;
    float4 tangentWS : TEXCOORD2;
    float4 uvAndSky : TEXCOORD3;
    float3 color : TEXCOORD4;
    UNITY_VERTEX_INPUT_INSTANCE_ID
    UNITY_VERTEX_OUTPUT_STEREO
};

// Moves a vertex, given in the world at rest, to where the wind takes it.
void Blow(Attributes v, inout float3 pos, inout float3 normal, inout float3 tangent)
{
    float4x4 toWorld = GetObjectToWorldMatrix(), toPlant = GetWorldToObjectMatrix();
    float4 part = 0.0;
#if defined(UNITY_INSTANCING_ENABLED)
    part = SYLVA_PART_WIND;
    if (part.x > 0.0)
    {
        toWorld = _SylvaPlantToWorld;
        toPlant = _SylvaWorldToPlant;
    }
#endif
    SylvaAir air;
    if (!SylvaAirAt(toWorld, toPlant, _Middle, air))
        return;
    uint bits = uint(round(v.fine.y * 65535.0)), row = uint(round(v.carry.x * 65535.0));
    float g = v.carry.y, twig = v.fine.x, leaf = float(bits & 1023u) / 1023.0;
    float3 across = SylvaAcross(bits >> 10u);
    if (part.x > 0.0)
    {
        // A placed part: its vertices know their place on the part, the part knows its place on the plant.
        row = uint(round(part.x)) - 1u;
        g = min(part.y + g, 1.0);
        twig = saturate(part.z + part.w * twig);
        float4x4 m = mul(toPlant, GetObjectToWorldMatrix());
        float3 wide = float3(length(m._m00_m10_m20), length(m._m01_m11_m21), length(m._m02_m12_m22));
        leaf = min(leaf * max(wide.x, max(wide.y, wide.z)), 1.0);
        across = normalize(SylvaMirror(mul((float3x3)m, SylvaMirror(across))));
    }
    SylvaPoint p;
    p.pos = SylvaMirror(mul(toPlant, float4(pos, 1.0)).xyz);
    p.normal = SylvaMirror(mul((float3x3)toPlant, normal));
    p.tangent = SylvaMirror(mul((float3x3)toPlant, tangent));
    p = SylvaMove(p, row, g, twig, leaf, across, bits >> 10u, air);
    pos = mul(toWorld, float4(SylvaMirror(p.pos), 1.0)).xyz;
    normal = SafeNormalize(mul((float3x3)toWorld, SylvaMirror(p.normal)));
    tangent = SafeNormalize(mul((float3x3)toWorld, SylvaMirror(p.tangent)));
}

Varyings Vert(Attributes v)
{
    Varyings o = (Varyings)0;
    UNITY_SETUP_INSTANCE_ID(v);
    UNITY_TRANSFER_INSTANCE_ID(v, o);
    UNITY_INITIALIZE_VERTEX_OUTPUT_STEREO(o);

    o.positionWS = TransformObjectToWorld(v.positionOS.xyz);
    o.normalWS = TransformObjectToWorldNormal(v.normalOS);
    o.tangentWS = float4(TransformObjectToWorldDir(v.tangentOS.xyz), v.tangentOS.w * GetOddNegativeScale());
    Blow(v, o.positionWS, o.normalWS, o.tangentWS.xyz);
    o.positionCS = TransformWorldToHClip(o.positionWS);
    o.uvAndSky = float4(v.uv, v.sky);
    o.color = v.color.rgb;
    return o;
}

float4 BaseOf(Varyings i)
{
    float4 base = SAMPLE_TEXTURE2D(_BaseMap, sampler_BaseMap, i.uvAndSky.xy);
#if defined(_ALPHATEST_ON)
    clip(base.a - _Cutoff);
#endif
    return base;
}

float4 FragLit(Varyings i, FRONT_FACE_TYPE face : FRONT_FACE_SEMANTIC) : SV_Target
{
    UNITY_SETUP_INSTANCE_ID(i);
    UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(i);
    float side = IS_FRONT_VFACE(face, 1.0, -1.0);
    float3 base = BaseOf(i).rgb;
    float3 surface = SAMPLE_TEXTURE2D(_SurfaceMap, sampler_BaseMap, i.uvAndSky.xy).rgb;
    float3 bump = SAMPLE_TEXTURE2D(_NormalMap, sampler_BaseMap, i.uvAndSky.xy).xyz * 2.0 - 1.0;

    float3 n = normalize(i.normalWS);
    float3 b = cross(n, i.tangentWS.xyz) * i.tangentWS.w;
    float3 bumped = SafeNormalize(i.tangentWS.xyz * bump.x + b * bump.y + n * bump.z) * min(length(bump), 1.0);

    float2 own = side > 0.0 ? i.uvAndSky.zw : i.uvAndSky.wz;
    float4 part = SYLVA_PART_SKY;
    float toward = dot(part.xyz, n * side);
    float2 around = max(float2(1.0 + part.w + toward, 1.0 + part.w - toward), 0.0);

    SylvaSurface s;
    s.albedo = base * i.color * (1.0 + SYLVA_PART_TINT.rgb);
    s.normal = bumped * side;
    s.view = GetWorldSpaceNormalizeViewDir(i.positionWS);
    s.occlusion = surface.r;
    s.roughness = surface.g;
    s.through = _Through.rgb * surface.b;
    s.sky = saturate(own * around);
    s.sun = float4(0, 0, 0, 1);
    Light sun = GetMainLight(TransformWorldToShadowCoord(i.positionWS), i.positionWS, half4(1, 1, 1, 1));
    return float4(SylvaLit(s, i.positionWS, i.positionCS, sun), 1.0);
}

float4 FragDepth(Varyings i) : SV_Target
{
    BaseOf(i);
    return i.positionCS.z;
}

float4 FragNormals(Varyings i, FRONT_FACE_TYPE face : FRONT_FACE_SEMANTIC) : SV_Target
{
    BaseOf(i);
    return float4(normalize(i.normalWS) * IS_FRONT_VFACE(face, 1.0, -1.0), 0.0);
}

float3 _LightDirection;
float3 _LightPosition;

Varyings VertShadow(Attributes v)
{
    Varyings o = Vert(v);
#if defined(_CASTING_PUNCTUAL_LIGHT_SHADOW)
    float3 l = normalize(_LightPosition - o.positionWS);
#else
    float3 l = _LightDirection;
#endif
    // URP moves casters against their normal, which turns needles thinner than a dot of the shadow map inside out and makes their shadow too wide.
    // Moved along the light, a face comes to lie equally deep and keeps its outline.
    float facing = min(abs(dot(o.normalWS, l)), 1.0);
    float3 at = o.positionWS + l * (_ShadowBias.x + _ShadowBias.y * (1.0 - facing));
    o.positionCS = ApplyShadowClamping(TransformWorldToHClip(at));
    return o;
}

#endif
