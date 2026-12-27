// StandardMaterial plus what Bevy leaves out of a Sylva plant: light that shines through leaves, and the share of the
// sky that the plant itself hides. The same sums as `shade` in crates/sylva-render/src/shader.wgsl.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::{get_tag, get_world_from_local},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{
        alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing, winding_corrected_front_facing,
    },
    mesh_view_bindings::{lights, view},
    pbr_bindings::{normal_map_texture, normal_map_sampler},
    shadows::fetch_directional_shadow,
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

// rgb = colour of the light that shines through, relative to the leaf's own colour; w = 1 for leaves.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> through: vec4<f32>;
// The alpha channel says how much light each spot lets through.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var through_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var through_sampler: sampler;
// Two for each twig: how open the sky is around it (w on average, xyz more of it in that direction), and its own shade of
// colour. The first twig is wide open and has none.
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<storage, read> twig_sky: array<vec4<f32>>;

// Mean of max(n.l, 0) over surfaces whose directions average to a vector as long as `agree`, with `x` between its direction
// and the light's.
fn mean_sun(agree: f32, x: f32) -> f32 {
    let half = 0.25 * (1.0 + x);
    return select(mix(0.25, half, 2.0 * agree), mix(half, max(x, 0.0), 2.0 * agree - 1.0), agree > 0.5);
}

// The highlight of glTF's materials. `a2`: the fourth power of the roughness.
fn glint(a2: f32, nl: f32, nv: f32, nh: f32, vh: f32) -> f32 {
    let lobe = nh * nh * (a2 - 1.0) + 1.0;
    let vis = 0.5 / max(nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2), 0.0001);
    return a2 / (lobe * lobe) * vis * (0.04 + 0.96 * pow(1.0 - vh, 5.0)) * nl;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var uv = vec2<f32>(0.0);
@if(VERTEX_UVS_A)
    uv = in.uv;
    // Before anything can discard the pixel, which its neighbours need for their mip level.
    let mask = textureSample(through_texture, through_sampler, uv).a;
    // A pixel of a card stands for many leaves or spines. The more their directions differ, the shorter is the normal there,
    // but Bevy stretches it to full length and lights them like one flat surface.
    var agree = 1.0;
@if(STANDARD_MATERIAL_NORMAL_MAP && VERTEX_UVS_A)
    agree = clamp(length(textureSample(normal_map_texture, normal_map_sampler, uv).xyz * 2.0 - 1.0), 0.05, 1.0);

@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color *= twig_sky[2u * get_tag(in.instance_index) + 1u];
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);

    var out: FragmentOutput;
    if (pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u {
        out.color = main_pass_post_lighting_processing(pbr, pbr.material.base_color);
        return out;
    }

    let front = winding_corrected_front_facing(pbr.flags, is_front);
    let surface = normalize(in.world_normal) * select(-1.0, 1.0, front);
    // Bevy leaves this normal unturned on the back of a mesh with tangents, and moves the shadow lookup along it: into
    // the leaf instead of away from it.
    // Its length says how far. Bevy always goes the whole way, and past a needle or a spine that lies close by. A surface
    // needs that only as far as it is tilted to the sun.
    var step = 1.0;
    if lights.n_directional_lights > 0u {
        step = min(1.2 * length(cross(surface, lights.directional_lights[0].direction_to_light)), 1.0);
    }
    pbr.world_normal = surface * step;

    // x = open sky on the side we see, y = on the other side.
    var own = vec2<f32>(1.0);
@if(VERTEX_UVS_B)
    own = select(in.uv_b.yx, in.uv_b, front);
    let twig = twig_sky[2u * get_tag(in.instance_index)];
    let m = get_world_from_local(in.instance_index);
    let local = normalize(surface * mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz));
    let toward = dot(twig.xyz, local);
    let around = max(vec2<f32>(twig.w + toward, twig.w - toward), vec2<f32>(0.0));
    let sky = clamp(own * around, vec2<f32>(0.0), vec2<f32>(1.0));

    let ao = pbr.diffuse_occlusion;
    pbr.diffuse_occlusion = ao * sky.x;
    pbr.specular_occlusion = ao.r * sky.x;
    var color = apply_pbr_lighting(pbr);

    // What they get from the sun on average, in place of what one surface gets.
    let view_z = dot(vec4<f32>(
        view.view_from_world[0].z, view.view_from_world[1].z, view.view_from_world[2].z, view.view_from_world[3].z,
    ), in.world_position);
    for (var i = 0u; agree < 0.99 && i < lights.n_directional_lights; i++) {
        let light = &lights.directional_lights[i];
        let x = dot(pbr.N, (*light).direction_to_light);
        let sun = (*light).color.rgb * view.exposure / 3.14159265;
        let near = mean_sun(agree, x) - max(x, 0.0);
        let far = mean_sun(agree, -x) - max(-x, 0.0);
        if max(sun.r, max(sun.g, sun.b)) <= 0.0 {
            continue;
        }
        let near_shadow = fetch_directional_shadow(i, in.world_position, surface * step, view_z, in.position.xy);
        // Leaves that face different ways also spread a highlight.
        let half = normalize((*light).direction_to_light + pbr.V);
        let nl = max(x, 0.0);
        let nh = clamp(dot(pbr.N, half), 0.0, 1.0);
        let vh = clamp(dot(pbr.V, half), 0.0, 1.0);
        let nv = max(abs(dot(pbr.N, pbr.V)), 0.001);
        let a2 = pow(max(pbr.material.perceptual_roughness, 0.09), 4.0);
        let wide = min(a2 + 2.0 * (1.0 - agree) / agree, 1.0);
        let shine = glint(wide, nl, mix(0.5, nv, agree), nh, vh) - glint(a2, nl, nv, nh, vh);
        let matte = pbr.material.base_color.rgb * (1.0 - pbr.material.metallic);
        var extra = (matte * near * 0.96 + shine) * near_shadow;
        if through.w > 0.0 {
            let far_shadow = fetch_directional_shadow(i, in.world_position, -surface * step, view_z, in.position.xy);
            extra += matte * through.rgb * mask * far * far_shadow;
        }
        color = vec4<f32>(max(color.rgb + sun * extra, vec3<f32>(0.0)), color.a);
    }

    if through.w > 0.0 {
        // The light that falls on the other side, as a matte surface there would reflect it.
        var back = pbr;
        back.material.base_color = vec4<f32>(pbr.material.base_color.rgb * through.rgb * mask, 1.0);
        back.material.metallic = 0.0;
        back.material.reflectance = vec3<f32>(0.0);
        back.material.perceptual_roughness = 1.0;
        back.material.emissive = vec4<f32>(0.0);
        back.world_normal = -surface * step;
        back.N = -pbr.N;
        // Nearly straight on. Exactly so, rounding can make their product more than 1, of which Bevy cannot take a power.
        let beside = normalize(cross(back.N, select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(back.N.x) > 0.7)));
        back.V = normalize(back.N + 0.02 * beside);
        back.diffuse_occlusion = ao * sky.y;
        back.specular_occlusion = 0.0;
        color = vec4<f32>(color.rgb + apply_pbr_lighting(back).rgb, color.a);
    }

    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
