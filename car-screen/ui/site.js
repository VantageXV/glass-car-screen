// Runs in every website that the built-in system shows, before the site's own scripts.
(() => {
  if (window.__car) return;
  const els = new Set(), acts = {};
  let pos = null;
  const { play } = HTMLMediaElement.prototype;
  HTMLMediaElement.prototype.play = function () { els.add(this); if (level) even(true); return play.apply(this, arguments); };
  const M = window.MediaSession?.prototype;
  if (M) {
    const { setActionHandler: on, setPositionState: at } = M;
    M.setActionHandler = function (n, f) { acts[n] = f; return on.apply(this, arguments); };
    M.setPositionState = function (p) { pos = p?.duration ? { ...p, t: performance.now() } : null; return at.apply(this, arguments); };
  }
  // There is one window, so a link that asks for another one opens here.
  window.open = u => { if (u) location.href = new URL(u, location.href); return null; };
  addEventListener('click', e => { const a = e.target.closest?.('a[target]'); if (a && a.target != '_self') a.target = '_self'; }, true);

  const seen = new WeakMap();
  /** Whether it really goes on: a player can say that it plays while nothing comes. */
  const goes = e => { const s = seen.get(e), now = performance.now(); if (!s || s.at != e.currentTime || e.paused) { seen.set(e, { at: e.currentTime, t: now }); return true; } return now - s.t < 5000; };
  /** How much of the page it takes. One that is hidden, or not in the page at all, takes none. */
  const room = e => { if (!e.isConnected || !(e.checkVisibility?.() ?? e.offsetParent)) return 0; const r = e.getBoundingClientRect(); return r.width * r.height; };
  /** The player: the one that plays, or else the largest, or the longest. A silent one is a preview or a decoration. */
  const main = () => {
    for (const e of document.querySelectorAll('video, audio')) if (e.currentSrc) els.add(e);
    return [...els].filter(e => e.currentSrc && !e.muted).sort((a, b) => (a.paused - b.paused) || room(b) - room(a) || (b.duration || 0) - (a.duration || 0))[0];
  };
  const act = (n, f) => acts[n] ? acts[n]({ action: n }) : f?.();
  const click = q => document.querySelector(q)?.click();
  // On a PC with an HDR screen Windows shows a video as a layer of its own, brighter than the page. A filter that
  // changes nothing has the video drawn into the page instead, in the same colours as the rest.
  const plain = new CSSStyleSheet(); plain.replaceSync('video{filter:contrast(1.001)!important}');
  let level = false;
  const even = on => {
    level = on;
    for (const r of new Set([document, ...[...els].filter(e => e.isConnected).map(e => e.getRootNode())])) {
      const l = r.adoptedStyleSheets;
      if (l && l.includes(plain) != on) r.adoptedStyleSheets = on ? [...l, plain] : [...l].filter(s => s != plain);
    }
  };
  // A video in full screen keeps its shape. What is beside it is often the page's own white: that turns black.
  const inked = new Map();
  const ink = e => { if (inked.has(e)) return; const s = e.style; inked.set(e, [s.getPropertyValue('background'), s.getPropertyPriority('background')]); s.setProperty('background', '#000', 'important'); };
  const dark = () => {
    const f = document.fullscreenElement;
    if (!f) { for (const [e, [v, p]] of inked) { e.style.removeProperty('background'); if (v) e.style.setProperty('background', v, p); } inked.clear(); return; }
    const v = main();
    // Only what has a colour already: a new one could cover a video that lies below its frame.
    const solid = (e, s = getComputedStyle(e)) => /^rgb\(/.test(s.backgroundColor) || s.backgroundImage != 'none';
    ink(document.documentElement);
    for (const s of [f, v?.videoWidth && v.isConnected ? v : null]) for (let e = s; e; e = e.parentElement || e.getRootNode().host) if (solid(e)) ink(e);
    // Beside the picture, whatever is painted there and isn't see-through.
    const r = v?.isConnected && v.videoWidth && v.getBoundingClientRect(), k = r && Math.min(r.width / v.videoWidth, r.height / v.videoHeight);
    if (!k) return;
    const x = r.left + (r.width - v.videoWidth * k) / 2, y = r.top + (r.height - v.videoHeight * k) / 2;
    for (const [px, py, room] of [[x / 2, innerHeight / 2, x], [innerWidth - x / 2, innerHeight / 2, x], [innerWidth / 2, y / 2, y], [innerWidth / 2, innerHeight - y / 2, y]])
      if (room > 4) for (const e of document.elementsFromPoint(px, py)) if (e != v && solid(e)) ink(e);
  };
  for (const t of ['fullscreenchange', 'resize']) addEventListener(t, () => { dark(); setTimeout(dark, 300); });
  // A player is often a page inside the page, from another site. The outer page asks those, and passes orders on.
  const kids = new Map(), top = window == window.top;
  const tell = (d, ...w) => { for (const x of w.length ? w : [...Array(frames.length).keys()].map(i => frames[i])) x.postMessage({ car: d }, '*'); };
  /** The page inside that has the player, if this one has none that plays. */
  const kid = () => { const e = main(); if (!top || (e && !e.paused)) return null; const l = [...kids].filter(([, k]) => performance.now() - k.t < 3000 && k.m); return l.find(([, k]) => k.m.playing) || (e ? null : l[0]) || null; };
  const pass = (d, f) => { const k = kid(); k ? tell(d, k[0]) : f(); };
  addEventListener('message', e => {
    const d = e.data?.car;
    if (!d) return;
    e.stopImmediatePropagation();
    if (d.field) { if (top && e.source != window) { const n = +d.field.hits || 0; if (n > (pressed.get(e.source) || 0)) hits++; pressed.set(e.source, n); theirs = { typing: d.field.typing === true, text: String(d.field.text ?? '').slice(-60) }; } return; }
    if (top) { if ('m' in d && e.source != window) kids.set(e.source, { m: d.m, t: performance.now() }); return; }
    if (d.do == 'now' && d.even != null) even(d.even);
    if (d.do == 'now') window.top.postMessage({ car: { m: own.media() } }, '*'); else if (d.do in own) own[d.do](d.at);
    if (d.do == 'now' || d.do == 'pause') tell(d);
  }, true);
  // --- the text field in use, and a press on one: the page shows its keyboard for that ---
  const NOT = /^(button|checkbox|radio|range|submit|reset|file|color|image|hidden)$/;
  const field = e => !!e && (e.isContentEditable || ((e.tagName == 'TEXTAREA' || (e.tagName == 'INPUT' && !NOT.test(e.type))) && !e.disabled && !e.readOnly));
  const inside = () => { let e = document.activeElement; while (e?.shadowRoot?.activeElement) e = e.shadowRoot.activeElement; return e; };
  const shows = e => { const r = e.getBoundingClientRect(); return r.width > 3 && r.height > 3 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth && (e.checkVisibility?.({ opacityProperty: true, visibilityProperty: true }) ?? true); };
  const fields = root => [...root.querySelectorAll('input,textarea,[contenteditable]')].filter(e => field(e) && shows(e));
  // Only ever more of them, also when another page inside this one has the field.
  const pressed = new WeakMap();
  let hits = 0, latest = null, theirs = null, told = '';
  /** What this page, or the one inside it that has the keyboard, says of its field. */
  const typed = () => {
    const f = inside();
    if (top && theirs && /^I?FRAME$/.test(f?.tagName)) return { ...theirs, hits };
    if (!field(f)) return { typing: false, text: '', hits };
    latest = f;
    return { typing: true, text: f.type == 'password' ? '•'.repeat(f.value.length) : (f.value ?? f.textContent ?? '').slice(-60), hits };
  };
  // Pages inside this one say so themselves: from outside, only their frame can be seen.
  const report = () => { if (top) return; const m = typed(), t = JSON.stringify(m); if (t != told) { told = t; window.top.postMessage({ car: { field: m } }, '*'); } };
  for (const t of ['focusin', 'focusout', 'input']) addEventListener(t, () => setTimeout(report), true);
  const hit = () => { hits++; report(); };
  /** A press just beside a field is meant for it: the pointer in the car is not that exact. */
  const near = (root, x, y) => {
    const far = e => { const r = e.getBoundingClientRect(); return Math.hypot(Math.max(r.left - x, 0, x - r.right), Math.max(r.top - y, 0, y - r.bottom)); };
    return fields(root).map(e => [far(e), e]).filter(([d]) => d <= 26).sort((a, b) => a[0] - b[0])[0]?.[1];
  };
  const OTHER = 'a,button,select,summary,video,audio,label,input,iframe,[role=button],[role=link],[role=tab],[role=menuitem],[role=option],[role=checkbox],[onclick]';
  addEventListener('click', e => {
    if (!e.isTrusted || !e.detail) return; // Enter in a form also counts as a click on its button
    const p = e.composedPath().filter(x => x.nodeType == 1), was = inside(), root = p[0]?.getRootNode() || document;
    const f = p.find(field) || [p.find(x => x.tagName == 'LABEL')?.control].find(field) || (p.some(x => x.matches(OTHER)) ? null : near(root, e.clientX, e.clientY));
    let done = false;
    const look = () => {
      if (done) return;
      const now = inside();
      if (f?.isConnected && !field(now)) f.focus({ preventScroll: true }); // the site didn't do it
      if (field(inside()) && (f || inside() != was)) { done = true; hit(); } // also one that a button brought up
    };
    for (const t of f ? [40] : [40, 250, 700, 1300]) setTimeout(look, t);
  }, true);
  /** For the keyboard button: the last field used, or else a search box, or the largest. */
  const type = () => {
    if (typed().typing) return;
    const search = e => e.type == 'search' || /search/i.test([e.name, e.id, e.placeholder, e.getAttribute('aria-label')].join(' '));
    const f = latest?.isConnected && shows(latest) ? latest : fields(document).sort((a, b) => search(b) - search(a) || room(b) - room(a))[0];
    f?.focus({ preventScroll: true });
  };
  const own = {
    play: () => { const e = main(); if (e) e.play()?.catch(() => {}); else act('play'); },
    pause: () => { for (const e of els) if (!e.paused) e.pause(); if (!els.size) act('pause'); },
    next: () => act('nexttrack', () => click('.ytp-next-button')),
    previous: () => act('previoustrack', () => { const e = main(); if (e) e.currentTime = 0; }),
    seek: t => { const e = main(); if (acts.seekto && (pos || !e)) acts.seekto({ action: 'seekto', seekTime: t }); else if (e) e.currentTime = t; },
    full: () => {
      const e = main();
      if (document.fullscreenElement || !e || e.paused || !e.videoWidth || !e.isConnected) return;
      const yt = document.querySelector('.ytp-fullscreen-button');
      if (yt && yt.offsetParent) yt.click(); else e.requestFullscreen().catch(() => {});
    },
    small: () => { if (document.fullscreenElement) document.exitFullscreen(); },
    media: () => {
      const e = main(), s = navigator.mediaSession, d = s?.metadata;
      const title = d?.title || (e && e.duration > 5 ? document.title || location.hostname : '');
      if (!title) return null;
      const playing = e ? !e.paused && !e.ended && goes(e) : s.playbackState == 'playing';
      const at = pos ? pos.position + (playing ? (performance.now() - pos.t) / 1000 * (pos.playbackRate || 1) : 0) : e?.currentTime || 0;
      const dur = pos ? pos.duration : isFinite(e?.duration) ? e.duration : 0;
      return { title, artist: d?.artist || '', art: d?.artwork?.at(-1)?.src || '', playing, at: Math.round(at), dur: Math.round(dur), seek: !!(dur && (e || acts.seekto)), video: !!e?.videoWidth && e.isConnected, shape: e?.videoWidth ? +(e.videoWidth / e.videoHeight).toFixed(3) : 0 };
    },
  };
  // In WebView2 the site is mute on the PC. The page films itself for its sound alone, and hands that to the program.
  const host = top && window.chrome?.webview, share = navigator.mediaDevices?.getDisplayMedia?.bind(navigator.mediaDevices);
  const Reader = window.MediaStreamTrackProcessor, b64 = b => b.toBase64?.() ?? btoa(String.fromCharCode(...b));
  let ear = null, why = '';
  const hear = async () => {
    if (!host || ear) return;
    ear = 'asked';
    try {
      const st = await share({ preferCurrentTab: true, selfBrowserSurface: 'include', video: true, audio: { suppressLocalAudioPlayback: false, echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
      st.getVideoTracks().forEach(t => t.stop());
      const [track] = st.getAudioTracks();
      if (!track) throw new Error('no sound was shared');
      ear = track; why = '';
      const from = new Reader({ track }).readable.getReader();
      for (let loud = 0; ;) {
        const { value: d, done } = await from.read();
        if (done) break;
        const n = d.numberOfFrames, two = d.numberOfChannels > 1, l = new Float32Array(n), r = two ? new Float32Array(n) : l, out = new Int16Array(n * 2);
        d.copyTo(l, { planeIndex: 0, format: 'f32-planar' });
        if (two) d.copyTo(r, { planeIndex: 1, format: 'f32-planar' });
        d.close();
        for (let i = 0; i < n; i++) {
          const x = l[i], y = r[i];
          if (x || y) loud = 25;
          out[2 * i] = Math.max(-1, Math.min(1, x)) * 32767; out[2 * i + 1] = Math.max(-1, Math.min(1, y)) * 32767;
        }
        if (loud > 0) { loud--; host.postMessage('car-sound:' + b64(new Uint8Array(out.buffer))); }
      }
    } catch (e) { why = String(e?.message || e).slice(0, 120); }
    ear = null;
  };
  Object.defineProperty(window, '__car', { value: {
    hear, deaf: () => ear?.stop?.(),
    ...Object.fromEntries(['play', 'next', 'previous', 'seek', 'full'].map(n => [n, at => pass({ do: n, at }, () => own[n](at))])),
    pause: () => { own.pause(); tell({ do: 'pause' }); },
    small: own.small, type,
    now: on => {
      if (on != null) even(on);
      if (document.fullscreenElement) dark();
      tell({ do: 'now', even: on });
      const out = { w: innerWidth, h: innerHeight, ...typed(), url: location.href, name: document.title, full: !!document.fullscreenElement, m: kid()?.[1].m ?? own.media(), ...(host ? { ear: !ear ? 0 : ear == 'asked' ? 1 : 2, why } : {}) };
      return out;
    },
  } });
})();
