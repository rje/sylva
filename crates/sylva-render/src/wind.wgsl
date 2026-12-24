// Moves a vertex of a Sylva plant. No state: the same inputs always give the same place, so every pass and the previous frame can
// ask again. The twin of `sylva-core/src/wind.rs`, line for line: change both or neither.

struct SylvaWind {
    dir: vec3f,     // horizontal unit vector, already turned into the plant's own space
    speed: f32,     // metres per second, averaged over some minutes
    delay: f32,     // seconds until the gust reaches this plant: dot(world position, world dir) / max(speed, 1)
    time: f32,      // seconds, wrapped at 1024
    size: f32,      // the plant's height as a share of the screen's height
    gain: f32,      // 6, the default of the Rust twin
    seed: u32,      // one per placed plant
    base: u32,      // first element of this plant's block in sylva_rows
};
struct SylvaPoint { pos: vec3f, nrm: vec3f, tan: vec3f };

// Block: [0] = height, longest leaf stroke (m), twig angle (rad), row count
//        [1],[2] = where on the trunk the foliage hangs, at 8 heights
//        [3 + 4i ..] = row i: (foot, compliance) (q1, frequency) (q2, parent) (q3, g on the parent)
// parent: -1 trunk, -2 a stem of a plant without a trunk
@group(2) @binding(0) var<storage, read> sylva_rows: array<vec4f>;

const SYLVA_TAU: f32 = 6.2831853;

fn sylva_hash(a: u32, b: u32) -> f32 {
    let s: u32 = (a * 1664525u + b) * 747796405u + 2891336453u;
    let w: u32 = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return f32(((w >> 22u) ^ w) >> 8u) / 16777216.0;
}
// A sine whose rate is a whole number of turns per 1024 s, so wrapping the clock does not show.
fn sylva_osc(rate: f32, t: f32, phase: f32) -> f32 {
    let turns: f32 = round(rate * 1024.0) / 1024.0 * t;
    return sin(SYLVA_TAU * (fract(turns) + phase));
}
// Rotates v by the rotation vector w. Exact rotation for any w; the angle is right to third order.
fn sylva_turn(v: vec3f, w: vec3f) -> vec3f {
    let h: vec3f = 0.5 * w * (1.0 + dot(w, w) / 12.0);
    let c: vec3f = cross(h, v);
    return v + 2.0 / (1.0 + dot(h, h)) * (c + cross(h, c));
}
fn sylva_limb_share(size: f32) -> f32 { return smoothstep(0.06, 0.12, size); }

// How much of its own motion a row keeps at this size.
fn sylva_share(at: u32, size: f32) -> f32 {
    let parent: f32 = sylva_rows[at + 2u].w;
    let reach: f32 = length(2.0 * sylva_rows[at + 1u].xyz + 3.0 * sylva_rows[at + 2u].xyz + 4.0 * sylva_rows[at + 3u].xyz);
    if (parent > -1.5 && parent < -0.5) { return 1.0; }
    if (parent < 0.0 || reach == 0.0) { return sylva_limb_share(size); }
    return sylva_limb_share(size) * smoothstep(0.01, 0.02, size * reach / sylva_rows[0].x);
}

struct SylvaBeat { along: f32, across: f32, bob: f32 };
fn sylva_beat(rate: f32, ph: f32, t: f32) -> vec3f {
    let along: f32 = 0.6 * sylva_osc(rate, t, ph) + 0.4 * sylva_osc(1.37 * rate, t, 2.1 * ph);
    return vec3f(along, sylva_osc(0.91 * rate, t, 3.7 * ph), sylva_osc(1.13 * rate, t, 5.3 * ph));
}

// Rotation vector of a row's tip.
fn sylva_sway(row: u32, w: SylvaWind) -> vec3f {
    let at: u32 = w.base + 3u + 4u * row;
    let r0: vec4f = sylva_rows[at];
    let r1: vec4f = sylva_rows[at + 1u];
    let r2: vec4f = sylva_rows[at + 2u];
    let r3: vec4f = sylva_rows[at + 3u];
    let trunk: bool = r2.w > -1.5 && r2.w < -0.5;
    let axis: vec3f = normalize(2.0 * r1.xyz + 3.0 * r2.xyz + 4.0 * r3.xyz + vec3f(0.0, 1e-6, 0.0));
    let lean: f32 = w.gain * r0.w * w.speed * w.speed / (1.0 + w.speed / 5.0);
    let t: f32 = w.time - w.delay;
    let own: f32 = sylva_hash(w.seed, 0u);
    let gust: f32 = 0.5 + 0.3 * sylva_osc(0.084, t, own) + 0.2 * sylva_osc(0.202, t, 2.0 * own + 0.27);
    var b: vec3f = sylva_beat(r1.w, sylva_hash(w.seed, row + 1u), w.time);
    if (r2.w < -1.5) {
        // Fronds and shoots sway each in their own time, until one card stands for several of them.
        b = mix(sylva_beat(sylva_rows[w.base + 4u].w, own, w.time), b, smoothstep(0.25, 0.5, w.size));
    }
    let side: vec3f = vec3f(-w.dir.z, 0.0, w.dir.x);
    let push: vec3f = w.dir * (0.4 + 0.6 * gust + 0.5 * gust * b.x) + side * (0.35 * gust * b.y) + vec3f(0.0, 0.35 * gust * b.z, 0.0);
    let v: vec3f = cross(axis, push) * lean;
    let most: f32 = select(0.30, 0.12, trunk);
    return v / sqrt(1.0 + dot(v, v) / (most * most)) * sylva_share(at, w.size);
}

fn sylva_carry(p: SylvaPoint, row: u32, g: f32, w: SylvaWind) -> SylvaPoint {
    let at: u32 = w.base + 3u + 4u * row;
    let q: vec3f = sylva_rows[at].xyz
        + g * (sylva_rows[at + 1u].xyz + g * (sylva_rows[at + 2u].xyz + g * sylva_rows[at + 3u].xyz));
    let turn: vec3f = g * sylva_sway(row, w);
    return SylvaPoint(q + sylva_turn(p.pos - q, turn), sylva_turn(p.nrm, turn), sylva_turn(p.tan, turn));
}

// Where on the trunk hangs what is seen at this height, on average.
fn sylva_far_share(height01: f32, base: u32) -> f32 {
    let x: f32 = clamp(height01 * 8.0 - 0.5, 0.0, 7.0);
    let k: u32 = min(u32(x), 6u);
    let lo: f32 = sylva_rows[base + 1u + k / 4u][k % 4u];
    let hi: f32 = sylva_rows[base + 1u + (k + 1u) / 4u][(k + 1u) % 4u];
    // Nothing at the foot moves, whatever the profile says there.
    return mix(lo, hi, x - f32(k)) * smoothstep(0.0, 0.06, height01);
}

// An upward direction from six bits: the upper half of an octahedron, eight steps each way.
fn sylva_across(bits: u32) -> vec3f {
    let q: vec2f = vec2f(f32((bits >> 3u) & 7u), f32(bits & 7u)) * (2.0 / 7.0) - 1.0;
    let p: vec2f = vec2f(q.x + q.y, q.x - q.y) * 0.5;
    return normalize(vec3f(p.x, 1.0 - abs(p.x) - abs(p.y), p.y));
}

// p is a vertex at rest, in the plant's space. at = (row, g). twig = its share of the twig's turn. leaf = its share of the longest
// stroke, across the way it flutters, beat 0 to 1. Of a mesh in the plant's space these are TEXCOORD_2 and TEXCOORD_3 as they are.
fn sylva_move(p_in: SylvaPoint, row_in: u32, g_in: f32, twig_share: f32, leaf: f32, across: vec3f, beat: f32, w: SylvaWind) -> SylvaPoint {
    var p: SylvaPoint = p_in;
    let head: vec4f = sylva_rows[w.base];
    let height01: f32 = p.pos.y / head.x;
    var row: i32 = i32(row_in);
    var g: f32 = g_in;
    let gale: f32 = clamp(w.speed / 9.0, 0.0, 1.0);

    // Leaf: across its blade, so its outline hardly changes length. Never more than 0.4 px once the plant is small.
    let cap: f32 = 0.4 * head.x / (1080.0 * max(w.size, 0.01));
    let full: f32 = leaf * head.y * gale;
    let stroke: f32 = mix(min(full, cap), full, smoothstep(0.5, 0.75, w.size));
    p.pos = p.pos + across * (stroke * sylva_osc(3.0 + 3.0 * beat, w.time, beat + sylva_hash(w.seed, 77u)));

    // Twig: turns about the point of the limb that carries it.
    let twig: f32 = twig_share * head.z * gale * smoothstep(0.5, 0.75, w.size);
    if (twig > 0.0) {
        let at: u32 = w.base + 3u + 4u * row_in;
        let c: vec3f = sylva_rows[at].xyz + g * (2.0 * sylva_rows[at + 1u].xyz
            + g * (3.0 * sylva_rows[at + 2u].xyz + g * 4.0 * sylva_rows[at + 3u].xyz));
        let id: u32 = row_in * 4096u + u32(g * 4095.0);
        let a: f32 = sylva_osc(1.6 + 0.8 * sylva_hash(id, 1u), w.time, sylva_hash(id, w.seed));
        let b: f32 = sylva_osc(1.3 + 0.8 * sylva_hash(id, 2u), w.time, sylva_hash(id, w.seed + 1u));
        let turn: vec3f = twig * 0.4 * vec3f(a * w.dir.z, 0.5 * (a + b), b - a * w.dir.x);
        p = SylvaPoint(c + sylva_turn(p.pos - c, turn), sylva_turn(p.nrm, turn), sylva_turn(p.tan, turn));
    }
    // Limb, then what carries the limb, then the trunk. The smaller the plant, the more its trunk moves everything at one height
    // alike, as the impostor does.
    let near: f32 = sylva_limb_share(w.size);
    for (var i: i32 = 0; i < 4; i = i + 1) {
        if (row < 0) { break; }
        let at: u32 = w.base + 3u + 4u * u32(row);
        let parent: f32 = sylva_rows[at + 2u].w;
        if (near < 1.0 && parent == -1.0) { g = mix(sylva_far_share(height01, w.base), g, near); }
        p = sylva_carry(p, u32(row), g, w);
        g = sylva_rows[at + 3u].w;
        row = i32(round(parent));
    }
    return p;
}

// The impostor and any other far stand-in. height01 = height above the ground / plant height.
fn sylva_move_far(pos: vec3f, height01: f32, w: SylvaWind) -> vec3f {
    if (sylva_rows[w.base + 5u].w < -1.5) { return pos; }
    let p: SylvaPoint = SylvaPoint(pos, vec3f(0.0, 1.0, 0.0), vec3f(1.0, 0.0, 0.0));
    return sylva_carry(p, 0u, sylva_far_share(height01, w.base), w).pos;
}
