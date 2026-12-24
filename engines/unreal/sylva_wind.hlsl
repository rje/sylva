// Where the wind takes a vertex: crates/sylva-render/src/wind.wgsl line for line, for a Custom node. sylva_import.py puts this text in it.
// Everything is in the plant's own space, in Sylva's axes: metres, y up. docs/05-delivery-contract.md, section 12, explains the table.
struct SylvaWind
{
    Texture2D Limbs;  // The table, 256 groups of four numbers in a row.
    float3 dir;
    float speed, delay, time, size;
    uint seed;

    float4 Row(uint k) { return Limbs.Load(int3(k & 255u, k >> 8u, 0)); }

    float Hash(uint a, uint b)
    {
        uint s = (a * 1664525u + b) * 747796405u + 2891336453u;
        uint w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
        return float(((w >> 22u) ^ w) >> 8u) / 16777216.0;
    }

    float Osc(float rate, float t, float phase) { return sin(6.2831853 * (frac(round(rate * 1024.0) / 1024.0 * t) + phase)); }

    float3 Turn(float3 v, float3 w)
    {
        float3 h = 0.5 * w * (1.0 + dot(w, w) / 12.0), c = cross(h, v);
        return v + 2.0 / (1.0 + dot(h, h)) * (c + cross(h, c));
    }

    float LimbShare() { return smoothstep(0.06, 0.12, size); }

    float Share(float4 r1, float4 r2, float4 r3)
    {
        if (r2.w > -1.5 && r2.w < -0.5)
            return 1.0;
        float reach = length(2.0 * r1.xyz + 3.0 * r2.xyz + 4.0 * r3.xyz);
        if (r2.w < 0.0 || reach == 0.0)
            return LimbShare();
        return LimbShare() * smoothstep(0.01, 0.02, size * reach / Row(0).x);
    }

    float3 Beat(float rate, float ph, float t)
    {
        return float3(0.6 * Osc(rate, t, ph) + 0.4 * Osc(1.37 * rate, t, 2.1 * ph), Osc(0.91 * rate, t, 3.7 * ph), Osc(1.13 * rate, t, 5.3 * ph));
    }

    // Rotation vector of a limb's tip.
    float3 Sway(uint row, float4 r0, float4 r1, float4 r2, float4 r3)
    {
        bool trunk = r2.w > -1.5 && r2.w < -0.5;
        float3 axis = normalize(2.0 * r1.xyz + 3.0 * r2.xyz + 4.0 * r3.xyz + float3(0.0, 1e-6, 0.0));
        float lean = 6.0 * r0.w * speed * speed / (1.0 + speed / 5.0);
        float t = time - delay, own = Hash(seed, 0u);
        float gust = 0.5 + 0.3 * Osc(0.084, t, own) + 0.2 * Osc(0.202, t, 2.0 * own + 0.27);
        float3 b = Beat(r1.w, Hash(seed, row + 1u), time);
        if (r2.w < -1.5)
            b = lerp(Beat(Row(4u).w, own, time), b, smoothstep(0.25, 0.5, size));
        float3 side = float3(-dir.z, 0.0, dir.x);
        float3 push = dir * (0.4 + 0.6 * gust + 0.5 * gust * b.x) + side * (0.35 * gust * b.y) + float3(0.0, 0.35 * gust * b.z, 0.0);
        float3 v = cross(axis, push) * lean;
        float most = trunk ? 0.12 : 0.30;
        return v / sqrt(1.0 + dot(v, v) / (most * most)) * Share(r1, r2, r3);
    }

    float FarShare(float height01)
    {
        float x = clamp(height01 * 8.0 - 0.5, 0.0, 7.0);
        uint k = min(uint(x), 6u);
        float lo = Row(1u + k / 4u)[k % 4u], hi = Row(1u + (k + 1u) / 4u)[(k + 1u) % 4u];
        return lerp(lo, hi, x - float(k)) * smoothstep(0.0, 0.06, height01);
    }

    float3 Move(float3 p, uint first, float g, float twigShare, float leaf, float3 across, uint way)
    {
        float4 head = Row(0u);
        float height01 = p.y / head.x, gale = clamp(speed / 9.0, 0.0, 1.0);

        // Leaf: across its blade. Never more than 0.4 px once the plant is small.
        float full = leaf * head.y * gale, beat = Hash(first * 4096u + uint(g * 4095.0), way);
        float stroke = lerp(min(full, 0.4 * head.x / (1080.0 * max(size, 0.01))), full, smoothstep(0.5, 0.75, size));
        p += across * (stroke * Osc(3.0 + 3.0 * beat, time, beat + Hash(seed, 77u)));

        // Twig: turns about the point of the limb that carries it.
        float twig = twigShare * head.z * gale * smoothstep(0.5, 0.75, size);
        if (twig > 0.0)
        {
            uint at = 3u + 4u * first;
            float3 c = Row(at).xyz + g * (2.0 * Row(at + 1u).xyz + g * (3.0 * Row(at + 2u).xyz + g * 4.0 * Row(at + 3u).xyz));
            uint id = first * 4096u + uint(g * 4095.0);
            float a = Osc(1.6 + 0.8 * Hash(id, 1u), time, Hash(id, seed)), b = Osc(1.3 + 0.8 * Hash(id, 2u), time, Hash(id, seed + 1u));
            p = c + Turn(p - c, twig * 0.4 * float3(a * dir.z, 0.5 * (a + b), b - a * dir.x));
        }

        // Limb, then what carries the limb, then the trunk.
        float near = LimbShare();
        int row = int(first);
        for (int i = 0; i < 4 && row >= 0; i++)
        {
            uint at = 3u + 4u * uint(row);
            float4 r0 = Row(at), r1 = Row(at + 1u), r2 = Row(at + 2u), r3 = Row(at + 3u);
            if (near < 1.0 && r2.w == -1.0)
                g = lerp(FarShare(height01), g, near);
            float3 q = r0.xyz + g * (r1.xyz + g * (r2.xyz + g * r3.xyz));
            p = q + Turn(p - q, g * Sway(uint(row), r0, r1, r2, r3));
            g = r3.w;
            row = int(round(r2.w));
        }
        return p;
    }
};
