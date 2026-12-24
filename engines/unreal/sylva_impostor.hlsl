// The far stand-in of docs/05-delivery-contract.md, section 10, as two Custom nodes: sylva_import.py puts this text in both.
// All sums are in Sylva's own axes, y up, with the captured sphere at the origin and its radius as the unit. Unreal's local space is the same,
// times 100 and with y and z swapped: the component that carries the mesh stands at the sphere's centre and has its size.
struct SylvaImpostor
{
    float3 In(float3 local) { return local.xzy * 0.01; }
    float3 Out(float3 p) { return p.xzy * 100.0; }

    void Frame(float2 cell, out float3 right, out float3 up, out float3 f)
    {
        float2 q = float2(cell.x, 7.0 - cell.y) * 2.0 / 7.0 - 1.0;
        float x = 0.5 * (q.x + q.y), z = 0.5 * (q.x - q.y);
        f = normalize(float3(x, max(1.0 - abs(x) - abs(z), 0.0), z));
        right = f.y > 0.999 ? float3(1, 0, 0) : normalize(cross(float3(0, 1, 0), f));
        up = cross(f, right);
    }

    float2 Grid(float3 d)
    {
        d.y = max(d.y, 0.0);
        float2 p = d.xz / max(abs(d.x) + d.y + abs(d.z), 1e-5);
        return saturate(float2(p.x + p.y, p.y - p.x) * 0.5 + 0.5) * 7.0;
    }

    // The three pictures around a direction. Their shares: x, y, z.
    float3 Tiles(float3 d, out float2 cell[3])
    {
        float2 at = Grid(d), b = min(floor(at), 6.0), e = at - b;
        cell[0] = b;
        cell[1] = b + (e.x > e.y ? float2(1, 0) : float2(0, 1));
        cell[2] = b + 1.0;
        return float3(min(1.0 - e.x, 1.0 - e.y), abs(e.x - e.y), min(e.x, e.y));
    }

    float2 Uv(float2 cell, float2 q)
    {
        q = clamp(q, 0.01, 0.99);
        return float2(cell.x + q.x, cell.y + 1.0 - q.y) / 8.0;
    }

    float Height(Texture2D depth, SamplerState s, float2 uv, float level) { return 2.0 * depth.SampleLevel(s, uv, level).r - 1.0; }

    // Where the corner of the quad goes, in local centimetres. Drawn from the eye it stands in front of the plant, so that the pixel
    // can move back to the depth it shows; its outline is that of the quad through the centre.
    float3 Corner(float2 corner, float3 eyeLocal, float3 sun)
    {
        float3 right, up, f;
#if SHADOW_DEPTH_SHADER
        if (dot(sun, sun) > 0.5)
        {
            Frame(round(Grid(sun)), right, up, f);
            return Out(right * corner.x + up * corner.y);
        }
#endif
        float3 eye = In(eyeLocal);
        float away = max(length(eye), 1e-3);
        f = eye / away;
        right = normalize(cross(abs(f.y) > 0.999 ? float3(0, 0, 1) : float3(0, 1, 0), f));
        up = cross(f, right);
        float3 p = (right * corner.x + up * corner.y) / sqrt(max(1.0 - 1.0 / (away * away), 0.3));
        return Out(lerp(eye, p, max(away - 1.0, 0.1 * away) / away));
    }

    // Share of the sun that reaches p past what the three pictures nearest the sun show in front of it.
    float Shadow(Texture2D colour, Texture2D depth, SamplerState s, float3 p, float3 n, float3 sun, float level, float width)
    {
        float2 cell[3];
        float3 share = Tiles(sun, cell);
        float texel = 16.0 / width * exp2(level), sum = 0.0;
        p += n * (1.5 * texel * (dot(n, sun) >= 0.0 ? 1.0 : -1.0));
        for (int k = 0; k < 3; k++)
        {
            float3 right, up, f;
            Frame(cell[k], right, up, f);
            float2 uv = Uv(cell[k], float2(dot(p, right), dot(p, up)) * 0.5 + 0.5);
            float dark = smoothstep(1.0, 4.0, (Height(depth, s, uv, level) - dot(p, f)) / texel) * step(0.45, colour.SampleLevel(s, uv, level).a);
            sum += share[k] * (1.0 - dark);
        }
        return sum;
    }

    // Blends the three pictures nearest to the view. Returns coverage; `back` is how far the surface lies behind the quad, as a share of the
    // pixel's distance.
    float Look(Texture2D colour, Texture2D normals, Texture2D depth, Texture2D orm, Texture2D sss, Texture2D sunlight, SamplerState s,
               float3 local, float3 eyeLocal, float3 sun, float pixel, float cutoff, float maxLevel, float sunRange, float depthShadow,
               out float3 albedo, out float3 normal, out float3 surface, out float back)
    {
        float3 at = In(local), eye = In(eyeLocal);
        float width, height;
        colour.GetDimensions(width, height);
        albedo = surface = 0.0;
        normal = float3(0, 0, 1);
        back = 0.0;
#if SHADOW_DEPTH_SHADER
        if (dot(sun, sun) > 0.5)
        {
            float2 cell = round(Grid(sun));
            float3 right, up, f;
            Frame(cell, right, up, f);
            return colour.SampleLevel(s, Uv(cell, float2(dot(at, right), dot(at, up)) * 0.5 + 0.5), 1.0).a;
        }
#endif
        float far = length(at - eye), alpha = 0.0;
        float3 ray = (at - eye) / max(far, 1e-4), n = 0.0, p = 0.0;
        float4 arrives = 0.0;
        // `pixel`: how much a pixel spans at a distance of 1.
        float level = clamp(log2(max(pixel * length(eye) * width / 16.0, 1.0)), 0.0, maxLevel);
        float2 cell[3];
        float3 share = Tiles(normalize(eye), cell);
        for (int k = 0; k < 3; k++)
        {
            float3 right, up, f, hit = 0.0;
            Frame(cell[k], right, up, f);
            float down = dot(ray, f), h = 0.0;
            down = down > 0.0 ? max(down, 0.15) : min(down, -0.15);
            float2 q = 0.5;
            for (int pass = 0; pass < 3; pass++)
            {
                hit = eye + ray * ((h - dot(eye, f)) / down);
                q = float2(dot(hit, right), dot(hit, up)) * 0.5 + 0.5;
                if (pass < 2)
                    h = Height(depth, s, Uv(cell[k], q), max(level, 2.0));
            }
            float2 uv = Uv(cell[k], q);
            float4 c = colour.SampleLevel(s, uv, level);
            float w = share[k] * c.a * (all(q >= 0.0) && all(q <= 1.0) ? 1.0 : 0.0);
            alpha += w;
            albedo += c.rgb * w;
            n += (normals.SampleLevel(s, uv, level).xyz * 2.0 - 1.0) * w;
            surface += float3(orm.SampleLevel(s, uv, level).rg, sss.SampleLevel(s, uv, level).r) * w;
            arrives += (sunlight.SampleLevel(s, uv, level) - 0.5) * (2.0 * sunRange) * w;
            p += hit * w;
        }
        float one = 1.0 / max(alpha, 1e-4);
        albedo *= one;
        surface *= one;
        arrives *= one;
        p *= one;
        n = normalize(n + float3(0, 1e-5, 0));
        normal = n.xzy;
        back = max(dot(p - eye, ray) / max(far, 1e-4) - 1.0, 0.0);
        if (dot(sun, sun) > 0.5 && alpha >= cutoff)
        {
            float lit = saturate(arrives.w + dot(arrives.xyz, sun));
            if (depthShadow > 0.0)
                lit = lerp(lit, Shadow(colour, depth, s, p, n, sun, level, width), depthShadow);
            // Unreal's lights ask no material how much of them arrives. So the colour takes the sun's share, and the occlusion, which only the
            // sky's light sees, gives back what the sky should not lose.
            float most = max(max(lit, surface.r), 0.02);
            albedo *= most;
            surface.r /= most;
        }
        return alpha;
    }
};
