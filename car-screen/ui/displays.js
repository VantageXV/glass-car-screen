// A car with more than one display. The page draws all that are on, below each other, and the program gives each
// its own part. `#s` is the system, on the main display; `#s2` is the other one, which shows one app or, in music
// mode, the player; `#s3` is the dash cluster. A display that is higher than wide has room for both: there `#s2` is
// a half of `#s`, above or below its page, and everything else about it is the same.
window.carDisplays = c => {
  const { H, $, S, P, I, esc, pill, views, act, draw, toast, send, inCar } = c;
  P.swap = 'M4 4h16v7H4zM4 15h16v5H4M9 8h.01M12 13v-2';
  P.wide = 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5';
  P.shrink = 'M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5';
  let size = [null, null, null], area = [null, null, null];
  // How large each display is drawn, in percent of what it is by itself: for each car. The game says how large that is.
  const STEPS = [50, 75, 100, 125, 150, 175, 200], res = carRead('carres', {});
  let of = carRead('carfirst', null);
  const gauged = () => {
    const g = c.game().car;
    if (!g?.name || !Array.isArray(g.sizes) || g.sizes.length != 6) return;
    const n = { name: g.name, size: [0, 2, 4].map(i => g.sizes[i] ? [g.sizes[i], g.sizes[i + 1]] : null) };
    if (JSON.stringify(n) == JSON.stringify(of)) return;
    of = n; localStorage.carfirst = JSON.stringify(of);
    if (S.view == 'set-res') draw();
  };
  /** How much finer than by itself a display is drawn now, by what an app there is to the page. */
  const scale = as => { const n = as == 'cluster' ? 2 : as == 'other' && twin() ? other() : main(), was = of?.size[n], now = size[n]; return was && now ? now[0] / was[0] : 1; };
  const even = n => Math.ceil(n / 2) * 2;
  const sized = (n, p) => of.size[n].map(v => p == 100 ? v : even(Math.floor(v * p / 100)));
  act.res = v => {
    const [n, p] = v.split('=').map(Number), all = res[of.name] || [100, 100, 100];
    all[n] = p; res[of.name] = all;
    if (all.every(p => p == 100)) delete res[of.name];
    localStorage.carres = JSON.stringify(res); tell();
  };
  views['set-res'] = () => `<div class="bar"><h2>Resolution</h2>${pill('Done', 'go:settings', 1)}</div><div class="g scr">${!of
    ? '<div class="li"><small>Get in a car with a screen first. Its screens are listed here then.</small></div>'
    : `<div class="li"><div><b>${esc(of.name)}</b><small>Higher is sharper. It takes more of the PC, so go down a step if the game slows down. The screen is black for a moment when you change it.</small></div></div>`
    + of.size.map((s, n) => !s ? '' : `<div class="li res"><div><b>${n == 2 ? 'Dash cluster' : !of.size[1] ? 'Main screen' : n ? 'Lower screen' : 'Upper screen'}</b><small>${n == 2 && !set.cluster ? 'Counts once the dash cluster is ours' : ''}</small></div><div class="sz3">${STEPS.map(p =>
      pill(`${sized(n, p).join(' × ')}<small>${{ 50: 'Half', 100: 'Original', 200: 'Double' }[p] || p + '%'}</small>`, `res:${n}=${p}`, (res[of.name]?.[n] || 100) == p)).join('')}</div></div>`).join('')}</div>`;
  const set = { main: 0, music: false, cluster: false, edge: true, app: '', capp: '', up: true, at: .5, strip: true, pairs: [], fills: false, ...carRead('cardisp', {}) };
  const keep = () => { localStorage.cardisp = JSON.stringify(set); };
  const NAMES = ['upper', 'lower'];

  /** Two displays, or one that is high enough for two halves. */
  const twin = () => inCar && !!size[1];
  const upright = () => { const a = inCar && !twin() && size[0]; return !!a && a[0] < a[1] * 1.1; };
  /** (In more parts than two it is like any other: parts.js.) */
  const high = () => upright() && !parts.on();
  const two = () => twin() || high();
  const main = () => twin() && set.main ? 1 : 0;
  const other = () => 1 - main();
  /** A page of our own that can go to the other display like an app. */
  const PAGE = a => a == 'car' || a == 'fn' || a == 'map' || a == 'tv' || c.guest(a);
  /** The app on the other display. */
  const app = () => two() && set.app && (PAGE(set.app) || c.isOpen(set.app)) ? set.app : '';
  /** Also before it is open: the car screen has just started. */
  // The game brings the displays one after the other, so it takes a moment to know which ones a car has.
  let settled = false, settling = 0;
  const keeps = a => parts.has(a) || inCar && (set.app == a && (two() || !settled) || set.cluster && set.capp == a && !!(size[2] || !settled));
  const music = () => two() && set.music && !app();
  const lit = () => !!app() || music();
  /** One display, and not a high one: its music mode is that what plays fills it until it is touched, and again a while after. */
  const onlyOne = () => inCar && !!size[0] && !two();
  const fills = () => onlyOne() && set.fills && !parts.on();
  /** The display's page is one half of it. */
  const split = () => high() && lit();
  /** In words: where the page is, or where the other display is. */
  const here = n => high() ? (n == main() ? !set.up : set.up) ? 'top half' : 'bottom half' : two() ? NAMES[n] + ' screen' : 'car screen';

  const [s, s2, s3] = [$('#s'), document.createElement('div'), document.createElement('div')];
  s.classList.add('dsp');
  for (const [e, id, name] of [[s2, 's2', 'Second screen'], [s3, 's3', 'Dash cluster']]) { e.id = id; e.className = 'dsp'; e.hidden = true; e.setAttribute('aria-label', name); document.body.append(e); }
  s2.innerHTML = '<section id="v2"></section>';
  const v2 = $('#v2');
  // Between the displays, when the edge doesn't take you there: in the strip that the page leaves free anyway.
  const hops = [s, s2].map((e, i) => { const b = Object.assign(document.createElement('button'), { className: 'hop', hidden: true }); b.dataset.a = 'hop'; b.dataset.k = 'hop' + i; b.setAttribute('aria-label', 'Go to the other screen'); e.append(b); return b; });

  // --- what is on, and where. The program says how big each display is, and where its part of the page is ---
  let told = '', focus = 0;
  const tell = () => {
    if (set.cluster && area[2]) c.dash()?.fit(s3, area[2]);
    if (!inCar) return;
    const on = [false, false, false], power = c.game().power !== false;
    on[main()] = true;
    if (twin()) on[other()] = power && lit();
    on[2] = power && set.cluster && !!size[2];
    if (!twin() || (focus != main() && !on[focus])) focus = main();
    const m = { op: 'displays', on, focus, edge: set.edge, cluster: !!set.cluster, sizes: res }, t = JSON.stringify(m);
    if (t != told && send(m) !== false) told = t;
  };
  const lay = (e, a) => {
    e.hidden = !a;
    if (!a) return;
    const [x, y, w, h] = a.map(n => n + 'px');
    Object.assign(e.style, { left: x, top: y, width: w, height: h });
    for (const [k, v] of [['--rx', x], ['--ry', y], ['--rw', w], ['--rh', h]]) e.style.setProperty(k, v);
  };
  const mine = () => area[main()] || area.find(Boolean);
  /** The size of the system's display. */
  const dims = () => { const a = inCar && mine(); return a ? [a[2], a[3]] : [innerWidth, innerHeight]; };
  const arrange = () => {
    if (!inCar || !mine()) return;
    s.classList.add('placed');
    lay(s, mine());
    if (high()) {
      if (s2.parentNode != s) { s2.removeAttribute('style'); s.append(s2); }
      s2.hidden = !lit();
      s.style.setProperty('--sn', at()); s.style.setProperty('--ra', at() * 100 + 'fr'); s.style.setProperty('--rb', (1 - at()) * 100 + 'fr');
    } else {
      if (s2.parentNode == s) document.body.append(s2);
      lay(s2, twin() && lit() && area[main()] ? area[other()] : null);
    }
    s2.classList.toggle('in', high());
    lay(s3, set.cluster ? area[2] : null);
    s.classList.toggle('tall', dims()[0] < dims()[1] * 1.1 && !parts.on());
  };
  const heard = m => {
    if (m.op == 'game') return gauged();
    ({ size, area } = m);
    if (app() && c.appOf(S.view || '') == app() || PAGE(app()) && S.view == app()) S.view = 'home'; // it has been on a car with one display
    settled = false; clearTimeout(settling); settling = setTimeout(() => { settled = true; c.fewer(); draw(); }, 3000);
    arrange(); draw();
  };

  // --- the other display ---
  let full = false, touched = Date.now(), shown = '';
  const ico = (i, a, t, on) => `<button class="pill ico" data-k="${a}" data-a="${a}" aria-label="${t}"${on == null ? '' : ` aria-pressed="${on}"`}>${I(i)}</button>`;
  /** The button that takes an app to the other display. */
  const mover = a => parts.on() && parts.has(a, true) ? parts.mover(a) + (capp() == a ? '' : toDash(a)) : (split() ? '' : parts.on() ? parts.mover(a) : parts.button()) + (high() ? halves(a) : two() ? ico('swap', 'move:' + a, `Move to the ${here(app() == a ? main() : other())}`) : '') + (capp() == a ? '' : toDash(a));
  const setFull = on => {
    if (full == on) return;
    full = on;
    c.video(app(), on);
    draw();
  };
  const idle = () => { if (app() && c.wait() && !full && (!c.game().panel || c.watching(app())) && Date.now() - touched > c.wait() * 1000) setFull(true); };
  /** A touch or a key on the other display: true if it only brings back what the full screen hid. */
  const touch = () => { touched = Date.now(); const was = full; setFull(false); return was; };
  const drawn = () => {
    if (!inCar) return;
    const a = app(), np = $('#np');
    if (!a) full = false;
    const away = music();
    if (away != (np.parentNode == s2)) { if (away) s2.append(np); else $('#view').after(np); }
    s.classList.toggle('nonp', away);
    for (const [k, on] of [['split', split()], ['up', set.up], ['nostrip', !set.strip], ['line', high() && !split() && !!shows()]]) s.classList.toggle(k, on);
    drawSplit();
    s.classList.toggle('solo', solo());
    s2.classList.toggle('card', away);
    s2.classList.toggle('vid', !!a && full);
    const html = !a ? '' : PAGE(a) ? views[a](true) : views[a] ? views[a]() : H.other(a, true), key = PAGE(a) ? html : a && a + c.ready();
    if (key != shown) {
      shown = key;
      const k = v2.contains(document.activeElement) && document.activeElement.dataset.k;
      v2.innerHTML = html.replace('id="slot"', 'id="slot2"');
      if (k) (v2.querySelector(`[data-k="${CSS.escape(k)}"]`) || v2.querySelector('button'))?.focus();
    }
    v2.hidden = !a;
    parts.drawn();
    for (const [e, up] of [[hops[0], main() == 1], [hops[1], main() == 0]]) {
      e.hidden = high() || set.edge || !lit() || !c.game().panel;
      e.classList.toggle('up', up);
      const t = I(up ? 'up' : 'down'); if (e.dataset.i != up) { e.dataset.i = up; e.innerHTML = t; }
    }
    cluster();
    arrange();
    const [w, h] = area[other()]?.slice(2) || [800, 600], f = high() ? '' : Math.min(w / 44, h / 27) + 'px';
    if (s2.style.fontSize != f) s2.style.fontSize = f;
    const was = focus;
    tell();
    if (was != focus && c.game().panel == 'pad' && !s.contains(document.activeElement)) c.enter();
  };
  const goThere = () => (v2.querySelector('canvas') || s2.querySelector(a2())).focus();
  const a2 = () => app() ? '#v2 button' : '.pp';
  const inOther = () => parts.contains(document.activeElement) || lit() && s2.contains(document.activeElement);
  const enterOther = () => { if (!lit()) return toast(high() ? 'Only one app shows. Snap it to a half, or turn on music mode' : `The ${here(other())} is off. Move an app there, or turn on music mode`); touched = Date.now(); setTimeout(goThere, 60); };
  const looked = e => {
    if (!twin()) return;
    const n = s2.contains(e) ? other() : s.contains(e) ? main() : focus;
    if (n != focus) { focus = n; tell(); }
  };
  addEventListener('focusin', e => looked(e.target));
  for (const t of ['pointerdown', 'pointermove']) addEventListener(t, e => looked(e.target), true);

  act.move = a => {
    const was = app();
    c.leaveFull(); back(a); parts.closed(a);
    full = false; touched = Date.now();
    if (was == a) { set.app = ''; c.show(a); }
    else {
      set.app = a;
      const v = PAGE(S.view) ? S.view : c.appOf(S.view);
      if (v == a) { if (was) c.show(was); else if (high() && c.behind(a)) c.show(c.behind(a)); else S.view = 'home'; } // they change places
    }
    keep();
    if (c.game().panel == 'pad') setTimeout(() => app() == a ? goThere() : c.enter(), 80);
  };
  /** Told instead of opening it a second time. */
  const there = a => { back(a); if (parts.there(a)) return true; if (!a || a != app()) return false; toast(`${c.nameOf(a)} is on the ${here(other())}`); if (c.game().panel == 'pad') enterOther(); return true; };
  const closed = a => { parts.closed(a); if (set.capp == a) { set.capp = ''; keep(); } if (set.app == a) { set.app = ''; keep(); } };
  act.music = v => {
    if (onlyOne()) {
      set.fills = v == null ? !set.fills : v == '1'; keep();
      if (!set.fills) c.leaveFull(); else if (!c.fill()) toast('What plays fills the screen while you don’t touch it');
      return;
    }
    c.leaveFull(); set.music = v == null ? !set.music : v == '1'; keep(); if (set.music && app()) toast(`Now playing goes there when ${c.nameOf(app())} leaves the ${here(other())}`);
  };
  act.mainscr = v => { if (set.main == +v) return; c.leaveFull(); set.main = +v; full = false; focus = main(); keep(); setTimeout(() => { if (c.game().panel == 'pad') c.enter(); }, 80); };
  act.edge = v => { set.edge = v == '1'; keep(); };
  /** By hand: to the other display. */
  act.hop = () => {
    if (high()) return inOther() ? c.enter() : enterOther();
    touched = Date.now(); c.leaveFull();
    if (focus == main() ? !lit() : false) return;
    focus = focus == main() ? other() : main(); tell();
    if (c.game().panel == 'pad') setTimeout(() => focus == main() ? c.enter() : goThere(), 60);
  };
  act.cluster = v => { set.cluster = v == '1'; keep(); };

  /** What the page shows, as an app. */
  const shows = () => PAGE(S.view) ? S.view : c.appOf(S.view);
  const parts = window.carParts({ ...c, upright, halved: () => split(),
    /** The app in the other half, which leaves it for one of the parts. */
    half: () => { const a = upright() && app(); if (a) set.app = ''; return a || ''; }, halves: a => { if (a) { set.app = ''; act.move(a); } }, can: () => inCar && !!mine(), s, set, keep, ico, PAGE, shows });

  // --- the two halves of a high display: the line between them, dragging an app by its title, and pairs ---
  const SNAPS = [1 / 3, .5, 2 / 3], LEAST = .27;
  const at = () => Math.min(1 - LEAST, Math.max(LEAST, set.at || .5)); // the top half's part
  P.half = 'M5 3h14v18H5zM5 12h14M8.500 15.500h7M8.500 18h7';
  P.flip = 'M8 20V5M4.500 8.500 8 5l3.500 3.500M16 4v15M12.500 15.500 16 19l3.500-3.500';
  P.one = 'M5 3h14v18H5z';
  P.pair = 'M12 4l2.500 5 5.500.800-4 3.900.900 5.500L12 16.600l-4.900 2.600.900-5.500-4-3.900 5.500-.800z';
  P.s0 = 'M5 3h14v18H5zM5 9h14'; P.s1 = 'M5 3h14v18H5zM5 12h14'; P.s2 = 'M5 3h14v18H5zM5 15h14';
  const halves = a => split() && (a == app() || a == shows())
    ? ico('flip', 'flip', 'Swap top and bottom') + ico('one', 'whole:' + a, 'Use the whole screen')
    : ico('half', 'move:' + a, `Snap to the ${here(other())}`);
  const div = document.createElement('div');
  div.id = 'split'; div.hidden = true;
  div.innerHTML = '<button class="hop" data-k="grip" data-a="snaps" aria-label="Layout"></button>';
  const menu = document.createElement('div');
  menu.id = 'snap'; menu.className = 'g'; menu.hidden = true;
  const ghost = document.createElement('div');
  ghost.id = 'snapto'; ghost.hidden = true;
  s.append(div, menu, ghost);
  let offered = false;
  const paired = () => set.pairs.findIndex(p => p[0] == shows() && p[1] == app());
  const drawSplit = () => {
    const on = split() && !c.isFull();
    div.hidden = !on;
    if (!on) offered = false;
    menu.hidden = !offered;
    if (!offered) return;
    const html = SNAPS.map((r, i) => ico('s' + i, 'snapat:' + i, ['Smaller on top', 'Two equal halves', 'Larger on top'][i], Math.abs(at() - r) < .01)).join('')
      + '<i></i>' + ico('flip', 'flip', 'Swap top and bottom') + (app() && shows() ? ico('pair', 'pair', 'Keep this pair on home', paired() >= 0) : '') + ico('l4', 'layout:4', 'Four parts') + ico('one', 'whole', 'One app only');
    if (menu.dataset.h == html) return;
    const k = menu.contains(document.activeElement) && document.activeElement.dataset.k;
    menu.dataset.h = html; menu.innerHTML = html;
    if (k) menu.querySelector(`[data-k="${CSS.escape(k)}"]`)?.focus();
  };
  const focused = q => { if (c.game().panel == 'pad') setTimeout(() => $(q)?.focus(), 60); };
  act.snaps = () => { offered = !offered; menu.dataset.h = ''; if (offered) focused('#snap [aria-pressed=true],#snap button'); };
  act.snapat = i => { set.at = SNAPS[i]; keep(); };
  act.flip = () => { set.up = !set.up; if (set.at) set.at = 1 - set.at; keep(); }; // each keeps its size
  act.flipto = v => { if (+v != +set.up) act.flip(); };
  act.strip = v => { set.strip = v == '1'; keep(); };
  /** One app takes the whole display: the one named, or the page's. The other one stays open. */
  act.whole = a => {
    const was = app();
    if (!a && !shows()) a = was;
    c.leaveFull(); offered = false;
    set.app = ''; set.music = false; full = false; touched = Date.now(); keep();
    c.aside();
    if (a && a == was) { if (PAGE(a)) S.view = a; else c.show(a); c.aside(); }
    if (c.game().panel == 'pad') setTimeout(() => c.enter(), 80);
  };
  const named = p => p.slice(0, 2).map(a => c.nameOf(a)).join(' + ');
  act.pair = i => {
    if (i == null) { // keeps what shows, or forgets it again
      const n = paired(), p = [shows(), app(), set.up, at()];
      if (n >= 0) set.pairs.splice(n, 1); else { set.pairs.unshift(p); set.pairs.length = Math.min(set.pairs.length, 6); toast(`${named(p)} is on home now`); }
      return keep();
    }
    const [a, b, up, r] = set.pairs[i];
    c.leaveFull(); full = false; touched = Date.now();
    if (high()) Object.assign(set, { up, at: r });
    set.app = b; back(a); back(b);
    if (!PAGE(b)) c.open(b);
    if (PAGE(a)) S.view = a; else { c.open(a); S.view = a; }
    keep();
  };
  act.unpair = i => { const [p] = set.pairs.splice(i, 1); keep(); toast(`${named(p)} is off home`, () => { set.pairs.splice(i, 0, p); keep(); }); };
  /** On home: the pairs, each a press away. */
  const pairs = () => two() && !split() && set.pairs.length ? `<div class="g row prs">${set.pairs.slice(0, 5).map((p, i) => c.known(p[0]) && c.known(p[1]) ? `<button class="app" data-k="pr${i}" data-a="pair:${i}" aria-label="${esc(named(p))}"><div class="two">${H.icon(p[high() && p[2] ? 1 : 0])}${H.icon(p[high() && p[2] ? 0 : 1])}</div><span>${esc(named(p))}</span></button>` : '').join('')}</div>` : '';
  // By pointer: the line moves and stops at a third, a half and two thirds; near an edge, what is there goes away.
  let line = null, held = null, went = false;
  const em = () => parseFloat(getComputedStyle(s).fontSize);
  const span = () => { const r = s.getBoundingClientRect(), st = getComputedStyle(s), d = $('#dock').getBoundingClientRect(), top = r.top + parseFloat(st.paddingTop); return [top, (d.height ? Math.min(d.top, $('#np').parentNode == s && $('#np').offsetHeight && split() ? $('#np').getBoundingClientRect().top : d.top) : r.bottom) - top]; };
  const spot = (top, bottom) => { // shows where it goes: from here to there, in parts of the room
    const [y, h] = span(), o = s.getBoundingClientRect().top;
    ghost.hidden = false;
    Object.assign(ghost.style, { top: y - o + h * top + 'px', height: h * (bottom - top) + 'px' });
  };
  div.addEventListener('pointerdown', e => { if (e.button) return; const [y, h] = span(); line = { id: e.pointerId, y: e.clientY, off: e.clientY - y - h * at(), gone: 0 }; went = false; div.setPointerCapture(e.pointerId); });
  div.addEventListener('pointermove', e => {
    if (!line) return;
    if (!went && Math.abs(e.clientY - line.y) < em() * .8) return;
    went = true; touched = Date.now();
    const [y, h] = span(), p = (e.clientY - line.off - y) / h, near = SNAPS.find(r => Math.abs(r - p) < .025);
    line.gone = p < .1 ? 1 : p > .9 ? 2 : 0;
    if (line.gone) spot(0, 1); else ghost.hidden = true;
    set.at = Math.min(1 - LEAST, Math.max(LEAST, near ?? p));
    arrange();
  });
  for (const t of ['pointerup', 'pointercancel']) div.addEventListener(t, e => {
    if (!line) return;
    const { gone } = line; line = null; ghost.hidden = true;
    if (!went) { if (t == 'pointerup') { act.snaps(); draw(); } return; }
    if (gone) { const top = gone == 1; set.at = .5; act.whole(top == set.up ? shows() : app()); if (!shows() && top != set.up) S.view = app() || S.view; }
    keep(); draw(); c.measure();
  });
  div.addEventListener('click', e => { if (e.detail) { e.stopPropagation(); } }); // the pointer was seen above; a key comes without one
  /** Where the app that is held at `y` would go: 1 the top half, 2 the bottom one, 0 nowhere new. It has to be well
   *  into a half, and an app that has it all starts at the top: that half is for coming back up. */
  const zone = y => {
    const [t, h] = span(), p = (y - t) / h;
    if (split()) return (held.a == app()) == !!set.up ? p > at() + .12 ? 2 : 0 : p < at() - .12 ? 1 : 0;
    if (p > .45) held.down = true;
    return p > .62 ? 2 : held.down && p < .3 ? 1 : 0;
  };
  const show = z => z == 1 ? spot(0, split() ? at() : .5) : z == 2 ? spot(split() ? at() : .5, 1) : (ghost.hidden = true);
  const drop = (a, z) => {
    const mine = split() && (a == app() || a == shows());
    if (mine) { if (z && (a == app() ? set.up : !set.up) != (z == 1)) act.flip(); }
    else if (z) { set.up = z == 1; act.move(a); }
  };
  addEventListener('pointerdown', e => {
    if (offered && !e.target.closest('#snap,#split')) { offered = false; setTimeout(draw); }
    if (e.button || !high() || c.isFull() || full || !e.target.closest('.bar') || e.target.closest('button,input')) return;
    const a = s2.contains(e.target) ? app() : $('#view').contains(e.target) ? shows() : '';
    if (a) held = { a, x: e.clientX, y: e.clientY, on: false };
  });
  addEventListener('pointermove', e => {
    if (!held) return;
    if (!held.on && Math.abs(e.clientY - held.y) < em() * 2) return;
    held.on = true; touched = Date.now(); show(zone(e.clientY));
  });
  for (const t of ['pointerup', 'pointercancel']) addEventListener(t, e => {
    const h = held, z = h?.on && zone(e.clientY); held = null;
    if (!h?.on) return;
    ghost.hidden = true;
    if (t == 'pointerup' && z) { drop(h.a, z); draw(); }
  });
  addEventListener('keydown', e => { if (offered && e.key == 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); act.snaps(); draw(); focused('#split button'); } }, true);

  // --- telemetry without anything beside it, until it is turned off again ---
  let alone = localStorage.carsolo == '1';
  const solo = () => alone && S.view == 'car' && !c.isFull() && !split() && !parts.on();
  act.solo = () => { alone = !alone; localStorage.carsolo = alone ? '1' : '0'; };
  const tools = there => (there || split() ? '' : ico(alone ? 'shrink' : 'wide', 'solo', 'Full screen', alone)) + mover('car');

  // --- the dash cluster: what is on it is in cluster.js. It only shows; an app there is used from the panel ---
  const dash = () => inCar && !!(set.cluster && size[2]);
  /** The app on the dash cluster. */
  const capp = () => dash() && set.capp && c.isOpen(set.capp) ? set.capp : '';
  const cluster = () => c.dash()?.drawn(s3, set.cluster ? area[2] : null);
  const toDash = a => dash() && !PAGE(a) ? ico('dash', 'dash:' + a, `Show ${c.nameOf(a)} on the dash cluster`) : '';
  act.dash = a => {
    c.leaveFull();
    if (set.capp && set.capp != a) c.video(set.capp, false);
    if (set.app == a) { set.app = ''; full = false; }
    parts.closed(a);
    if (c.appOf(S.view) == a) S.view = 'home';
    set.capp = a;
    c.dash().needsApp(); c.video(a, true); keep();
    toast(`${c.nameOf(a)} is on the dash cluster. Open it here to bring it back`);
    if (c.game().panel == 'pad') setTimeout(() => c.enter(), 80);
  };
  /** Off the cluster again: where it goes is up to who asks. */
  const back = a => { if (!a || set.capp != a) return false; set.capp = ''; keep(); c.video(a, false); return true; };

  // --- settings ---
  const row = (t, d, a, now, o, can = true) => `<div class="li${can ? '' : ' no'}"><div><b>${t}</b><small>${d}</small></div>${o.map(([v, n]) => pill(n, a + ':' + v, now == v).replace('<button', can ? '<button' : '<button disabled')).join('')}</div>`;
  const ON = [[0, 'Off'], [1, 'On']];
  // A car with one screen shows what needs two, but greyed out. The dash cluster can always be set.
  views['set-disp'] = () => { const can = twin(), of = t => can ? t : 'For cars with two screens', h = high(); return `<div class="bar"><h2>Screens</h2>${pill('Done', 'go:settings', 1)}</div><div class="g scr">${
    row('Dash cluster', inCar && !size[2] ? 'This car shows its own for now' : 'Ours takes the place of the car’s, and can be set up as you like', 'cluster', +set.cluster, [[0, 'The car’s own'], [1, 'Ours']]).replace(/<\/div>$/, pill('Customise', 'go:set-clus') + '</div>')
    + row('Music mode', h ? 'Now playing gets a half to itself while no app is there' : onlyOne() ? 'What plays fills the screen while you don’t touch it, and gets small again when you do' : of(`Now playing gets the ${here(other())} to itself`), 'music', +(onlyOne() ? set.fills : set.music), ON, can || h || onlyOne())
    + (h ? row('Halves', 'This screen is high enough for two apps. Drag an app by its title to the top or the bottom, and the line between them to give one more room', 'flipto', +set.up, [[1, 'First app on top'], [0, 'At the bottom']]) + row('Player line', 'What plays, in one line above the dock while two apps show', 'strip', +set.strip, ON) + (set.pairs.length ? `<div class="li"><div><b>Pairs</b><small>Press one to take it off home</small></div>${set.pairs.map((p, i) => pill(esc(named(p)), 'unpair:' + i)).join('')}</div>` : '') : '')
    + row('Split the screen', 'Up to four apps at once. Drag an app by its title to another part, and the lines between them to give one more room', 'layout', parts.on() ? parts.count() : split() ? 2 : 1, [[1, 'Off'], [2, 'Two'], [3, 'Three'], [4, 'Four']])
    + row('Switch at the edge', of('Past the edge, the pointer and the highlight go on to the other screen'), 'edge', +set.edge, ON, can)
    + row('Main screen', of('Where home and your apps are'), 'mainscr', set.main, [[0, 'Upper'], [1, 'Lower']], can)}</div>`; };
  const entry = () => ({ 'set-disp': ['Screens', 'swap', 'Dash cluster, music mode, the main screen'], 'set-res': ['Resolution', 'sharp', 'How sharp each screen is drawn, from half to double'] });
  P.sharp = 'M4 9V4h5M20 15v5h-5M4 20L20 4M13 4h7v7';
  /** In the player: music mode. */
  H.np = () => (two() && !music() && !split() ? `<button id="bm" data-k="bm" data-a="big" aria-label="Full screen" aria-pressed="${c.big()}">${I(c.big() ? 'shrink' : 'wide')}</button>` : '') + (two() || onlyOne() ? `<button id="mm" data-k="mm" data-a="music" aria-label="Music mode" aria-pressed="${onlyOne() ? set.fills : !!set.music}">${I('note')}</button>` : '');
  H.roots = () => twin() && set.edge && lit() && !s2.hidden ? [s, s2] : [s];

  const css = document.createElement('style');
  css.textContent = `
.dsp.placed,#s2,#s3{position:fixed!important;max-height:none!important;margin:0!important;aspect-ratio:auto!important}
.dsp[hidden],#v2[hidden]{display:none!important}
#s2,#s3{isolation:isolate;overflow:hidden;color:var(--ink);line-height:1.3;user-select:none;background:#06222a}
#s2{display:grid;grid-template:minmax(0,1fr)/minmax(0,1fr);padding:1em;background:var(--pane,#06222a) 0 0/100% 100%}
#v2{position:relative;display:flex;flex-direction:column;overflow:hidden;gap:1em}
#s2.vid{padding:0}#s2.vid .bar{display:none}#s2.vid #slot2{border-radius:0}#s2.vid .tele{padding:1em}
.hop{position:absolute;left:50%;bottom:.1em;transform:translateX(-50%);z-index:4;width:5em;height:.9em;border-radius:1em;background:rgba(var(--lift),.251);display:grid;place-items:center}.hop.up{left:50%;bottom:auto;top:.1em;font-size:1em}.hop[hidden],.full .hop,.vid .hop{display:none}.hop svg{font-size:1em;stroke-width:3}
.li.no>div{opacity:.45}.li.res{display:grid;grid-template-columns:minmax(0,1fr);gap:.7em}.sz3{display:flex;flex-wrap:wrap;gap:.6em}.sz3 .pill{display:grid;justify-items:center;align-content:center;height:3.9em;padding:0 1em;min-width:8em;font-variant-numeric:tabular-nums}.sz3 .pill small{font-size:.8em;opacity:.7;color:inherit}
.ico{padding:0;width:3.4em;justify-content:center;flex:none}.ico svg{font-size:1.7em}
#s#s.nonp:not(.full,.solo,.split){grid-template-columns:6em minmax(0,1fr)}#s#s.nonp.left:not(.full,.solo,.split){grid-template-columns:minmax(0,1fr) 6em}
#s#s.nonp.tall:not(.full,.solo,.split){grid-template:minmax(0,1fr) 5.6em/minmax(0,1fr)}
#s#s.solo{grid-template:minmax(0,1fr)/minmax(0,1fr)}#s.solo #dock,#s.solo #np{display:none}
#np .src:has(#mm,#bm){grid-template-columns:1fr 1fr 3em}#np .src:has(#mm):has(#bm){grid-template-columns:1fr 1fr 3em 3em}#mm,#bm{display:grid;place-items:center;padding:0}#mm svg{font-size:1.5em}#bm svg{font-size:1.3em}
#s2#s2.card #np{padding:1.6em 2.6em;gap:.9em 3.2em}#s.solo .tele{grid-template-columns:repeat(6,minmax(0,1fr))}
#s2#s2.card #tt{font-size:min(6.2cqw,15cqh)}
#s2#s2.card #np .src{display:grid;grid-area:1/2;align-self:start;justify-self:end;width:min(100%,20em)}
#s#s.tall #seek{width:100%}
#split[hidden],#snap[hidden],#snapto[hidden]{display:none!important}
#s2#s2.in{position:relative!important;inset:auto;width:auto;height:auto;padding:0;background:none;z-index:0;overflow:visible}#s#s.split #view{isolation:isolate}
#s#s.split{grid-template:minmax(0,var(--ra)) 1em minmax(0,var(--rb)) auto 5.2em/minmax(0,1fr);row-gap:.45em}
#s#s.split #view{grid-row:1;order:0}#s#s.split #s2{grid-row:3;order:0}#s#s.split.up #view{grid-row:3}#s#s.split.up #s2{grid-row:1}
#s#s.split #np{grid-row:4;order:0!important}#s#s.split #dock{grid-row:5;order:0}#s.split #s2 #np{grid-row:1}
#split{grid-row:2;grid-column:1;display:grid;place-items:center;cursor:ns-resize;touch-action:none;position:relative;z-index:2}#split::before{content:'';position:absolute;inset:-.7em 0}
#s #split .hop{position:relative;left:auto;top:auto;bottom:auto;transform:none;width:6.5em;height:.7em;background:rgba(var(--lift),.55)}
#snap{position:absolute;z-index:9;left:50%;top:calc(1em + (100% - 11em)*var(--sn,.5));transform:translate(-50%,-50%);display:flex;align-items:center;gap:.5em;padding:.6em;border-radius:2.3em;background:rgb(var(--deep,6,26,31))!important;box-shadow:0 0 0 .15em rgba(var(--lift),.35),0 .6em 2.4em rgba(0,0,0,.55)}#snap i{width:1px;height:2.2em;background:rgba(var(--lift),.2)}
#snapto{position:absolute;z-index:6;left:1em;right:1em;border-radius:1.8em;background:rgba(var(--lift),.22);box-shadow:inset 0 0 0 .2em rgba(var(--lift),.8);pointer-events:none}
#s#s.split:not(.full) .bar{min-height:2.9em;gap:.6em;flex-wrap:nowrap}#s.split:not(.full) .bar h2{font-size:1.6em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}#s.split:not(.full) .bar .pill{height:2.9em}#s.split:not(.full) .bar .ico{width:2.9em}#s.split:not(.full) :is(#view,#v2){gap:.45em}
#s.tall:not(.split) .bar h2,#s.split .bar h2{cursor:grab;touch-action:none}
#s#s:is(.split,.line,.parts):not(.full,.nonp) #np{display:grid;grid-template:auto auto/3.4em minmax(0,1fr) auto;gap:0 1em;align-items:center;padding:.5em .8em .5em .6em;border-radius:1.5em;container-type:normal}
#s#s:is(.split,.line,.parts):not(.full,.nonp) #np :is(.src,#tl){display:none}#s#s:is(.split,.line,.parts):not(.full,.nonp) #art{grid-area:1/1/3/2;width:3.4em;height:3.4em;min-height:0;max-height:none;border-radius:.8em}#s#s:is(.split,.line,.parts):not(.full,.nonp) #tx{grid-area:1/2/3/3}#s#s:is(.split,.line,.parts):not(.full,.nonp) #tt{font-size:1.35em}#s#s:is(.split,.line,.parts):not(.full,.nonp) #ta{font-size:1.1em}
#s#s:is(.split,.line,.parts):not(.full,.nonp) .ct{grid-area:1/3/3/4;margin:0;gap:.3em;flex-direction:row}#s#s:is(.split,.line,.parts):not(.full,.nonp) .ct button{width:3.2em;height:3.2em}
#s#s.line:not(.full,.nonp) #np{grid-template-columns:3.4em minmax(0,1fr) auto 3.2em 3.2em}#s#s.line:not(.full,.nonp) #np#np .src{display:contents}#s#s.line:not(.full,.nonp) #np#np .src>:not(#mm,#bm){display:none}#s#s.line:not(.full,.nonp) #bm{grid-area:1/5/3/6}#s#s.line:not(.full,.nonp) #mm{grid-area:1/4/3/5}#s#s.line:not(.full,.nonp) :is(#mm,#bm){width:3.2em;height:3.2em;min-height:0;border-radius:50%}
#s#s.split.nostrip:not(.full,.nonp) #np{display:none}
#s#s.split.full{grid-template:minmax(0,var(--ra)) minmax(0,var(--rb))/minmax(0,1fr);row-gap:.25em}#s#s.split.full #view,#s#s.split.full #np{grid-row:1}#s#s.split.full #s2{grid-row:2}#s#s.split.full.up :is(#view,#np){grid-row:2}#s#s.split.full.up #s2{grid-row:1}#s#s.split.full #s2 #np{grid-row:1}
#s#s.split.full.vid #s2 .bar{display:none}#s#s.split.full.vid #s2 #slot2{border-radius:0}
#s#s.split:not(.full) .hero #clock{font-size:3.4em}#s#s.split .hero{flex-direction:row;align-items:baseline;justify-content:space-between;flex:none;padding:.4em .8em}#s#s.split .row{grid-template-columns:repeat(6,minmax(0,1fr));margin-top:auto}#s#s.split .row .app:nth-child(n+4){display:flex}#s#s.split .row .app:nth-child(n+7){display:none}
#s#s.tall:not(.split,.full,.line,.slim) #np{display:grid;grid-template:auto auto auto/10.5em minmax(0,1fr) auto;gap:.6em 1.4em;padding:1.1em;align-content:center;align-items:center;container-type:normal}
#s#s.tall:not(.split,.full,.line,.slim) #art{grid-area:1/1/4/2;width:10.5em;height:10.5em;max-height:none}#s#s.tall:not(.split,.full,.line,.slim) :is(.src,#tl){grid-column:2/4;margin:0}#s#s.tall:not(.split,.full,.line,.slim) #tx{grid-area:2/2/3/3;margin:0}#s#s.tall:not(.split,.full,.line,.slim) .ct{grid-area:2/3/3/4;margin:0;gap:.2em}#s#s.tall:not(.split,.full,.line,.slim) #tt{font-size:1.6em}#s#s.tall:not(.split,.full,.line,.slim) #tl{grid-row:3}
#s#s.tall:not(.split,.full,.line) .hero{flex-direction:row;align-items:baseline;justify-content:space-between;flex:none;padding:.2em .8em .5em}#s#s.tall:not(.split,.full,.line) .hero #clock{font-size:4.6em}#s#s.tall:not(.split,.full,.line,.slim) .ct button{font-size:.85em}
#s#s.tall:not(.split,.full):not(.line) .row{grid-template-columns:repeat(3,minmax(0,1fr));row-gap:1.3em}#s#s.tall:not(.split,.full):not(.line) .row .app:nth-child(-n+6){display:flex}#s#s.tall:not(.split,.full,.line) .prs~.row .app:nth-child(n+4){display:none}#s#s.tall:not(.split) .prs{padding:.6em .8em;gap:.6em}#s.tall:not(.split) .prs .app{flex-direction:row;gap:.8em;justify-content:flex-start;min-width:0;padding:0}#s.tall:not(.split) .prs .two{flex:none;width:4.4em;height:3.5em}#s.tall:not(.split) .prs .two .ic{width:2.6em;height:2.6em;border-radius:.8em}#s.tall:not(.split) .prs .two svg{font-size:1.3em}#s.tall:not(.split) .prs .app span{white-space:normal;text-align:left}
#s.tall #kb button{min-width:0!important;flex:1 1 4em;padding:0}#s.tall #kb .wd{flex-grow:1.4}#s.tall #kb .sp{flex-grow:4}#s.tall #kb>div{gap:.35em}
#s#s.split #s2.card #np{padding:1em 1.6em;gap:.5em 1.8em;grid-template-rows:auto auto auto auto;align-content:center}#s#s.split #s2.card #art{width:min(34cqw,calc(100cqh - 0em));grid-row:1/-1}#s#s.split #s2.card #tt{font-size:min(6cqw,11cqh)}#s#s.split #s2.card #ta{font-size:min(3.4cqw,7cqh);margin-top:.1em}#s#s.split #s2.card .tm{font-size:min(2.6cqw,5cqh);margin-top:.1em}#s#s.split #s2.card .ct button{font-size:min(2.3cqw,4.6cqh)}#s#s.split #s2.card #seek{font-size:1em}
#s.tall:not(.split) .prs{margin-bottom:0}#s.tall:not(.split) .prs{grid-template-columns:repeat(3,minmax(0,1fr))}.prs .app span{font-size:1em}.two{position:relative;width:6.6em;height:5em}.two .ic{position:absolute;left:0;top:0;width:3.7em;height:3.7em;border-radius:1.1em}.two .ic+.ic{left:auto;top:auto;right:0;bottom:0;box-shadow:0 0 0 .25em rgba(var(--panel),.75)}.two .ic svg{font-size:1.8em}`;
  document.head.append(css);

  return { look: looked, scale, keeps, capp, dash, uncap: () => back(set.capp), size2: () => size[2],
    two, app, music, fills, lit, heard, drawn, dims, mover, idle, touch, there, closed, solo, tools, entry, tell, inOther, enterOther, icon: ico, name: () => here(other()), split: () => split() || parts.on(), pairs, high, parts,
    /** The pages and apps that show now. */
    shown: () => [S.view, app(), ...parts.apps()],
    /** Which side the keyboard goes when something is typed at `e`: over the half that isn't typed in. */
    keysUp: e => split() ? s2.contains(e) != set.up : null,
    /** The miniplayer let go at `y`, or on its way: near an edge it becomes a half. */
    dropping: (a, y, end) => { const [t, h] = span(), p = (y - t) / h, z = !high() || split() ? 0 : p < .03 ? 1 : p > .97 ? 2 : 0; if (end || !z) ghost.hidden = true; else show(z); if (end && z) { drop(a, z); draw(); } return !!z; },
    fresh: () => { told = ''; tell(); }, full: () => full || parts.isFull(), fill: () => { touched = Date.now(); setFull(true); }, el: s2,
    /** Whether a place on the page belongs to the other display. */
    isThere: e => s2.contains(e.target) || parts.contains(e.target),
    main: () => focus == main(),
  };
};
