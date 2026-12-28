// What is in front at each pixel: part, place, triangle and height. Follows `Squeeze` in sylva-mesh/src/raster.rs.
struct View { rows: array<vec4<f32>, 3>, size: vec2<f32>, every: f32, low: f32, high: f32, reach: f32, wide: f32, pad: f32 }
struct Part { id: u32, cut: f32, texels: f32, pad: f32 }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> layer: array<f32>;
@group(1) @binding(0) var<uniform> part: Part;
@group(1) @binding(1) var<storage, read> positions: array<f32>;
@group(1) @binding(2) var<storage, read> uvs: array<vec2<f32>>;
@group(1) @binding(3) var<storage, read> indices: array<u32>;
@group(1) @binding(4) var<storage, read> places: array<vec4<f32>>;
@group(2) @binding(0) var holes: texture_2d<f32>;
@group(2) @binding(1) var smooth_repeat: sampler;

struct Out {
    @builtin(position) at: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) z: f32,
    @location(2) @interpolate(flat) place: u32,
    @location(3) @interpolate(flat) triangle: u32,
    @location(4) @interpolate(flat) squeeze: vec4<f32>,
}

fn corner(i: u32, place: u32) -> vec3<f32> {
    let p = vec4(positions[i * 3u], positions[i * 3u + 1u], positions[i * 3u + 2u], 1.0);
    let w = vec4(dot(places[place * 3u], p), dot(places[place * 3u + 1u], p), dot(places[place * 3u + 2u], p), 1.0);
    return vec3(dot(view.rows[0], w), dot(view.rows[1], w), dot(view.rows[2], w));
}

fn squeeze(uv: array<vec2<f32>, 3>, s: array<vec3<f32>, 3>) -> vec4<f32> {
    let area = (s[1].x - s[0].x) * (s[2].y - s[0].y) - (s[2].x - s[0].x) * (s[1].y - s[0].y);
    if abs(area) < 1e-7 { return vec4(0.0, 1.0, 0.0, 0.0); }
    let inv = 1.0 / area;
    let a = uv[1] - uv[0];
    let b = uv[2] - uv[0];
    let du = (a * (s[2].y - s[0].y) - b * (s[1].y - s[0].y)) * inv;
    let dv = (a * (s[2].x - s[0].x) - b * (s[1].x - s[0].x)) * inv;
    let sum = dot(du, du) + dot(dv, dv);
    let det = du.x * dv.y - du.y * dv.x;
    let det2 = det * det;
    let major = 0.5 * (sum + sqrt(max(sum * sum - 4.0 * det2, 0.0)));
    let minor = max(det2 / max(major, 1e-20), major / 64.0);
    let lod = 0.5 * log2(max(minor * part.texels, 1e-9));
    var taps = 1.0;
    if lod > -1.0 { taps = clamp(ceil(sqrt(major / max(minor, 1e-20))), 1.0, 8.0); }
    let across = du.x * du.y + dv.x * dv.y;
    var way = vec2(0.0, 1.0);
    if abs(across) > 1e-20 {
        let v = vec2(major - du.y * du.y - dv.y * dv.y, across);
        way = v / max(length(v), 1e-20);
    } else if length(vec2(du.x, dv.x)) > length(vec2(du.y, dv.y)) {
        way = vec2(1.0, 0.0);
    }
    return vec4(lod, taps, way * sqrt(major));
}

@vertex
fn vertex(@builtin(vertex_index) v: u32, @builtin(instance_index) place: u32) -> Out {
    let t = v / 3u;
    var p: vec3<f32>;
    var own = vec2(0.0);
    var narrow = vec4(0.0);
    if part.cut > 0.0 {
        // How the texture is squeezed takes all three corners.
        var s: array<vec3<f32>, 3>;
        var uv: array<vec2<f32>, 3>;
        for (var k = 0u; k < 3u; k++) {
            let i = indices[t * 3u + k];
            s[k] = corner(i, place);
            uv[k] = uvs[i];
        }
        p = s[v % 3u];
        own = uv[v % 3u];
        narrow = squeeze(uv, s);
    } else {
        p = corner(indices[v], place);
    }
    var out: Out;
    let q = (p.xy - 0.5) / view.every + 0.5;
    out.at = vec4(q.x / view.size.x * 2.0 - 1.0, 1.0 - q.y / view.size.y * 2.0, (p.z - view.low) / (view.high - view.low), 1.0);
    out.uv = own;
    out.z = p.z;
    out.place = place;
    out.triangle = t;
    out.squeeze = narrow;
    return out;
}

@fragment
fn fragment(p: Out) -> @location(0) vec4<u32> {
    if view.reach > 0.0 && abs(p.z - layer[u32(p.at.y) * u32(view.wide) + u32(p.at.x)]) > view.reach { discard; }
    if part.cut > 0.0 {
        let taps = u32(p.squeeze.y);
        var sum = 0.0;
        for (var k = 0u; k < taps; k++) {
            let st = p.uv + p.squeeze.zw * ((f32(k) + 1.0) / (p.squeeze.y + 1.0) - 0.5);
            sum += textureSampleLevel(holes, smooth_repeat, vec2(st.x, 1.0 - st.y), max(p.squeeze.x, 0.0)).r;
        }
        if sum / p.squeeze.y < part.cut { discard; }
    }
    return vec4(part.id, p.place, p.triangle, bitcast<u32>(p.z));
}
