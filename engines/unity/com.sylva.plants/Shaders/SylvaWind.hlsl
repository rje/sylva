// Where the wind takes a vertex: crates/sylva-render/src/wind.wgsl line for line. Change both or neither.
// The sums are in the plant's own space and in Sylva's axes, which are Unity's with x mirrored: metres, y up.
// docs/05-delivery-contract.md, section 12, explains the table.
#ifndef SYLVA_WIND_INCLUDED
#define SYLVA_WIND_INCLUDED

TEXTURE2D(_SylvaRows); // The table, 256 groups of four numbers in a row.

// Set by SylvaWind.cs before each camera.
float4 _SylvaWind;     // Where to, in the world; metres per second.
float4 _SylvaWindView; // The camera, and the share of its height that a metre fills from a metre away. Below 0: from any distance.
float _SylvaWindTime;  // Seconds, wrapped at 1024.

struct SylvaAir
{
    float3 dir;
    float speed, delay, time, size;
    uint seed;
};

struct SylvaPoint { float3 pos, normal, tangent; };

float3 SylvaMirror(float3 v) { return float3(-v.x, v.y, v.z); }

float4 SylvaRow(uint k) { return LOAD_TEXTURE2D_LOD(_SylvaRows, int2(k & 255u, k >> 8u), 0); }

float SylvaHash(uint a, uint b)
{
    uint s = (a * 1664525u + b) * 747796405u + 2891336453u;
    uint w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return float(((w >> 22u) ^ w) >> 8u) / 16777216.0;
}

// A sine whose rate is a whole number of turns per 1024 s, so wrapping the clock does not show.
float SylvaOsc(float rate, float t, float phase) { return sin(6.2831853 * (frac(round(rate * 1024.0) / 1024.0 * t) + phase)); }

float3 SylvaTurn(float3 v, float3 w)
{
    float3 h = 0.5 * w * (1.0 + dot(w, w) / 12.0), c = cross(h, v);
    return v + 2.0 / (1.0 + dot(h, h)) * (c + cross(h, c));
}

float SylvaLimbShare(float size) { return smoothstep(0.06, 0.12, size); }

float SylvaShare(float4 r1, float4 r2, float4 r3, float size)
{
    if (r2.w > -1.5 && r2.w < -0.5)
        return 1.0;
    float reach = length(2.0 * r1.xyz + 3.0 * r2.xyz + 4.0 * r3.xyz);
    if (r2.w < 0.0 || reach == 0.0)
        return SylvaLimbShare(size);
    return SylvaLimbShare(size) * smoothstep(0.01, 0.02, size * reach / SylvaRow(0u).x);
}

float3 SylvaBeat(float rate, float ph, float t)
{
    return float3(0.6 * SylvaOsc(rate, t, ph) + 0.4 * SylvaOsc(1.37 * rate, t, 2.1 * ph), SylvaOsc(0.91 * rate, t, 3.7 * ph), SylvaOsc(1.13 * rate, t, 5.3 * ph));
}

// Turns a point about its limb. Returns the limb that carries this one and the place on it.
SylvaPoint SylvaCarry(SylvaPoint p, uint row, float g, SylvaAir w, out float2 next)
{
    uint at = 3u + 4u * row;
    float4 r0 = SylvaRow(at), r1 = SylvaRow(at + 1u), r2 = SylvaRow(at + 2u), r3 = SylvaRow(at + 3u);
    next = float2(r2.w, r3.w);

    // Rotation vector of the limb's tip.
    bool trunk = r2.w > -1.5 && r2.w < -0.5;
    float3 axis = normalize(2.0 * r1.xyz + 3.0 * r2.xyz + 4.0 * r3.xyz + float3(0.0, 1e-6, 0.0));
    float lean = 6.0 * r0.w * w.speed * w.speed / (1.0 + w.speed / 5.0);
    float t = w.time - w.delay, own = SylvaHash(w.seed, 0u);
    float gust = 0.5 + 0.3 * SylvaOsc(0.084, t, own) + 0.2 * SylvaOsc(0.202, t, 2.0 * own + 0.27);
    float3 b = SylvaBeat(r1.w, SylvaHash(w.seed, row + 1u), w.time);
    if (r2.w < -1.5)
        b = lerp(SylvaBeat(SylvaRow(4u).w, own, w.time), b, smoothstep(0.25, 0.5, w.size));
    float3 side = float3(-w.dir.z, 0.0, w.dir.x);
    float3 push = w.dir * (0.4 + 0.6 * gust + 0.5 * gust * b.x) + side * (0.35 * gust * b.y) + float3(0.0, 0.35 * gust * b.z, 0.0);
    float3 v = cross(axis, push) * lean;
    float most = trunk ? 0.12 : 0.30;
    float3 turn = g * v / sqrt(1.0 + dot(v, v) / (most * most)) * SylvaShare(r1, r2, r3, w.size);

    float3 q = r0.xyz + g * (r1.xyz + g * (r2.xyz + g * r3.xyz));
    p.pos = q + SylvaTurn(p.pos - q, turn);
    p.normal = SylvaTurn(p.normal, turn);
    p.tangent = SylvaTurn(p.tangent, turn);
    return p;
}

// Where on the trunk hangs what is seen at this height, on average.
float SylvaFarShare(float height01)
{
    float x = clamp(height01 * 8.0 - 0.5, 0.0, 7.0);
    uint k = min(uint(x), 6u);
    float lo = SylvaRow(1u + k / 4u)[k % 4u], hi = SylvaRow(1u + (k + 1u) / 4u)[(k + 1u) % 4u];
    return lerp(lo, hi, x - float(k)) * smoothstep(0.0, 0.06, height01);
}

float3 SylvaAcross(uint bits)
{
    float2 q = float2((bits >> 3u) & 7u, bits & 7u) * (2.0 / 7.0) - 1.0, p = float2(q.x + q.y, q.x - q.y) * 0.5;
    return normalize(float3(p.x, 1.0 - abs(p.x) - abs(p.y), p.y));
}

SylvaPoint SylvaMove(SylvaPoint p, uint first, float g, float twigShare, float leaf, float3 across, uint way, SylvaAir w)
{
    float4 head = SylvaRow(0u);
    float height01 = p.pos.y / head.x, gale = clamp(w.speed / 9.0, 0.0, 1.0);
    uint id = first * 4096u + uint(g * 4095.0);

    // Leaf: across its blade. Never more than 0.4 px once the plant is small.
    float full = leaf * head.y * gale, beat = SylvaHash(id, way);
    float stroke = lerp(min(full, 0.4 * head.x / (1080.0 * max(w.size, 0.01))), full, smoothstep(0.5, 0.75, w.size));
    p.pos += across * (stroke * SylvaOsc(3.0 + 3.0 * beat, w.time, beat + SylvaHash(w.seed, 77u)));

    // Twig: turns about the point of the limb that carries it.
    float twig = twigShare * head.z * gale * smoothstep(0.5, 0.75, w.size);
    if (twig > 0.0)
    {
        uint at = 3u + 4u * first;
        float3 c = SylvaRow(at).xyz + g * (2.0 * SylvaRow(at + 1u).xyz + g * (3.0 * SylvaRow(at + 2u).xyz + g * 4.0 * SylvaRow(at + 3u).xyz));
        float a = SylvaOsc(1.6 + 0.8 * SylvaHash(id, 1u), w.time, SylvaHash(id, w.seed));
        float b = SylvaOsc(1.3 + 0.8 * SylvaHash(id, 2u), w.time, SylvaHash(id, w.seed + 1u));
        float3 turn = twig * 0.4 * float3(a * w.dir.z, 0.5 * (a + b), b - a * w.dir.x);
        p.pos = c + SylvaTurn(p.pos - c, turn);
        p.normal = SylvaTurn(p.normal, turn);
        p.tangent = SylvaTurn(p.tangent, turn);
    }

    // Limb, then what carries the limb, then the trunk.
    float limbs = SylvaLimbShare(w.size);
    int row = int(first);
    for (int i = 0; i < 4 && row >= 0; i++)
    {
        if (limbs < 1.0 && SylvaRow(5u + 4u * uint(row)).w == -1.0)
            g = lerp(SylvaFarShare(height01), g, limbs);
        float2 next;
        p = SylvaCarry(p, uint(row), g, w, next);
        row = int(round(next.x));
        g = next.y;
    }
    return p;
}

// The impostor.
float3 SylvaMoveFar(float3 pos, SylvaAir w)
{
    if (SylvaRow(5u).w < -1.5)
        return pos;
    SylvaPoint p;
    p.pos = pos;
    p.normal = float3(0, 1, 0);
    p.tangent = float3(1, 0, 0);
    float2 next;
    return SylvaCarry(p, 0u, SylvaFarShare(pos.y / SylvaRow(0u).x), w, next).pos;
}

// The air around a plant. `middle` is the plant's, in Sylva's axes, and its height, or 0 if it stands still.
bool SylvaAirAt(float4x4 toWorld, float4x4 toPlant, float4 middle, out SylvaAir w)
{
    w = (SylvaAir)0;
    if (middle.w <= 0.0 || _SylvaWind.w <= 0.0)
        return false;
    float3 origin = float3(toWorld._m03, toWorld._m13, toWorld._m23);
    float3 dir = SylvaMirror(mul((float3x3)toPlant, _SylvaWind.xyz));
    w.dir = normalize(float3(dir.x, 0.0, dir.z) + float3(1e-6, 0.0, 0.0));
    w.speed = _SylvaWind.w;
    // Gusts travel at 8 m/s whatever the speed is: else a change of speed would make them race through plants far from the world's origin.
    w.delay = dot(origin, _SylvaWind.xyz) / 8.0;
    w.time = _SylvaWindTime;
    float tall = middle.w * length(float3(toWorld._m01, toWorld._m11, toWorld._m21));
    float away = distance(_SylvaWindView.xyz, mul(toWorld, float4(SylvaMirror(middle.xyz), 1.0)).xyz);
    w.size = _SylvaWindView.w < 0.0 ? -_SylvaWindView.w * tall : _SylvaWindView.w * tall / max(away, 0.001);
    int3 spot = int3(round(origin * 4.0));
    w.seed = 1u + (asuint(spot.x) * 73856093u ^ asuint(spot.y) * 19349663u ^ asuint(spot.z) * 83492791u);
    return true;
}

#endif
