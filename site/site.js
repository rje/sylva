const $ = s => document.querySelector(s), metres = m => m < 1 ? Math.round(m * 100) + ' cm' : (m < 10 ? m.toFixed(1) : Math.round(m)) + ' m';
const el = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids); return e };

// The grove: plants at true scale. `view` is how many metres the stage is high.
if (window.GROVE !== undefined || typeof GROVE !== 'undefined') {
  const stage = $('#stage'), tags = $('#tags'), zoom = $('#zoom'), LOW = .3, HIGH = 98;
  const toView = v => LOW * (HIGH / LOW) ** (v / 1000), toSlider = m => 1000 * Math.log(m / LOW) / Math.log(HIGH / LOW);
  const plants = GROVE.map(p => {
    const img = el('img', { className: 'p', alt: '', width: p.pw, height: p.ph, decoding: 'async' }); img.dataset.src = `img/grove/${p.id}.webp`;
    stage.append(img); const tag = el('span', {}, p.name, el('i', {}, metres(p.tall))); tags.append(tag);
    return { ...p, img, tag };
  });
  let view = 34, run = 0;
  const draw = () => {
    const W = stage.clientWidth, H = stage.clientHeight, k = H * .94 / view, half = W / k / 2;
    // A narrow screen follows the plants to the left, and at the end goes to the redwoods on the right.
    const far = Math.min(1, Math.max(0, Math.log(view / 45) / Math.log(HIGH / 45)));
    const mid = (1 - far) * -Math.max(0, view - .5) * Math.max(0, 1.05 - half / view) + far * Math.min(82, Math.max(0, 1.1 * (125 - half)));
    const shown = [];
    for (const p of plants) {
      const x = W / 2 + (p.x - p.w / 2 - mid) * k, seen = p.back ? Math.min(1, Math.max(0, (view - 13) / 10)) : 1, on = seen && x < W && x + p.w * k > 0 && p.h * k > 3;
      p.img.style.display = on ? '' : 'none'; p.tag.style.display = 'none';
      if (!on) continue;
      if (p.img.dataset.src) { p.img.src = p.img.dataset.src; delete p.img.dataset.src }
      const s = p.w * k / p.pw;
      p.img.style.opacity = seen;
      p.img.style.transform = `translate(${x}px,${p.g * p.h * k}px) scale(${s})`;
      const c = x + p.w * k / 2; if (seen > .6 && p.h * k > H * .16 && c > 50 && c < W - 50) shown.push([p, c]);
    }
    const taken = [];
    for (const [p, c] of shown.sort((a, b) => b[0].h - a[0].h)) {
      const w = p.name.length * 4 + 12; if (taken.some(([a, b]) => c - w < b && c + w > a)) continue;
      taken.push([c - w, c + w]); p.tag.style.display = ''; p.tag.style.left = c + 'px';
    }
    $('#tall').textContent = metres(view) + ' tall view'; zoom.value = toSlider(view);
    zoom.setAttribute('aria-valuetext', metres(view));
    for (const b of document.querySelectorAll('.stops button')) b.setAttribute('aria-pressed', Math.abs(Math.log(b.dataset.m / view)) < .03);
  };
  const still = matchMedia('(prefers-reduced-motion:reduce)').matches;
  const go = (to, ms) => {
    cancelAnimationFrame(run); if (still) { view = to; return draw() }
    const a = Math.log(view), b = Math.log(to), t0 = performance.now();
    const step = t => { const u = Math.min(1, Math.max(0, (t - t0) / ms)), e = u < .5 ? 4 * u ** 3 : 1 - (2 - 2 * u) ** 3 / 2; view = Math.exp(a + (b - a) * e); draw(); if (u < 1) run = requestAnimationFrame(step) };
    run = requestAnimationFrame(step);
  };
  zoom.addEventListener('input', () => { cancelAnimationFrame(run); view = toView(+zoom.value); draw() });
  document.querySelectorAll('.stops button').forEach(b => b.onclick = () => go(+b.dataset.m, 1600));
  new ResizeObserver(draw).observe(stage);
  if (still || location.hash || document.hidden) draw();
  else {
    // Fetch everything the opening move will pass, then start among the mushrooms.
    draw(); const ready = plants.filter(p => p.img.src).map(p => p.img.decode().catch(() => {})); view = .34; draw();
    Promise.race([Promise.all(ready), new Promise(r => setTimeout(r, 2500))]).then(() => setTimeout(() => go(34, 4200), 700));
  }
  const show = kind => {
    const r = ROWS[kind]; document.querySelectorAll('#pick button').forEach(b => b.setAttribute('aria-pressed', b.dataset.k === kind));
    $('#row').replaceChildren(...r.items.map(i => { const f = el('figure', {}, el('img', { src: `img/rows/${i.file}.webp`, alt: `${r.name}, ${i.label}` })); f.style.width = i.share * 104 + '%'; return f }));
    $('#under').replaceChildren(...r.items.map(i => { const s = el('span', { textContent: i.label }); s.style.width = i.share * 100 + '%'; return s })); $('#cmd').textContent = r.cmd;
  };
  document.querySelectorAll('#pick button').forEach(b => b.onclick = () => show(b.dataset.k)); show('seed');
}

// The oak's graph: a node shows its lines of the file.
if (typeof LINES !== 'undefined') {
  const last = { tree: 'branches', twig: 'twig.leaves' };
  const choose = node => {
    const box = node.closest('.graph'); last[box.dataset.g] = node.dataset.n;
    document.querySelectorAll('.node').forEach(n => { n.classList.toggle('on', n === node); n.setAttribute('aria-pressed', n === node) });
    box.querySelectorAll('.wire').forEach(w => w.classList.toggle('on', w.dataset.a === node.dataset.s || w.dataset.b === node.dataset.s));
    $('#lines').innerHTML = LINES[node.dataset.n]; $('#lines').scrollTop = 0;
  };
  const turn = g => {
    document.querySelectorAll('.graph').forEach(b => b.hidden = b.dataset.g !== g);
    document.querySelectorAll('#which button').forEach(b => b.setAttribute('aria-pressed', b.dataset.g === g));
    choose($(`.node[data-n="${last[g]}"]`));
  };
  document.querySelectorAll('.node').forEach(n => {
    const act = () => n.classList.contains('group') ? turn(n.dataset.s) : choose(n);
    n.onclick = act; n.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); act() } };
  });
  document.querySelectorAll('#which button').forEach(b => b.onclick = () => turn(b.dataset.g)); turn('tree');
}

// Plants: [id, name, Latin name, family, height, width, main]
const card = $('#card'), open = p => {
  const [id, name, latin, family, h, w, main] = p, cmd = `sylva build ${id} --gltf`;
  $('#c-img').src = `img/plants/${id}.webp`; $('#c-img').alt = name; $('#c-name').textContent = name; $('#c-latin').textContent = latin;
  $('#c-size').textContent = `${metres(h)} tall, ${metres(w)} wide`; $('#c-fam').textContent = family; $('#c-state').textContent = ['First version', 'One of the main plants', 'Invented'][main];
  $('#c-grow').href = `grow.html#plant=${id}`; $('#c-cmd').textContent = cmd; $('#c-copy').textContent = 'Copy command'; $('#c-copy').onclick = () => navigator.clipboard.writeText(cmd).then(() => $('#c-copy').textContent = 'Copied');
  card.showModal();
};
const tile = p => { const b = el('button', { type: 'button', onclick: () => open(p) }, el('span', { className: 'pic' }, el('img', { src: `img/plants/${p[0]}.webp`, alt: '', loading: 'lazy' })), p[1], el('small', {}, metres(p[4]))); return el('li', {}, b) };
card.addEventListener('click', e => { if (e.target === card || e.target.id === 'c-close') card.close() });
const main = $('#main'), other = $('#other'), odd = $('#odd'); let family = '';
const fill = () => {
  const q = ($('#q')?.value || '').trim().toLowerCase(), hit = PLANTS.filter(p => (!family || p[3] === family) && (!q || (p[0].replaceAll('_', ' ') + ' ' + p[1] + ' ' + p[2]).toLowerCase().includes(q)));
  const [b, a, c] = [0, 1, 2].map(k => hit.filter(p => p[6] === k));
  main.replaceChildren(...a.map(tile)); if (!other) return;
  other.replaceChildren(...b.map(tile)); $('#g1').hidden = !a.length; $('#g2').hidden = !b.length;
  odd.replaceChildren(...c.map(tile)); $('#g3').hidden = !c.length;
  $('#count').textContent = hit.length ? `${hit.length} ${hit.length === 1 ? 'result' : 'results'}` : 'No plant has that name. Try the Latin name, or a relative.';
};
if (other) {
  const n = {}; for (const p of PLANTS) n[p[3]] = (n[p[3]] || 0) + 1;
  const chip = (f, t) => el('button', { type: 'button', textContent: t, onclick() { family = f; for (const c of $('#chips').children) c.setAttribute('aria-pressed', c === this); fill() } });
  $('#chips').append(chip('', 'All'), ...Object.keys(n).sort((a, b) => n[b] - n[a]).map(f => chip(f, `${f} ${n[f]}`))); $('#chips').firstChild.setAttribute('aria-pressed', true);
  $('#q').addEventListener('input', fill);
}
fill();

// The same plants in another look.
document.querySelectorAll('#style button').forEach(b => b.onclick = () => {
  document.querySelectorAll('#style button').forEach(o => o.setAttribute('aria-pressed', o === b));
  document.querySelectorAll('#styled img').forEach(i => i.src = `img/looks/${b.dataset.l}-${i.dataset.p}.webp`);
  $('#place').src = `img/scene/${b.dataset.l}.webp`;
  $('#lookname').parentElement.innerHTML = b.dataset.l === 'real' ? '<b>sylva render english_oak</b> <span id="lookname"></span>' : `<b>sylva render english_oak --look</b> <span id="lookname">${b.dataset.l}</span>`;
});
