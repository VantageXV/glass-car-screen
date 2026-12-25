// Apps and mods by others (src/guests.rs has the program's side, `ui/sdk.js` an app's). A guest is an app's folder, a
// mod that is connected, or both under one id; it brings places and areas for Maps, a panel of buttons, items for the
// sidebar and the dash cluster, and an app also pages of its own. Those run in frames that are boxed in. What a guest
// says is only ever taken as text, numbers and names from lists: nothing of it goes into this page as it is.
window.carColor = v => typeof v == 'string' && v.length < 80 && !/[;{}<>"'\\]|url|var/i.test(v) && CSS.supports('color', v) ? v : '';
window.carGuests = c => {
  const { $, S, P, I, H, esc, pill, views, act, draw, toast, send } = c, color = window.carColor;
  const all = new Map(), set = carRead('carguests', {}), ID = /^[a-z0-9-]{1,50}$/;
  const keep = () => { localStorage.carguests = JSON.stringify(set); };
  P.plug = 'M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4';
  const text = (v, n = 40) => typeof v == 'string' || typeof v == 'number' ? String(v).replace(/[\p{Cc}]+/gu, ' ').slice(0, n) : '';
  const num = (v, or = null) => typeof v == 'number' && Number.isFinite(v) ? v : or;
  const obj = v => v && typeof v == 'object' && !Array.isArray(v) ? v : {};
  const list = v => Array.isArray(v) ? v : [];
  const key = id => 'x-' + id, of = a => typeof a == 'string' && a.startsWith('x-') ? all.get(a.slice(2)) : null;
  const guest = id => {
    let g = all.get(id);
    if (!g) all.set(id, g = { id, name: id, by: '', about: '', icon: null, color: '', uses: [], sites: [], app: null, mod: false, from: { file: {}, app: {}, mod: {} }, panel: null, items: new Map(), listen: null, wrong: '', seen: Date.now() });
    return g;
  };
  const on = g => (set[g.id]?.on ?? !g.app?.example) && !g.error;
  /** What an app wants that the person is asked about once: the internet, and hands on the car. */
  const WANTS = g => g.app ? [...g.sites, ...(g.uses.includes('car') ? ['car'] : [])].join() : '';
  const may = g => !WANTS(g) || set[g.id]?.ok == WANTS(g);

  // --- icons: one of the car screen's own by its name, a path on a 24 x 24 grid, or a picture ---
  const PATH = /^[Mm][\d\sMmLlHhVvCcSsQqTtAaZz,.eE+-]{3,3000}$/, NAMED = new Set();
  const hash = t => [...t].reduce((n, x) => (n * 31 + x.codePointAt(0)) >>> 0, 7).toString(36);
  const iconOf = (g, v) => {
    if (typeof v != 'string' || !v) return null;
    if (/^\w{1,20}$/.test(v) && Object.hasOwn(P, v)) return { n: v };
    if (PATH.test(v)) { const n = 'xi' + hash(v); P[n] = v; NAMED.add(n); return { n }; }
    if (/^data:image\/(png|jpeg|webp|svg\+xml);base64,[A-Za-z0-9+/=]+$/.test(v) && v.length < 90000) return { src: v };
    if (g.app && /^[^\\:*?"<>|]+\.(png|jpe?g|webp|svg)$/i.test(v) && !v.split('/').some(p => !p || p.startsWith('.'))) return { src: at(g) + v.split('/').map(enc).join('/') + '?v=' + g.stamp };
    return null;
  };
  const enc = p => encodeURIComponent(p).replace(/['()]/g, h => '%' + h.charCodeAt(0).toString(16));
  const at = g => window.CARAPPS + (g.skin ? 's/' : 'a/') + enc(g.folder) + '/';
  const sign = (i, or = 'plug') => i?.src ? `<img class="xim" src="${esc(i.src)}" alt="">` : I(i?.n || or);
  const tile = g => g.icon?.src ? `<div class="ic xic"><img src="${esc(g.icon.src)}" alt=""></div>` : `<div class="ic" style="background:${g.color || `hsl(${parseInt(hash(g.id), 36) % 360} 45% 38%)`}">${g.icon ? I(g.icon.n) : `<b style="font-size:2.4em;font-weight:600">${esc([...g.name][0]?.toUpperCase() || '?')}</b>`}</div>`;

  // --- what a guest is ---
  const about = (g, a) => {
    g.name = text(a.name) || g.name; g.by = text(a.author || a.by); g.about = text(a.about, 120);
    g.color = color(a.color) || g.color; g.icon = iconOf(g, a.icon) || g.icon;
  };
  /** Reads the apps' folder; what changed in there starts anew. */
  const load = async () => {
    let l;
    try { l = await (await fetch(`/apps?k=${window.CAR}`)).json(); } catch { return; }
    const here = new Set(l.map(a => a.id));
    for (const g of [...all.values()]) if (g.app && !g.skin && !here.has(g.id)) { shut(g); g.app = null; g.from.app = {}; g.from.file = {}; if (!g.mod) gone(g); }
    for (const a of l) {
      if (!ID.test(a.id)) continue;
      const g = guest(a.id), was = g.stamp;
      if (was == a.stamp && (g.app || g.error)) continue;
      if (was) shut(g);
      Object.assign(g, { folder: a.folder, stamp: a.stamp, error: a.error || '', wrong: '', app: a.error ? {} : obj(a.app), from: { file: {}, app: {}, mod: g.from.mod } });
      if (a.error) { g.name = a.folder; continue; }
      g.icon = null; g.color = ''; about(g, { name: a.folder, ...a.app });
      g.uses = list(a.app.uses).filter(u => ['car', 'music'].includes(u));
      g.sites = list(a.app.internet).filter(s => typeof s == 'string' && /^[a-z0-9.*:-]+$/.test(s));
      const m = a.map;
      if (m) told(g, 'file', { op: 'places', list: Array.isArray(m) ? m : m.places }), told(g, 'file', { op: 'areas', list: m.areas });
      if (was && set[g.id]?.seen) toast(g.name + ' was read again');
    }
    placed(); entries(); draw();
  };
  /** Its place among the apps: once by itself, then as the person has it. */
  const entries = () => {
    let changed = false;
    for (const g of all.values()) {
      const a = key(g.id), can = on(g) && !g.skin && (g.app?.page || g.panel);
      if (can) {
        c.name(a, g.name);
        views[a] = there => view(g, there);
        if (!set[g.id]?.seen) { set[g.id] = { ...set[g.id], seen: 1 }; c.add(a); changed = true; }
      } else if (views[a]) { delete views[a]; c.unname(a); if (S.view == a) S.view = 'home'; }
    }
    if (changed) keep();
    c.listed();
  };
  const gone = g => { all.delete(g.id); };
  const shut = g => { for (const f of [...frames.values()]) if (f.g == g) drop(f); g.from.app = {}; if (!g.mod) { g.panel = null; g.items.clear(); } };

  // --- its page, or its panel ---
  const LIKE = { car: 'Control the car: doors, locks, windows and lights', music: 'See and control what plays' };
  const wants = g => [...(g.uses.includes('car') ? [['ajar', LIKE.car]] : []), ...(g.sites.length ? [['globe', 'Use the internet: ' + g.sites.map(esc).join(', ')]] : [])];
  const view = (g, there) => {
    const a = key(g.id), head = `<div class="bar"><h2>${esc(g.panel?.title && !g.app?.page ? g.panel.title : g.name)}</h2>${c.mover(a)}</div>`;
    if (!may(g)) return head + `<div class="g ph">${tile(g)}<p>${esc(g.name)}${g.by ? ' by ' + esc(g.by) : ''} wants to:</p>${wants(g).map(([i, t]) => `<p class="xw">${I(i)}<span>${t}</span></p>`).join('')}<div class="bar">${pill('Not now', 'go:home')}${pill('Allow', 'xok:' + g.id, 1)}</div></div>`;
    return head + (g.app?.page ? `<div class="xslot" data-x="page:${g.id}"></div>` : `<div class="g scr xp">${rows(g) || '<p class="empty">Nothing to show yet.</p>'}</div>`);
  };
  act.xok = id => { const g = all.get(id); if (!g) return; set[id] = { ...set[id], ok: WANTS(g) }; keep(); behind(); };

  // --- a panel: rows of buttons and the like, drawn as the car screen's own ---
  const TYPES = ['title', 'text', 'button', 'toggle', 'choice', 'slider', 'bar', 'input'];
  const row = (g, r) => {
    r = obj(r);
    return { id: text(r.id, 60), type: TYPES.includes(r.type) ? r.type : 'text', name: text(r.name, 80), note: text(r.note, 160), icon: iconOf(g, r.icon), color: color(r.color), car: r.car === true, off: r.off === true, label: text(r.label, 30), on: r.on === true,
      value: typeof r.value == 'number' ? num(r.value, 0) : text(r.value, 200), min: num(r.min, 0), max: num(r.max, 100), step: num(r.step, 1) || 1, unit: text(r.unit, 8), hint: text(r.hint),
      options: list(r.options).slice(0, 12).map(o => typeof o == 'object' && o ? { id: text(o.id, 60), name: text(o.name) } : { id: text(o, 60), name: text(o) }), buttons: list(r.buttons).slice(0, 4).map(b => ({ id: text(obj(b).id, 60), name: text(obj(b).name, 30), icon: iconOf(g, obj(b).icon) })) };
  };
  const rows = (g, car) => (g.panel?.rows || []).map((r, i) => {
    if (car && !r.car) return '';
    const n = `${g.id}=${i}`, button = (t, a, on, i) => `<button class="pill" data-k="${a}" data-a="${a}" aria-pressed="${!!on}"${r.off ? ' disabled' : ''}>${i ? sign(i) : ''}${esc(t)}</button>`;
    if (r.type == 'title') return `<h3 class="xh">${esc(r.name)}</h3>`;
    const what = `${r.icon ? `<i class="ci mk"${r.color ? ` style="background:${r.color}"` : ''}>${sign(r.icon)}</i>` : ''}<div><b>${esc(r.name)}</b>${r.note ? `<small>${esc(r.note)}</small>` : ''}</div>`;
    return `<div class="li">${what}${
      r.type == 'button' ? button(r.label || r.name, 'xb:' + n, 1) : r.type == 'toggle' ? button(r.on ? 'On' : 'Off', 'xt:' + n, r.on) : r.type == 'choice' ? r.options.map((o, j) => button(o.name || o.id, `xc:${n}=${j}`, o.id == r.value)).join('')
      : r.type == 'slider' ? `<span class="xv">${esc(r.value)}${esc(r.unit)}</span><input type="range" data-k="xs:${n}" data-xs="${n}" min="${r.min}" max="${r.max}" step="${r.step}" value="${+r.value || 0}" aria-label="${esc(r.name)}"${r.off ? ' disabled' : ''}>`
      : r.type == 'bar' ? `<div class="mt xm"><i style="width:${Math.round(Math.max(0, Math.min(1, +r.value || 0)) * 100)}%"></i></div>`
      : r.type == 'input' ? `<input type="search" id="xi-${n.replace('=', '-')}" data-k="xi:${n}" data-xi="${n}" placeholder="${esc(r.hint)}" aria-label="${esc(r.name)}" value="${esc(r.value)}">`
      : r.value !== '' ? `<span class="xv">${esc(r.value)}</span>` : ''}${r.buttons.map((b, j) => button(b.name, `xr:${n}=${j}`, 0, b.icon)).join('')}</div>`;
  }).join('');
  const rowAt = v => { const [id, i, j] = v.split('='), g = all.get(id), r = g?.panel?.rows[+i]; return r && { g, r, j: +j }; };
  const changed = (g, r, value) => post(g, { op: 'changed', row: r.id, value });
  act.xb = v => { const x = rowAt(v); if (x) post(x.g, { op: 'pressed', row: x.r.id }); };
  act.xr = v => { const x = rowAt(v); if (x) post(x.g, { op: 'pressed', row: x.r.id, button: x.r.buttons[x.j]?.id }); };
  act.xt = v => { const x = rowAt(v); if (x) { x.r.on = !x.r.on; changed(x.g, x.r, x.r.on); } };
  act.xc = v => { const x = rowAt(v), o = x?.r.options[x.j]; if (o) { x.r.value = o.id; changed(x.g, x.r, o.id); } };
  let sliding = 0;
  document.addEventListener('input', e => {
    const x = e.target.dataset?.xs && rowAt(e.target.dataset.xs);
    if (!x) return;
    x.r.value = +e.target.value; sliding = Date.now() + 400;
    const t = e.target.previousElementSibling; if (t) t.textContent = x.r.value + x.r.unit;
    clearTimeout(x.r.t); x.r.t = setTimeout(() => changed(x.g, x.r, x.r.value), 60);
  });
  document.addEventListener('input', e => { const x = e.target.dataset?.xi && rowAt(e.target.dataset.xi); if (x) { x.r.value = e.target.value.slice(0, 200); clearTimeout(x.r.t); x.r.t = setTimeout(() => changed(x.g, x.r, x.r.value), 400); } });

  // --- the frames. They lie over the place that the page leaves for them, so that drawing the page anew keeps them ---
  const frames = new Map(); // by what they show: page:garage, behind:garage, skin:home
  const source = new WeakMap();
  const open = (id, g, src) => {
    const el = document.createElement('iframe');
    el.className = 'xf'; el.setAttribute('sandbox', 'allow-scripts'); el.setAttribute('allow', 'autoplay'); el.setAttribute('aria-label', g.name); el.dataset.x = id;
    el.src = at(g) + src;
    const f = { id, g, el, sent: {}, listen: null, shown: null, used: Date.now(), ready: false };
    // The highlight comes in at the side that it came from.
    el.addEventListener('focus', e => {
      if (c.game().panel != 'pad' || !f.ready) return;
      const a = e.relatedTarget?.getBoundingClientRect(), b = el.getBoundingClientRect();
      say(f, { op: 'enter', ...(a && b.width && b.height ? { x: ((a.left + a.right) / 2 - b.left) / b.width, y: ((a.top + a.bottom) / 2 - b.top) / b.height } : {}) });
    });
    // (One that left for a place that isn't its own is empty now: it starts again, though not over and over.)
    el.addEventListener('load', () => { clearTimeout(f.empty); if (f.hailed) { f.hailed = false; return; } f.ready = false; f.empty = setTimeout(() => { if (f.ready || !frames.has(id) || (g.again || 0) > 3) return; g.again = (g.again || 0) + 1; g.wrong = 'It went to a page that it may not show, or does not load /car-screen.js'; drop(f); behind(); lay(); }, 2500); });
    frames.set(id, f);
    return f;
  };
  const drop = f => { clearTimeout(f.empty); f.el.remove(); frames.delete(f.id); if (typing == f) typing = null; };
  const attach = (f, to) => {
    if (f.el.parentNode == to) return;
    // (Moved this way it goes on as it was; an older browser starts it anew.)
    if (f.el.isConnected && to.moveBefore) to.moveBefore(f.el, null); else to.append(f.el);
    source.set(f.el.contentWindow, f);
  };
  /** The scripts that work without being seen. */
  const behind = () => {
    for (const g of all.values()) {
      const id = 'behind:' + g.id, want = g.app?.background && on(g) && may(g);
      if (want && !frames.has(id)) { const f = open(id, g, '~background'); f.el.hidden = true; attach(f, document.body); }
      else if (!want && frames.has(id)) drop(frames.get(id));
    }
  };
  const put = (e, k, v) => { if (e.style[k] != v) e.style[k] = v; };
  /** After each drawing of the page, and when sizes change: every frame goes where its place is now. */
  const lay = () => {
    const seen = new Set();
    for (const slot of document.querySelectorAll('.xslot')) {
      const id = slot.dataset.x, [kind, name] = id.split(':'), g = kind == 'skin' ? skin : all.get(name), r = slot.getBoundingClientRect(), home = slot.closest('.dsp');
      if (!g || !home || !r.width || !r.height || seen.has(id)) continue;
      const src = kind == 'skin' ? g.pages[name] : g.app?.page;
      if (!src) continue;
      seen.add(id);
      const f = frames.get(id) || open(id, g, src.split('/').map(enc).join('/')), b = home.getBoundingClientRect();
      attach(f, home); f.el.hidden = false; f.used = Date.now();
      put(f.el, 'left', r.left - b.left - home.clientLeft + 'px'); put(f.el, 'top', r.top - b.top - home.clientTop + 'px'); put(f.el, 'width', r.width + 'px'); put(f.el, 'height', r.height + 'px');
      f.home = home; f.rect = r;
      const screen = { w: Math.round(r.width), h: Math.round(r.height), on: home.id == 's3' ? 'cluster' : home.id == 's2' ? 'second' : 'main' }, now = JSON.stringify(screen);
      if (f.shown !== true || f.screen != now) { f.shown = true; f.screen = now; if (f.ready) { say(f, { op: 'theme', theme: theme(f) }); say(f, { op: 'shown', on: true, screen, pad: c.game().panel == 'pad' }); f.sent = {}; feed(); } }
    }
    const idle = [...frames.values()].filter(f => !seen.has(f.id) && !f.id.startsWith('behind:'));
    for (const f of idle) if (f.shown !== false) { f.shown = false; f.el.hidden = true; if (document.activeElement == f.el) f.el.blur(); if (typing == f) typing = null; say(f, { op: 'shown', on: false }); }
    // (The last few stay as they were left. A skin's go with the skin.)
    for (const f of idle.sort((a, b) => b.used - a.used).filter((f, i) => i > 2 || f.g.skin && f.g != skin)) drop(f);
  };
  const sizes = new ResizeObserver(() => lay());

  // --- what they get ---
  const say = (f, m) => f.el.contentWindow?.postMessage(m, '*'); // (a frame has no address to name; it can only show its own pages)
  /** To all of a guest: its pages, its script, its mod. */
  const post = (g, m) => { for (const f of frames.values()) if (f.g == g) say(f, m); if (g.mod) send({ op: 'mod', to: g.id, m }); };
  const VARS = ['ink', 'dim', 'on', 'onink', 'good', 'bad', 'warn', 'info', 'panel', 'lift', 'deep', 'pane'];
  const theme = f => {
    const st = getComputedStyle(document.documentElement), vars = Object.fromEntries(VARS.map(k => ['--' + k, st.getPropertyValue('--' + k).trim()])), r = f.rect, s = f.home, o = s?.getBoundingClientRect();
    vars['--glass'] = String(S.glass / 100);
    if (c.skinFont()) vars['--font'] = 'CarSkin';
    if (r && o) Object.assign(vars, { '--px': o.left - r.left + 'px', '--py': o.top - r.top + 'px', '--pw': o.width + 'px', '--ph': o.height + 'px' });
    return { vars, size: s ? parseFloat(getComputedStyle(s.id == 's3' ? s : s).fontSize) || 12 : 12, font: c.skinFont(), name: skin?.name || window.SKIN?.name || 'Default' };
  };
  /** The colours, the background or the letters may have changed. */
  let worn = '';
  const themed = () => { const st = document.documentElement.style.cssText + S.glass + c.skinFont() + $('#s').style.fontSize; if (st == worn) return; worn = st; for (const f of frames.values()) if (f.ready) say(f, { op: 'theme', theme: theme(f) }); };
  const TOPIC = {
    car: () => { const g = c.game(); return g.car ? { ...g.car, in: g.invehicle !== false, engine: g.engine !== false, power: g.power !== false, sizes: undefined, gauges: undefined, small: undefined } : null; },
    place: () => c.me(),
    radio: () => { const r = c.game().radio; return r ? { on: !!r.on, station: r.station || '', title: r.title || '', artist: r.artist || '', art: r.on ? c.cover() : '' } : null; },
    media: () => { const m = c.media(); return m.title ? { title: m.title, artist: m.artist || '', playing: !!m.playing, at: Math.round(m.at || 0), length: Math.round(m.dur || 0), art: c.game().radio?.on ? '' : c.cover() } : null; },
    time: () => { const g = c.game(); return g.min == null ? null : { minute: g.min, day: g.day ?? null }; },
    controls: () => c.game().fn || null,
    apps: () => c.apps(),
  };
  const MUSIC = ['radio', 'media'];
  const allowed = (g, t) => !MUSIC.includes(t) || !g.app || g.skin || g.uses.includes('music');
  /** What changed of what each one listens to. */
  const feed = () => {
    let now = null;
    const news = (to, l, g, sent) => {
      const m = {};
      for (const t of l) {
        if (!Object.hasOwn(TOPIC, t) || !allowed(g, t)) continue;
        now ||= {}; if (!(t in now)) { now[t] = TOPIC[t](); now[t + '|'] = JSON.stringify(now[t]); }
        if (sent[t] !== now[t + '|']) { sent[t] = now[t + '|']; m[t] = now[t]; }
      }
      const u = JSON.stringify(c.units());
      if (sent.units != u) { sent.units = u; m.units = c.units(); }
      if (Object.keys(m).length) to({ op: 'now', ...m });
    };
    for (const f of frames.values()) if (f.ready && f.listen && f.shown !== false) news(m => say(f, m), f.listen, f.g, f.sent);
    for (const g of all.values()) if (g.mod && g.listen && on(g)) news(m => send({ op: 'mod', to: g.id, m }), g.listen, g, g.sent ||= {});
  };

  // --- what they say ---
  const place = (g, p) => {
    p = obj(p);
    const x = num(p.x), y = num(p.y);
    if (x == null || y == null || Math.abs(x) > 30000 || Math.abs(y) > 30000) return null;
    const near = p.near === true || p.near === 'always' ? 1e9 : num(p.near, 1100);
    return { id: text(p.id, 60) || `${x},${y}`, x, y, z: num(p.z) ?? undefined, n: text(p.name) || g.name, l: text(p.note, 80), ic: iconOf(g, p.icon) || g.icon, k: color(p.color) || g.color || '', home: p.home === true || p.owned === true, r: near, big: p.big === true, buttons: list(p.buttons).slice(0, 3).map(b => ({ id: text(obj(b).id, 60), name: text(obj(b).name, 24) })) };
  };
  const area = a => {
    a = obj(a);
    const points = list(a.points).filter(p => Array.isArray(p) && num(p[0]) != null && num(p[1]) != null).slice(0, 400).map(p => [p[0], p[1]]), x = num(a.x), y = num(a.y), r = num(a.r);
    if (!(points.length > 1 || x != null && y != null && r > 0 && r < 20000)) return null;
    return { points: points.length > 1 ? points : null, x, y, r, k: color(a.color) || '#4c9dff', n: text(a.name), line: a.line === true, dashed: a.dashed === true };
  };
  let placing = 0;
  /** Its places changed: a moment later, since many may come at once. */
  const placed = () => { placing ||= setTimeout(() => { placing = 0; c.placed(); if (c.shown().includes('map')) c.later(); }, 60); };
  const ITEM = (g, i) => `x-${g.id}-${hash(i)}`;
  const CMD = ['door', 'window', 'lock', 'mirrors', 'lights', 'wipers', 'ind', 'roof', 'interior', 'engine', 'horn', 'siren'];
  let asked = null, drawing = 0;
  const soon = () => { drawing ||= setTimeout(() => { drawing = 0; if (Date.now() < sliding) return soon(); draw(); }, 80); };
  const seesPanel = g => c.shown().includes(key(g.id)) || c.shown().includes('fn');
  const told = (g, by, m, back = () => {}) => {
    const from = g.from[by] ||= {}, no = t => back({ op: 'error', text: t }), who = by == 'mod' || g.skin;
    switch (m.op) {
      case 'places': from.places = new Map(list(m.list).slice(0, 3000).map(p => place(g, p)).filter(Boolean).map(p => [p.id, p])); from.raw = new Map(list(m.list).map(p => [text(obj(p).id, 60), p])); return placed();
      case 'place': { const id = text(m.id, 60), was = from.raw?.get(id), { op, ...p } = m, now = { ...was, ...p }, q = place(g, now); if (!q) return no('A place needs x and y'); (from.raw ||= new Map()).set(id || q.id, now); (from.places ||= new Map()).set(q.id, q); return placed(); }
      case 'remove': from.places?.delete(text(m.id, 60)); from.raw?.delete(text(m.id, 60)); return placed();
      case 'areas': from.areas = list(m.list).slice(0, 300).map(area).filter(Boolean); return placed();
      case 'waypoint': return c.goTo(num(m.x) != null && num(m.y) != null && Math.abs(m.x) < 30000 && Math.abs(m.y) < 30000 ? { x: m.x, y: m.y, z: num(m.z) ?? undefined, n: text(m.name) } : null);
      case 'show': if (num(m.x) == null || num(m.y) == null) return no('car.map.show needs x and y'); c.show({ x: m.x, y: m.y, n: text(m.name) }); return draw();
      case 'panel': { const had = !!g.panel; g.panel = { title: text(m.title), rows: list(m.rows).slice(0, 80).map(r => row(g, r)) }; if (!had) entries(); if (!had || seesPanel(g)) soon(); return; }
      case 'row': { const i = g.panel?.rows.findIndex(r => r.id == text(m.id, 60)) ?? -1; if (i < 0) return no(`There is no row "${text(m.id)}" in the panel`); const was = g.panel.rows[i], n = row(g, { ...was, ...m }); for (const k of ['icon']) if (!(k in m)) n[k] = was[k]; if (!('options' in m)) n.options = was.options; if (!('buttons' in m)) n.buttons = was.buttons; g.panel.rows[i] = n; if (seesPanel(g)) soon(); return; }
      case 'item': { const id = text(m.id, 60); if (!id || g.items.size > 19 && !g.items.has(id)) return no('An item needs an id, and there can be 20'); const was = g.items.get(id) || {}, i = { ...was, ...m }; g.items.set(id, i); known(g, id, i); return paintItems(); }
      case 'listen': return 'to' in m && listened(g, list(m.to).filter(t => Object.hasOwn(TOPIC, t)), by, back);
      case 'say': if (text(m.text, 90)) { toast(text(m.text, 90)); if (m.chime) c.chime(); } return;
      case 'ask': { const id = text(m.id, 60), secs = Math.min(60, Math.max(3, num(m.seconds, 10))); c.offer({ icon: iconOf(g, m.icon) || g.icon, title: text(m.title, 40) || g.name, note: text(m.note, 60), button: text(m.button, 24) || 'OK', secs, honk: m.honk === true, chime: m.chime === true, then: yes => back({ op: 'answer', id, yes }) }); return; }
      case 'open': { const a = text(m.app), to = { maps: 'map', telemetry: 'car', controls: 'fn' }[a] || (a in views && !a.startsWith('set-') ? a : c.known(a) || (views[key(a)] ? key(a) : '')); if (!to) return no(`There is no app "${a}"`); act.go(to); return draw(); }
      case 'car': if (!who && !g.uses.includes('car')) return no('To control the car, app.json needs "uses": ["car"]'); if (!Array.isArray(m.do) || !CMD.includes(m.do[0])) return no('The car knows ' + CMD.join(', ')); return void send({ op: 'vehicle', cmd: m.do.slice(0, 3) });
      case 'radio': case 'media': {
        if (!who && !g.uses.includes('music')) return no('To control what plays, app.json needs "uses": ["music"]');
        if (m.op == 'radio') { if (['on', 'off', 'next', 'previous'].includes(m.do)) act.tune(m.do); else no('The radio knows on, off, next and previous'); return; }
        return c.play(m.do, num(m.at)) || no('What plays knows play, pause, toggle, next, previous and seek');
      }
      case 'tell': if (by == 'mod') { for (const f of frames.values()) if (f.g == g) say(f, { op: 'told', data: m.data }); } else if (g.mod) send({ op: 'mod', to: g.id, m: { op: 'told', data: m.data } }); else no('Its mod is not connected'); return;
      default: return no(`"${text(m.op)}" is not known here`);
    }
  };
  const listened = (g, to, by, back) => { if (by == 'mod') { g.listen = to; g.sent = {}; } else back({ listen: to }); feed(); };
  /** The program's word of a mod. */
  const heard = m => {
    if (m.op == 'mods') { for (const g of [...all.values()]) if (g.mod && !m.on.includes(g.id)) bye(g); return; }
    if (m.op == 'appfolder') return void load();
    if (!ID.test(m.id)) return;
    if (m.m.op == 'bye') { const g = all.get(m.id); if (g) bye(g); return; }
    const g = guest(m.id);
    if (m.m.op == 'hello') {
      g.mod = true; g.from.mod = {}; g.listen = null; if (!g.app) about(g, m.m);
      for (const f of frames.values()) if (f.g == g && f.ready) say(f, { op: 'mod', on: true });
      return draw();
    }
    if (on(g)) told(g, 'mod', m.m, a => send({ op: 'mod', to: g.id, m: a }));
  };
  const bye = g => {
    if (!g.mod) return;
    g.mod = false; g.from.mod = {}; g.listen = null; placed();
    if (g.app) { for (const f of frames.values()) if (f.g == g && f.ready) say(f, { op: 'mod', on: false }); } else { g.panel = null; g.items.clear(); entries(); gone(g); }
    paintItems(); draw();
  };

  // --- from the frames ---
  let typing = null, kept = carRead('carstores', {});
  addEventListener('message', e => {
    const f = source.get(e.source), m = e.data;
    if (!f || !frames.has(f.id) || f.el.contentWindow != e.source || !m || typeof m != 'object' || typeof m.op != 'string') return;
    const g = f.g;
    if (m.op == 'ready') {
      f.ready = f.hailed = true; f.sent = {}; f.listen = null;
      const icons = Object.fromEntries(Object.entries(P).filter(([n]) => !NAMED.has(n)));
      say(f, { op: 'hello', app: { id: g.id, name: g.name, version: text(g.app?.version, 20) }, store: kept[g.id] || {}, icons, units: c.units(), screen: f.screen ? JSON.parse(f.screen) : {}, theme: theme(f) });
      say(f, { op: 'shown', on: !!f.shown, pad: c.game().panel == 'pad' });
      if (g.mod) say(f, { op: 'mod', on: true });
      if (c.game().panel == 'pad' && document.activeElement == f.el) say(f, { op: 'enter' });
      return;
    }
    if (m.op == 'drew') { if (f.shown) c.drew(); return; }
    if (m.op == 'touch') return c.touched(f.el);
    if (m.op == 'typing') { typing = m.on ? f : typing == f ? null : typing; return; }
    if (m.op == 'leave' || m.op == 'key') {
      if (document.activeElement != f.el) return;
      if (m.op == 'leave' ? /^Arrow(Left|Right|Up|Down)$/.test(m.key) : /^(F1[3-8]|Home|Escape)$/.test(m.key)) f.el.dispatchEvent(new KeyboardEvent('keydown', { key: m.key, bubbles: true, cancelable: true }));
      return;
    }
    if (m.op == 'type') return keyboard(f, m);
    if (m.op == 'keep') {
      const t = JSON.stringify(obj(m.store));
      if (t.length > 32000) return say(f, { op: 'error', text: 'An app can keep 32 KB at most. This was not kept' });
      if (JSON.stringify(kept).length + t.length > 600000) return say(f, { op: 'error', text: 'All apps together have kept too much. This was not kept' });
      if (t == '{}') delete kept[g.id]; else kept[g.id] = JSON.parse(t);
      localStorage.carstores = JSON.stringify(kept);
      for (const o of frames.values()) if (o.g == g && o != f) say(o, { op: 'hello', app: { id: g.id, name: g.name }, store: kept[g.id] || {}, icons: P, units: c.units(), screen: o.screen ? JSON.parse(o.screen) : {}, theme: theme(o) });
      return;
    }
    if (m.op == 'broke') { console.warn(`app ${g.name}:`, text(m.text, 200)); if (g.wrong != text(m.text, 160)) { g.wrong = text(m.text, 160); if (S.view == 'set-mods') soon(); } return; }
    told(g, 'app', m, a => { if ('listen' in a) { f.listen = a.listen; f.sent = {}; } else say(f, a); });
  });
  // The keyboard on the screen writes into a field of ours, which passes it on.
  const field = Object.assign(document.createElement('input'), { id: 'xfield', tabIndex: -1 });
  field.setAttribute('aria-hidden', 'true');
  let into = null;
  const keyboard = (f, m) => {
    if (!f.home) return;
    into = f; f.home.append(field); field.value = text(m.value, 2000); field.placeholder = text(m.hint);
    c.keyboard(field, f.rect.top - f.home.getBoundingClientRect().top + num(m.at, 0) * f.rect.height > f.home.clientHeight / 2);
  };
  field.addEventListener('input', () => into && say(into, { op: 'typed', value: field.value }));
  field.addEventListener('keydown', e => { if (e.key == 'Enter' && into) { e.preventDefault(); e.stopPropagation(); say(into, { op: 'entered' }); } });
  field.addEventListener('focus', () => { if (into?.el.isConnected) into.el.focus(); });

  // --- items for the sidebar and the dash cluster. They are remembered, so that they keep their place until the guest is back ---
  const items = carRead('caritems', {});
  const seen = k => { const [, g, i] = /^x-(.+)-([^-]+)$/.exec(k) || []; const o = all.get(g); if (!o || !on(o)) return null; for (const [id, v] of o.items) if (hash(id) == i) return [o, v]; return null; };
  const words = k => { const s = seen(k); return s ? text(s[1].text, 40) : ''; };
  const drawItem = (k, look) => `<span class="xit" data-xit="${k}" data-look="${look ? 1 : 0}"></span>`;
  const paintItems = () => {
    for (const e of document.querySelectorAll('.dsp [data-xit]')) {
      const s = seen(e.dataset.xit), v = s?.[1], look = e.dataset.look == '1', bar = num(v?.value);
      const t = !v ? '<b>–</b>' : `${look ? `<small>${esc(text(v.name) || s[0].name)}</small>` : `<i class="sy" data-c="${['green', 'blue', 'red', 'amber'].includes(v.tone) ? v.tone : ''}">${sign(iconOf(s[0], v.icon) || s[0].icon)}</i>`}<b>${esc(text(v.text, 40))}</b>${bar == null ? '' : `<span class="mt"><i style="width:${Math.round(Math.max(0, Math.min(1, bar)) * 100)}%"></i></span>`}`;
      if (e.now != t) { e.now = t; e.innerHTML = t; }
    }
  };
  const known = (g, id, i) => {
    const k = ITEM(g, id), n = text(i.name) || g.name;
    if (items[k] == n) return;
    items[k] = n; for (const old of Object.keys(items).slice(0, -40)) delete items[old];
    localStorage.caritems = JSON.stringify(items); c.newItem(k, sidebar(k), cluster(k));
  };
  const sidebar = k => [esc(items[k]), t => drawItem(k, t)], cluster = k => [esc(items[k]), ['Icon', 'Text'], t => drawItem(k, t)];

  // --- a skin's own pages in place of ours: the home screen, telemetry, the dash cluster ---
  let skin = null;
  const PAGES = { home: 'Home', telemetry: 'Telemetry', cluster: 'Dash cluster' };
  /** The skin that is on, with its pages, or none. */
  const wear = m => {
    const pages = m && Object.keys(m.pages || {}).length ? m.pages : null, was = skin;
    skin = pages ? { id: 'skin-' + hash(m.id), skin: true, folder: m.id, name: m.name, stamp: m.stamp, pages, app: null, mod: false, uses: ['car', 'music'], sites: [], from: { app: {} }, items: new Map(), panel: null, icon: null, color: '' } : null;
    if (was) shut(was);
    worn = '';
  };
  const own = p => skin?.pages[p] && set[':pages'] !== false ? `<div class="xslot${p == 'telemetry' ? '' : ' whole'}" data-x="skin:${p}"></div>` : '';
  act.xpages = v => { set[':pages'] = v == '1'; keep(); };

  // --- settings ---
  act.xon = id => { const g = all.get(id); if (!g) return; const to = !on(g); set[id] = { ...set[id], on: to }; if (!to) { shut(g); g.from.mod = {}; g.items.clear(); if (!g.app) g.panel = null; } else if (g.app) { g.stamp = ''; load(); } else if (g.mod) toast(`${g.name} is back when it connects again`); keep(); entries(); placed(); behind(); };
  views['set-mods'] = () => {
    const l = [...all.values()].sort((a, b) => a.name.localeCompare(b.name));
    const has = g => [g.app?.page && 'app', g.app?.background && 'works in the background', g.mod && 'connected to the game', (n => n && `${n} on the map`)(placesOf(g).length)].filter(Boolean).join(', ');
    return `<div class="bar"><h2>Apps and mods</h2>${pill('Done', 'go:settings', 1)}</div><div class="g scr">${l.map(g => `<div class="li">${tile(g)}<div><b>${esc(g.name)}</b><small class="${g.error || g.wrong ? 'xbad' : ''}">${esc(g.error || g.wrong || [g.by && 'by ' + g.by, g.about || has(g)].filter(Boolean).join(' · '))}</small>${g.app && !g.error && wants(g).length ? `<small class="xmay">May ${wants(g).map(w => w[1][0].toLowerCase() + w[1].slice(1)).join('. May ')}</small>` : ''}</div>${g.error ? '' : pill(on(g) ? 'On' : 'Off', 'xon:' + g.id, on(g))}</div>`).join('')
      || '<p class="empty">None yet.</p>'}<div class="li"><div><small>Apps go in the apps folder beside the program, each in a folder of its own. Mods in the game show here while they are connected. docs has a guide to making them.</small></div></div></div>`;
  };

  // --- for Maps ---
  const placesOf = g => on(g) ? Object.values(g.from).flatMap(f => [...(f.places?.values() || [])]) : [];
  const css = document.createElement('style');
  css.textContent = `
.xslot{flex:1;min-height:0;border-radius:1.8em}#s3 .xslot,.xslot.over{position:absolute;inset:0}
.xmay{display:block}.xf{position:absolute;border:0;z-index:1;background:none;color-scheme:dark}.xf[hidden]{display:none}#s2 .xf,#s .xf{border-radius:1.8em}#s3 .xf{z-index:2}:is(#s,#s2).pad .xf:focus{outline:none;box-shadow:none}
#xfield{position:absolute;left:0;bottom:0;width:1px;height:1px;opacity:0;pointer-events:none;border:0;padding:0}
.xim{width:1.7em;height:1.7em;object-fit:contain;display:block}.ci .xim,.mk .xim{width:2em;height:2em}.xic img{width:100%;height:100%;object-fit:cover}.xic{overflow:hidden}
.xw{display:flex;align-items:center;gap:.7em;text-align:left;color:var(--ink)!important}.xw svg{font-size:1.5em;flex:none}.xh{font-size:1.2em;font-weight:600;color:var(--dim);margin:0;padding:1.1em 1.2em .3em}.xh+.li{border-top:0}
.xp .li{flex-wrap:wrap}.xp .li>div:first-of-type{flex:1 1 9em}.xp .pill .xim{width:1.4em;height:1.4em}.xv{font-size:1.3em;font-weight:600;font-variant-numeric:tabular-nums;white-space:nowrap}.li .xm{flex:0 0 10em}.xbad{color:var(--warn)!important}
.xit{display:grid;justify-items:center;gap:.3em}.xit .sy svg{font-size:2.2em}.xit .xim{width:2.4em;height:2.4em}.xit .mt{display:block;width:6em}`;
  document.head.append(css);
  for (const e of [$('#view'), $('#v2'), $('#s3'), ...document.querySelectorAll('.part')]) if (e) sizes.observe(e);
  /** Once the rest of the page is there. */
  const start = () => { load(); setInterval(() => { if (!resting) { feed(); } }, 500); };
  let resting = false, pad = null;
  return {
    start, heard, wear, own, items: Object.fromEntries(Object.keys(items).map(k => [k, sidebar(k)])), kinds: Object.fromEntries(Object.keys(items).map(k => [k, cluster(k)])),
    is: a => !!of(a) && a in views, icon: a => { const g = of(a); return g ? tile(g) : ''; },
    drawn: () => { behind(); lay(); themed(); paintItems(); const p = c.game().panel == 'pad'; if (p != pad) { pad = p; for (const f of frames.values()) if (f.ready) say(f, { op: 'pad', on: p }); } },
    /** The frame that takes the place of a page. */
    frameIn: v => { const s = v.querySelector('.xslot'); return s && frames.get(s.dataset.x)?.el; },
    fit: () => lay(), feed, typing: () => !!typing && document.activeElement == typing.el,
    rest: v => { resting = v; for (const f of frames.values()) say(f, { op: 'rest', on: v }); if (!v) load(); },
    /** Everything that guests have for the map: their places by guest, and areas. */
    layers: () => [...all.values()].map(g => ({ key: key(g.id), name: esc(g.name), icon: g.icon, color: g.color || '#4c9dff', places: placesOf(g).map(p => ({ ...p, g: g.id })) })).filter(l => l.places.length),
    areas: () => [...all.values()].filter(on).flatMap(g => Object.values(g.from).flatMap(f => f.areas || [])),
    press: (id, p, b) => { const g = all.get(id); if (g) post(g, { op: 'pressed', place: p, button: b }); },
    /** Rows that a panel wants among the car's own controls. */
    controls: () => [...all.values()].filter(g => on(g) && may(g) && g.panel?.rows.some(r => r.car)).map(g => `<h3 class="xh">${esc(g.name)}</h3><div class="xp">${rows(g, true)}</div>`).join(''),
    entry: () => ({ 'set-mods': ['Apps and mods', 'plug', 'What others have made, and what each may do'] }), sign, PAGES, pagesOn: () => set[':pages'] !== false,
  };
};
