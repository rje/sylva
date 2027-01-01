// Mipmapped PBR + ORM (AO/Roughness/Metallic) + Two-Sided Foliage SSS + Diagnostic Overlays WGSL

struct Globals {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,        // xyz normalized direction TO sun, w = sun intensity
    cam_pos: vec4<f32>,        // xyz camera pos, w = wind_time
    sss_color: vec4<f32>,      // xyz foliage SSS linear tint, w = how much brighter a clouded sky is, 0 for a clear one
    flags: vec4<f32>,          // x = is_foliage, y = is_ground, z = bark_rough, w = leaf_rough
    diag: vec4<f32>,           // x = diag_mode (0=PBR,1=Wire/Density,2=ProtoID,3=Order/Skel,4=Light/Occ), y = is_accent
    bark_base: vec4<f32>,      // xyz species base bark linear tint (for normalized relative tinting)
    crown_c: vec4<f32>,        // xyz crown centre, w = extinction per metre
    crown_h: vec4<f32>,        // xyz crown half extents, w = 1 when the plant has a canopy
    imp: vec4<f32>,            // xyz impostor sphere centre, w = radius
    look: vec4<f32>,           // x = 1 with a look, y = tones, z = softness of their edges, w = how dark hollows are
    look_shade: vec4<f32>,     // w = how dark the plant's own shadows on it are
    look_sun: vec4<f32>,
    look_sky: array<vec4<f32>, 2>,
    look_ground: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_smp: sampler_comparison;

@group(1) @binding(0) var mat_tex: texture_2d<f32>;   // sRGB Albedo
@group(1) @binding(1) var mat_smp: sampler;
@group(1) @binding(2) var norm_tex: texture_2d<f32>;  // Linear Normal
@group(1) @binding(3) var orm_tex: texture_2d<f32>;   // Linear ORM: R=AO, G=Roughness, B=Metallic
@group(1) @binding(4) var sss_tex: texture_2d<f32>;   // Linear Thickness / SSS mask

struct VertIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(4) wind_w: f32,
    @location(12) carry: vec2<f32>,
    @location(13) fine: vec2<f32>,
    @location(10) sky: vec4<f32>,
};

struct InstIn {
    @location(5) m0: vec4<f32>,
    @location(6) m1: vec4<f32>,
    @location(7) m2: vec4<f32>,
    @location(8) m3: vec4<f32>,
    @location(9) tint: vec4<f32>, // rgb = what its colour is multiplied by, w = proto_id + 0.999 * occ_rank
    @location(11) sky: vec4<f32>,
    @location(14) wind: vec4<f32>, // row, g, twig share at the foot and what is gained along the part; below 0 for a mesh in the plant's space
};

struct VertOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(5) occ: f32,
    @location(6) proto_id: f32,
    @location(7) wind_w: f32,
    // Share of the open sky's light that arrives (w + xyz . normal), of this point and of its instance. The two multiply.
    @location(8) sky: vec4<f32>,
    @location(9) @interpolate(flat) inst_sky: vec4<f32>,
};

fn build_inst_mat(inst: InstIn) -> mat4x4<f32> {
    return mat4x4<f32>(inst.m0, inst.m1, inst.m2, inst.m3);
}

@group(2) @binding(1) var<uniform> wind: SylvaWind;

/// Where the wind takes a vertex, and its normal there.
fn blown(v: VertIn, inst: InstIn) -> SylvaPoint {
    let m = build_inst_mat(inst);
    let at_rest = SylvaPoint((m * vec4<f32>(v.pos, 1.0)).xyz, normalize((m * vec4<f32>(v.normal, 0.0)).xyz), vec3<f32>(1.0, 0.0, 0.0));
    let bits = u32(round(v.fine.y * 65535.0));
    var row = u32(round(v.carry.x * 65535.0));
    if wind.speed <= 0.0 || row == 65535u {
        return at_rest;
    }
    var g = v.carry.y;
    var twig = v.fine.x;
    var leaf = f32(bits & 1023u) / 1023.0;
    var across = sylva_across(bits >> 10u);
    if inst.wind.x >= 0.0 {
        // A placed part: its vertices know their place on the part, the instance knows the part's place on the plant.
        row = u32(inst.wind.x);
        g = min(inst.wind.y + g, 1.0);
        twig = clamp(inst.wind.z + inst.wind.w * twig, 0.0, 1.0);
        leaf = min(leaf * max(length(inst.m0.xyz), max(length(inst.m1.xyz), length(inst.m2.xyz))), 1.0);
        across = normalize((m * vec4<f32>(across, 0.0)).xyz);
    }
    let beat = sylva_hash(row * 4096u + u32(g * 4095.0), bits >> 10u);
    return sylva_move(at_rest, row, g, twig, leaf, across, beat, wind);
}

struct ShadowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_shadow(v: VertIn, inst: InstIn) -> ShadowOut {
    let wp = blown(v, inst).pos;
    var out: ShadowOut;
    out.clip = g.light_view_proj * vec4<f32>(wp, 1.0);
    out.uv = vec2<f32>(v.uv.x, 1.0 - v.uv.y); // textures and UVs are v-up
    return out;
}

@fragment
fn fs_shadow_alpha(in: ShadowOut) {
    let a = textureSample(mat_tex, mat_smp, in.uv).a;
    if a < 0.5 {
        discard;
    }
}

@vertex
fn vs_main(v: VertIn, inst: InstIn) -> VertOut {
    let moved = blown(v, inst);
    let wp = moved.pos;
    let wn = moved.nrm;

    var out: VertOut;
    out.clip = g.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.world_n = wn;
    out.uv = vec2<f32>(v.uv.x, 1.0 - v.uv.y); // textures and UVs are v-up

    out.color = v.color * inst.tint.rgb;
    out.occ = fract(inst.tint.w);
    out.proto_id = floor(inst.tint.w);
    out.wind_w = v.wind_w;
    out.sky = v.sky;
    out.inst_sky = inst.sky;
    return out;
}

fn perturb_normal(n: vec3<f32>, wp: vec3<f32>, uv: vec2<f32>, map_n: vec3<f32>, strength: f32) -> vec3<f32> {
    let dp1 = dpdx(wp);
    let dp2 = dpdy(wp);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    // Which way u and v grow. Rows of pixels run down the screen, so on a surface that faces us both sums alone point backwards.
    let side = select(-1.0, 1.0, dot(dp1, dp2perp) >= 0.0);
    let t = (dp2perp * duv1.x + dp1perp * duv2.x) * side;
    let b = (dp2perp * duv1.y + dp1perp * duv2.y) * side;
    let max_len = max(dot(t, t), dot(b, b));
    // Only where there are no coordinates at all: seen from afar these are tiny but still say which way the texture runs.
    if max_len < 1e-24 {
        return n;
    }
    let invmax = inverseSqrt(max_len);
    let mn = vec3<f32>(map_n.x * strength, map_n.y * strength, map_n.z);
    // Length carries how far the surfaces under this texel agree; see mean_sun.
    return normalize(t * (invmax * mn.x) + b * (invmax * mn.y) + n * mn.z) * min(length(map_n), 1.0);
}

fn pcf_shadow(n: vec3<f32>, world_pos: vec3<f32>) -> f32 {
    let m = g.light_view_proj;
    let across = vec3<f32>(m[0][0], m[1][0], m[2][0]);
    let up = vec3<f32>(m[0][1], m[1][1], m[2][1]);
    // Size of a texel on the plant, both ways: the map is as narrow as the plant is.
    let texel_m = 2.0 / (SHADOW_PX * vec2<f32>(length(across), length(up)));
    // Step off the surface on its sunny side, so it never shades itself: by what the filter's width makes of its tilt, and no more, or needles
    // that lie close by are skipped.
    let facing = select(-1.0, 1.0, dot(n, g.sun_dir.xyz) >= 0.0);
    let tilt = abs(vec2<f32>(dot(n, normalize(across)), dot(n, normalize(up))));
    let lp = m * vec4<f32>(world_pos + n * (facing * 2.2 * dot(tilt, texel_m)), 1.0);
    var proj = lp.xyz / max(lp.w, 1e-5);
    // Ground far down-sun lies beyond the map's depth but is still in the plant's shadow.
    proj.z = min(proj.z, 1.0);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, -proj.y * 0.5 + 0.5);
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || proj.z < 0.0 {
        return 1.0;
    }
    let bias = 0.5 * min(texel_m.x, texel_m.y) * length(vec3<f32>(m[0][2], m[1][2], m[2][2]));
    let texel = 1.0 / SHADOW_PX;
    // 16-tap rotated Vogel-disk PCF eliminates blocky shadow stair-stepping across trunks!
    let rot = fract(sin(dot(world_pos.xz, vec2<f32>(12.9898, 78.233))) * 43758.5453) * 6.283185;
    let cr = cos(rot);
    let sr = sin(rot);
    var sum = 0.0;
    for (var i: i32 = 0; i < 16; i++) {
        let fi = f32(i);
        let r = sqrt((fi + 0.5) / 16.0) * 2.15 * texel;
        let a = fi * 2.3999632;
        let dx = cos(a) * r;
        let dy = sin(a) * r;
        let off = vec2<f32>(dx * cr - dy * sr, dx * sr + dy * cr);
        sum += textureSampleCompare(shadow_tex, shadow_smp, uv + off, proj.z - bias);
    }
    let lit = sum / 16.0;
    // In a scene, what other things cast is as dark as it is; a look softens only a thing's shadows on itself.
    if g.look_sky[1].w > 0.0 && g.look.x > 0.5 && g.look_shade.w > 0.01 {
        let blocked = textureLoad(shadow_tex, vec2<i32>(uv * (SHADOW_PX - 1.0)), 0);
        if proj.z - blocked > g.look_sky[1].w {
            return 1.0 - (1.0 - lit) / g.look_shade.w;
        }
    }
    return lit;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Offscreen pictures keep scene light in a float target. Samples are averaged first and tone-mapped last, as engines do.
override HDR: bool = false;
override SHADOW_PX: f32 = 4096.0;

/// Scene light that the tone curve turns into this display colour.
fn from_display(srgb: vec3<f32>) -> vec3<f32> {
    let y = pow(min(srgb, vec3<f32>(0.995)), vec3<f32>(2.2));
    let a = 2.43 * y - 2.51;
    let b = 0.59 * y - 0.03;
    return (-b - sqrt(max(b * b - 0.56 * a * y, vec3<f32>(0.0)))) / (2.0 * a);
}

/// A colour meant for the screen, in whatever the target stores.
fn shown(srgb: vec3<f32>) -> vec3<f32> {
    if HDR {
        return from_display(srgb);
    }
    return srgb;
}

/// Lit surface to target, fading into the distance haze.
fn expose(lit: vec3<f32>, haze: f32) -> vec3<f32> {
    let far = select(vec3<f32>(0.50, 0.60, 0.72), vec3<f32>(0.80, 0.82, 0.85), g.sss_color.w > 0.0);
    if HDR {
        return mix(lit * 0.92, from_display(far), haze);
    }
    return mix(pow(aces_tonemap(lit * 0.92), vec3<f32>(1.0 / 2.2)), far, haze);
}

fn heatmap_color(t_in: f32) -> vec3<f32> {
    let t = clamp(t_in, 0.0, 1.0);
    let c0 = vec3<f32>(0.08, 0.14, 0.62);
    let c1 = vec3<f32>(0.10, 0.72, 0.68);
    let c2 = vec3<f32>(0.96, 0.84, 0.16);
    let c3 = vec3<f32>(0.92, 0.16, 0.12);
    if t < 0.33 {
        return mix(c0, c1, t / 0.33);
    } else if t < 0.66 {
        return mix(c1, c2, (t - 0.33) / 0.33);
    } else {
        return mix(c2, c3, (t - 0.66) / 0.34);
    }
}

fn proto_pastel(id: f32) -> vec3<f32> {
    let h = fract(id * 0.61803399);
    let r = 0.55 + 0.42 * cos(6.28318 * (h + 0.00));
    let gr = 0.55 + 0.42 * cos(6.28318 * (h + 0.33));
    let b = 0.55 + 0.42 * cos(6.28318 * (h + 0.66));
    return vec3<f32>(r, gr, b);
}

@fragment
fn fs_main(in: VertOut, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let l = normalize(g.sun_dir.xyz);
    let v = normalize(g.cam_pos.xyz - in.world_pos);
    var n = normalize(in.world_n);
    let is_foliage = g.flags.x > 0.5;
    let is_ground = g.flags.y > 0.5;
    let is_accent = g.diag.y > 0.5;
    let diag_mode = i32(g.diag.x + 0.5);

    if (is_foliage || is_accent) && !is_front {
        n = -n;
    }

    let surface_n = n;

    // Diagnostic Overlay Modes (Phase 3)
    if diag_mode > 0 && !is_ground {
        let ndl = 0.42 + 0.58 * max(dot(n, l), 0.0);
        if diag_mode == 1 {
            // Triangle Density / Edge Heatmap based on screen-space position derivatives
            let area = length(cross(dpdx(in.world_pos), dpdy(in.world_pos)));
            let density = clamp(1.0 - sqrt(area) * 14.0, 0.0, 1.0);
            let uv_grid = abs(fract(in.uv * 4.0 - 0.5) - 0.5);
            let edge = 1.0 - smoothstep(0.0, 0.055, min(uv_grid.x, uv_grid.y));
            let col = mix(heatmap_color(density), vec3<f32>(0.05, 0.06, 0.08), edge * 0.38);
            return vec4<f32>(shown(col * ndl), 1.0);
        } else if diag_mode == 2 {
            // Synthetic Silviculture Prototype Cluster IDs
            let pcol = select(vec3<f32>(0.34, 0.30, 0.26), proto_pastel(in.proto_id), is_foliage || is_accent);
            return vec4<f32>(shown(pcol * ndl), 1.0);
        } else if diag_mode == 3 {
            // Branch Order / Wind Weight X-Ray
            let col = heatmap_color(in.wind_w);
            return vec4<f32>(shown(col * (0.55 + 0.45 * ndl)), 1.0);
        } else if diag_mode == 4 {
            // Voxel Light / Occlusion Rank Slice (deep indigo interior core -> teal -> bright gold/red sunlit tips!)
            let occ_t = select(
                clamp(in.world_pos.y / 14.0 * 0.52 + length(in.world_pos.xz) * 0.06, 0.04, 0.55),
                clamp((in.occ - 0.10) / 0.85, 0.0, 1.0),
                is_foliage || is_accent,
            );
            let col = heatmap_color(occ_t);
            return vec4<f32>(shown(col * (0.48 + 0.52 * ndl)), 1.0);
        }
    }

    var albedo = in.color;
    var rough = g.flags.z;
    var ao = 1.0;
    var sss_mask = 0.72;

    if is_ground {
        let dist = length(in.world_pos.xz);
        let grid_v = abs(fract(in.world_pos.xz - 0.5) - 0.5) / max(fwidth(in.world_pos.xz), vec2<f32>(1e-4));
        let line = 1.0 - min(min(grid_v.x, grid_v.y), 1.0);
        let major_v = abs(fract(in.world_pos.xz * 0.2 - 0.5) - 0.5) / max(fwidth(in.world_pos.xz * 0.2), vec2<f32>(1e-4));
        let major = 1.0 - min(min(major_v.x, major_v.y), 1.0);
        let fade = exp(-dist * 0.045);
        let earth_col = vec3<f32>(0.15, 0.17, 0.14);
        albedo = mix(earth_col, vec3<f32>(0.26, 0.29, 0.24), line * 0.24 * fade + major * 0.42 * fade);
        rough = 0.95;
    } else if is_foliage {
        let tex_rgba = textureSample(mat_tex, mat_smp, in.uv);
        if tex_rgba.a < 0.5 {
            discard;
        }
        let tex = tex_rgba.rgb;
        let orm = textureSample(orm_tex, mat_smp, in.uv).rgb;
        let raw_n = textureSample(norm_tex, mat_smp, in.uv).xyz * 2.0 - 1.0;
        let map_n = vec3<f32>(raw_n.x, -raw_n.y, raw_n.z);
        // Preserve full RGB botanical leaf albedo (yellow-green veins, mesophyll mottling, margin aging!)
        let base_ref = max(g.bark_base.rgb, vec3<f32>(0.025));
        let rel_tint = clamp(in.color / base_ref, vec3<f32>(0.20), vec3<f32>(4.2));
        albedo = tex * rel_tint;
        ao = orm.r;
        rough = orm.g;
        n = perturb_normal(n, in.world_pos, in.uv, map_n, 1.0);
        sss_mask = textureSample(sss_tex, mat_smp, in.uv).r;
    } else if is_accent {
        albedo = textureSample(mat_tex, mat_smp, in.uv).rgb * in.color / g.bark_base.rgb;
        let orm = textureSample(orm_tex, mat_smp, in.uv).rgb;
        let raw_n = textureSample(norm_tex, mat_smp, in.uv).xyz * 2.0 - 1.0;
        ao = orm.r;
        rough = orm.g;
        n = perturb_normal(n, in.world_pos, in.uv, vec3<f32>(raw_n.x, -raw_n.y, raw_n.z), 1.0);
        // One value for the whole material. What is solid stands in its own shadow, so only petals show it.
        sss_mask = textureSample(sss_tex, mat_smp, in.uv).r;
    } else {
        // The exported coordinates only, as an engine would: stretched bark has to show here.
        let tex = textureSample(mat_tex, mat_smp, in.uv).rgb;
        let orm = textureSample(orm_tex, mat_smp, in.uv).rgb;
        let raw_n = textureSample(norm_tex, mat_smp, in.uv).xyz * 2.0 - 1.0;

        // Species sRGB bark_albedo.png modulated by normalized vertex color ratio (preserves copper upper bark, dark birch base & moss!)
        let base_ref = max(g.bark_base.rgb, vec3<f32>(0.04));
        let rel_tint = clamp(in.color / base_ref, vec3<f32>(0.025), vec3<f32>(4.5));
        albedo = tex * rel_tint;
        ao = orm.r;
        rough = orm.g;
        n = perturb_normal(n, in.world_pos, in.uv, vec3<f32>(raw_n.x, -raw_n.y, raw_n.z), 1.0);
    }

    if diag_mode == 6 {
        // The ground hides what is below it, but nothing stands before it for the ink to go round: it is told by its sign.
        return vec4<f32>(n * 0.5 + 0.5, length(in.world_pos - g.cam_pos.xyz) * select(1.0, -1.0, is_ground || g.diag.w > 1.5));
    }
    if diag_mode == 5 {
        return vec4<f32>(expose(albedo, 0.0), 1.0);
    }

    // The mesh's own normal: bumps in the texture do not move the surface.
    let shadow = pcf_shadow(surface_n, in.world_pos);

    let kind = select(select(select(0, 2, is_accent), 1, is_foliage), 3, is_ground);
    let sky = clamp(vec2<f32>(open_to_sky(in.sky, surface_n) * open_to_sky(in.inst_sky, surface_n), open_to_sky(in.sky, -surface_n) * open_to_sky(in.inst_sky, -surface_n)), vec2<f32>(0.0), vec2<f32>(1.0));
    let lit = shade(albedo, n, v, ao, sky, rough, sss_mask, shadow, kind);

    if g.look.x > 0.5 && g.sun_dir.w > 0.0 {
        if is_ground {
            let far = smoothstep(14.0, 60.0, length(in.world_pos.xz));
            let lit = g.look_ground.rgb * mix(g.look_shade.rgb, g.look_sun.rgb, mix(0.25, 1.0, shadow));
            return vec4<f32>(flat_shown(mix(lit, g.look_sky[0].rgb, far)), 1.0);
        }
        let away = 1.0 - exp(-length(in.world_pos - g.cam_pos.xyz) * g.look_sky[0].w);
        return vec4<f32>(flat_shown(mix(lit, g.look_sky[0].rgb, away)), 1.0);
    }
    if is_ground {
        let g_fade = smoothstep(26.0, 62.0, length(in.world_pos.xz));
        return vec4<f32>(expose(lit, g_fade), 1.0);
    }
    return vec4<f32>(finish(lit, in.world_pos), 1.0);
}

// Mean of max(n·l, 0) over surfaces whose directions average to `n`: length 1 = all agree, 0.5 = they fill the
// hemisphere around `n`, 0 = every direction. Impostor texels cover many leaves, so their normals are short.
fn mean_sun(n: vec3<f32>, l: vec3<f32>) -> f32 {
    let c = min(length(n), 1.0);
    let x = dot(n, l) / max(length(n), 1e-4);
    let hemi = 0.25 * (1.0 + x);
    return select(mix(0.25, hemi, 2.0 * c), mix(hemi, max(x, 0.0), 2.0 * c - 1.0), c > 0.5);
}

const SKY_UP = vec3<f32>(0.21, 0.29, 0.42);
const SKY_DOWN = vec3<f32>(0.09, 0.09, 0.07);
/// Light a leaf passes, against what it reflects.
const LEAF_THROUGH = vec3<f32>(0.8, 1.0, 0.4);

/// Share of the open sky's light on a surface facing `n`, from what was measured there.
fn open_to_sky(sky: vec4<f32>, n: vec3<f32>) -> f32 {
    return max(sky.w + dot(sky.xyz, n), 0.0);
}

/// The sky as a matte surface facing `y` sees it.
fn sky_light(y: f32) -> vec3<f32> {
    let clear = mix(SKY_DOWN, SKY_UP, y * 0.5 + 0.5);
    if g.sss_color.w > 0.0 {
        return mix(clear, vec3<f32>(dot(clear, vec3<f32>(0.33))), 0.85) * (1.0 + g.sss_color.w);
    }
    return clear;
}

/// Light as a look wants it: from the colour of shade to the colour of sun, smoothly or in steps. `docs/looks.md` explains it for engines.
fn looked(albedo: vec3<f32>, n: vec3<f32>, l: vec3<f32>, open: f32, through: f32, shadow: f32) -> vec3<f32> {
    let front = mean_sun(n, l);
    let back = mean_sun(-n, l) * 0.6 * through;
    var tone = clamp(max(front, back) * 1.25 * mix(1.0, open, 0.35 * g.look.w), 0.0, 1.0) * mix(1.0, shadow, g.look_shade.w);
    // Under the open sky even shade is not all one tone.
    tone = mix(0.30 * (0.5 + 0.5 * n.y) * mix(1.0, open, g.look.w), 1.0, tone);
    if g.look.y > 0.5 {
        let s = tone * g.look.y;
        let at = floor(s);
        let half = max(0.5 * g.look.z, 0.5 * fwidth(s));
        let into = smoothstep(1.0 - 2.0 * half, 1.0, s - at);
        tone = clamp((at + into) / g.look.y, 0.0, 1.0);
    }
    return albedo * mix(g.look_shade.rgb, g.look_sun.rgb, tone) * mix(1.0, open, 0.5 * g.look.w);
}

/// A look's colours are those of the screen: no tone curve may change them.
fn flat_shown(c: vec3<f32>) -> vec3<f32> {
    return shown(pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2)));
}

// The metallic-roughness material of glTF, as Bevy, Blender and other engines draw it: matte below, a clear skin with 4% reflection
// above, and leaves that also pass light. Nothing here may be prettier than that, or the plant looks different in the game.
// `sylva-mesh/src/light.rs` holds the same on the CPU. kind: 0 = bark, 1 = foliage, 2 = accent, 3 = ground
fn shade(albedo: vec3<f32>, n: vec3<f32>, v: vec3<f32>, ao: f32, sky: vec2<f32>, rough: f32, sss_mask: f32, shadow: f32, kind: i32) -> vec3<f32> {
    let l = normalize(g.sun_dir.xyz);
    if g.look.x > 0.5 && g.sun_dir.w > 0.0 {
        return looked(albedo, n, l, sky.x * ao, sss_mask * select(0.0, 1.0, kind == 1), shadow);
    }
    let sun = vec3<f32>(1.0, 0.93, 0.80) * g.sun_dir.w * 0.92 * shadow;
    let open = ao * sky.x;
    let agree = min(length(n), 1.0);
    let dir = n / max(length(n), 1e-4);
    // Where a texel stands for surfaces facing every way, its mean direction says nothing about the angle they are seen at.
    let nv = mix(0.5, max(abs(dot(dir, v)), 1e-3), agree);

    // Surfaces that disagree under one pixel spread a sharp highlight into a wide, faint one (Toksvig).
    let a2 = min(pow(max(rough, 0.05), 4.0) + 2.0 * (1.0 - agree) / max(agree, 0.05), 1.0);
    let h = normalize(l + v);
    let nl = max(dot(dir, l), 0.0);
    let nh = max(dot(dir, h), 0.0);
    let lobe = nh * nh * (a2 - 1.0) + 1.0;
    let vis = 0.5 / max(nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2), 1e-4);
    let fresnel = 0.04 + 0.96 * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    let glint = sun * (a2 / (lobe * lobe) * vis * fresnel * nl);

    // Share of the sky a surface reflects at this angle and roughness (Karis, "Physically Based Shading on Mobile").
    let r = rough * vec4<f32>(-1.0, -0.0275, -0.572, 0.022) + vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let skin = 0.04 * (-1.04 * a004 + r.z) + 1.04 * a004 + r.w;
    let mirrored = reflect(-v, dir).y * mix(1.5, 1.0, rough) * agree;
    let gloss = max(sky_light(mirrored), vec3<f32>(0.0)) * skin * open;

    var lit = albedo * (1.0 - skin) * (sky_light(n.y) * open + sun * mean_sun(n, l)) + glint + gloss;
    if kind == 1 {
        lit += albedo * LEAF_THROUGH * sss_mask * (sky_light(-n.y) * ao * sky.y + sun * mean_sun(-n, l));
    } else if kind == 2 {
        lit += albedo * sss_mask * (sky_light(-n.y) * ao * sky.y + sun * mean_sun(-n, l));
    }
    return lit;
}

fn finish(lit: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    // Fog keys off world scale, never off the representation being drawn.
    let cam_dist = length(wp - g.cam_pos.xyz);
    let fog = select(clamp(1.0 - exp(-max(cam_dist - 40.0, 0.0) * 0.008), 0.0, 0.35), 0.0, g.diag.w > 0.5);
    return expose(lit, fog);
}

// ---------------------------------------------------------------------------------------------
// Hemi-octahedral impostor. Bind group 1: albedo+coverage, object normal (rgb) + depth (a),
// occlusion + roughness + transmission, sunlight reach (linear in the sun's direction).
// This is the reference for engine-side materials; see impostor.wgsl notes in the exported manifest.
// ---------------------------------------------------------------------------------------------
const IMP_GRID: f32 = 8.0;

struct ImpOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) wp: vec3<f32>,
};

struct ImpFrame { r: vec3<f32>, u: vec3<f32>, f: vec3<f32> };

fn imp_frame(cell: vec2<f32>) -> ImpFrame {
    let u = -1.0 + 2.0 * cell.x / (IMP_GRID - 1.0);
    let v = 1.0 - 2.0 * cell.y / (IMP_GRID - 1.0);
    let x = 0.5 * (u + v);
    let z = 0.5 * (u - v);
    let f = normalize(vec3<f32>(x, max(1.0 - abs(x) - abs(z), 0.0), z));
    var r = vec3<f32>(1.0, 0.0, 0.0);
    if f.y <= 0.999 {
        r = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), f));
    }
    return ImpFrame(r, cross(f, r), f);
}

fn imp_grid(dir: vec3<f32>) -> vec2<f32> {
    let d = vec3<f32>(dir.x, max(dir.y, 0.0), dir.z);
    let p = d.xz / max(abs(d.x) + abs(d.y) + abs(d.z), 1e-5);
    let uv = vec2<f32>(p.x + p.y, p.x - p.y);
    return clamp(vec2<f32>(uv.x * 0.5 + 0.5, 0.5 - uv.y * 0.5), vec2<f32>(0.0), vec2<f32>(1.0)) * (IMP_GRID - 1.0);
}

fn imp_corner(i: u32) -> vec2<f32> {
    var q = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    return q[i];
}

@vertex
fn vs_impostor(@builtin(vertex_index) i: u32) -> ImpOut {
    let to_cam = g.cam_pos.xyz - g.imp.xyz;
    let dist = length(to_cam);
    let f = to_cam / max(dist, 1e-4);
    let r = normalize(cross(select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(f.y) > 0.999), f));
    let u = cross(f, r);
    // Cover the bounding sphere's perspective silhouette.
    let k = 1.0 / sqrt(max(1.0 - pow(g.imp.w / max(dist, 1e-4), 2.0), 0.3));
    let q = imp_corner(i) * g.imp.w * k;
    var out: ImpOut;
    out.wp = g.imp.xyz + r * q.x + u * q.y;
    out.clip = g.view_proj * vec4<f32>(out.wp, 1.0);
    return out;
}

fn imp_uv(cell: vec2<f32>, q: vec2<f32>) -> vec2<f32> {
    let c = clamp(q, vec2<f32>(0.01), vec2<f32>(0.99));
    return (cell + vec2<f32>(c.x, 1.0 - c.y)) / IMP_GRID;
}

struct ImpHit { uv: vec2<f32>, p: vec3<f32>, inside: f32 };

// Intersect the view ray with the cell's depth surface (two refinement steps).
fn imp_hit(cell: vec2<f32>, ro: vec3<f32>, rd: vec3<f32>, lod: f32) -> ImpHit {
    let fr = imp_frame(cell);
    let rad = g.imp.w;
    let dn = dot(rd, fr.f);
    let den = select(min(dn, -0.15), max(dn, 0.15), dn > 0.0);
    var h = 0.0;
    var q = vec2<f32>(0.5);
    var p = vec3<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        p = ro + rd * ((h - dot(ro, fr.f)) / den);
        q = vec2<f32>(dot(p, fr.r), dot(p, fr.u)) / rad * 0.5 + 0.5;
        if k < 2 {
            h = (textureSampleLevel(norm_tex, mat_smp, imp_uv(cell, q), max(lod, 2.0)).a * 2.0 - 1.0) * rad;
        }
    }
    let ok = all(q >= vec2<f32>(0.0)) && all(q <= vec2<f32>(1.0));
    return ImpHit(imp_uv(cell, q), p, select(0.0, 1.0, ok));
}

// Sun reaching `p`, by looking at the three baked views nearest the sun: is anything in front of `p` there?
fn imp_shadow(p: vec3<f32>, n: vec3<f32>, l: vec3<f32>, lod: f32) -> f32 {
    let gp = imp_grid(normalize(vec3<f32>(l.x, max(l.y, 0.0), l.z)));
    let b = min(floor(gp), vec2<f32>(IMP_GRID - 2.0));
    let fr = gp - b;
    var cells = array<vec2<f32>, 3>(b, b + select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), fr.x > fr.y), b + 1.0);
    var ws = array<f32, 3>(min(1.0 - fr.x, 1.0 - fr.y), abs(fr.x - fr.y), min(fr.x, fr.y));
    let texel = 2.0 * g.imp.w * IMP_GRID / f32(textureDimensions(mat_tex).x) * exp2(lod);
    let q0 = p + n * (1.5 * texel * select(-1.0, 1.0, dot(n, l) >= 0.0));
    var sum = 0.0;
    for (var i = 0; i < 3; i++) {
        let f = imp_frame(cells[i]);
        let uv = imp_uv(cells[i], vec2<f32>(dot(q0, f.r), dot(q0, f.u)) / g.imp.w * 0.5 + 0.5);
        let there = textureSampleLevel(mat_tex, mat_smp, uv, lod).a;
        let h = (textureSampleLevel(norm_tex, mat_smp, uv, lod).a * 2.0 - 1.0) * g.imp.w;
        let dark = smoothstep(1.0, 4.0, (h - dot(q0, f.f)) / texel) * step(0.45, there);
        sum += ws[i] * (1.0 - dark);
    }
    return sum;
}

struct ImpFragOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_impostor(in: ImpOut) -> ImpFragOut {
    let texels = f32(textureDimensions(mat_tex).x) / IMP_GRID;
    let foot = max(length(dpdx(in.wp)), length(dpdy(in.wp)));
    let lod = clamp(log2(max(foot * texels / (2.0 * g.imp.w), 1.0)), 0.0, 4.0);

    let ro = g.cam_pos.xyz - g.imp.xyz;
    let rd = normalize(in.wp - g.cam_pos.xyz);
    let gp = imp_grid(normalize(ro));
    let b = min(floor(gp), vec2<f32>(IMP_GRID - 2.0));
    let fr = gp - b;
    var cells = array<vec2<f32>, 3>(b, b + select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), fr.x > fr.y), b + 1.0);
    var ws = array<f32, 3>(min(1.0 - fr.x, 1.0 - fr.y), abs(fr.x - fr.y), min(fr.x, fr.y));

    var alpha = 0.0;
    var col = vec3<f32>(0.0);
    var nrm = vec3<f32>(0.0);
    var orm = vec3<f32>(0.0);
    var sun = vec4<f32>(0.0);
    var pos = vec3<f32>(0.0);
    for (var i = 0; i < 3; i++) {
        let hit = imp_hit(cells[i], ro, rd, lod);
        let c = textureSampleLevel(mat_tex, mat_smp, hit.uv, lod);
        let w = ws[i] * c.a * hit.inside;
        alpha += w;
        col += c.rgb * w;
        nrm += (textureSampleLevel(norm_tex, mat_smp, hit.uv, lod).xyz * 2.0 - 1.0) * w;
        orm += textureSampleLevel(orm_tex, mat_smp, hit.uv, lod).rgb * w;
        sun += (textureSampleLevel(sss_tex, mat_smp, hit.uv, lod) * 4.0 - 2.0) * w;
        pos += hit.p * w;
    }
    if alpha < 0.5 {
        discard;
    }
    let k = 1.0 / alpha;
    let wp = pos * k + g.imp.xyz;
    let v = -rd;
    let n = nrm * k;
    let ao = orm.r * k;
    let mask = orm.b * k;
    let l = normalize(g.sun_dir.xyz);
    var shadow = clamp((sun.a + dot(sun.rgb, l)) * k, 0.0, 1.0);
    if g.diag.z > 0.0 {
        shadow = mix(shadow, imp_shadow(pos * k, n / max(length(n), 1e-4), l, lod), g.diag.z);
    }
    let lit = shade(col * k, n, v, ao, vec2<f32>(1.0), orm.g * k, mask, shadow, select(0, 1, mask > 0.25));
    let clip = g.view_proj * vec4<f32>(wp, 1.0);
    let seen = select(finish(lit, wp), flat_shown(lit), g.look.x > 0.5 && g.sun_dir.w > 0.0);
    return ImpFragOut(vec4<f32>(seen, 1.0), clamp(clip.z / clip.w, 0.0, 1.0));
}

// Shadow casting: one sun-facing quad showing the nearest baked view.
struct ImpShadowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_impostor_shadow(@builtin(vertex_index) i: u32) -> ImpShadowOut {
    let cell = round(imp_grid(normalize(g.sun_dir.xyz)));
    let fr = imp_frame(cell);
    let q = imp_corner(i);
    var out: ImpShadowOut;
    out.clip = g.light_view_proj * vec4<f32>(g.imp.xyz + (fr.r * q.x + fr.u * q.y) * g.imp.w, 1.0);
    out.uv = imp_uv(cell, q * 0.5 + 0.5);
    return out;
}

@fragment
fn fs_impostor_shadow(in: ImpShadowOut) {
    if textureSample(mat_tex, mat_smp, in.uv).a < 0.5 {
        discard;
    }
}

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) idx: u32) -> SkyOut {
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: SkyOut;
    out.clip = vec4<f32>(pos[idx], 0.0, 1.0);
    out.uv = pos[idx] * 0.5 + 0.5;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    if g.imp.w < 0.0 {
        return scene_sky(in.uv * 2.0 - 1.0);
    }
    let t = clamp(in.uv.y, 0.0, 1.0);
    if g.look.x > 0.5 {
        return vec4<f32>(flat_shown(mix(g.look_sky[0].rgb, g.look_sky[1].rgb, smoothstep(0.35, 1.0, t))), 1.0);
    }
    let dull = step(0.001, g.sss_color.w);
    let horizon = mix(vec3<f32>(0.50, 0.60, 0.72), vec3<f32>(1.05, 1.08, 1.12), dull);
    let zenith = mix(vec3<f32>(0.18, 0.32, 0.52), vec3<f32>(0.80, 0.84, 0.90), dull);
    let ground = vec3<f32>(0.36, 0.42, 0.48);
    let sky = select(mix(ground, horizon, t * 2.6), mix(horizon, zenith, pow((t - 0.38) / 0.62, 0.78)), t >= 0.38);
    return vec4<f32>(shown(sky), 1.0);
}

fn lattice(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn lumps(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(lattice(i), lattice(i + vec2<f32>(1.0, 0.0)), u.x), mix(lattice(i + vec2<f32>(0.0, 1.0)), lattice(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

fn ragged(p: vec2<f32>) -> f32 {
    return 0.53 * lumps(p) + 0.27 * lumps(p * 2.07 + 1.3) + 0.13 * lumps(p * 4.28 + 4.0) + 0.07 * lumps(p * 8.87 + 9.6) - 0.5;
}

/// Heaped clouds: each a pile of round puffs on a level foot. `p` is the direction round and up, in radians; `sun` the side it is lit from.
/// Gives how brightly lit the cloud is there, and how much of it there is.
fn clouds(p: vec2<f32>, sun: vec2<f32>, many: f32) -> vec2<f32> {
    let at = p + 0.05 * vec2<f32>(ragged(p * 14.0), ragged(p * 14.0 + vec2<f32>(9.0, 0.0))) + 0.02 * vec2<f32>(ragged(p * 45.0 + vec2<f32>(5.0, 0.0)), ragged(p * 45.0 + vec2<f32>(0.0, 7.0)));
    var best = -9.0;
    var out = vec2<f32>(0.0);
    for (var row = 0; row < 2; row++) {
        let far = row == 1;
        let apart = select(0.62, 0.36, far);
        for (var o = -1; o <= 1; o++) {
            let c = floor(p.x / apart) + f32(o);
            let k = vec2<f32>(c + 37.0 * f32(row), 0.5);
            if lattice(k) >= many * 1.3 {
                continue;
            }
            let size = select(0.22, 0.07, far) * (0.5 + 0.9 * pow(lattice(k + vec2<f32>(0.0, 1.0)), 1.5));
            let mid = (c + 0.3 + 0.4 * lattice(k + vec2<f32>(0.0, 2.0))) * apart;
            let foot = select(0.10, 0.05, far) * (0.7 + 0.9 * lattice(k + vec2<f32>(0.0, 3.0)));
            let lean = lattice(k + vec2<f32>(0.0, 4.0)) - 0.5;
            if at.y <= foot || abs(at.x - mid) > 2.0 * size {
                continue;
            }
            for (var j = 0; j < 16; j++) {
                let up = pow(f32(j) / 15.0, 1.3);
                let r = size * (0.34 - 0.10 * up) * (0.75 + 0.5 * lattice(k + vec2<f32>(0.0, 30.0 + f32(j))));
                let puff = vec2<f32>(mid + (lattice(k + vec2<f32>(0.0, 10.0 + f32(j))) - 0.5) * size * 2.6 * (1.0 - 0.75 * up) + size * 0.35 * up * lean, foot + up * size * 1.15 + r * 0.35);
                let d = (at - puff) / r;
                let in2 = 1.0 - dot(d, d);
                if in2 <= 0.0 {
                    continue;
                }
                let z = sqrt(in2);
                let top = z * r + r * 0.3 - up * size * 0.15;
                if top > best {
                    best = top;
                    out.x = (0.5 + 0.9 * dot(d, sun) + 0.1 * z) * (0.45 + 0.55 * clamp((at.y - foot) / (size * 0.6), 0.0, 1.0));
                }
                out.y = max(out.y, clamp(in2 * 6.0, 0.0, 1.0) * clamp((at.y - foot) / (0.02 + 0.12 * size), 0.0, 1.0));
            }
        }
    }
    return out;
}

/// The sky behind a scene: it knows where the picture looks. With a look its clouds are painted in the look's tones.
fn scene_sky(at: vec2<f32>) -> vec4<f32> {
    let d = normalize(g.imp.xyz + g.crown_c.xyz * at.x + g.crown_h.xyz * at.y);
    let p = vec2<f32>(atan2(d.x, -d.z), asin(d.y));
    let high = smoothstep(0.0, 0.75, p.y);
    let painted = g.look.x > 0.5;
    var c = select(mix(vec3<f32>(0.24, 0.34, 0.47), vec3<f32>(0.05, 0.12, 0.27), high), mix(g.look_sky[0].rgb, g.look_sky[1].rgb, high), painted);
    if g.crown_c.w > 0.0 {
        let side = clamp(4.0 * sin(atan2(g.sun_dir.x, -g.sun_dir.z) - p.x), -1.0, 1.0);
        let cloud = clouds(p, normalize(vec2<f32>(0.7 * side, 0.85)), g.crown_c.w);
        let bright = select(vec3<f32>(0.80, 0.82, 0.85), vec3<f32>(1.0, 0.985, 0.94), painted);
        let dull = mix(bright * vec3<f32>(0.58, 0.68, 0.82), c, 0.2);
        let tone = select(smoothstep(0.2, 0.9, cloud.x), 0.55 * smoothstep(0.25, 0.42, cloud.x) + 0.45 * smoothstep(0.58, 0.78, cloud.x), painted);
        // Low ones are far away.
        c = mix(c, mix(dull, bright, tone), cloud.y * smoothstep(-0.02, 0.10, p.y));
    }
    if painted {
        return vec4<f32>(flat_shown(c), 1.0);
    }
    return vec4<f32>(shown(pow(c, vec3<f32>(1.0 / 2.2))), 1.0);
}
