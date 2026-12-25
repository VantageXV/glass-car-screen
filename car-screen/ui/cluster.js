// What our dash cluster shows. Nothing on it is fixed: every item can be placed, resized, changed, added and taken
// off in Settings > Screens > Dash cluster. The items sit in the left, the middle or the right part of the cluster,
// so one layout fits every car: the parts are the car's own round gauges and what is between them, or thirds. A car
// with two smaller round gauges as well (`car.small`) has two parts more, `a` and `b`, and a layout of its own.
/** A line that is too long for `e` rolls to its end and back. `kept` stays the same for one place: a line drawn anew
 *  carries on from where it was. */
window.rolling = (e, kept, hold) => {
  const t = e.textContent;
  let i = e.firstElementChild;
  if (!i) { i = document.createElement('i'); i.textContent = t; e.replaceChildren(i); }
  const d = Math.ceil(i.offsetWidth - e.clientWidth), what = t + '|' + d;
  if (i.what == what) return;
  i.what = what;
  i.getAnimations().forEach(a => a.cancel());
  if (d < 2 || !e.clientWidth || matchMedia('(prefers-reduced-motion:reduce)').matches) return;
  const go = d / (parseFloat(getComputedStyle(e).fontSize) * 1.6) * 1000, all = go + 4000;
  const a = i.animate([{ transform: 'none' }, { transform: 'none', offset: 2000 / all, easing: `steps(${Math.max(1, Math.round(go / 66))})` }, { transform: `translateX(${-d}px)`, offset: 1 - 2000 / all }, { transform: `translateX(${-d}px)` }], { duration: all, iterations: Infinity, direction: 'alternate' });
  if (kept.what == what) a.startTime = kept.at;
  else Object.assign(kept, { what, at: document.timeline.currentTime });
  if (hold) a.pause();
};

window.carCluster = c => {
  const { $, P, I, esc, pill, views, act, draw, toast, W, dial, arrows, lamp, sym, meter, wiper, gauge, ring } = c;
  P.dash = 'M3 17a9 9 0 0 1 18 0zM12 17l3-5M7 14h.01M17 14h.01M12 9.500v.01';
  P.minus = 'M5 12h14';
  const say = (k, n) => `<small>${n}</small><b data-t="${k}"></b>`;
  const plain = (k, i) => `<span class="ln">${i}<b data-t="${k}"></b></span>`;
  /** Name, the looks it can have, and what each one draws. */
  const KIND = {
    now: ['Now playing', ['Picture', 'Text'], t => `<div class="nw${t ? ' tx' : ''}"><i class="pc"></i><div><b></b><small></small></div></div>`],
    app: ['App', [''], () => '<div class="ap"></div>'],
    ind: ['Indicators', ['Icon', 'Text'], t => t ? say('ind', 'Indicators') : arrows],
    speed: ['Speed', ['Dial', 'Text'], t => t ? '<b class="hu" data-t="speed"></b><small data-t="speedUnit"></small>' : dial('speed')],
    rpm: ['Revs', ['Dial', 'Text', 'Bar'], t => t ? (t == 2 ? '' : say('rpm', 'Revs')) + (t == 2 ? `<small>Revs</small>${meter('rpm')}` : '') : dial('rpm')],
    gear: ['Gear', ['Large', 'Text'], t => t ? say('gear', 'Gear') : '<b class="hu" data-t="gear"></b>'],
    lights: ['Headlights', ['Icon', 'Text'], t => t ? say('lights', 'Headlights') : lamp],
    wipers: ['Wipers', ['Icon', 'Text'], t => t ? say('wipers', 'Wipers') : wiper],
    clock: ['Clock', ['Text', 'Icon'], t => t ? plain('clock', I('clock')) : '<b data-t="clock"></b>'],
  };
  const RINGS = ['fuel', 'health', 'engine', 'body'];
  for (const [k, i, m] of [['fuel', 'fuel', 1], ['health', 'wrench', 1], ['engine', 'engine', 1], ['body', 'car', 1], ['tyres', 'tyre'], ['doors', 'door'], ['hand', 'park'], ['throttle', 'pedal', 1], ['brake', 'brake', 1], ['steer', 'wheel']])
    KIND[k] = [W[k][0], m ? ['Icon', 'Text', 'Bar', 'Dial', ...(RINGS.includes(k) ? ['Ring'] : [])] : ['Icon', 'Text'], t => t == 4 ? ring(k, i) : t == 3 ? gauge(k, i) : t == 1 ? say(k, W[k][0]) : plain(k, sym(k, i)) + (t == 2 ? meter(k) : '')];
  // Other parts of the car screen bring items of their own, some with a function that keeps them up to date.
  for (const [k, v] of Object.entries(c.more || {})) KIND[k] = v;
  // Kind, part of the cluster, middle of the item across and down that part, size, look.
  const DEF = [['rpm', 'l', .5, .5, 1, 0], ['speed', 'r', .5, .5, 1, 0], ['ind', 'c', .5, .12, 1, 0], ['gear', 'c', .5, .37, 1, 0], ['lights', 'c', .27, .63, 1.15, 0], ['fuel', 'c', .64, .63, 1.15, 0], ['now', 'c', .5, .86, 1, 0]];
  const SMALL_TOO = [['rpm', 'l', .5, .5, 1, 0], ['speed', 'r', .5, .5, 1, 0], ['ind', 'c', .5, .12, 1, 0], ['gear', 'c', .5, .36, .9, 0], ['lights', 'c', .5, .64, 1, 0], ['now', 'c', .5, .87, 1, 0], ['engine', 'a', .5, .5, 1, 3], ['fuel', 'b', .5, .5, 1, 3]];
  const NEEDLE = { skin: '', red: '#ff6a4d', white: '#ffffff', blue: '#4da3ff', green: '#2ee66b', amber: '#ffc14d' };
  const MOST = 24, SMALL = .4, LARGE = 3.5;
  const got = carRead('carclus', {}), ok = i => i && KIND[i.k] && 'lcrab'.includes(i.z) && [i.x, i.y, i.s].every(Number.isFinite);
  let n = 0;
  const make = ([k, z, x, y, s, t, f]) => ({ id: ++n, k, z, x, y, s, t, ...(f ? { f } : {}) }); // f: 1 in front of the others, -1 behind them
  const list = (l, def) => Array.isArray(l) ? l.filter(ok).map(i => make([i.k, i.z, i.x, i.y, i.s, KIND[i.k][1][i.t] == null ? 0 : i.t, [1, -1].includes(i.f) ? i.f : 0])) : def.map(make);
  /** The car has two smaller round gauges too. */
  const small = () => { const s = c.game().car?.small; return Array.isArray(s) && s.length == 6 && s.every(Number.isFinite) && s[2] > 8 && s[5] > 8 ? s : null; };
  const plan = { items: list(got.items, DEF), small: list(got.small, SMALL_TOO) };
  const { items: _, small: __, ...kept } = got;
  const set = { grow: 5, needle: 'skin', ...kept, ...(got.v ? {} : { needle: !got.needle || got.needle == 'red' ? 'skin' : got.needle }), v: 2, get items() { return plan[small() ? 'small' : 'items']; }, set items(l) { plan[small() ? 'small' : 'items'] = l; } };
  const save = () => { const bare = l => l.map(({ id, ...i }) => i); localStorage.carclus = JSON.stringify({ ...set, items: bare(plan.items), small: bare(plan.small) }); };

  // --- where everything goes: in hundredths of the picture, so that the small copy in Settings is the same ---
  const parts = (w, h, g) => {
    if (g) {
      const ring = (x, y, r) => { const d = r * 1.84; return { x: x - d / 2, y: y - d / 2, w: d, h: d, ring: true }; }; // its rim hides the edge
      const more = g.length > 10 ? { a: ring(...g.slice(10, 13)), b: ring(...g.slice(13, 16)) } : {};
      return { ...more, l: ring(...g.slice(0, 3)), r: ring(...g.slice(3, 6)), c: { x: g[6], y: g[7], w: g[8] - g[6], h: g[9] - g[7] }, em: Math.min((g[8] - g[6]) / 15, (g[9] - g[7]) / 13) };
    }
    const em = Math.min(w / 50, h / 18), in_ = (w - 4 * em) / 2.8, at = (x, k) => ({ x, y: em, w: in_ * k, h: h - 2 * em });
    return { l: at(em, 1), c: at(2 * em + in_, .8), r: at(3 * em + in_ * 1.8, 1), em };
  };
  const between = (v, a, b) => a > b ? (a + b) / 2 : Math.max(a, Math.min(b, v));
  /** Its middle and the size of its letters, in pixels of the picture. */
  const spot = (i, w, p) => {
    const z = p[i.z] || p.c, round = (i.k == 'speed' || i.k == 'rpm') && !i.t || i.t >= 3 && 'ab'.includes(i.z);
    return { x: z.x + i.x * z.w, y: z.y + i.y * z.h, em: i.s * (round ? Math.min(z.w, z.h) / (i.t == 4 ? 6.4 : 10) : i.k == 'app' ? Math.min(z.w / 16, z.h / 9) : p.em) };
  };
  const put = (e, k, v) => { if (e.style.getPropertyValue(k) != v) e.style.setProperty(k, v); };
  const place = (box, w, h, g) => {
    const p = parts(w, h, g);
    for (const e of box.querySelectorAll('.cit')) {
      const i = set.items.find(i => i.id == e.dataset.i);
      if (!i) continue;
      const a = spot(i, w, p), up = (k, x, y, em) => { put(e, k + 'x', (x / w * 100).toFixed(2) + '%'); put(e, k + 'y', (y / h * 100).toFixed(2) + '%'); put(e, k + 'f', (em / w * 100).toFixed(3) + 'cqw'); };
      up('--', a.x, a.y, a.em);
      if (i.k != 'now') continue;
      // Grown, it stays between the car's own gauges, or at least on the picture.
      const z = p.c, inside = i.z == 'c', em = inside ? Math.min(a.em * 1.05, z.w / 15.2) : Math.min(a.em * 1.35, w / 17), l = inside ? z : { x: p.em, y: p.em, w: w - 2 * p.em, h: h - 2 * p.em };
      up('--b', between(a.x, l.x + 7.6 * em, l.x + l.w - 7.6 * em), between(a.y, l.y + 3.1 * em, l.y + l.h - 3.1 * em), em);
    }
  };
  const gauges = () => { const g = c.game().car?.gauges; return Array.isArray(g) && g.length == 10 && g.every(Number.isFinite) && g[2] > 20 && g[5] > 20 && g[8] > g[6] && g[9] > g[7] ? [...g, ...(small() || [])] : null; };
  const items = edits => set.items.filter(i => edits || i.k != 'app' || c.app()).map(i => {
    const h = KIND[i.k][2](i.t), what = `class="cit k-${i.k}" data-i="${i.id}"${i.f ? ` style="z-index:${i.f * 9}"` : ''}`;
    return edits ? `<button ${what} data-k="ci-${i.id}" data-a="cpick:${i.id}" aria-label="${KIND[i.k][0]}" aria-pressed="${sel == i.id}">${i.k == 'app' ? h.replace('></', '>' + (c.app() ? c.icon(c.app()) : I('grid')) + '</') : h}<i class="rz"></i></button>` : `<div ${what}>${i.k == 'app' ? h.replace('class', 'id="slot3" class') : h}</div>`;
  }).join('');

  // --- now playing: small beside the rest, and larger for a moment when the song or the station changes ---
  let song = null, till = 0, timer = 0;
  // In the settings' picture only when it is to be seen: there it would lie on what is being set up.
  let preview = false;
  const grown = (on, moves = true) => {
    for (const e of document.querySelectorAll(preview || !on ? '#s3 .k-now, .cprev .k-now' : '#s3 .k-now')) {
      if (e.classList.contains('up') == on) continue;
      const from = e.offsetWidth;
      e.classList.toggle('up', on);
      if (moves && from && e.offsetWidth && !matchMedia('(prefers-reduced-motion:reduce)').matches) e.animate([{ transform: `translate(-50%,-50%) scale(${from / e.offsetWidth})` }, { transform: 'translate(-50%,-50%)' }], { duration: 240, easing: 'ease-out' });
    }
    // What it would only half cover is gone for that moment. An app and the car's gauges stay.
    for (const box of document.querySelectorAll('#s3, .cprev')) {
      const up = on && box.querySelector('.k-now.up:not(.nil)')?.getBoundingClientRect();
      for (const e of box.querySelectorAll('.cit:not(.k-now,.k-app,.k-ind)')) {
        const r = up && !e.querySelector('.dial') && e.getBoundingClientRect();
        e.classList.toggle('under', !!r && r.left < up.right && r.right > up.left && r.top < up.bottom - 2 && r.bottom > up.top + 2);
      }
    }
  };
  const grow = (ms, shown = false) => { if (preview && !shown) grown(false); preview = shown; till = Date.now() + ms; clearTimeout(timer); timer = setTimeout(() => { grown(false); roll(); }, ms); grown(true); roll(); };
  const playing = () => {
    const m = c.now(), all = [...document.querySelectorAll('#s3 .k-now, .cprev .k-now')];
    for (const e of all) {
      const t = m ? m.t : 'Nothing playing', a = m ? m.a : '', pic = m?.pic || '', [b, s, p] = [e.querySelector('b'), e.querySelector('small'), e.querySelector('.pc')];
      if (b.textContent != t) b.textContent = t;
      if (s.textContent != a) s.textContent = a;
      if (p.pic != pic) { p.pic = pic; p.innerHTML = pic; }
      e.classList.toggle('nil', !m);
    }
    const id = m ? m.id : '';
    if (id == song) return;
    const was = song; song = id;
    if (id && was != null && set.grow && all.length) grow(set.grow * 1000);
  };

  // Long names roll, at speed too: the needles beside them are drawn all the time anyway. Not in the settings' picture
  // of it, and not while it is large: there a name has two lines.
  const rolls = {};
  const roll = () => {
    for (const e of document.querySelectorAll('#s3 .k-now')) for (const q of ['b', 'small']) window.rolling(e.querySelector(q), rolls[e.dataset.i + q] ||= {}, false);
  };

  let had = null;
  const paint = d => {
    if (had != (had = !!small())) { sel = 0; setTimeout(draw); }
    for (const e of document.querySelectorAll('#s3 .cit, .cprev .cit')) { const f = e.classList[1]?.slice(2); KIND[f]?.[3]?.(e, d); } };

  // --- the cluster itself ---
  let html = '', where = '';
  const drawn = (el, area) => {
    const now = area ? c.own() || items(false) : '';
    if (now != html) { html = now; where = ''; el.innerHTML = now; }
    playing(); paint(c.game().car || {});
    fit(el, area);
    for (const e of document.querySelectorAll('.cprev')) { place(e, ...frame()); }
    if (Date.now() < till) grown(true, false);
    roll();
    const n = NEEDLE[set.needle] || '', st = document.documentElement.style;
    if (st.getPropertyValue('--needle') != n) n ? st.setProperty('--needle', n) : st.removeProperty('--needle');
  };
  let size = null;
  const fit = (el, area) => {
    size = area ? area.slice(2) : size;
    if (!area) return;
    if (c.app()) needsApp();
    const g = gauges(), id = JSON.stringify([size, g, set.items]);
    if (id != where) { where = id; el.classList.toggle('own', !!g); place(el, ...size, g); }
  };
  /** The shape of this car's cluster. Without one, a common shape. */
  const frame = () => { const s = c.size() || size; return s ? [...s, gauges()] : [1536, 498, null]; };

  // --- setting it up ---
  let sel = 0, chosen = false; // chosen: pressed or taken from the list, so it is the one to drag, whatever else is there
  const one = () => set.items.find(i => i.id == sel);
  const edit = f => v => { const i = one(); if (i) { f(i, v); save(); } };
  const ico = (i, a, t) => `<button class="pill ico" data-k="${a}" data-a="${a}" aria-label="${t}">${I(i)}</button>`;
  const outline = ([w, h, g]) => Object.values(parts(w, h, g)).filter(z => z.w).map(z => `<i class="zn${z.ring ? ' ring' : ''}" style="left:${z.x / w * 100}%;top:${z.y / h * 100}%;width:${z.w / w * 100}%;height:${z.h / h * 100}%"></i>`).join('');
  views['set-clus'] = () => {
    const i = one(), f = frame(), k = i && KIND[i.k];
    return `<div class="bar"><h2>Dash cluster</h2>${pill('Reset', 'creset')}${pill('Done', 'go:set-disp', 1)}</div><div class="cprev" style="aspect-ratio:${f[0]}/${f[1]}">${outline(f)}${items(true)}</div><div class="g scr">${
      i ? `<div class="li"><div><b>${k[0]}</b><small>${Math.round(i.s * 100)}%</small></div>${ico('minus', 'csize:-1', 'Smaller')}${ico('plus', 'csize:1', 'Larger')}${pill('Remove', 'crm:')}</div>${k[1].length > 1 ? `<div class="li adds"><div><b>Look</b></div><div class="ps">${k[1].map((n, t) => pill(n, 'clook:' + t, i.t == t)).join('')}</div></div>` : ''}<div class="li"><div><b>Move</b><small>Or drag it</small></div>${ico('left', 'cmove:l', 'Left')}${ico('up', 'cmove:u', 'Up')}${ico('down', 'cmove:d', 'Down')}${ico('right', 'cmove:r', 'Right')}</div>`
        : '<div class="li"><div><b>Pick an item to change it</b><small>Drag it to move it, and its corner to resize it</small></div></div>'}${i ? `<div class="li"><div><b>Where they overlap</b></div>${pill('In front', 'cfront:', i.f == 1)}${pill('Behind', 'cback:', i.f == -1)}</div>` : ''}<div class="li adds"><div><b>On the dash</b><small>To pick one that is under another</small></div><div class="ps">${set.items.map(i => pill(KIND[i.k][0], 'cpick:' + i.id, i.id == sel)).join('')}</div></div><div class="li adds"><div><b>Add</b></div><div class="ps">${pill('Fuel ring', 'cadd:fuel.4')}${Object.entries(KIND).filter(([k]) => k != 'app' || !set.items.some(i => i.k == 'app')).map(([k, v]) => pill(v[0], 'cadd:' + k)).join('')}</div></div><div class="li"><div><b>Now playing grows</b><small>When the song or station changes</small></div>${[[0, 'Off'], [3, '3 s'], [5, '5 s'], [8, '8 s']].map(([v, t]) => pill(t, 'cgrow:' + v, set.grow == v)).join('')}</div><div class="li"><div><b>Needles</b></div>${Object.keys(NEEDLE).map(k => pill(k[0].toUpperCase() + k.slice(1), 'cneedle:' + k, set.needle == k)).join('')}</div></div>`;
  };
  /** Moves an item to a place on the picture. It then belongs to the part it is nearest to. */
  const moveTo = (i, x, y, snap) => {
    const [w, h, g] = frame(), p = parts(w, h, g);
    x = between(x, 0, w); y = between(y, 0, h);
    const far = z => Math.hypot(Math.max(0, Math.abs(x - z.x - z.w / 2) - (z.ring ? 0 : z.w / 2)), Math.max(0, Math.abs(y - z.y - z.h / 2) - (z.ring ? 0 : z.h / 2))) - (z.ring ? z.w / 2 : 0);
    i.z = ['l', 'c', 'r', 'a', 'b'].filter(k => p[k]).sort((a, b) => far(p[a]) - far(p[b]))[0];
    const z = p[i.z], line = v => snap && Math.abs(v - .5) < .035 ? .5 : +v.toFixed(3);
    i.x = line((x - z.x) / z.w); i.y = line((y - z.y) / z.h);
  };
  const room = () => set.items.length < MOST || (toast('The cluster is full. Remove something first'), false);
  const add = k => { const i = make([k, 'c', .5, k == 'app' ? .47 : .5, 1, 0]); set.items.push(i); return i; };
  Object.assign(act, {
    cpick: v => { sel = sel == v ? 0 : +v; chosen = true; },
    cfront: edit(i => { i.f = i.f == 1 ? 0 : 1; }), cback: edit(i => { i.f = i.f == -1 ? 0 : -1; }),
    clook: edit((i, v) => { i.t = KIND[i.k][1][+v] ? +v : 0; }),
    csize: edit((i, v) => { i.s = +between(i.s * (v > 0 ? 1.1 : 1 / 1.1), SMALL, LARGE).toFixed(2); }),
    cmove: edit((i, v) => { const [w, h, g] = frame(), a = spot(i, w, parts(w, h, g)), d = h * .03; moveTo(i, a.x + (v == 'l' ? -d : v == 'r' ? d : 0), a.y + (v == 'u' ? -d : v == 'd' ? d : 0)); }),
    crm: () => { const i = one(); if (!i) return; const at = set.items.indexOf(i); set.items.splice(at, 1); sel = 0; save(); toast(KIND[i.k][0] + ' removed', () => { set.items.splice(at, 0, i); save(); }); if (i.k == 'app') c.appGone(); },
    cadd: v => { const [k, t] = v.split('.'); if (!KIND[k] || !room()) return; const i = add(k); if (KIND[k][1][+t]) i.t = +t; sel = i.id; chosen = true; save(); if (k == 'app' && !c.app()) toast('Open an app and press its dash button to show it here'); },
    creset: () => { const was = set.items; set.items = (small() ? SMALL_TOO : DEF).map(make); if (c.app()) needsApp(); sel = 0; save(); toast('The cluster is as it came', () => { set.items = was; save(); }); },
    cgrow: v => { set.grow = +v; save(); if (set.grow) setTimeout(() => grow(set.grow * 1000, true), 60); },
    cneedle: v => { set.needle = v; save(); },
  });
  const needsApp = () => { if (!set.items.some(i => i.k == 'app')) { add('app'); save(); } };
  /** The items at a point of the settings' picture, the smallest first. A small one can also be pressed right beside it. */
  const under = (box, x, y) => {
    const near = Math.max(6, box.clientHeight / 40), found = [];
    for (const e of box.querySelectorAll('.cit')) {
      const i = set.items.find(i => i.id == e.dataset.i), r = e.getBoundingClientRect(), [w, h] = [r.width / 2, r.height / 2], [dx, dy] = [Math.abs(x - r.left - w), Math.abs(y - r.top - h)];
      const more = Math.min(w, h) < 24 ? near : 0, round = e.querySelector('.dial,.rg');
      if (i && (round ? Math.hypot(dx, dy) <= w + more : dx <= w + more && dy <= h + more)) found.push([w * h, i]);
    }
    return found.sort((a, b) => a[0] - b[0]).map(f => f[1]);
  };
  // Dragging. The page may be drawn anew meanwhile, so nothing holds on to an element.
  let drag = null, moved = false;
  document.addEventListener('pointerdown', e => {
    const box = e.target.closest?.('.cprev');
    if (!box || e.button) return;
    // What is picked already stays so while it is dragged, also from under another one.
    const all = under(box, e.clientX, e.clientY), rz = !!e.target.closest('.rz'), i = rz || chosen && all.includes(one()) ? one() : all[0];
    if (!i) return;
    const b = box.getBoundingClientRect(), [w, h, g] = frame(), k = w / b.width, a = spot(i, w, parts(w, h, g));
    drag = { i, id: e.pointerId, k, a, b, x: e.clientX, y: e.clientY, s: i.s, size: rz, all };
    moved = false;
  });
  addEventListener('pointermove', e => {
    if (!drag || e.pointerId != drag.id) return;
    const { i, k, a, b, x, y } = drag, dx = e.clientX - x, dy = e.clientY - y;
    if (!moved && Math.hypot(dx, dy) < 4) return;
    moved = true;
    if (drag.size) { const mx = b.left + a.x / k, my = b.top + a.y / k; i.s = +between(drag.s * Math.hypot(e.clientX - mx, e.clientY - my) / Math.max(8, Math.hypot(x - mx, y - my)), SMALL, LARGE).toFixed(2); }
    else moveTo(i, a.x + dx * k, a.y + dy * k, true);
    c.again();
    for (const p of document.querySelectorAll('.cprev')) place(p, ...frame());
  });
  for (const t of ['pointerup', 'pointercancel']) addEventListener(t, e => {
    if (!drag || e.pointerId != drag.id) return;
    const { i, all, size } = drag; drag = null;
    if (moved) { save(); if (sel != i.id) chosen = false; sel = i.id; }
    // A press picks the smallest one there, and the next press there the one under it.
    else if (!size && t == 'pointerup' && all.length) chosen = true, sel = all.length == 1 && sel == i.id ? 0 : all[(all.findIndex(a => a.id == sel) + 1) % all.length].id;
    moved = false;
    setTimeout(draw); // (after the click, which does nothing here)
  });
  // The pointer goes by what is under it, above: a click would only ever reach what is on top.
  document.addEventListener('click', e => { if (e.detail && e.target.closest?.('.cprev')) { e.stopPropagation(); e.preventDefault(); } }, true);

  const css = document.createElement('style');
  css.textContent = `
#s3,.cprev{container-type:size}#s3,.cprev{background:#000 var(--cbg,none) center/100% 100% no-repeat}
.cprev{position:relative;flex:none;width:100%;border-radius:1.2em;overflow:hidden;touch-action:none}
.cit{position:absolute;left:var(--x);top:var(--y);font-size:var(--f);transform:translate(-50%,-50%);z-index:1;display:grid;justify-items:center;gap:.3em;text-align:center;white-space:nowrap;line-height:1.1;font-variant-numeric:tabular-nums;color:var(--ink)}
.cit b{font-size:1.75em;font-weight:600}.cit .hu{font-size:4.6em;line-height:1}.cit small{font-size:1.1em;color:var(--dim)}.cit .ln{display:flex;align-items:center;gap:.4em}.cit .ln svg{font-size:2em}.cit .sy svg{font-size:2em}
.cit .dial{width:10em;max-width:none}.cit .inds{width:14em}.cit .mt{width:7em}.k-ind{z-index:4}.k-app{z-index:2}.k-now{z-index:3}
:is(#s3,.cprev) .dial .nd path{stroke:var(--needle,var(--nc,var(--bad)))}:is(#s3,.cprev) .dial .nd .fl{fill:var(--needle,var(--nc,var(--bad)));stroke:none}
.ap{width:16em;height:9em;background:#000;border-radius:.4em;overflow:hidden;position:relative;display:grid;place-items:center}.ap canvas{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;display:block}.cprev .ap{background:rgba(var(--lift),.122)}.cprev .ap{place-items:start;padding:.5em;box-sizing:border-box}.cprev .ap svg{font-size:1.7em}.cprev .ap .ic{font-size:.6em}
.nw{display:flex;align-items:center;gap:.6em;max-width:14em;text-align:left}.nw>div{display:grid;gap:.1em;min-width:0}.cit .nw b,.cit .nw small{overflow:hidden;text-overflow:ellipsis}#s3 .nw :is(b,small){text-overflow:clip}#s3 .nw :is(b,small) i{font-style:normal;display:inline-block}#s3 .up .nw b i{display:inline}.cit .nw b{font-size:1.15em}.cit .nw small{font-size:.95em}.cit .nw small:empty{display:none}
.pc{position:relative;flex:none;width:2.9em;height:2.9em;border-radius:.45em;overflow:hidden;background:rgba(var(--lift),.122)}.pc :is(img,svg){position:absolute;inset:0;width:100%;height:100%;object-fit:cover}.pc .bk{display:none}.pc .logo{object-fit:contain}.pc .bars{transform:scale(1.34)}.nw.tx .pc,.nil .pc{display:none}
#s3 .nil{display:none}.under{visibility:hidden}
.up{left:var(--bx);top:var(--by);font-size:var(--bf)}.up .nw{width:15.2em;max-width:none;background:#000;padding:.35em .4em;gap:.8em}.up .pc{width:5.4em;height:5.4em;border-radius:.6em}.cit.up .nw b{font-size:1.5em;white-space:normal;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2}.cit.up .nw small{font-size:1.15em}.up .nw.tx{justify-content:center;text-align:center}
.zn{position:absolute;border:1px dashed rgba(var(--lift),.200);border-radius:.6em}.zn.ring{border-radius:50%}
.cprev .cit{cursor:grab;touch-action:none}.cprev .cit>*{pointer-events:none}.cprev .cit>.rz{pointer-events:auto;display:none;font-size:max(1em,12px)}.cprev .cit[aria-pressed=true]{z-index:20!important;outline:2px solid #fff;outline-offset:2px;border-radius:.3em}.cprev .cit[aria-pressed=true]>.rz{display:block;right:-.6em;bottom:-.6em}.cprev .nil{opacity:.6}
#s.pad .cprev .cit:focus{outline:3px solid var(--good);outline-offset:4px;border-radius:.3em;box-shadow:none}
.adds{align-items:flex-start}.ps{display:flex;flex-wrap:wrap;gap:.5em;flex:4!important}.ps .pill{height:2.6em}`;
  document.head.append(css);
  return { drawn, fit, needsApp, paint, add: (k, v) => { KIND[k] = v; } };
};
