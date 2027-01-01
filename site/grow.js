// Draws what grow-worker.js grows. The light is that of Sylva's own renderer, `shade` in crates/sylva-render/src/shader.wgsl.
const $ = s => document.querySelector(s), canvas = $('#view');
const gl = canvas.getContext('webgl2', { antialias: true, alpha: true, premultipliedAlpha: true, powerPreference: 'high-performance' });
const SHADOW = 2048, KINDS = ['bark', 'leaf', 'accent'];

// Matrices by columns, as WebGL wants them.
const times = (a, b) => { const o = new Float32Array(16); for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) for (let k = 0; k < 4; k++) o[4 * c + r] += a[4 * k + r] * b[4 * c + k]; return o };
const sub = (a, b) => a.map((v, i) => v - b[i]), dot = (a, b) => a.reduce((s, v, i) => s + v * b[i], 0), unit = a => { const l = Math.hypot(...a) || 1; return a.map(v => v / l) };
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const look = (eye, at) => { const f = unit(sub(eye, at)), r = unit(cross([0, 1, 0], f)), u = cross(f, r); return new Float32Array([r[0], u[0], f[0], 0, r[1], u[1], f[1], 0, r[2], u[2], f[2], 0, -dot(r, eye), -dot(u, eye), -dot(f, eye), 1]) };
const lens = (fov, wide, near, far) => { const t = 1 / Math.tan(fov / 2), d = near - far; return new Float32Array([t / wide, 0, 0, 0, 0, t, 0, 0, 0, 0, (far + near) / d, -1, 0, 0, 2 * far * near / d, 0]) };
const box = (r, near, far) => new Float32Array([1 / r, 0, 0, 0, 0, 1 / r, 0, 0, 0, 0, -2 / (far - near), 0, 0, 0, -(far + near) / (far - near), 1]);

const CORNER = `#version 300 es
layout(location=0) in vec3 at; layout(location=1) in vec2 uv; layout(location=2) in vec4 way; layout(location=3) in vec4 colour;
layout(location=4) in vec4 r0; layout(location=5) in vec4 r1; layout(location=6) in vec4 r2; layout(location=7) in vec4 tint;
uniform mat4 view; out vec3 world, normal, hue; out vec2 tex; out float open;
void main(){ vec4 p=vec4(at,1.); world=vec3(dot(r0,p),dot(r1,p),dot(r2,p)); normal=normalize(vec3(dot(r0.xyz,way.xyz),dot(r1.xyz,way.xyz),dot(r2.xyz,way.xyz)));
 tex=vec2(uv.x,1.-uv.y); hue=colour.rgb*4.5*tint.rgb; open=way.w*tint.w; gl_Position=view*vec4(world,1.); }`;
const SHADE = `precision highp float; precision highp sampler2DShadow; uniform sampler2DShadow dark; uniform mat4 sunView; uniform vec3 sunWay; uniform float texel;
float lit(vec3 p, vec3 n){ vec3 q=(sunView*vec4(p+n*(dot(n,sunWay)<0.?-1.:1.)*texel*1.6,1.)).xyz*.5+.5; if(any(lessThan(q.xy,vec2(0.)))||any(greaterThan(q.xy,vec2(1.)))) return 1.;
 float turn=fract(sin(dot(gl_FragCoord.xy,vec2(12.9898,78.233)))*43758.5453)*6.2832, s=0.; for(int i=0;i<10;i++){ float a=float(i)*2.4+turn, r=sqrt((float(i)+.5)/10.)*2.2/${SHADOW}.; s+=texture(dark,vec3(q.xy+vec2(cos(a),sin(a))*r,min(q.z,1.)-.0007)); } return s/10.; }`;
const PAINT = `#version 300 es
${SHADE}
in vec3 world, normal, hue; in vec2 tex; in float open; out vec4 pixel;
uniform sampler2D albedo, slope, orm, thin; uniform vec3 eye; uniform int kind; uniform float through;
const vec3 UP=vec3(.21,.29,.42), DOWN=vec3(.09,.09,.07);
vec3 sky(float y){ return mix(DOWN,UP,y*.5+.5); }
float meanSun(vec3 n, vec3 l){ float c=min(length(n),1.), x=dot(n,l)/max(length(n),1e-4), h=.25*(1.+x); return c>.5?mix(h,max(x,0.),2.*c-1.):mix(.25,h,2.*c); }
vec3 bumpy(vec3 n, vec3 m){ vec3 a=dFdx(world), b=dFdy(world); vec2 s=dFdx(tex), t=dFdy(tex); vec3 bp=cross(b,n), ap=cross(n,a); float side=dot(a,bp)>=0.?1.:-1.;
 vec3 u=(bp*s.x+ap*t.x)*side, v=(bp*s.y+ap*t.y)*side; float most=max(dot(u,u),dot(v,v)); if(most<1e-24) return n; float k=inversesqrt(most); return normalize(u*k*m.x+v*k*m.y+n*m.z)*min(length(m),1.); }
void main(){ if(world.y<0.&&eye.y>0.) discard; vec4 c=texture(albedo,tex); if(kind==1&&c.a<.5) discard; vec3 l=sunWay, v=normalize(eye-world), n=normalize(normal); if(kind>0&&!gl_FrontFacing) n=-n; vec3 flatN=n;
 vec3 m=texture(slope,tex).xyz*2.-1.; n=bumpy(n,vec3(m.x,-m.y,m.z)); vec3 o=texture(orm,tex).rgb; vec3 base=c.rgb*clamp(hue,vec3(.025),vec3(4.5));
 vec3 sun=vec3(1.,.93,.80)*2.8*.92*lit(world,flatN); float agree=min(length(n),1.); vec3 d=n/max(length(n),1e-4); float nv=mix(.5,max(abs(dot(d,v)),1e-3),agree), rough=o.g, here=o.r*open;
 float a2=min(pow(max(rough,.05),4.)+2.*(1.-agree)/max(agree,.05),1.); vec3 h=normalize(l+v); float nl=max(dot(d,l),0.), nh=max(dot(d,h),0.), lobe=nh*nh*(a2-1.)+1.;
 float vis=.5/max(nl*sqrt(nv*nv*(1.-a2)+a2)+nv*sqrt(nl*nl*(1.-a2)+a2),1e-4), fres=.04+.96*pow(1.-max(dot(v,h),0.),5.); vec3 glint=sun*(a2/(lobe*lobe)*vis*fres*nl);
 vec4 r=rough*vec4(-1.,-.0275,-.572,.022)+vec4(1.,.0425,1.04,-.04); float a4=min(r.x*r.x,exp2(-9.28*nv))*r.x+r.y, skin=.04*(-1.04*a4+r.z)+1.04*a4+r.w;
 vec3 gloss=max(sky(reflect(-v,d).y*mix(1.5,1.,rough)*agree),vec3(0.))*skin*here;
 vec3 light=base*(1.-skin)*(sky(n.y)*here+sun*meanSun(n,l))+glint+gloss; float pass=kind==1?texture(thin,tex).r:kind==2?through:0.;
 light+=base*(kind==1?vec3(.8,1.,.4):vec3(1.))*pass*(sky(-n.y)*here+sun*meanSun(-n,l)); light*=.92;
 pixel=vec4(pow(clamp(light*(2.51*light+.03)/(light*(2.43*light+.59)+.14),0.,1.),vec3(1./2.2)),1.); }`;
const GROUND = `#version 300 es
layout(location=0) in vec2 q; uniform mat4 view; uniform vec3 mid; uniform float wide; out vec3 world; out vec2 off; void main(){ off=q; world=mid+vec3(q.x,0.,q.y)*wide; gl_Position=view*vec4(world,1.); }`;
const FLOOR = `#version 300 es
${SHADE}
in vec3 world; in vec2 off; out vec4 pixel; void main(){ float away=1.-smoothstep(.45,1.,length(off)); pixel=vec4(0.,.02,.03,1.)*(.5*(1.-lit(world,vec3(0.,1.,0.)))*away); }`;

const program = (v, f) => { const p = gl.createProgram(); for (const [k, s] of [[gl.VERTEX_SHADER, v], [gl.FRAGMENT_SHADER, f]]) { const o = gl.createShader(k); gl.shaderSource(o, s); gl.compileShader(o); if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw Error(gl.getShaderInfoLog(o)); gl.attachShader(p, o) }
  gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw Error(gl.getProgramInfoLog(p)); const u = {}; for (let i = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i--;) { const n = gl.getActiveUniform(p, i).name; u[n] = gl.getUniformLocation(p, n) } return { p, u } };
let paint, cast, ground, sheet, shade, far, things = null, rate = matchMedia('(max-width:640px)').matches ? 6e4 : 3e5, calm = 0, ease = 1, last = 0, late = 0, turn = { yaw: .5, pitch: .1, zoom: 1, lift: 0 }, due = 0;

function ready() {
  paint = program(CORNER, PAINT); cast = program(CORNER, '#version 300 es\nprecision lowp float; void main(){}'); ground = program(GROUND, FLOOR);
  sheet = gl.createVertexArray(); gl.bindVertexArray(sheet); gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
  far = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, far); gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, SHADOW, SHADOW);
  for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE], [gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
  shade = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, shade); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, far, 0);
}

function unpack(buffer) {
  const n = new DataView(buffer).getUint32(0, true), head = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, 4, n))), from = 4 + n;
  if (things) { things.made.forEach(([k, o]) => gl[k](o)) }
  const made = [], keep = (k, o) => (made.push([k, o]), o), end = Object.values(head.pictures).reduce((m, p) => Math.min(m, p.at), buffer.byteLength - from);
  const data = keep('deleteBuffer', gl.createBuffer()); gl.bindVertexArray(null); gl.bindBuffer(gl.ARRAY_BUFFER, data); gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(buffer, from, end), gl.STATIC_DRAW);
  const draws = head.draws.map(d => {
    const a = keep('deleteVertexArray', gl.createVertexArray()), i = keep('deleteBuffer', gl.createBuffer()); gl.bindVertexArray(a); gl.bindBuffer(gl.ARRAY_BUFFER, data);
    [[3, gl.FLOAT, false, 0], [2, gl.FLOAT, false, 12], [4, gl.SHORT, true, 20], [4, gl.UNSIGNED_SHORT, true, 28]].forEach(([n, t, unit, at], k) => { gl.enableVertexAttribArray(k); gl.vertexAttribPointer(k, n, t, unit, head.corner, d.corners + at) });
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, i); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(buffer, from + d.indices, d.indexCount * 4), gl.STATIC_DRAW); return { ...d, a };
  });
  // Where every part stands, its middle and how far it reaches.
  const count = head.kinds.reduce((n, k) => n + k.count, 0), places = new Float32Array(count * 16), balls = new Float32Array(count * 4), body = new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1]); let n0 = 0;
  for (const k of head.kinds) { k.first = n0; const p = new Float32Array(buffer, from + k.placed, k.count * 16); places.set(p, n0 * 16); const [x, y, z] = k.middle;
    for (let i = 0; i < k.count; i++, n0++) { const o = i * 16; for (let r = 0; r < 3; r++) balls[n0 * 4 + r] = p[o + 4 * r] * x + p[o + 4 * r + 1] * y + p[o + 4 * r + 2] * z + p[o + 4 * r + 3]; balls[n0 * 4 + 3] = k.round * Math.hypot(p[o], p[o + 4], p[o + 8]) } }
  const set = () => ({ all: new Float32Array(16 + count * 16), at: keep('deleteBuffer', gl.createBuffer()), spans: [] }), near = set(), sunny = set(); near.all.set(body); sunny.all.set(body);
  const sharp = gl.getExtension('EXT_texture_filter_anisotropic'), pictures = {};
  for (const [name, p] of Object.entries(head.pictures)) {
    const t = pictures[name] = keep('deleteTexture', gl.createTexture()); gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, KINDS.includes(name) ? gl.SRGB8_ALPHA8 : gl.RGBA8, p.width, p.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(buffer, from + p.at, p.width * p.height * 4)); gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR); if (sharp) gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
  }
  things = { head, draws, pictures, made, places, balls, near, sunny, size: new Float32Array(count), dark: false }; return head;
}

const SUN = unit([Math.cos(.77) * Math.sin(.73), Math.sin(.77), Math.cos(.77) * Math.cos(.73)]);
// Chooses for each part how fine it has to be: `area(x, y, z, r)` is how many pixels it covers, or 0 when nobody sees it. A part needs
// about one triangle for each pixel. When all together are more than `most`, everything gets coarser by the same factor.
function choose(into, area, most) {
  const { head, places, balls, size } = things; let want = 1, sum = 0;
  for (let i = 0; i < size.length; i++) size[i] = area(balls[4 * i], balls[4 * i + 1], balls[4 * i + 2], balls[4 * i + 3]);
  const level = (k, a) => { let l = 0; while (l < k.triangles.length - 1 && k.triangles[l] > a * want) l++; return l };
  for (let round = 0; round < 6; round++, want *= Math.max(.15, .9 * most / sum)) { sum = 0; for (const k of head.kinds) for (let i = k.first; i < k.first + k.count; i++) if (size[i]) sum += k.triangles[level(k, size[i])]; if (sum <= most) break }
  let at = 1; into.spans = head.kinds.map(k => {
    const n = k.triangles.map(() => 0); for (let i = k.first; i < k.first + k.count; i++) if (size[i]) n[level(k, size[i])]++;
    const spans = n.map(c => { const from = at; at += c; return [from, c] }), next = spans.map(x => x[0]);
    for (let i = k.first; i < k.first + k.count; i++) if (size[i]) { const o = 16 * next[level(k, size[i])]++; for (let c = 0; c < 16; c++) into.all[o + c] = places[16 * i + c] }
    return spans;
  });
  gl.bindBuffer(gl.ARRAY_BUFFER, into.at); gl.bufferData(gl.ARRAY_BUFFER, into.all.subarray(0, at * 16), gl.DYNAMIC_DRAW); return sum;
}
function each(from, before = () => {}) {
  for (const d of things.draws) {
    const [first, n] = d.part === null ? [0, 1] : from.spans[d.part][d.level]; if (!n) continue;
    before(d); gl.bindVertexArray(d.a); gl.bindBuffer(gl.ARRAY_BUFFER, from.at);
    for (let k = 0; k < 4; k++) { gl.enableVertexAttribArray(4 + k); gl.vertexAttribPointer(4 + k, 4, gl.FLOAT, false, things.head.placed, first * things.head.placed + 16 * k); gl.vertexAttribDivisor(4 + k, 1) }
    gl.drawElementsInstanced(gl.TRIANGLES, d.indexCount, gl.UNSIGNED_INT, 0, n);
  }
}
const bind = (k, t) => { gl.activeTexture(gl.TEXTURE0 + k); gl.bindTexture(gl.TEXTURE_2D, t) };
function draw(still) {
  due = 0; still = still === true; if (!things) return; const { head, pictures } = things, low = head.low, high = head.high, mid = low.map((v, i) => (v + high[i]) / 2), size = sub(high, low), round = Math.hypot(...size) / 2;
  const sun = things.sun ||= times(box(round * 1.02, 0, 4 * round), look(mid.map((v, i) => v + SUN[i] * 2 * round), mid));
  gl.enable(gl.DEPTH_TEST); gl.disable(gl.BLEND); gl.disable(gl.CULL_FACE);
  if (!things.dark) { gl.bindFramebuffer(gl.FRAMEBUFFER, shade); gl.viewport(0, 0, SHADOW, SHADOW); gl.clear(gl.DEPTH_BUFFER_BIT); gl.useProgram(cast.p); gl.uniformMatrix4fv(cast.u.view, false, sun); const texel = 2.04 * round / SHADOW; choose(things.sunny, (x, y, z, r) => 3.14 * (r / texel) ** 2, 1.2e7); each(things.sunny); things.dark = true }
  // When frames come late while it turns, the next ones have fewer pixels and triangles, until they come in time.
  if (!still) { const t = performance.now(), gap = t - last; last = t; if (gap < 250) { late = gap > 24 ? late + 1 : Math.max(0, late - .25); if (late >= 3 && ease > .5) { ease -= .25; late = 0 } } }
  const ratio = Math.min(devicePixelRatio, 2) * (still ? 1 : ease), W = Math.round(canvas.clientWidth * ratio), H = Math.round(canvas.clientHeight * ratio); if (canvas.width !== W || canvas.height !== H) { canvas.width = W; canvas.height = H }
  // Far enough that the whole plant fits between the two lines of text, whichever way it is turned.
  const foot = ($('#state').offsetHeight + 26) / canvas.clientHeight, top = 44 / canvas.clientHeight;
  const fov = .5, across = Math.hypot(size[0], size[2]) / 2, t = Math.tan(fov / 2), fit = Math.max(size[1] / 2 / t / (1 - foot - top), across / t / (W / H) * 1.08) + across * .6, reach = fit / turn.zoom;
  const at = [mid[0], mid[1] + turn.lift * size[1] - (foot - top) * t * reach, mid[2]], eye = [at[0] + reach * Math.cos(turn.pitch) * Math.sin(turn.yaw), at[1] + reach * Math.sin(turn.pitch), at[2] + reach * Math.cos(turn.pitch) * Math.cos(turn.yaw)];
  const view = times(lens(fov, W / H, Math.max(reach - 1.5 * round, reach * .02), reach + 6 * round), look(eye, at)), light = u => { gl.uniformMatrix4fv(u.view, false, view); gl.uniformMatrix4fv(u.sunView, false, sun); gl.uniform3fv(u.sunWay, SUN); gl.uniform1f(u.texel, 2.04 * round / SHADOW); gl.uniform1i(u.dark, 4); bind(4, far) };
  gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, W, H); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.useProgram(paint.p); light(paint.u); gl.uniform3fv(paint.u.eye, eye); gl.uniform1f(paint.u.through, head.through); ['albedo', 'slope', 'orm', 'thin'].forEach((n, k) => gl.uniform1i(paint.u[n], k));
  // What the picture leaves out is not drawn: the four sides of the view, each as the way into it.
  const ahead = unit(sub(at, eye)), right = unit(cross(ahead, [0, 1, 0])), up = cross(right, ahead), sides = [[right, W / H], [up, 1]].flatMap(([d, k]) => [1, -1].map(s => unit(ahead.map((a, i) => a * t * k + s * d[i])))), focal = H / 2 / t;
  const began = performance.now(), body = head.draws.reduce((n, d) => n + (d.part === null ? d.indexCount / 3 : 0), 0);
  const drawn = body + choose(things.near, (x, y, z, r) => {
    const a = x - eye[0], b = y - eye[1], c = z - eye[2]; for (const s of sides) if (a * s[0] + b * s[1] + c * s[2] < -r) return 0;
    return 3.14 * (r * focal / Math.max(Math.hypot(a, b, c) - r, r * .2)) ** 2;
  }, Math.max(2e6, Math.min(still ? 8e7 : 1.5e7, rate * (still ? 150 : 10 * ease)) - body));
  each(things.near, d => { const k = KINDS[d.kind]; gl.uniform1i(paint.u.kind, d.kind); bind(0, pictures[k]); bind(1, pictures[k + '_slope']); bind(2, pictures[k + '_orm']); bind(3, pictures.leaf_through) });
  gl.useProgram(ground.p); light(ground.u); gl.uniform3f(ground.u.mid, mid[0], Math.max(0, Math.min(0, high[1])), mid[2]); gl.uniform1f(ground.u.wide, 2.4 * round); gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false); gl.bindVertexArray(sheet); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); gl.depthMask(true);
  // While it turns the picture has to keep up. Once it stands still there is time for a finer one, and for seeing how fast this computer is.
  if (still) { gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4)); const ms = performance.now() - began; if (drawn > 1e6) rate = rate * .4 + .6 * drawn / ms; window.drew = { drawn, ms, rate } }
  else { clearTimeout(calm); calm = setTimeout(() => requestAnimationFrame(() => draw(true)), 160) }
}
const again = () => { due ||= requestAnimationFrame(draw) };

// Turning: drag, pinch, wheel or arrow keys.
const held = new Map(), tidy = () => { turn.pitch = Math.min(1.45, Math.max(-.12, turn.pitch)); turn.zoom = Math.min(12, Math.max(.6, turn.zoom)); turn.lift = Math.min(.5, Math.max(-.5, turn.lift)); if (turn.zoom <= 1) turn.lift = 0; again() };
canvas.addEventListener('pointerdown', e => { canvas.setPointerCapture(e.pointerId); held.set(e.pointerId, [e.clientX, e.clientY]); $('#hint').hidden = true });
canvas.addEventListener('pointermove', e => {
  const was = held.get(e.pointerId); if (!was) return; const dx = e.clientX - was[0], dy = e.clientY - was[1];
  if (held.size === 2) { const o = [...held].find(([k]) => k !== e.pointerId)[1]; turn.zoom *= Math.hypot(e.clientX - o[0], e.clientY - o[1]) / Math.max(1, Math.hypot(was[0] - o[0], was[1] - o[1])); turn.lift += dy / canvas.clientHeight / 2 / turn.zoom }
  else if (e.shiftKey || e.buttons === 2) turn.lift += dy / canvas.clientHeight / turn.zoom; else { turn.yaw -= dx * .008; turn.pitch += dy * .006 }
  held.set(e.pointerId, [e.clientX, e.clientY]); tidy();
});
for (const k of ['pointerup', 'pointercancel']) canvas.addEventListener(k, e => held.delete(e.pointerId));
canvas.addEventListener('contextmenu', e => e.preventDefault());
canvas.addEventListener('wheel', e => { e.preventDefault(); const old = turn.zoom; turn.zoom *= Math.exp(-e.deltaY * .0015); const y = .5 - e.offsetY / canvas.clientHeight; turn.lift += y * (1 / old - 1 / Math.min(12, Math.max(.6, turn.zoom))); tidy() }, { passive: false });
canvas.addEventListener('keydown', e => { const k = { ArrowLeft: ['yaw', -.15], ArrowRight: ['yaw', .15], ArrowUp: ['pitch', .1], ArrowDown: ['pitch', -.1] }[e.key]; if (k) turn[k[0]] += k[1]; else if (e.key === '+' || e.key === '=') turn.zoom *= 1.2; else if (e.key === '-') turn.zoom /= 1.2; else return; e.preventDefault(); tidy() });
new ResizeObserver(again).observe(canvas);
canvas.addEventListener('webglcontextlost', e => { e.preventDefault(); things = null; say('The graphics card gave up on this plant. Reload the page and try a smaller one.') });

// The form.
const SEASONS = ['spring', 'summer', 'autumn', 'winter'], asked = new URLSearchParams(location.hash.slice(1)), WORKER = document.currentScript.dataset.worker, worker = new Worker(WORKER);
const now = { id: PLANTS.some(p => p[0] === asked.get('plant')) ? asked.get('plant') : 'english_oak', seed: asked.has('seed') ? +asked.get('seed') || 0 : -1, age: asked.has('age') ? +asked.get('age') : -1, season: SEASONS.indexOf(asked.get('season')) };
let sharper = null, later = 0, module = null, run = 0, busy = false, next = false, own = '', given = '', loaded = false;
const say = (t, wrong) => { const s = $('#state'); s.textContent = t; s.classList.toggle('wrong', !!wrong) }, metres = m => m < 1 ? Math.round(m * 100) + ' cm' : m.toFixed(m < 10 ? 1 : 0) + ' m', many = n => n >= 1e6 ? (n / 1e6).toFixed(1) + ' million' : n.toLocaleString('en');
const small = () => matchMedia('(max-width:640px)').matches;
const edited = () => own && own !== given;
function grow() {
  clearTimeout(later); sharper?.terminate(); sharper = null; if (!loaded) return; if (busy) { next = true; return } busy = true; say('Growing…'); $('#stage').classList.add('busy');
  worker.postMessage(order(small() ? 256 : 512, ++run));
}
const order = (pixels, run) => ({ grow: edited() ? own : now.id, seed: now.seed, age: now.age, season: now.season < 0 ? 9 : now.season, pixels, run });
// The first picture is quick. Then the same plant grows once more, aside, with finer surfaces; stones show theirs from close by and need more.
function sharpen() {
  const stone = PLANTS.find(p => p[0] === now.id)[3].startsWith('Stones'); sharper = new Worker(WORKER); sharper.postMessage({ module });
  sharper.onmessage = ({ data: m }) => { if (m.plant) { unpack(m.plant); again(); window.sharp = m.run } sharper?.terminate(); sharper = null }; sharper.postMessage(order(stone ? (small() ? 1024 : 2048) : small() ? 512 : 1024, run));
}
function show() {
  const p = PLANTS.find(p => p[0] === now.id); $('#name').textContent = p[1]; $('#latin').textContent = p[2]; $('#q').value = p[1];
  const cmd = ['sylva build', edited() ? 'my_plant.toml' : now.id]; if (now.seed >= 0) cmd.push('--seed ' + now.seed); if (now.age >= 0) cmd.push('--age ' + now.age); if (now.season >= 0) cmd.push('--season ' + SEASONS[now.season]); $('#cmd').textContent = cmd.join(' ') + ' --gltf';
  $('#seed').value = now.seed < 0 ? '' : now.seed; $('#age').value = now.age < 0 ? 1 : now.age; $('#agesays').textContent = now.age < 0 ? 'as in the recipe' : Math.round(now.age * 100) + '% grown';
  document.querySelectorAll('#season button').forEach(b => b.setAttribute('aria-pressed', +b.dataset.s === now.season));
  const h = new URLSearchParams({ plant: now.id }); if (now.seed >= 0) h.set('seed', now.seed); if (now.age >= 0) h.set('age', now.age); if (now.season >= 0) h.set('season', SEASONS[now.season]); history.replaceState(null, '', '#' + h);
}
const change = o => { Object.assign(now, o); show(); grow() };
const pick = id => { own = given = ''; $('#text').value = ''; turn = { yaw: .5, pitch: .1, zoom: 1, lift: 0 }; ease = 1; worker.postMessage({ recipe: id }); change({ id, seed: -1, age: -1, season: -1 }) };
worker.onmessage = ({ data: m }) => {
  if (m.got) return say(`Fetching Sylva, ${(m.got / 1e6).toFixed(1)} of ${(m.all / 1e6).toFixed(1)} MB`);
  if (m.ready) { loaded = true; module = m.module; worker.postMessage({ recipe: now.id }); return grow() }
  if (m.recipe) { if (m.id === now.id) { given = m.recipe; if (!own) { own = given; $('#text').value = given } } return }
  busy = false; $('#stage').classList.remove('busy');
  if (m.wrong) say(m.fatal ? `Sylva could not be fetched: ${m.wrong}. Reload the page to try again.` : m.wrong, true);
  else {
    const h = unpack(m.plant), s = sub(h.high, h.low); $('#back').hidden = !edited(); say(`${metres(Math.max(.001, h.high[1]))} tall, ${metres(Math.max(s[0], s[2]))} wide. Grown in ${(m.ms / 1000).toFixed(1)} s${small() ? '' : `, ${many(h.triangles)} triangles${h.kinds.length ? ' in full' : ''}`}.`);
    $('#seed').placeholder = h.seed; canvas.setAttribute('aria-label', `${h.name}, drawn in three dimensions. Arrow keys turn it, plus and minus zoom.`); again(); window.shownRun = m.run; if (!next) later = setTimeout(sharpen, 500);
  }
  if (next) { next = false; grow() }
};
$('#new').onclick = () => change({ seed: 1 + Math.floor(Math.random() * 9999) });
$('#seed').onchange = e => change({ seed: e.target.value === '' ? -1 : Math.max(0, Math.floor(+e.target.value) || 0) });
$('#age').oninput = e => change({ age: +e.target.value });
document.querySelectorAll('#season button').forEach(b => b.onclick = () => change({ season: +b.dataset.s }));
$('#text').oninput = e => { own = e.target.value; $('#try').disabled = false }; $('#try').onclick = () => { show(); grow() }; $('#back').onclick = () => { own = given; $('#text').value = given; $('#back').hidden = true; show(); grow() };
$('#copy').onclick = () => navigator.clipboard.writeText($('#cmd').textContent).then(() => { $('#copy').textContent = 'Copied'; setTimeout(() => $('#copy').textContent = 'Copy', 1500) });
// All there is, by group, with a picture each. Typing leaves what fits.
const q = $('#q'), list = $('#list'), GROUPS = ['Broadleaf trees', 'Conifers', 'Palms', 'Shrubs', 'Flowers and herbs', 'Grasses', 'Ferns', 'Vines', 'Succulents', 'Fungi, moss and lichen', 'Corals', 'Deadwood', 'Stones and cliffs', 'Invented'];
const make = (tag, o, ...inside) => { const e = Object.assign(document.createElement(tag), o); e.append(...inside); return e };
const groups = [...new Set([...GROUPS, ...PLANTS.map(p => p[3])])].map(g => {
  const rows = PLANTS.filter(p => p[3] === g).map(p => { const e = make('div', { id: 'o-' + p[0], className: 'one' }, make('img', { loading: 'lazy', alt: '', src: `img/plants/${p[0]}.webp` }), make('span', {}, p[1], make('em', {}, p[2]))); e.setAttribute('role', 'option'); e.dataset.p = p[0]; e.words = p.slice(0, 4).join(' ').replaceAll('_', ' ').toLowerCase(); return e });
  const count = make('span', {}), box = make('div', {}, make('h2', {}, g + ' ', count), ...rows); box.setAttribute('role', 'group'); box.setAttribute('aria-label', g); return { box, rows, count };
}).filter(g => g.rows.length);
const none = make('p', { hidden: true }, 'No plant has that name.'); list.append(...groups.map(g => g.box), none); let marked = null;
const mark = e => { marked?.classList.remove('on'); marked = e || null; marked?.classList.add('on'); marked ? q.setAttribute('aria-activedescendant', marked.id) : q.removeAttribute('aria-activedescendant'); marked?.scrollIntoView({ block: 'nearest' }) };
const shown = () => groups.flatMap(g => g.rows).filter(e => !e.hidden);
function fits(s) { const words = s.toLowerCase().split(/\s+/).filter(Boolean); for (const g of groups) { let n = 0; for (const e of g.rows) n += !(e.hidden = !words.every(w => e.words.includes(w))); g.count.textContent = n; g.box.hidden = !n } none.hidden = shown().length > 0 }
function open(yes) {
  if (yes === !list.hidden) return; list.hidden = !yes; q.setAttribute('aria-expanded', yes); document.querySelectorAll('.one[aria-selected]').forEach(e => e.removeAttribute('aria-selected'));
  if (yes) { fits(''); q.select(); const e = $('#o-' + now.id); e.setAttribute('aria-selected', true); mark(e); list.scrollTop = e.offsetTop - list.clientHeight / 2 } else { mark(null); q.value = PLANTS.find(p => p[0] === now.id)[1] }
}
q.onclick = () => open(true); q.oninput = () => { const s = q.value; open(true); q.value = s; fits(s); mark(s && shown()[0]); list.scrollTop = 0 }; $('#all').onclick = () => { const yes = list.hidden; open(yes); if (yes) q.focus() };
q.onkeydown = e => {
  if (e.key === 'Escape') open(false); else if (e.key === 'Enter' && marked) { const id = marked.dataset.p; open(false); pick(id) }
  else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { if (list.hidden) open(true); else { const l = shown(); mark(l[Math.max(0, Math.min(l.length - 1, l.indexOf(marked) + (e.key === 'ArrowDown' ? 1 : -1)))]) } } else return; e.preventDefault();
};
list.onmousedown = e => e.preventDefault(); list.onclick = e => { const r = e.target.closest('.one'); if (r) { open(false); pick(r.dataset.p) } };
document.addEventListener('pointerdown', e => { if (!e.target.closest('.find')) open(false) }); q.onblur = e => { if (!e.relatedTarget?.closest?.('.find')) open(false) };
document.querySelectorAll('#some button').forEach(b => b.onclick = () => pick(b.dataset.p));
show();
if (!gl) say('This needs WebGL 2, which this browser does not have or has turned off.', true);
else if (!window.DecompressionStream) say('This browser is too old for it. Any from 2023 or later will do.', true);
else try { ready(); say('Fetching Sylva'); worker.postMessage({ load: document.currentScript.dataset.sylva }) } catch (e) { say('The graphics card refused: ' + e.message, true) }
