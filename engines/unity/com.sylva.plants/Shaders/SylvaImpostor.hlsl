// The hemi-octahedral impostor: a port of `fs_impostor` in crates/sylva-render/src/shader.wgsl.
// The mesh is four corners; the vertex shader places them. All sums are in Sylva's own axes, which are the object's with x mirrored.
#ifndef SYLVA_IMPOSTOR_INCLUDED
#define SYLVA_IMPOSTOR_INCLUDED

#include "SylvaLight.hlsl"
#include "SylvaWind.hlsl"

TEXTURE2D(_BaseMap);
SAMPLER(sampler_BaseMap);
TEXTURE2D(_NormalMap);  // Object-space normal, depth.
TEXTURE2D(_SurfaceMap); // Occlusion, roughness, transmission.
TEXTURE2D(_SunMap);

CBUFFER_START(UnityPerMaterial)
float4 _BaseMap_TexelSize;
float4 _Through;
float4 _Middle;
float4 _Sphere;
float4 _DepthRange;
float _Grid;
float _MaxLevel;
float _Cutoff;
float _SunRange;
float _DepthShadow;
CBUFFER_END

struct Attributes
{
    float2 corner : TEXCOORD0; // -1 or 1 each way.
    UNITY_VERTEX_INPUT_INSTANCE_ID
};

struct Varyings
{
    float4 positionCS : SV_POSITION;
    float3 plant : TEXCOORD0; // Where the pixel is, in Sylva's axes, from the centre of the sphere.
    UNITY_VERTEX_INPUT_INSTANCE_ID
    UNITY_VERTEX_OUTPUT_STEREO
};

float3 Mirror(float3 v) { return float3(-v.x, v.y, v.z); }
float3 ToWorld(float3 p) { return TransformObjectToWorld(Mirror(p + _Sphere.xyz)); }
float3 FromWorld(float3 p) { return Mirror(TransformWorldToObject(p)) - _Sphere.xyz; }
float3 DirFromWorld(float3 d) { return Mirror(TransformWorldToObjectDir(d)); }

struct Frame { float3 r, u, f; };

Frame FrameOf(float2 cell)
{
    float2 q = cell * 2.0 / (_Grid - 1.0) - 1.0;
    q.y = -q.y;
    float x = 0.5 * (q.x + q.y), z = 0.5 * (q.x - q.y);
    Frame o;
    o.f = normalize(float3(x, max(1.0 - abs(x) - abs(z), 0.0), z));
    o.r = o.f.y > 0.999 ? float3(1, 0, 0) : normalize(cross(float3(0, 1, 0), o.f));
    o.u = cross(o.f, o.r);
    return o;
}

float2 GridOf(float3 d)
{
    d.y = max(d.y, 0.0);
    float2 p = d.xz / max(abs(d.x) + d.y + abs(d.z), 1e-5);
    return saturate(float2(p.x + p.y, p.y - p.x) * 0.5 + 0.5) * (_Grid - 1.0);
}

// The three tiles around a direction, and their shares.
struct Tiles { float2 cell[3]; float share[3]; };

Tiles TilesOf(float3 d)
{
    float2 at = GridOf(d);
    float2 b = min(floor(at), _Grid - 2.0), k = at - b;
    Tiles t;
    t.cell[0] = b;
    t.cell[1] = b + (k.x > k.y ? float2(1, 0) : float2(0, 1));
    t.cell[2] = b + 1.0;
    t.share[0] = min(1.0 - k.x, 1.0 - k.y);
    t.share[1] = abs(k.x - k.y);
    t.share[2] = min(k.x, k.y);
    return t;
}

// Row 0 is the top row of the picture, which Unity counts from the bottom.
float2 TileUv(float2 cell, float2 q)
{
    q = clamp(q, 0.01, 0.99);
    return float2(cell.x + q.x, _Grid - 1.0 - cell.y + q.y) / _Grid;
}

float DepthAt(float2 uv, float level)
{
    return lerp(_DepthRange.x, _DepthRange.y, SAMPLE_TEXTURE2D_LOD(_NormalMap, sampler_BaseMap, uv, level).a);
}

struct Hit { float2 uv; float3 p; float inside; };

// Where the view ray meets the surface that a tile's depth map describes, in two steps.
Hit HitOf(float2 cell, float3 eye, float3 ray, float level)
{
    Frame o = FrameOf(cell);
    float down = dot(ray, o.f), h = 0.0;
    down = down > 0.0 ? max(down, 0.15) : min(down, -0.15);
    float2 q = 0.5;
    Hit hit = (Hit)0;
    for (int k = 0; k < 3; k++)
    {
        hit.p = eye + ray * ((h - dot(eye, o.f)) / down);
        q = float2(dot(hit.p, o.r), dot(hit.p, o.u)) / _Sphere.w * 0.5 + 0.5;
        if (k < 2)
            h = DepthAt(TileUv(cell, q), max(level, 2.0));
    }
    hit.uv = TileUv(cell, q);
    hit.inside = all(q >= 0.0) && all(q <= 1.0) ? 1.0 : 0.0;
    return hit;
}

struct Seen { float3 p, normal, albedo, surface; float4 sun; float level; };

// Blends the three views nearest the camera's. Ends pixels beside the plant.
Seen Look(Varyings i)
{
    float3 eye = FromWorld(GetCameraPositionWS());
    float3 ray = normalize(i.plant - eye);
    float foot = max(length(ddx(i.plant)), length(ddy(i.plant)));
    Seen s = (Seen)0;
    s.level = clamp(log2(max(foot * _BaseMap_TexelSize.z / _Grid / (2.0 * _Sphere.w), 1.0)), 0.0, _MaxLevel);
    Tiles t = TilesOf(normalize(eye));
    float alpha = 0.0;
    for (int k = 0; k < 3; k++)
    {
        Hit hit = HitOf(t.cell[k], eye, ray, s.level);
        float4 c = SAMPLE_TEXTURE2D_LOD(_BaseMap, sampler_BaseMap, hit.uv, s.level);
        float w = t.share[k] * c.a * hit.inside;
        alpha += w;
        s.albedo += c.rgb * w;
        s.normal += (SAMPLE_TEXTURE2D_LOD(_NormalMap, sampler_BaseMap, hit.uv, s.level).xyz * 2.0 - 1.0) * w;
        s.surface += SAMPLE_TEXTURE2D_LOD(_SurfaceMap, sampler_BaseMap, hit.uv, s.level).rgb * w;
        s.sun += (SAMPLE_TEXTURE2D_LOD(_SunMap, sampler_BaseMap, hit.uv, s.level) - 0.5) * (2.0 * _SunRange) * w;
        s.p += hit.p * w;
    }
    clip(alpha - _Cutoff);
    float k1 = 1.0 / max(alpha, 1e-4);
    s.albedo *= k1;
    s.normal *= k1;
    s.surface *= k1;
    s.sun *= k1;
    s.p *= k1;
    return s;
}

// Sun that reaches p: in the three views nearest the sun, is anything in front of it?
float DepthShadow(float3 p, float3 n, float3 l, float level)
{
    Tiles t = TilesOf(l);
    float texel = 2.0 * _Sphere.w * _Grid * _BaseMap_TexelSize.x * exp2(level);
    p += n * (1.5 * texel * (dot(n, l) >= 0.0 ? 1.0 : -1.0));
    float sum = 0.0;
    for (int k = 0; k < 3; k++)
    {
        Frame o = FrameOf(t.cell[k]);
        float2 uv = TileUv(t.cell[k], float2(dot(p, o.r), dot(p, o.u)) / _Sphere.w * 0.5 + 0.5);
        float there = SAMPLE_TEXTURE2D_LOD(_BaseMap, sampler_BaseMap, uv, level).a;
        float dark = smoothstep(1.0, 4.0, (DepthAt(uv, level) - dot(p, o.f)) / texel) * step(0.45, there);
        sum += t.share[k] * (1.0 - dark);
    }
    return sum;
}

// Where the wind takes a point of the picture. What the pixel shader looks up stays where it is at rest.
float3 Blown(float3 p)
{
    SylvaAir air;
    if (SylvaAirAt(GetObjectToWorldMatrix(), GetWorldToObjectMatrix(), _Middle, air))
        p = SylvaMoveFar(p + _Sphere.xyz, air) - _Sphere.xyz;
    return p;
}

Varyings Vert(Attributes v)
{
    Varyings o = (Varyings)0;
    UNITY_SETUP_INSTANCE_ID(v);
    UNITY_TRANSFER_INSTANCE_ID(v, o);
    UNITY_INITIALIZE_VERTEX_OUTPUT_STEREO(o);
    float3 eye = FromWorld(GetCameraPositionWS());
    float away = max(length(eye), 1e-4);
    float3 f = eye / away;
    float3 r = normalize(cross(abs(f.y) > 0.999 ? float3(0, 0, 1) : float3(0, 1, 0), f));
    // Wide enough for the outline of the sphere, which perspective makes larger.
    float wide = _Sphere.w / sqrt(max(1.0 - _Sphere.w * _Sphere.w / (away * away), 0.3));
    o.plant = (r * v.corner.x + cross(f, r) * v.corner.y) * wide;
    o.positionCS = TransformWorldToHClip(ToWorld(Blown(o.plant)));
    return o;
}

float DeviceDepth(float3 positionWS)
{
    float4 c = TransformWorldToHClip(positionWS);
#if defined(SHADER_API_GLCORE) || defined(SHADER_API_GLES3)
    return saturate(c.z / c.w * 0.5 + 0.5);
#else
    return saturate(c.z / c.w);
#endif
}

float3 NormalToWorld(float3 n)
{
    // Its length matters: take out only the object's size.
    float4x4 m = GetObjectToWorldMatrix();
    return mul((float3x3)m, Mirror(n)) / max(length(float3(m._m00, m._m10, m._m20)), 1e-6);
}

float4 FragLit(Varyings i, out float depth : SV_Depth) : SV_Target
{
    UNITY_SETUP_INSTANCE_ID(i);
    UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(i);
    Seen seen = Look(i);
    float3 positionWS = ToWorld(seen.p);
    depth = DeviceDepth(positionWS);

    // The plant shades itself by its maps. Shadows of other things are looked up on its sunny side, clear of its own.
    float3 l = DirFromWorld(_MainLightPosition.xyz);
    float3 outside = ToWorld(seen.p + l * (_Sphere.w * 1.05 - dot(seen.p, l)));
    Light sun = GetMainLight(TransformWorldToShadowCoord(outside), outside, half4(1, 1, 1, 1));

    SylvaSurface s;
    s.albedo = seen.albedo;
    s.normal = NormalToWorld(seen.normal);
    s.view = GetWorldSpaceNormalizeViewDir(positionWS);
    s.occlusion = seen.surface.r;
    s.roughness = seen.surface.g;
    s.through = seen.surface.b > 0.25 ? _Through.rgb * seen.surface.b : 0.0;
    s.sky = 1.0;
    s.sun = float4(NormalToWorld(seen.sun.xyz), seen.sun.w);
    float own = saturate(seen.sun.w + dot(seen.sun.xyz, l));
    if (_DepthShadow > 0.0)
        own = lerp(own, DepthShadow(seen.p, SafeNormalize(seen.normal), l, seen.level), _DepthShadow);
    sun.shadowAttenuation *= own;
    return float4(SylvaLit(s, positionWS, i.positionCS, sun), 1.0);
}

float4 FragDepth(Varyings i, out float depth : SV_Depth) : SV_Target
{
    UNITY_SETUP_INSTANCE_ID(i);
    UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(i);
    depth = DeviceDepth(ToWorld(Look(i).p));
    return depth;
}

float4 FragNormals(Varyings i, out float depth : SV_Depth) : SV_Target
{
    UNITY_SETUP_INSTANCE_ID(i);
    UNITY_SETUP_STEREO_EYE_INDEX_POST_VERTEX(i);
    Seen seen = Look(i);
    depth = DeviceDepth(ToWorld(seen.p));
    return float4(SafeNormalize(NormalToWorld(seen.normal)), 0.0);
}

float3 _LightDirection;
float3 _LightPosition;

struct ShadowVaryings
{
    float4 positionCS : SV_POSITION;
    float2 uv : TEXCOORD0;
};

// One quad across the light, with the baked view nearest to it.
ShadowVaryings VertShadow(Attributes v)
{
    UNITY_SETUP_INSTANCE_ID(v);
#if defined(_CASTING_PUNCTUAL_LIGHT_SHADOW)
    float3 l = normalize(FromWorld(_LightPosition));
#else
    float3 l = DirFromWorld(_LightDirection);
#endif
    float2 cell = round(GridOf(l));
    Frame o = FrameOf(cell);
    ShadowVaryings s;
    s.positionCS = ApplyShadowClamping(TransformWorldToHClip(ToWorld(Blown((o.r * v.corner.x + o.u * v.corner.y) * _Sphere.w))));
    s.uv = TileUv(cell, v.corner * 0.5 + 0.5);
    return s;
}

float4 FragShadow(ShadowVaryings i) : SV_Target
{
    clip(SAMPLE_TEXTURE2D(_BaseMap, sampler_BaseMap, i.uv).a - _Cutoff);
    return 0.0;
}

#endif
