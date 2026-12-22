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
    crown_c: vec4<f32>,        // xyz crown centre, w = extinction per metre
    crown_h: vec4<f32>,        // xyz crown half extents, w = 1 when the plant has a canopy
    imp: vec4<f32>,            // xyz impostor sphere centre, w = radius
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_smp: sampler_comparison;

@group(1) @binding(0) var mat_tex: texture_2d<f32>;   // sRGB Albedo
@group(1) @binding(1) var mat_smp: sampler;
@group(1) @binding(2) var norm_tex: texture_2d<f32>;  // Linear Normal
@group(1) @binding(3) var orm_tex: texture_2d<f32>;   // Linear ORM: R=AO, G=Roughness, B=Metallic
@group(1) @binding(4) var sss_tex: texture_2d<f32>;   // Linear Thickness / SSS mask

// Canopy sky visibility: one function of position, so every representation of a plant is lit alike.
fn crown_ambient(p: vec3<f32>) -> f32 {
    if g.crown_h.w < 0.5 {
        return 1.0;
    }
    let r = min(length((p - g.crown_c.xyz) / g.crown_h.xyz), 1.0);
    return 0.38 + 0.62 * r * r;
}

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
    out.uv = vec2<f32>(v.uv.x, 1.0 - v.uv.y); // textures and UVs are v-up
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
    out.uv = vec2<f32>(v.uv.x, 1.0 - v.uv.y); // textures and UVs are v-up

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
        n = perturb_normal(n, in.world_pos, in.uv, map_n, 1.0);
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
        let n_uv = perturb_normal(n, in.world_pos, in.uv, uv_mn, 1.0);
        let n_tri = perturb_normal(n, in.world_pos, top_uv, tri_mn, 1.0);
        n = normalize(mix(n_uv, n_tri, tri_w));
    }

    let ndotl = max(dot(n, l), 0.0);
    let shadow = pcf_shadow(in.light_pos, ndotl, in.world_pos);

    let kind = select(select(select(0, 2, is_accent), 1, is_foliage), 3, is_ground);
    let sky_vis = select(crown_ambient(in.world_pos), 1.0, is_ground);
    let lit = shade(albedo, n, v, ao, sky_vis, rough, sss_mask, shadow, kind);

    if is_ground {
        let g_fade = smoothstep(26.0, 62.0, length(in.world_pos.xz));
        let srgb_g = pow(aces_tonemap(lit * 0.92), vec3<f32>(1.0 / 2.2));
        return vec4<f32>(mix(srgb_g, vec3<f32>(0.50, 0.60, 0.72), g_fade), 1.0);
    }
    return vec4<f32>(finish(lit, in.world_pos), 1.0);
}

// kind: 0 = bark, 1 = foliage, 2 = accent, 3 = ground
fn shade(albedo: vec3<f32>, n: vec3<f32>, v: vec3<f32>, ao: f32, sky_vis: f32, rough: f32, sss_mask: f32, shadow: f32, kind: i32) -> vec3<f32> {
    let l = normalize(g.sun_dir.xyz);
    let ndotl = max(dot(n, l), 0.0);
    let sun_col = vec3<f32>(1.0, 0.93, 0.80) * g.sun_dir.w;
    let sky_amb = vec3<f32>(0.21, 0.29, 0.42);
    let gnd_amb = vec3<f32>(0.09, 0.09, 0.07);
    let hemi = mix(gnd_amb, sky_amb, n.y * 0.5 + 0.5) * sky_vis * ao;

    let h = normalize(l + v);
    let ndotv = max(dot(n, v), 0.0);
    let spec_pow = mix(96.0, 5.0, rough * rough);
    let fresnel = 0.03 + 0.97 * pow(1.0 - ndotv, 5.0);
    let spec = pow(max(dot(n, h), 0.0), spec_pow) * (0.26 + 0.46 * fresnel) * (1.0 - rough * 0.78);
    let is_fol = kind == 1;
    let sheen = select(0.0, pow(1.0 - ndotv, 3.0) * 0.06, is_fol || kind == 2);
    let spec_weight = select(0.30, mix(0.24, 0.06, clamp((rough - 0.24) / 0.45, 0.0, 1.0)), is_fol);
    let direct_ao = select(0.70 + 0.30 * ao, 0.24 + 0.76 * ao, kind == 0);
    var lit = albedo * (hemi + sun_col * ndotl * shadow * 0.92 * direct_ao)
        + sun_col * spec * shadow * spec_weight * direct_ao
        + sky_amb * sheen * ao * sky_vis;
    if is_fol {
        // Light through the blade carries the blade's own colour.
        let through = albedo * vec3<f32>(1.9, 2.0, 0.9);
        let back = pow(clamp(dot(v, -l + n * 0.28), 0.0, 1.0), 2.8);
        let wrap = max(dot(-n, l) * 0.45 + 0.45, 0.0);
        lit += through * sun_col * (back * 0.80 + wrap * 0.16) * sss_mask * (0.12 + 0.88 * shadow) * (0.5 + 0.5 * sky_vis);
    }
    return lit;
}

fn finish(lit: vec3<f32>, wp: vec3<f32>) -> vec3<f32> {
    // Fog keys off world scale, never off the representation being drawn.
    let cam_dist = length(wp - g.cam_pos.xyz);
    let fog = select(clamp(1.0 - exp(-max(cam_dist - 40.0, 0.0) * 0.008), 0.0, 0.35), 0.0, g.diag.w > 0.5);
    let srgb = pow(aces_tonemap(lit * 0.92), vec3<f32>(1.0 / 2.2));
    return mix(srgb, vec3<f32>(0.50, 0.60, 0.72), fog);
}

// ---------------------------------------------------------------------------------------------
// Hemi-octahedral impostor. Bind group 1: albedo+coverage, object normal (rgb) + depth (a), ORM, SSS.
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

// The atlas already holds depth seen from (nearly) the sun's direction: use it as the shadow map.
// Works for any crown shape and needs no extra pass, so LOD-swapped plants keep their light and dark sides.
fn imp_shadow(p: vec3<f32>, l: vec3<f32>) -> f32 {
    let cell = round(imp_grid(l));
    let fr = imp_frame(cell);
    let rad = g.imp.w;
    let h = dot(p, fr.f);
    let q0 = vec2<f32>(dot(p, fr.r), dot(p, fr.u)) / rad * 0.5 + 0.5;
    var lit = 0.0;
    for (var k = 0; k < 8; k++) {
        let a = f32(k) * 2.3999632;
        let q = q0 + vec2<f32>(cos(a), sin(a)) * sqrt((f32(k) + 0.5) / 8.0) * 0.012;
        let uv = imp_uv(cell, q);
        let cov = textureSampleLevel(mat_tex, mat_smp, uv, 0.0).a;
        let d = (textureSampleLevel(norm_tex, mat_smp, uv, 0.0).a * 2.0 - 1.0) * rad;
        // Soft depth test: foliage a little behind the lit surface still receives light through gaps.
        lit += 1.0 - cov * smoothstep(0.02, 0.13, (d - h) / rad);
    }
    return lit / 8.0;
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
    var sss = 0.0;
    var pos = vec3<f32>(0.0);
    for (var i = 0; i < 3; i++) {
        let hit = imp_hit(cells[i], ro, rd, lod);
        let c = textureSampleLevel(mat_tex, mat_smp, hit.uv, lod);
        let w = ws[i] * c.a * hit.inside;
        alpha += w;
        col += c.rgb * w;
        nrm += (textureSampleLevel(norm_tex, mat_smp, hit.uv, lod).xyz * 2.0 - 1.0) * w;
        orm += textureSampleLevel(orm_tex, mat_smp, hit.uv, lod).rgb * w;
        sss += textureSampleLevel(sss_tex, mat_smp, hit.uv, lod).r * w;
        pos += hit.p * w;
    }
    if alpha < 0.45 {
        discard;
    }
    let k = 1.0 / alpha;
    let wp = pos * k + g.imp.xyz;
    let v = -rd;
    var n = normalize(nrm * k + vec3<f32>(0.0, 1e-4, 0.0));
    let sky_vis = crown_ambient(wp);
    let ao = clamp(orm.r * k / sky_vis, 0.0, 1.0);
    let mask = sss * k;
    let shadow = imp_shadow(wp - g.imp.xyz, normalize(g.sun_dir.xyz));
    let lit = shade(col * k, n, v, ao, sky_vis, orm.g * k, mask, shadow, select(0, 1, mask > 0.25));
    let clip = g.view_proj * vec4<f32>(wp, 1.0);
    return ImpFragOut(vec4<f32>(finish(lit, wp), 1.0), clamp(clip.z / clip.w, 0.0, 1.0));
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
    if textureSample(mat_tex, mat_smp, in.uv).a < 0.45 {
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
