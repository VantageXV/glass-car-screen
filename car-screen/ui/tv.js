// TV: the game's own channels, as its TVs show them. The game picks what is on, decodes it and plays its sound from the
// car; the picture comes here by way of the program (src/tv.rs). It is on only while its page shows: each channel goes
// on by itself, so coming back is like switching a TV on again. With sound it turns off what else plays, and is muted
// as soon as something else is started.
window.carTV = c => {
  const { P, I, esc, pill, views, act, draw, send } = c;
  P.tv = 'M3 7h18v12H3zM8 3l4 4 4-4M17 11v0M17 15v0';
  P.loud = 'M4 9v6h4l5 4V5L8 9zM16.500 9a4 4 0 0 1 0 6M19 6.500a8 8 0 0 1 0 11';
  P.mute = 'M4 9v6h4l5 4V5L8 9zM17 9.500l5 5M22 9.500l-5 5';
  const KIND = { ad: 'Adverts', news: 'News', sports: 'Sports' };
  const told = () => c.game().tv;
  const all = () => told()?.channels || [];
  let on = false, muted = false, resting = false, chosen = localStorage.cartvch || '', said = '', link = null;
  let waits = true, since = 0, label = 0;

  const cv = Object.assign(document.createElement('canvas'), { width: 1280, height: 720 }), g = cv.getContext('2d', { alpha: false });
  const known = id => all().some(a => a[0] == id);
  /** The channel that is on, or was just chosen. */
  const now = () => known(chosen) ? chosen : told()?.on || '';
  const name = () => all().find(a => a[0] == now())?.[1] || 'TV';
  const plays = () => on && !waits && told()?.state == 'play';
  const loud = () => on && !muted;
  const words = () => plays() ? KIND[told().kind] || 'Live' : on ? told()?.state == 'none' && Date.now() - since > 3000 ? 'Nothing on' : 'Tuning in' : '';

  // --- the picture ---
  /** A TV between channels. Few and large points, so that it is little work. */
  const snow = () => {
    const w = 160, h = 90, d = new ImageData(w, h), n = new Uint32Array(d.data.buffer);
    for (let i = 0; i < n.length; i++) { const v = Math.random() * 150 | 0; n[i] = 0xff000000 | v << 16 | v << 8 | v; }
    if (cv.width != w || cv.height != h) { cv.width = w; cv.height = h; }
    g.putImageData(d, 0, 0);
  };
  const black = () => g.fillRect(0, 0, cv.width, cv.height);
  const picture = data => {
    if (!data.byteLength) return;
    if (waits || !cv.isConnected) return;
    const [, codedWidth, codedHeight, full] = new Uint32Array(data, 0, 4);
    const f = new VideoFrame(new Uint8Array(data, 16), { format: 'I420', codedWidth, codedHeight, timestamp: 0, colorSpace: { primaries: 'bt709', transfer: 'bt709', matrix: 'bt709', fullRange: !!full } });
    if (cv.width != codedWidth || cv.height != codedHeight) { cv.width = codedWidth; cv.height = codedHeight; }
    g.drawImage(f, 0, 0); f.close();
  };
  const connect = () => {
    const w = link = new WebSocket(`ws://${location.host}/tv?k=${window.CAR}`);
    w.binaryType = 'arraybuffer';
    w.onmessage = e => { if (link == w) picture(e.data); };
    w.onclose = () => { if (link == w) setTimeout(() => link == w && connect(), 1000); };
  };

  // --- on and off ---
  const tuned = () => { waits = true; since = Date.now(); label = since + 4000; };
  const tell = () => {
    const m = { op: 'tv', channel: on ? now() || chosen : 'off', volume: muted ? 0 : c.volume() }, t = JSON.stringify(m);
    if (t != said && send(m)) said = t;
  };
  const sync = () => {
    const want = c.inCar && !resting && !!told() && c.shown().includes('tv') && c.audible();
    if (want != on) {
      on = want;
      if (on) { muted = false; tuned(); black(); connect(); c.quiet(); } else { const w = link; link = null; w?.close(); black(); }
      c.changed();
    }
    if (c.inCar) tell();
    if (on && waits && Date.now() - since < 3000) snow(); else if (on && waits) black();
    paint();
  };
  setInterval(sync, 120);
  const tune = id => { if (!known(id) || id == now()) return; localStorage.cartvch = chosen = id; tuned(); tell(); paint(); };
  const step = d => { const l = all(), i = l.findIndex(a => a[0] == now()); if (l.length > 1) tune(l[(i + d + l.length) % l.length][0]); };
  act.tvch = tune;
  act.tvstep = d => step(+d);
  act.tvmute = () => { muted = !muted; if (!muted) c.quiet(); tell(); c.changed(); };
  act.tvfull = () => c.full();

  // --- the page ---
  const ico = (i, a, t) => `<button class="pill ico" data-k="${a}" data-a="${a}" aria-label="${t}">${I(i)}</button>`;
  const shape = () => JSON.stringify([!!told(), all(), told()?.here]);
  let made = '';
  views.tv = () => {
    made = shape();
    if (!told() || !c.inCar) return `<div class="bar"><h2>TV</h2>${c.mover('tv')}</div><div class="g ph">${c.icon('tv')}<p>${c.inCar ? 'The channels come from the game. Get in a car to watch.' : 'The game’s channels play on the car’s screen, while you are in a car.'}</p></div>`;
    const l = all(), here = told().here;
    return `<div class="bar tvb"><h2><span data-tv="name"></span><small data-tv="words"></small></h2>${l.length > 1 ? ico('chdown', 'tvstep:-1', 'Channel down') + ico('chup', 'tvstep:1', 'Channel up') : ''}<button class="pill ico" data-k="tvmute" data-a="tvmute" data-tv="mute"></button>${c.mover('tv')}</div>`
      + `<button class="tvs" data-k="tvs" data-a="tvfull" aria-label="Full screen"><b data-tv="label" hidden></b></button>`
      + (l.length > 1 ? `<div class="tvc">${l.map(([id, n], i) => (i == here && i ? '<i></i>' : '') + pill(`<small>${i + 1}</small>${esc(n)}`, 'tvch:' + id)).join('')}</div>` : '');
  };
  P.chup = 'M6 15l6-6 6 6'; P.chdown = 'M6 9l6 6 6-6';
  const text = (e, t) => { if (e.textContent != t) e.textContent = t; };
  const attr = (e, k, v) => { if (e.getAttribute(k) != v) e.setAttribute(k, v); };
  let shows = '';
  const paint = () => {
    const at = document.querySelector('.tvs');
    if (!at) return;
    if (cv.parentNode != at) at.prepend(cv);
    const id = now(), n = all().findIndex(a => a[0] == id);
    for (const e of document.querySelectorAll('[data-tv]')) {
      const k = e.dataset.tv;
      if (k == 'name') text(e, name());
      else if (k == 'words') text(e, words());
      else if (k == 'mute') { if (e.dataset.i != +muted) { e.dataset.i = +muted; e.innerHTML = I(muted ? 'mute' : 'loud'); } attr(e, 'aria-label', muted ? 'Sound on' : 'Mute'); attr(e, 'aria-pressed', muted); }
      else if (k == 'label') { const t = Date.now() < label && n >= 0 ? `${n + 1}  ${name()}` : told()?.state == 'none' && Date.now() - since > 3000 ? 'No signal' : ''; text(e, t); if (e.hidden == !!t) e.hidden = !t; }
    }
    for (const e of document.querySelectorAll('.tvc [data-a]')) attr(e, 'aria-pressed', e.dataset.a == 'tvch:' + id);
    if (shows != id + made) { shows = id + made; document.querySelector('.tvc [aria-pressed=true]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' }); }
  };
  /** After each word from the game. True if the page has to be made anew. */
  const heard = () => {
    const t = told();
    if (waits && t?.state == 'play' && (!known(chosen) || t.on == chosen) && Date.now() - since > 250) { waits = false; c.changed(); }
    else if (on && !waits && t?.state == 'none') { tuned(); label = 0; c.changed(); }
    sync();
    return c.shown().includes('tv') && shape() != made;
  };

  const css = document.createElement('style');
  css.textContent = `
.tvs{position:relative;flex:1;min-height:0;border-radius:1.8em;overflow:hidden;background:#000;display:block;padding:0}
.tvs canvas{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;display:block}
.tvs:focus-visible{outline-offset:-3px}
.tvs b{position:absolute;left:1em;top:.8em;font-size:2em;font-weight:600;white-space:pre;color:#fff;text-shadow:0 0 .3em #000,0 .05em .15em #000}
.tvb h2 span{margin-right:.5em}.tvb h2 small{font-size:.6em;font-weight:500;color:var(--dim)}
.tvc{display:flex;gap:.6em;align-items:center;overflow-x:auto;scrollbar-width:none;flex:none;border-radius:1.7em}.tvc .pill{flex:none}.tvc .pill small{opacity:.6}.tvc i{flex:none;width:1px;height:2em;background:rgba(var(--lift),.25)}
.full.vid .tvc,#s2.vid .tvc,#s#s.split .tvc{display:none}.full.vid #view .tvs,#s2.vid .tvs{border-radius:0}`;
  document.head.append(css);

  return { heard, drawn: () => { sync(); }, on: () => on, loud, plays, name, words, step, tell,
    /** Something else has started to play. */
    hush: () => { if (!loud()) return; muted = true; tell(); c.changed(); },
    fresh: () => { said = ''; tell(); }, rest: v => { resting = v; sync(); },
    /** The keys of a remote, while nothing but the picture shows. */
    key: k => { const d = { ArrowUp: 1, PageUp: 1, ArrowDown: -1, PageDown: -1 }[k]; if (!d || !on || all().length < 2) return false; step(d); return true; } };
};
