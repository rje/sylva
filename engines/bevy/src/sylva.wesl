// StandardMaterial plus what Bevy leaves out of a Sylva plant: light that shines through leaves, and the share of the
// sky that the plant itself hides. The same sums as `shade` in crates/sylva-render/src/shader.wgsl.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::{get_tag, get_world_from_local},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{
        alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing, winding_corrected_front_facing,
    },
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

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var uv = vec2<f32>(0.0);
@if(VERTEX_UVS_A)
    uv = in.uv;
    // Before anything can discard the pixel, which its neighbours need for their mip level.
    let mask = textureSample(through_texture, through_sampler, uv).a;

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
    pbr.world_normal = surface;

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

    if through.w > 0.0 {
        // The light that falls on the other side, as a matte surface there would reflect it.
        var back = pbr;
        back.material.base_color = vec4<f32>(pbr.material.base_color.rgb * through.rgb * mask, 1.0);
        back.material.metallic = 0.0;
        back.material.reflectance = vec3<f32>(0.0);
        back.material.perceptual_roughness = 1.0;
        back.material.emissive = vec4<f32>(0.0);
        back.world_normal = -surface;
        back.N = -pbr.N;
        back.V = back.N;
        back.diffuse_occlusion = ao * sky.y;
        back.specular_occlusion = 0.0;
        color = vec4<f32>(color.rgb + apply_pbr_lighting(back).rgb, color.a);
    }

    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
