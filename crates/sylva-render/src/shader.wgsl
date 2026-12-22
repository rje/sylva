// Mipmapped PBR + ORM (AO/Roughness/Metallic) + Two-Sided Foliage SSS + Diagnostic Overlays WGSL

struct Globals {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,        // xyz normalized direction TO sun, w = sun intensity
    cam_pos: vec4<f32>,        // xyz camera pos, w = wind_time
    sss_color: vec4<f32>,      // xyz foliage SSS linear tint, w = wind_amp
    flags: vec4<f32>,          // x = is_foliage, y = is_ground, z = bark_rough, w = leaf_rough
    diag: vec4<f32>,           // x = diag_mode (0=PBR,1=Wire/Density,2=ProtoID,3=Order/Skel,4=Light/Occ), y = is_accent
    bark_base: vec4<f32>,      // xyz species base bark linear tint (for normalized relative tinting)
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
};

struct InstIn {
    @location(5) m0: vec4<f32>,
    @location(6) m1: vec4<f32>,
    @location(7) m2: vec4<f32>,
    @location(8) m3: vec4<f32>,
    @location(9) tint_phase: vec4<f32>, // x = tint shift, y = wind_phase, z = occ_rank, w = proto_id
};

struct VertOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec3<f32>,
    @location(4) light_pos: vec4<f32>,
    @location(5) occ: f32,
    @location(6) proto_id: f32,
    @location(7) wind_w: f32,
};

fn build_inst_mat(inst: InstIn) -> mat4x4<f32> {
    return mat4x4<f32>(inst.m0, inst.m1, inst.m2, inst.m3);
}

struct ShadowOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_shadow(v: VertIn, inst: InstIn) -> ShadowOut {
    let m = build_inst_mat(inst);
    let wp = (m * vec4<f32>(v.pos, 1.0)).xyz;
    var out: ShadowOut;
    out.clip = g.light_view_proj * vec4<f32>(wp, 1.0);
    out.uv = v.uv;
    return out;
}

@fragment
fn fs_shadow_alpha(in: ShadowOut) {
    let a = textureSample(mat_tex, mat_smp, in.uv).a;
    if a < 0.45 {
        discard;
    }
}

@vertex
fn vs_main(v: VertIn, inst: InstIn) -> VertOut {
    let m = build_inst_mat(inst);
    var local_p = v.pos;

    let w_amp = g.sss_color.w;
    if w_amp > 0.001 && v.wind_w > 0.001 {
        let t = g.cam_pos.w + inst.tint_phase.y;
        let sway = sin(t * 1.45 + v.pos.y * 0.7) * 0.08 + sin(t * 3.1 + local_p.x * 2.2) * 0.025;
        local_p.x += sway * v.wind_w * w_amp;
        local_p.z += sway * 0.45 * v.wind_w * w_amp;
    }

    let wp = (m * vec4<f32>(local_p, 1.0)).xyz;
    let wn = normalize((m * vec4<f32>(v.normal, 0.0)).xyz);

    var out: VertOut;
    out.clip = g.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.world_n = wn;
    out.uv = v.uv;

    let tj = inst.tint_phase.x;
    let shift = vec3<f32>(1.0 + tj * 0.16, 1.0 + tj * 0.07, 1.0 - tj * 0.10);
    out.color = v.color * shift;
    out.light_pos = g.light_view_proj * vec4<f32>(wp + wn * 0.012, 1.0);
    out.occ = clamp(inst.tint_phase.z, 0.0, 1.0);
    out.proto_id = inst.tint_phase.w;
    out.wind_w = v.wind_w;
    return out;
}

fn perturb_normal(n: vec3<f32>, wp: vec3<f32>, uv: vec2<f32>, map_n: vec3<f32>, strength: f32) -> vec3<f32> {
    let dp1 = dpdx(wp);
    let dp2 = dpdy(wp);
    let duv1 = dpdx(uv);
    let duv2 = dpdy(uv);
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let max_len = max(dot(t, t), dot(b, b));
    if max_len < 1e-8 {
        return n;
    }
    let invmax = inverseSqrt(max_len);
    let mn = vec3<f32>(map_n.x * strength, map_n.y * strength, map_n.z);
    return normalize(t * (invmax * mn.x) + b * (invmax * mn.y) + n * mn.z);
}

fn pcf_shadow(lp: vec4<f32>, ndotl: f32, world_pos: vec3<f32>) -> f32 {
    let proj = lp.xyz / max(lp.w, 1e-5);
    let uv = vec2<f32>(proj.x * 0.5 + 0.5, -proj.y * 0.5 + 0.5);
    if uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || proj.z < 0.0 || proj.z > 1.0 {
        return 1.0;
    }
    let bias = max(0.0024 * (1.0 - ndotl), 0.0007);
    let texel = 1.0 / 2048.0;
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
    return sum / 16.0;
}

fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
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
            return vec4<f32>(col * ndl, 1.0);
        } else if diag_mode == 2 {
            // Synthetic Silviculture Prototype Cluster IDs
            let pcol = select(vec3<f32>(0.34, 0.30, 0.26), proto_pastel(in.proto_id), is_foliage || is_accent);
            return vec4<f32>(pcol * ndl, 1.0);
        } else if diag_mode == 3 {
            // Branch Order / Wind Weight X-Ray
            let col = heatmap_color(in.wind_w);
            return vec4<f32>(col * (0.55 + 0.45 * ndl), 1.0);
        } else if diag_mode == 4 {
            // Voxel Light / Occlusion Rank Slice (deep indigo interior core -> teal -> bright gold/red sunlit tips!)
            let occ_t = select(
                clamp(in.world_pos.y / 14.0 * 0.52 + length(in.world_pos.xz) * 0.06, 0.04, 0.55),
                clamp((in.occ - 0.10) / 0.85, 0.0, 1.0),
                is_foliage || is_accent,
            );
            let col = heatmap_color(occ_t);
            return vec4<f32>(col * (0.48 + 0.52 * ndl), 1.0);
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
        if tex_rgba.a < 0.45 {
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
        // Two-sided foliage variation: cooler, slightly matte lighter underside (silvery-sage on pale olive leaves!)
        if !is_front {
            let is_olive_like = g.bark_base.r > 0.14 && g.bark_base.b > 0.11 && g.bark_base.g < 0.30;
            if is_olive_like {
                albedo = mix(albedo * vec3<f32>(0.92, 1.04, 0.96), vec3<f32>(0.42, 0.46, 0.40), 0.38);
            } else {
                albedo = albedo * vec3<f32>(0.88, 1.06, 0.94);
            }
            rough = clamp(rough + 0.20, 0.48, 0.95);
        }
        n = perturb_normal(n, in.world_pos, in.uv, map_n, 2.35);
        sss_mask = textureSample(sss_tex, mat_smp, in.uv).r;
    } else if is_accent {
        // Dual-frequency procedural micro-grain + 3D organic bump normal (kills plastic/clay sheen on fungi/succulents/cacti!)
        let wp = in.world_pos;
        let micro = sin(wp.x * 38.0 + wp.y * 23.0) * cos(wp.z * 31.0);
        let micro2 = sin(wp.x * 112.0 - wp.z * 97.0) * cos(wp.y * 89.0);
        let grain = micro * 0.62 + micro2 * 0.38;
        let bump_h = micro * 0.0045 + micro2 * 0.0022;
        let bn_x = dpdx(bump_h);
        let bn_y = dpdy(bump_h);
        let dp1 = dpdx(wp);
        let dp2 = dpdy(wp);
        let bump_n = cross(dp2, n) * bn_x + cross(n, dp1) * bn_y;
        n = normalize(n - bump_n * 18.0);
        let warm_bounce = select(1.0, 1.16, in.color.r > 0.65 && in.color.g > 0.35 && in.color.b < 0.25);
        albedo = in.color * (0.89 + 0.11 * grain) * warm_bounce;
        let is_crimson_cap = in.color.r > 0.42 && in.color.g < 0.20 && in.color.b < 0.12;
        let is_gold_petal = in.color.r > 0.72 && in.color.g > 0.52 && in.color.b < 0.24;
        rough = select(
            select(0.80 + 0.12 * grain, 0.66 + 0.10 * grain, is_gold_petal),
            clamp(0.46 + 0.12 * grain, 0.36, 0.60),
            is_crimson_cap,
        );
    } else {
        // Seamless world-metric Triplanar blend on horizontal root flares & SDF crotches (ZERO clay UV stretching!)
        let uv_tex = textureSample(mat_tex, mat_smp, in.uv).rgb;
        let uv_orm = textureSample(orm_tex, mat_smp, in.uv).rgb;
        let uv_rn = textureSample(norm_tex, mat_smp, in.uv).xyz * 2.0 - 1.0;
        let uv_mn = vec3<f32>(uv_rn.x, -uv_rn.y, uv_rn.z);

        let top_uv = in.world_pos.xz * 1.15;
        let tri_tex = textureSample(mat_tex, mat_smp, top_uv).rgb;
        let tri_orm = textureSample(orm_tex, mat_smp, top_uv).rgb;
        let tri_rn = textureSample(norm_tex, mat_smp, top_uv).xyz * 2.0 - 1.0;
        let tri_mn = vec3<f32>(tri_rn.x, -tri_rn.y, tri_rn.z);

        let tri_w = select(smoothstep(0.38, 0.82, abs(n.y)), 0.0, g.diag.z > 0.5);
        let tex = mix(uv_tex, tri_tex, tri_w);
        let orm = mix(uv_orm, tri_orm, tri_w);
        let map_n = normalize(mix(uv_mn, tri_mn, tri_w));

        // Species sRGB bark_albedo.png modulated by normalized vertex color ratio (preserves copper upper bark, dark birch base & moss!)
        let base_ref = max(g.bark_base.rgb, vec3<f32>(0.04));
        let rel_tint = clamp(in.color / base_ref, vec3<f32>(0.025), vec3<f32>(4.5));
        albedo = tex * rel_tint;
        ao = orm.r;
        rough = orm.g;
        let n_uv = perturb_normal(n, in.world_pos, in.uv, uv_mn, 2.25);
        let n_tri = perturb_normal(n, in.world_pos, top_uv, tri_mn, 2.05);
        n = normalize(mix(n_uv, n_tri, tri_w));
    }

    let ndotl = max(dot(n, l), 0.0);
    let shadow = pcf_shadow(in.light_pos, ndotl, in.world_pos);

    // Rich outdoor sunlight + cool sky fill + grounded bounce modulated by real cavity AO!
    let sun_col = vec3<f32>(1.0, 0.93, 0.80) * g.sun_dir.w;
    let sky_amb = vec3<f32>(0.21, 0.29, 0.42);
    let gnd_amb = vec3<f32>(0.09, 0.09, 0.07);
    let occ_term = (0.36 + 0.64 * clamp(in.occ, 0.18, 1.0)) * (0.35 + 0.65 * ao);
    let hemi = mix(gnd_amb, sky_amb, n.y * 0.5 + 0.5) * occ_term;

    // GGX-inspired specular + soft grazing fuzz/sheen for velvety leaves & dusty succulents
    let h = normalize(l + v);
    let spec_pow = mix(96.0, 5.0, rough * rough);
    let ndotv = max(dot(n, v), 0.0);
    let fresnel = 0.03 + 0.97 * pow(1.0 - ndotv, 5.0);
    let spec = pow(max(dot(n, h), 0.0), spec_pow) * (0.26 + 0.46 * fresnel) * (1.0 - rough * 0.78);
    let sheen = select(0.0, pow(1.0 - ndotv, 3.0) * 0.06, is_foliage || is_accent);

    let spec_weight = select(0.30, mix(0.24, 0.06, clamp((rough - 0.24) / 0.45, 0.0, 1.0)), is_foliage);
    // Micro-cavity self-shadowing inside deep bark chasms keeps deep fissures crisp dark even in direct sun!
    let direct_ao = select(0.24 + 0.76 * ao, 0.70 + 0.30 * ao, is_foliage || is_ground || is_accent);
    var lit = albedo * (hemi + sun_col * ndotl * shadow * 0.92 * direct_ao)
        + sun_col * spec * shadow * spec_weight * direct_ao
        + sky_amb * sheen * ao;

    // Thickness-masked backlit Foliage Subsurface Scattering (SSS)
    if is_foliage {
        let back = pow(clamp(dot(v, -l + n * 0.28), 0.0, 1.0), 2.8);
        let wrap = max(dot(-n, l) * 0.45 + 0.45, 0.0);
        let sss = g.sss_color.xyz * sun_col * (back * 0.95 + wrap * 0.14) * sss_mask * (0.28 + 0.72 * shadow) * occ_term;
        lit += sss * 0.95;
    } else if is_accent && in.color.r > 0.72 && in.color.g > 0.52 && in.color.b < 0.24 {
        // Warm golden translucent petal wrap-SSS for vibrant sunlit sunflowers!
        let wrap = max(dot(n, l) * 0.5 + 0.5, 0.0);
        lit += in.color * sun_col * (0.34 + 0.36 * wrap);
    }

    let cam_dist = length(in.world_pos - g.cam_pos.xyz);
    let horiz_col = vec3<f32>(0.50, 0.60, 0.72);
    if is_ground {
        let g_fade = smoothstep(26.0, 62.0, length(in.world_pos.xz));
        let mapped_g = aces_tonemap(lit * 0.92);
        let srgb_g = pow(mapped_g, vec3<f32>(1.0 / 2.2));
        return vec4<f32>(mix(srgb_g, horiz_col, g_fade), 1.0);
    }

    let fog = clamp(1.0 - exp(-max(cam_dist - 40.0, 0.0) * 0.008), 0.0, 0.35);
    let mapped = aces_tonemap(lit * 0.92);
    let srgb = mix(pow(mapped, vec3<f32>(1.0 / 2.2)), horiz_col, fog);
    return vec4<f32>(srgb, 1.0);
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
    out.clip = vec4<f32>(pos[idx], 0.9999, 1.0);
    out.uv = pos[idx] * 0.5 + 0.5;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let t = clamp(in.uv.y, 0.0, 1.0);
    let horizon = vec3<f32>(0.50, 0.60, 0.72);
    let zenith = vec3<f32>(0.18, 0.32, 0.52);
    let ground = vec3<f32>(0.36, 0.42, 0.48);
    let sky = select(mix(ground, horizon, t * 2.6), mix(horizon, zenith, pow((t - 0.38) / 0.62, 0.78)), t >= 0.38);
    return vec4<f32>(sky, 1.0);
}
