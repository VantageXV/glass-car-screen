// The car screen's side of an app: <script src="/car-screen.js"></script> gives a page `car`.
// Everything here only asks the car screen for things; docs/For developers.md says what there is.
(() => {
  'use strict';
  const up = m => parent.postMessage(m, '*');
  const TOPICS = ['car', 'place', 'radio', 'media', 'time', 'controls', 'apps'];
  const heard = {}, topics = new Set(), asks = new Map(), root = document.documentElement;
  let ready, store = {}, icons = {}, count = 0, resting = false, pad = false, keep = 0;
  const num = v => typeof v == 'number' && Number.isFinite(v);
  const fire = (what, ...a) => { for (const f of heard[what] || []) try { f(...a); } catch (e) { console.error(e); up({ op: 'broke', text: String(e?.message || e) }); } };
  const listen = t => { if (!TOPICS.includes(t) || topics.has(t)) return; topics.add(t); up({ op: 'listen', to: [...topics] }); };

  const car = window.car = {
    /** The newest of everything listened to: car.now.car.speed and so on. */
    now: {}, app: {}, units: { speed: 'mph', dist: 'mi', clock: '12' }, screen: {}, shown: false,
    ready: new Promise(r => { ready = r; }),
    /** Calls `f` with each change. Gives back a function that ends it. */
    on(what, f) {
      (heard[what] ||= new Set()).add(f); listen(what);
      if (car.now[what]) setTimeout(() => heard[what].has(f) && f(car.now[what]));
      return () => heard[what].delete(f);
    },

    // --- the map ---
    map: {
      places: list => up({ op: 'places', list }), place: p => up({ op: 'place', ...p }), remove: id => up({ op: 'remove', id }), areas: list => up({ op: 'areas', list }),
      go: p => up({ op: 'waypoint', ...p }), stop: () => up({ op: 'waypoint' }), show: p => up({ op: 'show', ...p }),
    },
    // --- parts of the car screen itself ---
    panel: p => up({ op: 'panel', ...p }), row: (id, change) => up({ op: 'row', ...change, id }), item: i => up({ op: 'item', ...i }),
    say: (text, more) => up({ op: 'say', text, ...more }), open: app => up({ op: 'open', app }),
    /** A question in the corner. True if it was taken. */
    ask: q => new Promise(r => { const id = 'q' + ++count; asks.set(id, r); up({ op: 'ask', ...q, id }); }),
    // --- the car and what plays ---
    do: (...order) => up({ op: 'car', do: order }), radio: what => up({ op: 'radio', do: what }), media: (what, at) => up({ op: 'media', do: what, at }),
    // --- kept until the next time ---
    load: (key, or) => key in store ? store[key] : or,
    save: (key, value) => { if (value == null) delete store[key]; else store[key] = value; clearTimeout(keep); keep = setTimeout(flush, 300); },
    /** To the app's mod in the game, which has the same id. */
    tell: data => up({ op: 'tell', data }),

    // --- helpers ---
    icon: (name, size) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true"${size ? ` style="font-size:${size}"` : ''}><path d="${icons[name] || icons.star || ''}"/></svg>`,
    speed: v => num(v) ? Math.round(v * ({ kmh: 3.6, kn: 1.94384 }[car.units.speed] || 2.23694)) : null,
    speedUnit: () => ({ kmh: 'km/h', kn: 'kn' })[car.units.speed] || 'mph',
    distance: m => !num(m) ? '' : car.units.dist == 'km' ? (m < 950 ? Math.round(m / 10) * 10 + ' m' : (m / 1000).toFixed(m < 1e4 ? 1 : 0) + ' km') : m < 160 ? Math.round(m * 3.28084 / 50) * 50 + ' ft' : (m / 1609.344).toFixed(m < 16093 ? 1 : 0) + ' mi',
    clock: min => { if (!num(min)) return ''; const h = min / 60 | 0, m = String(min % 60).padStart(2, '0'); return car.units.clock == '24' ? String(h).padStart(2, '0') + ':' + m : (h % 12 || 12) + ':' + m + (h < 12 ? ' AM' : ' PM'); },
  };
  const flush = () => { clearTimeout(keep); keep = 0; up({ op: 'keep', store }); };
  addEventListener('pagehide', () => keep && flush());
  addEventListener('error', e => up({ op: 'broke', text: e.message + (e.lineno ? `, line ${e.lineno}` : '') }));
  addEventListener('unhandledrejection', e => up({ op: 'broke', text: String(e.reason?.message || e.reason) }));
  addEventListener('securitypolicyviolation', e => console.warn(`The car screen blocked ${e.blockedURI}. An app only loads its own files, and sites named under "internet" in app.json.`));

  // --- pages without a script: data-car="speed" and the like ---
  const pct = v => num(v) ? Math.round(Math.max(0, Math.min(1, v)) * 100) + '%' : null;
  const c = () => car.now.car || {}, p = () => car.now.place || {}, r = () => car.now.radio || {}, m = () => car.now.media || {};
  const plays = () => r().on ? { t: r().title || r().station, a: r().title ? r().artist : '' } : { t: m().title, a: m().artist };
  const WORDS = {
    speed: () => car.speed(c().speed), speedUnit: car.speedUnit, gear: () => c().reverse || c().gear < 0 ? 'R' : c().gear === 0 ? 'N' : c().gear, revs: () => num(c().revs) ? Math.round(c().revs / 50) * 50 : null,
    fuel: () => pct(c().fuel), engine: () => pct(c().engineHealth), body: () => pct(c().bodyHealth), temp: () => pct(c().temp), name: () => c().name,
    clock: () => car.clock(car.now.time?.minute), day: () => car.now.time?.day != null ? ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'][car.now.time.day] : null,
    street: () => p().street, left: () => p().waypoint ? car.distance(p().left) : null, title: () => plays().t, artist: () => plays().a, station: () => r().station,
  };
  const PARTS = {
    speed: () => c().speed / ({ kmh: 72.2, kn: 72 }[car.units.speed] || 71.5), revs: () => num(c().revs) ? c().revs / (c().maxRevs || 8000) : c().rpm, fuel: () => c().fuel, engine: () => c().engineHealth, body: () => c().bodyHealth,
    temp: () => c().temp, throttle: () => c().throttle, brake: () => c().brake, steer: () => num(c().steer) ? c().steer / 2 + .5 : null, media: () => m().length ? m().at / m().length : 0,
  };
  const SIGNS = {
    left: () => c().left, right: () => c().right, lights: () => c().lights, beam: () => c().beam, handbrake: () => c().handbrake, engine: () => c().engine, in: () => c().in, radio: () => r().on, playing: () => r().on || m().playing, locked: () => car.now.controls?.locked,
    waypoint: () => p().waypoint, lowFuel: () => c().fuel < .15, doors: () => (c().doors || []).some(Boolean),
  };
  const NEEDS = { clock: 'time', day: 'time', street: 'place', left: 'place', waypoint: 'place', title: 'media', artist: 'media', station: 'radio', media: 'media', radio: 'radio', playing: 'media', locked: 'controls' };
  const fill = () => {
    const need = (k, ...more) => { listen(NEEDS[k] || 'car'); if (NEEDS[k] == 'media') listen('radio'); };
    for (const e of document.querySelectorAll('[data-car]')) { const k = e.dataset.car; if (!WORDS[k]) continue; need(k); const t = String(WORDS[k]() ?? '–'); if (e.textContent != t) e.textContent = t; }
    for (const e of document.querySelectorAll('[data-car-bar]')) { const k = e.dataset.carBar; if (!PARTS[k]) continue; need(k); const v = PARTS[k](), t = (num(v) ? Math.max(0, Math.min(1, v)) : 0).toFixed(3); if (e.style.getPropertyValue('--v') != t) e.style.setProperty('--v', t); }
    for (const e of document.querySelectorAll('[data-car-on]')) { const k = e.dataset.carOn; if (!SIGNS[k]) continue; need(k); e.classList.toggle('on', !!SIGNS[k]()); }
    for (const e of document.querySelectorAll('img[data-car-art]')) { listen('radio'); listen('media'); const u = (r().on ? r().art : m().art) || ''; e.hidden = !u; if (u && e.getAttribute('src') != u) e.src = u; }
    for (const e of document.querySelectorAll('[data-icon]')) if (e.dataset.had != e.dataset.icon) { e.dataset.had = e.dataset.icon; e.innerHTML = car.icon(e.dataset.icon); }
  };
  document.addEventListener('click', e => {
    const b = e.target.closest?.('[data-do],[data-open],[data-radio],[data-media],[data-tell]');
    if (!b) return;
    const d = b.dataset, word = t => { try { return JSON.parse(t); } catch { return t; } };
    if (d.do) car.do(...d.do.trim().split(/\s+/).map(word));
    if (d.open) car.open(d.open);
    if (d.radio) car.radio(d.radio);
    if (d.media) car.media(d.media);
    if (d.tell) car.tell(word(d.tell));
  });

  // --- what the car screen says ---
  const styles = t => {
    for (const [k, v] of Object.entries(t.vars)) v ? root.style.setProperty(k, v) : root.style.removeProperty(k);
    root.style.fontSize = t.size + 'px'; root.style.colorScheme = 'dark';
    if (t.font && t.font != styles.font) { styles.font = t.font; new FontFace('CarSkin', `url("${t.font}")`).load().then(f => document.fonts.add(f)).catch(() => {}); }
  };
  const TELL = {
    hello: d => {
      store = d.store || {}; icons = d.icons; car.app = d.app; car.units = d.units; car.screen = d.screen; styles(d.theme);
      ready(car); fire('ready', car); fill();
      new MutationObserver(fill).observe(document.body, { childList: true, subtree: true, attributeFilter: ['data-icon', 'data-car', 'data-car-bar', 'data-car-on'] });
    },
    theme: d => { styles(d.theme); fire('theme', d.theme); },
    now: d => { if (d.units) car.units = d.units; for (const t of TOPICS) if (t in d) { car.now[t] = d[t]; fire(t, d[t]); } fill(); },
    shown: d => { car.shown = d.on; if (d.screen) car.screen = d.screen; pad = !!d.pad; root.classList.toggle('pad', pad); fire('shown', d.on); },
    pad: d => { pad = d.on; root.classList.toggle('pad', pad); },
    rest: d => { resting = d.on; fire('rest', d.on); },
    answer: d => { asks.get(d.id)?.(!!d.yes); asks.delete(d.id); },
    pressed: d => fire('pressed', d), changed: d => fire('changed', d.row, d.value), told: d => fire('told', d.data), mod: d => { car.modHere = d.on; fire('mod', d.on); },
    error: d => console.warn('Car screen:', d.text),
    typed: d => { const e = field; if (!e?.isConnected) return; e.value = d.value; e.dispatchEvent(new InputEvent('input', { bubbles: true })); },
    entered: () => { const e = field; if (!e?.isConnected) return; e.dispatchEvent(new Event('change', { bubbles: true })); const k = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }); if (e.dispatchEvent(k)) e.form?.requestSubmit(); },
    enter: d => {
      const every = stops().map(e => [e, e.getBoundingClientRect()]), seen = every.filter(([, r]) => r.bottom > 0 && r.top < innerHeight), l = seen.length ? seen : every, x = Math.max(0, Math.min(1, d.x)) * innerWidth, y = Math.max(0, Math.min(1, d.y)) * innerHeight;
      const far = ([, r]) => Math.hypot(Math.max(r.left - x, x - r.right, 0), Math.max(r.top - y, y - r.bottom, 0));
      if (d.x == null) { if (!l.some(([e]) => e == document.activeElement)) l[0]?.[0].focus(); } else l.sort((a, b) => far(a) - far(b))[0]?.[0].focus();
    },
  };
  addEventListener('message', e => { if (e.source == parent && e.data && Object.hasOwn(TELL, e.data.op)) TELL[e.data.op](e.data); });
  // Nobody sees or hears the car screen: what repeats waits.
  const every = window.setInterval;
  window.setInterval = (f, ms, ...a) => every(typeof f == 'function' ? () => { if (!resting) f(...a); } : f, ms);

  // --- a controller or the arrow keys: from button to button, and out of the app past its edge ---
  const TEXT = e => e && (e.tagName == 'TEXTAREA' || e.tagName == 'INPUT' && !/^(range|checkbox|radio|button|submit|color|file|reset|image)$/.test(e.type) || e.isContentEditable);
  const stops = () => [...document.querySelectorAll('button,a[href],input,select,textarea,summary,[tabindex]:not([tabindex="-1"])')].filter(e => !e.disabled && e.getClientRects().length && getComputedStyle(e).visibility != 'hidden');
  const step = (f, x, y) => {
    const a = f.getBoundingClientRect(), [lo, hi, u, v] = y ? ['top', 'bottom', 'left', 'right'] : ['left', 'right', 'top', 'bottom'], to = x || y;
    let best = null, least = 1e9;
    for (const e of stops()) {
      if (e == f || e.contains(f)) continue;
      const b = e.getBoundingClientRect();
      if (((b[lo] + b[hi]) - (a[lo] + a[hi])) * to < 8) continue;
      const gap = Math.max(0, to > 0 ? b[lo] - a[hi] : a[lo] - b[hi]), off = Math.max(b[u] - a[v], a[u] - b[v], 0), mid = Math.abs(b[u] + b[v] - a[u] - a[v]) / 2;
      if (x && off > 0) continue; // sideways only within the row
      const d = gap + off * 2 + mid * .1;
      if (d < least) { least = d; best = e; }
    }
    return best;
  };
  /** Text without buttons is read by scrolling: true if there was more of it that way. */
  const onward = (f, y) => {
    const l = [...document.querySelectorAll('*')].filter(e => e != document.body && (e == document.scrollingElement || /auto|scroll/.test(getComputedStyle(e).overflowY)) && (y > 0 ? e.scrollTop + e.clientHeight < e.scrollHeight - 2 : e.scrollTop > 2)), e = l.find(e => e.contains(f)) || l[0], was = e?.scrollTop;
    e?.scrollBy({ top: y * e.clientHeight * .5, behavior: 'instant' });
    return !!e && e.scrollTop != was; // (never kept in here by one that can't move)
  };
  addEventListener('keydown', e => {
    touch();
    if (e.defaultPrevented) return;
    const f = document.activeElement, dir = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (/^F1[3-8]$/.test(e.key) || e.key == 'Home' && !TEXT(f) || e.key == 'Escape') { e.preventDefault(); return up({ op: 'key', key: e.key }); }
    if (e.key == 'Enter' && pad && e.isTrusted && TEXT(f)) { e.preventDefault(); return type(f); }
    if (!dir || dir[0] && (TEXT(f) || f?.type == 'range') || f?.tagName == 'TEXTAREA' || f?.tagName == 'SELECT') return;
    e.preventDefault();
    const best = f && f != document.body ? step(f, ...dir) : stops()[0];
    if (best) { best.focus({ preventScroll: true }); best.scrollIntoView({ block: 'nearest' }); }
    else if (!dir[1] || !onward(f, dir[1])) up({ op: 'leave', key: e.key });
  });
  // The car screen has a keyboard of its own, for players without one at hand.
  let field = null;
  const type = e => { field = e; const b = e.getBoundingClientRect(); up({ op: 'type', value: e.value ?? '', hint: e.placeholder || '', at: (b.top + b.bottom) / 2 / innerHeight }); };
  addEventListener('click', e => { if (e.isTrusted && e.detail && TEXT(e.target)) type(e.target); });
  addEventListener('focusin', e => up({ op: 'typing', on: TEXT(e.target) }));
  addEventListener('focusout', () => up({ op: 'typing', on: false }));
  let last = 0;
  const touch = now => { if (now === true || Date.now() - last > 700) { last = Date.now(); up({ op: 'touch' }); } };
  addEventListener('pointerdown', () => touch(true), true); addEventListener('pointermove', () => touch(), true); addEventListener('wheel', () => touch(), { passive: true });
  document.addEventListener('pointerenter', () => touch(true), true);

  // --- the car's picture ---
  // It is only made anew when something changes, and the car screen can't see that for itself in here.
  let told = false, moving = 0;
  const drew = () => { if (told || !car.shown) return; told = true; frame(() => { told = false; up({ op: 'drew' }); }); };
  const frame = window.requestAnimationFrame.bind(window);
  window.requestAnimationFrame = f => frame(t => { drew(); f(t); }); // a canvas
  const move = () => { if (document.getAnimations().some(a => a.playState == 'running') || [...document.querySelectorAll('video')].some(v => !v.paused)) { moving = 1; drew(); setTimeout(move, 33); } else { moving = 0; drew(); } };
  for (const t of ['transitionrun', 'animationstart', 'playing']) document.addEventListener(t, () => { if (!moving) { moving = 1; move(); } }, true);
  for (const t of ['scroll', 'input', 'focusin', 'focusout', 'load', 'pointerover', 'pointerdown', 'pointerup']) addEventListener(t, drew, { capture: true, passive: true });
  new MutationObserver(drew).observe(root, { childList: true, subtree: true, attributes: true, characterData: true });
  document.fonts?.ready.then(drew); car.on('shown', () => { drew(); setTimeout(drew, 120); });

  up({ op: 'ready' });
})();
