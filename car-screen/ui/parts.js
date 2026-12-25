// The main display can be split into up to four parts, each with an app of its own. (Two of a display that is higher
// than wide are its halves, which displays.js has.)
// `set.parts` has what each part shows, from left to right and top to bottom: '*' is the page (home, or the app opened
// from it), '' is a part that waits for an app. With one part there is nothing here, and the page has it all.
window.carParts = c => {
  const { H, $, S, P, I, esc, act, draw, toast, s, set, keep, ico, PAGE, shows, can } = c;
  P.l1 = 'M4 5h16v14H4z'; P.l2 = 'M4 5h16v14H4zM12 5v14'; P.l3 = 'M4 5h16v14H4zM13 5v14M13 12h7'; P.l4 = 'M4 5h16v14H4zM12 5v14M4 12h16';
  const SNAPS = [1 / 3, .5, 2 / 3], LEAST = .25, NAMES = [[], [''], ['left part', 'right part'], ['large part', 'top right part', 'bottom right part'], ['top left part', 'top right part', 'bottom left part', 'bottom right part']];
  const WORDS = ['', 'One app', 'Two side by side', 'One large, two small', 'Four parts'];
  /** Rows and columns of each part, by how many there are. */
  const PLACES = [[], [], ['1/2/3/3', '1/3/3/4'], ['1/2/3/3', '1/3/2/4', '2/3/3/4'], ['1/2/2/3', '1/3/2/4', '2/2/3/3', '2/3/3/4']];
  if (!Array.isArray(set.parts) || set.parts.length > 4 || set.parts.filter(a => a == '*').length != 1) set.parts = ['*'];
  const on = () => can() && set.parts.length > 1;
  const apps = () => on() ? set.parts.filter(a => a && a != '*') : [];
  /** `page`: or the page shows it. */
  const has = (a, page) => !!a && a != '*' && (apps().includes(a) || !!page && a == shows());
  /** The part an app is in, the page's too. */
  const spot = a => { const i = set.parts.indexOf(a); return i < 0 && a && a == shows() ? set.parts.indexOf('*') : i; };
  const nameAt = i => NAMES[set.parts.length][i] || 'screen';

  const boxes = [0, 1, 2, 3].map(i => { const e = document.createElement('section'); e.className = 'part'; e.id = 'part' + i; e.hidden = true; s.append(e); return e; });
  const lines = ['v', 'h'].map(k => { const e = document.createElement('div'); e.className = 'pdv ' + k; e.hidden = true; e.innerHTML = '<i></i>'; s.append(e); return e; });
  const menu = document.createElement('div');
  menu.id = 'layouts'; menu.className = 'g'; menu.hidden = true;
  const ghost = document.createElement('div');
  ghost.id = 'partto'; ghost.hidden = true;
  s.append(menu, ghost);
  let offered = false, shown = ['', '', '', ''], filled = new Set(), touched = Date.now();

  // --- what is where ---
  const focusOn = i => { if (c.game().panel == 'pad') setTimeout(() => (i == set.parts.indexOf('*') ? $('#view canvas,#view button') : boxes[i].querySelector('canvas') || boxes[i].querySelector('button'))?.focus(), 80); };
  const wake = () => { touched = Date.now(); const was = filled.size > 0; for (const a of filled) c.video(a, false); filled.clear(); return was; };
  /** The page can't show what a part does. */
  const apart = () => { if (has(shows())) S.view = 'home'; };
  const layout = n => {
    if (!can() || !(n >= 1 && n <= 4)) return;
    wake();
    if (n == 2 && c.upright()) { const a = apps()[0] || (set.were || []).find(x => c.known(x) && x != shows()); layout(1); return c.halves(a); }
    const old = set.parts, half = n > 1 && c.half();
    if (n == 1) { if (old.length > 1) set.were = old.filter(a => a && a != '*'); set.parts = ['*']; }
    else {
      // The empty ones go first, then the last ones.
      const now = [...old];
      while (now.length > n) { let i = now.lastIndexOf(''); if (i < 0) i = now.at(-1) == '*' ? now.length - 2 : now.length - 1; now.splice(i, 1); }
      const more = old.length == 1 ? [...new Set([half, ...(set.were || [])])].filter(a => a && c.known(a) && a != shows()) : [];
      while (now.length < n) now.push(more.shift() || '');
      set.parts = now;
    }
    keep(); open(); apart();
  };
  /** Opens the parts' apps that aren't: the car screen has just started, or the display is on again. */
  const open = () => { for (const a of apps()) if (!PAGE(a) && !c.isOpen(a)) { if (c.known(a)) c.open(a); else set.parts[set.parts.indexOf(a)] = ''; } };
  const swap = (i, j) => { if (i == j || !(j in set.parts)) return; [set.parts[i], set.parts[j]] = [set.parts[j], set.parts[i]]; wake(); keep(); };
  /** An app goes to a part. If that one was the page's, it opens there. */
  const put = (i, a) => {
    if (!on() || !(i in set.parts) || !c.known(a)) return false;
    wake();
    const at = set.parts.indexOf(a);
    if (at >= 0) swap(at, i);
    else if (set.parts[i] == '*') { act.go(a); }
    else { if (shows() == a) S.view = 'home'; set.parts[i] = a; if (!PAGE(a)) c.open(a); }
    keep(); focusOn(i);
    return true;
  };
  act.layout = n => { offered = false; layout(+n); if (on()) focusOn(Math.max(0, set.parts.indexOf(''))); };
  act.layouts = () => { offered = !offered; if (offered && c.game().panel == 'pad') setTimeout(() => $('#layouts [aria-pressed=true]')?.focus(), 60); };
  act.pput = v => { const i = v.indexOf('='); put(+v.slice(0, i), v.slice(i + 1)); };
  /** To the next part, which gives its own in return; an app that shows nowhere goes to one that is free, or the last. */
  act.pnext = a => { const i = spot(a); if (i >= 0) { const j = (i + 1) % set.parts.length; swap(i, j); return focusOn(j); } const free = set.parts.indexOf(''); put(free >= 0 ? free : set.parts.findLastIndex(x => x != '*'), a); };
  /** Takes an app out of its part, or an empty part away. */
  act.pclear = v => { const i = +v; if (!(i in set.parts) || set.parts[i] == '*') return; wake(); if (set.parts[i]) set.parts[i] = ''; else set.parts.splice(i, 1); keep(); c.aside(); if (c.game().panel == 'pad') setTimeout(() => c.enter(), 80); };
  /** One app has it all. The others are back with the next split. */
  act.palone = a => {
    if (a && has(a)) { const p = shows(), i = set.parts.indexOf(a); set.parts[i] = p && c.known(p) ? p : ''; layout(1); set.were = [a, ...(set.were || []).filter(x => x != a)]; keep(); if (PAGE(a)) S.view = a; else c.show(a); }
    else layout(1);
    c.aside();
  };
  const there = a => { if (!has(a)) return false; const i = set.parts.indexOf(a); toast(`${c.nameOf(a)} is in the ${nameAt(i)}`); focusOn(i); return true; };
  const closed = a => { const i = set.parts.indexOf(a); if (i >= 0) { set.parts[i] = ''; keep(); } if (set.were) set.were = set.were.filter(x => x != a); filled.delete(a); };
  const mover = a => {
    const i = spot(a);
    return ico('swap', 'pnext:' + a, i < 0 ? 'Show in a part of the screen' : `Move to the ${nameAt((i + 1) % set.parts.length)}`) + (i < 0 ? '' : ico('one', 'palone:' + a, 'Use the whole screen')) + (i >= 0 && set.parts[i] != '*' ? ico('x', 'pclear:' + i, 'Take out of this part') : '');
  };

  const button = () => can() ? ico('l4', 'layouts', 'Split the screen') : '';

  // --- drawing ---
  const pick = i => `<div class="bar"><h2>Pick an app</h2>${ico('x', 'pclear:' + i, 'Take this part away')}</div><div class="g scr"><div class="apps">${S.apps.filter(a => c.known(a) && !has(a)).map(a => `<button class="app" data-k="pp${i}-${a}" data-a="pput:${i}=${a}">${H.icon(a)}<span>${esc(c.nameOf(a))}</span></button>`).join('')}</div></div>`;
  const drawn = () => {
    s.classList.toggle('parts', on());
    if (on()) { open(); apart(); }
    const n = set.parts.length, view = $('#view');
    view.style.gridArea = on() ? PLACES[n][set.parts.indexOf('*')] : '';
    view.classList.toggle('pvid', on() && filled.has(shows()));
    boxes.forEach((e, i) => {
      const a = on() ? set.parts[i] : null, show = a != null && a != '*';
      e.hidden = !show;
      if (!show) { if (shown[i]) { shown[i] = ''; e.innerHTML = ''; } return; }
      e.style.gridArea = PLACES[n][i];
      e.classList.toggle('pvid', filled.has(a));
      const html = !a ? pick(i) : PAGE(a) ? c.views[a](true) : (c.views[a] ? c.views[a]() : H.other(a, true)), key = !a || PAGE(a) ? html : a + n + i + c.ready();
      if (key == shown[i]) return;
      shown[i] = key;
      const k = e.contains(document.activeElement) && document.activeElement.dataset.k, top = e.querySelector('.scr')?.scrollTop;
      e.innerHTML = html.replace('id="slot"', `id="slotp${i}"`);
      if (top && e.querySelector('.scr')) e.querySelector('.scr').scrollTop = top;
      if (k) (e.querySelector(`[data-k="${CSS.escape(k)}"]`) || e.querySelector('button'))?.focus();
    });
    lines[0].hidden = !on(); lines[1].hidden = !on() || n < 3;
    if (n > 2) lines[1].style.gridArea = n == 3 ? '2/3/3/4' : '2/2/3/4';
    sizes();
    if (!can()) offered = false;
    menu.hidden = !offered;
    const html = [1, 2, 3, 4].map(i => `<button class="pill" data-k="lay${i}" data-a="layout:${i}" aria-pressed="${n == i && !(i == 1 && c.halved())}">${I(i == 2 && c.upright() ? 's1' : 'l' + i)}<span>${i == 2 && c.upright() ? 'Two halves' : WORDS[i]}</span></button>`).join('');
    if (menu.dataset.h != html) { const k = menu.contains(document.activeElement) && document.activeElement.dataset.k; menu.dataset.h = html; menu.innerHTML = html; if (k) menu.querySelector(`[data-k="${k}"]`)?.focus(); }
  };
  const part = k => Math.min(1 - LEAST, Math.max(LEAST, set[k] || .5));
  const sizes = () => { for (const [k, v] of [['--pl', part('px')], ['--pr', 1 - part('px')], ['--pa', part('py')], ['--pb', 1 - part('py')]]) s.style.setProperty(k, v * 100 + 'fr'); };

  // --- a video fills its own part, never the others ---
  const fill = a => { if (!on() || !a || spot(a) < 0 || filled.has(a)) return; filled.add(a); c.video(a, true); draw(); };
  const idle = () => { if (!on() || !c.wait() || Date.now() - touched < c.wait() * 1000) return; for (const a of [shows(), ...apps()]) if (a && c.watching(a)) fill(a); };

  // --- by pointer: the lines between the parts, and dragging an app by its title ---
  const em = () => parseFloat(getComputedStyle(s).fontSize);
  const room4 = () => { const r = [$('#view'), ...boxes].filter(e => !e.hidden).map(e => e.getBoundingClientRect()); return { x: Math.min(...r.map(q => q.left)), y: Math.min(...r.map(q => q.top)), X: Math.max(...r.map(q => q.right)), Y: Math.max(...r.map(q => q.bottom)) }; };
  lines.forEach((e, i) => {
    let held = null;
    const k = i ? 'py' : 'px';
    e.addEventListener('pointerdown', v => { if (v.button) return; held = room4(); e.setPointerCapture(v.pointerId); e.classList.add('on'); });
    e.addEventListener('pointermove', v => {
      if (!held) return;
      const p = i ? (v.clientY - held.y) / (held.Y - held.y) : (v.clientX - held.x) / (held.X - held.x), near = SNAPS.find(q => Math.abs(q - p) < .025);
      set[k] = Math.min(1 - LEAST, Math.max(LEAST, near ?? p)); touched = Date.now(); sizes();
    });
    for (const t of ['pointerup', 'pointercancel']) e.addEventListener(t, () => { if (!held) return; held = null; e.classList.remove('on'); keep(); draw(); c.measure(); });
  });
  const over = (x, y) => on() ? set.parts.findIndex((a, i) => { const r = (a == '*' ? $('#view') : boxes[i]).getBoundingClientRect(); return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom; }) : -1;
  let drag = null;
  addEventListener('pointerdown', e => {
    if (offered && !e.target.closest('#layouts,[data-a=layouts]')) { offered = false; setTimeout(draw); }
    if (e.button || !on() || !e.target.closest('.bar') || e.target.closest('button,input')) return;
    const i = over(e.clientX, e.clientY);
    if (i >= 0) drag = { i, x: e.clientX, y: e.clientY, on: false };
  });
  addEventListener('pointermove', e => {
    if (!drag || !drag.on && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < em() * 2) return;
    drag.on = true; touched = Date.now();
    const j = over(e.clientX, e.clientY);
    ghost.hidden = j < 0 || j == drag.i;
    if (ghost.hidden) return;
    const r = (set.parts[j] == '*' ? $('#view') : boxes[j]).getBoundingClientRect(), o = s.getBoundingClientRect();
    Object.assign(ghost.style, { left: r.left - o.left + 'px', top: r.top - o.top + 'px', width: r.width + 'px', height: r.height + 'px' });
  });
  for (const t of ['pointerup', 'pointercancel']) addEventListener(t, e => { const d = drag; drag = null; ghost.hidden = true; if (!d?.on || t == 'pointercancel') return; const j = over(e.clientX, e.clientY); if (j >= 0 && j != d.i) { swap(d.i, j); draw(); } });
  addEventListener('keydown', e => { if (offered && e.key == 'Escape') { e.preventDefault(); e.stopImmediatePropagation(); offered = false; draw(); c.enter(); } }, true);

  const css = document.createElement('style');
  css.textContent = `
.part[hidden],.pdv[hidden],#layouts[hidden],#partto[hidden]{display:none!important}
.part{position:relative;display:flex;flex-direction:column;overflow:hidden;gap:.6em;min-width:0;min-height:0}
#s#s.parts{grid-template:minmax(0,var(--pa)) minmax(0,var(--pb)) auto/5.6em minmax(0,var(--pl)) minmax(0,var(--pr));gap:.8em}
#s#s.parts #dock{grid-area:1/1/4/2;order:0}#s#s.parts #view{order:0;min-width:0;gap:.6em}#s#s.parts #np{grid-area:3/2/4/4;order:0!important}#s#s.parts.nostrip #np{display:none}
#s.parts .bar{min-height:2.9em;gap:.6em;flex-wrap:nowrap}#s.parts .bar h2{font-size:1.6em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;cursor:grab;touch-action:none}#s.parts .bar .pill{height:2.9em}#s.parts .bar .ico{width:2.9em}#s.parts .bar input{height:2.9em;min-width:0;flex:1}
#s.parts .hero{flex-direction:row;align-items:baseline;justify-content:space-between;flex:none;padding:.4em .8em}#s.parts .hero #clock{font-size:3.4em}#s.parts .hero~.row{margin-top:auto;grid-template-columns:repeat(auto-fill,minmax(5.4em,1fr))}#s.parts .part .apps{grid-template-columns:repeat(auto-fill,minmax(5.6em,1fr));padding:1.2em .8em;gap:1.2em .4em}#s.parts :is(#view,.part) .li{flex-wrap:wrap}#s.parts :is(#view,.part) .li>div:not(.ic){flex:1 1 13em}
#s.parts .pvid{gap:0}#s.parts .pvid :is(.bar,.tvc){display:none}#s.parts .pvid :is(#slot,[id^=slotp],.tvs){border-radius:1.2em}
.pdv{position:relative;z-index:3;display:grid;place-items:center;touch-action:none}.pdv i{border-radius:1em;background:rgba(var(--lift),.4);opacity:0}.pdv:hover i,.pdv.on i{opacity:1}
.pdv.v{grid-area:1/3/3/4;justify-self:start;width:.8em;margin-left:-.8em;cursor:ew-resize}.pdv.v i{width:.3em;height:5em}.pdv.h{align-self:start;height:.8em;margin-top:-.8em;cursor:ns-resize}.pdv.h i{height:.3em;width:5em}
#layouts{position:absolute;z-index:9;left:50%;top:50%;transform:translate(-50%,-50%);display:grid;gap:.5em;padding:.8em;border-radius:2em;background:rgb(var(--deep,6,26,31))!important;box-shadow:0 0 0 .15em rgba(var(--lift),.35),0 .6em 2.4em rgba(0,0,0,.55)}#layouts .pill{gap:.8em;justify-content:flex-start}#layouts svg{font-size:1.7em}
#partto{position:absolute;z-index:6;border-radius:1.8em;background:rgba(var(--lift),.22);box-shadow:inset 0 0 0 .2em rgba(var(--lift),.8);pointer-events:none}`;
  document.head.append(css);

  return {
    on, can, button, apps, has, put, layout, there, closed, mover, drawn, fill, idle, wake, open, boxes,
    slot: a => { const i = set.parts.indexOf(a); return i < 0 ? null : boxes[i].querySelector('[id^=slotp]'); },
    isFull: a => a ? filled.has(a) : filled.size > 0, count: () => on() ? set.parts.length : 1,
    contains: e => on() && boxes.some(b => b.contains(e)), name: a => nameAt(set.parts.indexOf(a)),
  };
};
