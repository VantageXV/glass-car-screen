// The parts of the built-in system that are not about apps: the car's data, the bar beside a full
// screen app, the telemetry page, the keyboard on the screen, and the choice of an app's icon.
window.carOS = c => {
  const { H, $, S, P, I, C2, esc, pill, views, act, draw, toast, send } = c;
  Object.assign(P, {
    star: 'm12 4 2.500 5 5.500.8-4 3.900.9 5.500-4.900-2.600-4.900 2.600.9-5.500-4-3.900 5.500-.8z', news: 'M4 5h13v14H6a2 2 0 0 1-2-2zM17 9h3v8a2 2 0 0 1-2 2M7 9h7M7 13h7', shop: 'M4 9h16l-1.500 11h-13zM8 9a4 4 0 0 1 8 0',
    heart: 'M12 20s-8-5-8-11a4.500 4.500 0 0 1 8-2.500A4.500 4.500 0 0 1 20 9c0 6-8 11-8 11z', mail: 'M4 6h16v12H4zM4 7l8 6 8-6', up: 'M6 15l6-6 6 6', down: 'M6 9l6 6 6-6', grip: 'M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01',
    left: 'M11 4 3 12l8 8v-5h10V9H11z', right: 'M13 4l8 8-8 8v-5H3V9h10z', vol: 'M4 9v6h4l5 4V5L8 9zM16.500 9a4 4 0 0 1 0 6M19 6.500a8 8 0 0 1 0 11', fuel: 'M5 20V5h9v15M3 20h13M8 9h3M14 10h3v7a1.500 1.500 0 0 0 3 0V9l-3-3', wrench: 'M14 6a4 4 0 0 0 5 5l-9 9a2.100 2.100 0 0 1-3-3l9-9a4 4 0 0 0-2-2z', clock: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16zM12 8v4l3 2',
  });
  const read = (k, or) => { try { return JSON.parse(localStorage[k]) ?? or; } catch { return or; } };
  const keep = (k, v) => { localStorage[k] = JSON.stringify(v); };

  // --- units ---
  const units = { speed: 'mph', dist: 'mi', fuel: '%', clock: '12', temp: 'C', ...read('carunits', {}) };
  const UNITS = [['speed', 'Speed', { mph: 'mph', kmh: 'km/h', kn: 'knots' }], ['dist', 'Distance', { mi: 'Miles', km: 'Kilometres' }], ['fuel', 'Fuel', { '%': 'Percent', '8': 'Eighths' }], ['clock', 'Clock', { 12: '12 hour', 24: '24 hour' }]];
  act.unit = v => { const [k, u] = v.split('='); units[k] = u; keep('carunits', units); paint(); };
  const pct = v => Math.round(Math.max(0, Math.min(1, v)) * 100);

  // --- the car's data. A car that doesn't send something doesn't show it ---
  const car = () => c.game().car || {};
  const least = (...v) => { const n = v.filter(x => typeof x == 'number'); return n.length ? Math.min(...n) : undefined; };
  const num = v => typeof v == 'number' ? v : undefined;
  const list = v => Array.isArray(v) ? v : [];
  const GET = {
    speed: d => num(d.speed) == null ? null : Math.round(d.speed * { mph: 2.23694, kmh: 3.6, kn: 1.94384 }[units.speed]),
    speedUnit: () => ({ mph: 'mph', kmh: 'km/h', kn: 'kn' })[units.speed],
    gear: d => num(d.gear) == null ? null : d.gear < 0 || d.reverse ? 'R' : d.gear == 0 ? 'N' : d.gear,
    rpm: d => num(d.revs) != null ? Math.round(d.revs / 50) * 50 + ' rpm' : num(d.rpm) == null ? null : pct(d.rpm) + '%',
    fuel: d => num(d.fuel) == null ? null : units.fuel == '8' ? Math.round(Math.max(0, Math.min(1, d.fuel)) * 8) + '/8' : pct(d.fuel) + '%',
    health: d => { const h = num(d.health) ?? least(d.engineHealth, d.bodyHealth); return h == null ? null : pct(h) + '%'; },
    engine: d => num(d.engineHealth) == null ? null : pct(d.engineHealth) + '%', body: d => num(d.bodyHealth) == null ? null : pct(d.bodyHealth) + '%',
    throttle: d => num(d.throttle) == null ? null : pct(d.throttle) + '%', brake: d => num(d.brake) == null ? null : pct(d.brake) + '%',
    temp: d => num(d.temp) == null ? null : pct(d.temp) + '%',
    odo: d => num(d.odometer) == null ? null : (d.odometer / (units.dist == 'mi' ? 1609.344 : 1000)).toFixed(1) + (units.dist == 'mi' ? ' mi' : ' km'),
    steer: d => num(d.steer) == null ? null : Math.abs(d.steer) < .03 ? 'Straight' : (d.steer < 0 ? 'Left ' : 'Right ') + pct(Math.abs(d.steer)) + '%',
    lights: d => d.beam ? 'High beam' : typeof d.lights == 'boolean' ? (d.lights ? 'Low beam' : 'Off') : null,
    hand: d => typeof d.handbrake == 'boolean' ? (d.handbrake ? 'On' : 'Off') : null,
    tyres: d => { const t = list(d.tyres).filter(x => x != null), bad = t.filter(x => x < .5).length; return t.length ? (bad ? bad + ' damaged' : 'All good') : null; },
    doors: d => { const t = list(d.doors).filter(x => x != null), n = t.filter(Boolean).length; return t.length ? (n ? n + ' open' : 'All closed') : null; },
    name: d => typeof d.name == 'string' && d.name ? d.name : null,
    clock: () => { const m = c.game().min; return m == null ? null : clock(m); },
  };
  const BAR = { rpm: d => num(d.rpm), fuel: d => num(d.fuel), health: d => num(d.health) ?? least(d.engineHealth, d.bodyHealth), engine: d => num(d.engineHealth), body: d => num(d.bodyHealth), throttle: d => num(d.throttle), brake: d => num(d.brake), temp: d => num(d.temp) };
  const clock = m => { const h = m / 60 | 0, mm = String(m % 60).padStart(2, '0'); return units.clock == '24' ? String(h).padStart(2, '0') + ':' + mm : (h % 12 || 12) + ':' + mm + (h < 12 ? ' AM' : ' PM'); };
  /** Fills in what shows now; nothing is built anew while the car drives. */
  let last = 0, from = {}, to = {}, since = 0;
  const heard = () => { // the car's data, from the game
    const now = Date.now(), d = car();
    from = between(); to = { speed: d.speed, revs: d.revs }; since = now;
    if (now - last < 1000 / c.fps.ui - 15) return;
    last = now; paint();
  };
  /** A dial's place between the last two readings, a tenth of a second apart. */
  const between = () => { const k = Math.min(1, (Date.now() - since) / 100), v = {}; for (const n of ['speed', 'revs']) v[n] = num(from[n]) == null || num(to[n]) == null ? to[n] : from[n] + (to[n] - from[n]) * k; return v; };
  const glide = () => { setTimeout(glide, 1000 / c.fps.ui); if (c.fps.ui > 10 && Date.now() - since < 100 + 1000 / c.fps.ui && $('.dsp [data-dial]')) drawDials({ ...car(), ...between() }); };
  setTimeout(glide, 1000);
  const paint = () => {
    const d = car();
    for (const e of document.querySelectorAll('.dsp [data-t]')) { const v = GET[e.dataset.t](d), t = v == null ? '–' : String(v); if (e.textContent != t) e.textContent = t; }
    for (const e of document.querySelectorAll('.dsp [data-w]')) { const v = BAR[e.dataset.w](d), w = (v == null ? 0 : pct(v)) + '%'; if (e.style.width != w) e.style.width = w; e.classList.toggle('low', v != null && v < .2 && !/rpm|throttle|brake|temp/.test(e.dataset.w)); }
    for (const e of document.querySelectorAll('.dsp [data-ring]')) drawRing(e, d);
    for (const e of document.querySelectorAll('.dsp [data-has]')) e.hidden = GET[e.dataset.has](d) == null;
    for (const e of document.querySelectorAll('.dsp [data-tone]')) { const t = TONE[e.dataset.tone]?.(d) || ''; if (e.dataset.c != t) e.dataset.c = t; }
    for (const e of document.querySelectorAll('.dsp [data-auto]')) e.hidden = e.dataset.auto == 'wipers' ? c.game().fn?.wipers != 'auto' : !d.lightsAuto;
    for (const e of document.querySelectorAll('.dsp [data-turn]')) turn(e, Math.round((num(d.steer) || 0) * 24) * 5);
    for (const e of document.querySelectorAll('.dsp [data-g] .nd')) turn(e, Math.round(Math.max(0, Math.min(1, BAR[e.closest('[data-g]').dataset.g](d) || 0)) * 100) * SWEEP / 100 - SWEEP / 2);
    drawDials(c.fps.ui > 10 && num(to.speed) != null ? { ...d, ...between() } : d);
    for (const e of document.querySelectorAll('.dsp .ind')) e.classList.toggle('on', !!d[e.dataset.s]);
    c.painted?.(d);
  };
  const arrows = '<div class="inds"><i class="ind" data-s="left">' + I('left', 1) + '</i><i class="ind" data-s="right">' + I('right', 1) + '</i></div>';
  const meter = k => `<div class="mt"><i data-w="${k}"></i></div>`;

  /** A small round gauge from empty to full, with its sign in the middle. */
  const gauge = (k, i) => {
    const at = (v, r) => { const a = (v * SWEEP - SWEEP / 2 - 90) * Math.PI / 180; return (50 + r * Math.cos(a)).toFixed(2) + ' ' + (50 + r * Math.sin(a)).toFixed(2); };
    const arc = (a, b) => `M${at(a, 43)}A43 43 0 ${(b - a) * SWEEP > 180 ? 1 : 0} 1 ${at(b, 43)}`, red = BAR[k] && !/rpm|throttle|brake/.test(k) ? .2 : 0;
    const l = styleOf('fuel'), own = Object.entries({ '--fc': l.faceColor, '--rim': l.rimColor, '--tk': l.color, '--nc': l.needleColor, '--rdc': l.redColor }).filter(x => x[1]).map(x => x.join(':')).join(';');
    return `<div class="dial gd" data-g="${k}"><svg viewBox="0 0 100 100" aria-hidden="true" style="${own}"><circle class="fc" cx="50" cy="50" r="49"/><path class="tr" d="${arc(0, 1)}"/>${red ? `<path class="tr rd" d="${arc(0, red)}"/>` : ''}${[0, .25, .5, .75, 1].map(v => `<path class="tk" d="M${at(v, 44)}L${at(v, v % .5 ? 37 : 34)}" stroke-width="${v % .5 ? 2.4 : 4}"/>`).join('')}<g class="nd"><path d="M50 29 50 7"/></g></svg>${sym(k, i)}</div>`;
  };

  /** Only its sign with a ring around it, as full as the car's level. Both glow red when that is low: the fuel at 15%. */
  const LOW = { fuel: .15, health: .25, engine: .25, body: .25 };
  const ring = (k, i) => `<div class="rg" data-ring="${k}"><svg viewBox="0 0 100 100" aria-hidden="true"><circle cx="50" cy="50" r="44"/><circle class="lv" cx="50" cy="50" r="44" pathLength="100" stroke-dasharray="0 200" transform="rotate(-90 50 50)"/></svg><i>${I(i)}</i></div>`;
  const drawRing = (e, d) => {
    const k = e.dataset.ring, v = BAR[k](d), at = v == null ? 0 : pct(v), t = at + ' 200', l = e.querySelector('.lv');
    if (l.getAttribute('stroke-dasharray') != t) { l.setAttribute('stroke-dasharray', t); l.style.visibility = at ? '' : 'hidden'; }
    e.classList.toggle('low', v != null && at <= LOW[k] * 100);
  };

  // --- pictures for the car's data. "Icon" shows these, "Text" shows words ---
  const G = {
    head: 'M11 6c5 0 9 2 9 6s-4 6-9 6c-2-3-2-9 0-12zM7 8 3 9M7 12H3M7 16l-4 1', low: 'M11 6c5 0 9 2 9 6s-4 6-9 6c-2-3-2-9 0-12zM7 7l-4 2M7 11l-4 2M7 15l-4 2', high: 'M11 6c5 0 9 2 9 6s-4 6-9 6c-2-3-2-9 0-12zM7 7H3M7 12H3M7 17H3',
    engine: 'M7 9h3l2-2h4l2 3h2v7h-2l-2 2H9l-3-3H4M4 12v7M6 9v7M12 7V4M9 4h6', car: 'M4 16v-4l2-5h12l2 5v4zM4 12h16M6 16v3M18 16v3M7.500 14h.01M16.500 14h.01', shifter: 'M6 5v14M12 5v14M18 5v7M6 12h12',
    pedal: 'M9 4h6l1 10H8zM10 14l-2 6M14 14l2 6M10 7h4M10 10h4', brake: 'M5 8h14v7H5zM9 8v7M15 8v7M12 4v4', wheel: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM3.500 10.500 10 12M20.500 10.500 14 12M12 14v7',
    park: 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM10 16V8h2.500a2.500 2.500 0 0 1 0 5H10M3 6a10 10 0 0 0 0 12M21 6a10 10 0 0 1 0 12', tyre: 'M8 3c-4 4-4 9-2 14h12c2-5 2-10-2-14M6 20h12M12 7v5M12 15h.01',
    door: 'M5 20V11l6-7h8v16zM5 11h14M15 14h2', wiper: 'M2 11C7 5 17 5 22 11L18 18C14 15 10 15 6 18zM11 16 6 9M16 16.500 11 8', heat: 'M10 14V5a2 2 0 0 1 4 0v9a4 4 0 1 1-4 0zM12 9v8', road: 'M8 4 4 20M16 4l4 16M12 5v2M12 11v2M12 17v2',
  };
  Object.assign(P, G);
  const word = { ind: d => d.left && d.right ? 'Hazards' : d.left ? 'Left' : d.right ? 'Right' : 'Off', auto: d => d.lightsAuto ? 'Auto' : '', turn: d => num(d.steer) == null ? null : pct(Math.abs(d.steer)) + '%',
    flats: d => { const t = list(d.tyres).filter(x => x != null); return t.length ? t.filter(x => x < .5).length || 'OK' : null; }, ajar: d => { const t = list(d.doors).filter(x => x != null); return t.length ? t.filter(Boolean).length || 'Closed' : null; } };
  Object.assign(GET, word);
  /** The wipers are among what the car can switch (`fn`). Whether they wipe now: null where it isn't known. */
  const wiping = () => { const f = c.game().fn || {}; return typeof f.wiping == 'boolean' ? f.wiping : f.wipers ? f.wipers == 'on' : null; };
  GET.wipers = () => { const on = wiping(); return on == null ? null : (on ? 'Wiping' : 'Off') + (c.game().fn.wipers == 'auto' ? ', auto' : ''); };
  const SHORT = { steer: 'turn', tyres: 'flats', doors: 'ajar' };
  // What an icon's colour says: green and blue as on a real dash, amber to look at, red for wrong.
  const TONE = {
    wipers: () => wiping() ? 'green' : '',
    lights: d => d.beam ? 'blue' : d.lights ? 'green' : '', hand: d => d.handbrake ? 'red' : '',
    tyres: d => list(d.tyres).some(x => x != null && x < .5) ? 'red' : '', doors: d => list(d.doors).some(Boolean) ? 'red' : '',
    health: d => worn(BAR.health(d)), engine: d => worn(BAR.engine(d)), body: d => worn(BAR.body(d)), fuel: d => BAR.fuel(d) < .15 ? 'amber' : '',
  };
  const worn = v => v == null ? '' : v < .25 ? 'red' : v < .6 ? 'amber' : '';
  const sym = (k, i) => `<i class="sy" data-tone="${k}">${I(i)}</i>`;
  const lamp = `<i class="sy lamp" data-tone="lights"><u class="lo">${I('low')}</u><u class="hi">${I('high')}</u><em data-auto>A</em></i>`;
  const wiper = `<i class="sy lamp wp" data-tone="wipers">${I('wiper')}<em data-auto="wipers">A</em></i>`;
  const wheel = `<i class="sy" data-turn>${I('wheel')}</i>`;

  // --- the dials ---
  const TOP = { mph: 160, kmh: 260, kn: 140 }, SWEEP = 250;
  const DIAL = {
    speed: (d, l) => ({ max: l.max?.[units.speed] || TOP[units.speed], step: l.step || 20, at: GET.speed(d), say: GET.speed(d), unit: GET.speedUnit() }),
    rpm: (d, l) => {
      const top = num(d.maxRevs) || 8000, max = l.max || Math.ceil(top / 1000) + (top % 1000 ? 0 : 1);
      const at = num(d.revs) != null ? d.revs / 1000 : num(d.rpm) != null ? d.rpm * top / 1000 : null;
      return { max, step: l.step || 1, at, red: l.red === false ? 0 : Math.min(max, l.red || top * .9 / 1000), say: at == null ? null : Math.round(at * 20) * 50, unit: 'rpm' };
    },
  };
  /** Whole degrees, and no gliding in between: every picture of the page costs the game time. */
  const turn = (e, a) => { const t = `rotate(${Math.round(a)}deg)`; if (e.style.transform != t) e.style.transform = t; };
  /** How the dials look. A skin changes any of it, for both or for one. */
  const LOOKS = { start: -SWEEP / 2, sweep: SWEEP, ticks: true, numbers: true, value: true, unit: true, needle: 'line', numberRadius: 30, numberSize: 7.5, valueY: 78, valueSize: 17, unitY: 88, glowWidth: 26, barWidth: 4, barRadius: 46 };
  const styleOf = k => ({ ...LOOKS, ...window.SKIN?.dials?.[k] });
  const NEEDLES = { line: '<path d="M50 58 50 13"/>', long: '<path d="M50 62 50 6"/>', short: '<path d="M50 30 50 8"/>', wedge: '<path class="fl" d="M47.500 56 49.400 9H50.600L52.500 56z"/>', none: '' };
  let ids = 0;
  const face = ({ max, step, red }, l) => {
    const spot = (v, r) => { const a = (v * l.sweep + l.start - 90) * Math.PI / 180; return (50 + r * Math.cos(a)).toFixed(2) + ' ' + (50 + r * Math.sin(a)).toFixed(2); };
    const arc = (a, b, r) => `M${spot(a, r)}A${r} ${r} 0 ${(b - a) * l.sweep > 180 ? 1 : 0} 1 ${spot(b, r)}`;
    const img = u => `<image href="${u}" x="0" y="0" width="100" height="100"/>`;
    let t = '';
    const every = max / step > 9 ? 2 : 1;
    for (let i = 0; i <= max / step + .001; i++) {
      const v = i * step / max, big = i % every == 0, [x, y] = spot(v, l.numberRadius).split(' ');
      t += (l.ticks ? `<path class="tk${red && i * step >= red ? ' rd' : ''}" d="M${spot(v, 44)}L${spot(v, big ? 37 : 40)}" stroke-width="${big ? 2.2 : 1.2}"/>` : '') + (big && l.numbers ? `<text x="${x}" y="${(+y + l.numberSize * .4).toFixed(2)}" style="font-size:${l.numberSize}px">${+(i * step).toFixed(1)}</text>` : '');
    }
    // The light behind the needle: it fills the dial up to where the needle is.
    const id = 'gw' + ++ids, r = 47 - l.glowWidth / 2, more = (cls, r, w, c) => `<path class="tl ${cls}" pathLength="1000" stroke-dasharray="0 2000" d="${arc(0, .9999, r)}" style="stroke:${c};stroke-width:${w}"/>`;
    const glow = l.glow ? `<defs><radialGradient id="${id}" gradientUnits="userSpaceOnUse" cx="50" cy="50" r="47"><stop offset="${((47 - l.glowWidth) / 47).toFixed(3)}" stop-color="${l.glow}" stop-opacity="0"/><stop offset=".8" stop-color="${l.glow}" stop-opacity=".38"/><stop offset="1" stop-color="${l.glow}" stop-opacity=".95"/></radialGradient></defs>` + more('', r, l.glowWidth, `url(#${id})`) : '';
    const own = Object.entries({ '--fc': l.faceColor, '--rim': l.rimColor, '--tk': l.color, '--nc': l.needleColor, '--rdc': l.redColor, '--hub': l.hubColor, '--vc': l.valueColor }).filter(x => x[1]).map(x => x.join(':')).join(';');
    return `<svg viewBox="0 0 100 100" aria-hidden="true" style="${own}">${l.face ? img(l.face) : '<circle class="fc" cx="50" cy="50" r="49"/>'}${glow}${l.face ? '' : `<path class="tr" d="${arc(0, .9999, 46)}"/>${red ? `<path class="tr rd" d="${arc(red / max, .9999, 46)}"/>` : ''}`}${l.bar ? more('br', l.barRadius, l.barWidth, l.bar) : ''}${t}<g class="nd">${l.needlePicture ? img(l.needlePicture) : NEEDLES[l.needle] ?? NEEDLES.line}</g>${l.hub ? img(l.hub) : l.needle == 'none' || l.needle == 'short' || l.needlePicture ? '' : '<circle class="hb" cx="50" cy="50" r="5"/>'}<text class="v" x="50" y="${l.valueY}" style="--vs:${l.valueSize}px"${l.value ? '' : ' display="none"'}></text><text class="un" x="50" y="${l.unitY}"${l.unit ? '' : ' display="none"'}></text></svg>`;
  };
  /** Puts the needle, and the light behind it, at a part of the way round. */
  const aim = (e, at, l) => {
    turn(e.querySelector('.nd'), at * l.sweep + l.start);
    for (const p of e.querySelectorAll('.tl')) { const t = Math.round(at * l.sweep) / l.sweep * 1000, d = t.toFixed(1) + ' 2000'; if (p.getAttribute('stroke-dasharray') != d) p.setAttribute('stroke-dasharray', d); }
  };
  const dial = k => `<div class="dial" data-dial="${k}"></div>`;
  const drawDials = d => {
    for (const e of document.querySelectorAll('.dsp [data-dial]')) {
      const l = styleOf(e.dataset.dial), m = DIAL[e.dataset.dial](d, l), id = [m.max, m.step, m.red || '', window.SKIN?.v || ''].join('/');
      if (e.dataset.id != id) { e.innerHTML = face(m, l); e.dataset.id = id; }
      aim(e, Math.max(0, Math.min(1, (m.at || 0) / m.max)), l);
      const say = [m.say == null ? '–' : String(m.say), m.unit];
      [e.querySelector('.v'), e.querySelector('.un')].forEach((t, i) => { if (t.textContent != say[i]) t.textContent = say[i]; });
      e.querySelector('.v').classList.toggle('n4', say[0].length > 3);
    }
  };

  // --- the sidebar: beside what is in full screen, or always, on any of the four sides ---
  const slide = (i, n, v, a, b, s, t) => `<span class="ln">${t ? `<small>${n}</small>` : I(i)}<b>${v}%</b></span><input type="range" data-v="${i}" min="${a}" max="${b}" step="${s}" value="${v}" aria-label="${n}">`;
  const said = (k, n) => `<small>${n}</small><b data-t="${k}"></b>`;
  const both = (k, n, i, m) => t => (t ? said(k, n) : `<span class="ln">${typeof i == 'string' && i[0] != '<' ? sym(k, i) : i}${m === 0 ? '' : `<b data-t="${k}"></b>`}</span>`) + (m ? meter(k) : '');
  /** Name, and how it looks: as text (true), or as a picture. */
  const W = {
    ind: ['Indicators', t => t ? said('ind', 'Indicators') : arrows], lights: ['Headlights', t => t ? said('lights', 'Headlights') + '<small data-t="auto"></small>' : lamp],
    speed: ['Speed', t => t ? '<b class="big" data-t="speed"></b><small data-t="speedUnit"></small>' : dial('speed')], rpm: ['Revs', t => t ? `<b data-t="rpm"></b>${meter('rpm')}` : dial('rpm')],
    gear: ['Gear', t => t ? said('gear', 'Gear') : `<span class="ln">${I('shifter')}<b class="big" data-t="gear"></b></span>`],
    volume: ['Volume', t => slide('vol', 'Volume', c.volume(), 0, 100, 5, t)], bright: ['Brightness', t => slide('sun', 'Brightness', c.bright(), 50, 300, 10, t)],
    fuel: ['Fuel', both('fuel', 'Fuel', 'fuel', 1)], health: ['Condition', both('health', 'Condition', 'wrench', 1)], engine: ['Engine', both('engine', 'Engine', 'engine', 1)], body: ['Bodywork', both('body', 'Bodywork', 'car', 1)],
    tyres: ['Tyres', both('tyres', 'Tyres', 'tyre', 0)], doors: ['Doors', both('doors', 'Doors', 'door', 0)], hand: ['Handbrake', both('hand', 'Handbrake', 'park', 0)],
    throttle: ['Throttle', both('throttle', 'Throttle', 'pedal', 1)], brake: ['Brake', both('brake', 'Brake', 'brake', 1)], steer: ['Steering', both('steer', 'Steering', wheel, 0)],
    wipers: ['Wipers', t => t ? said('wipers', 'Wipers') : wiper],
    status: ['Car status', t => c.status(t)],
    clock: ['Clock', t => (t ? '' : I('clock')) + '<b data-t="clock"></b>'], play: ['Play and pause', () => `<button data-a="pp" aria-label="Play or pause">${I(c.media().playing ? 'pause' : 'play', 1)}</button>`],
  };
  Object.assign(W, c.items); // those of apps and mods
  // Name, on, the whole width, as text.
  const DEF = [['ind', 1, 1, 0], ['speed', 1, 1, 1], ['lights', 1, 0, 0], ['gear', 1, 0, 0], ['volume', 1, 1, 0], ['bright', 0, 1, 0], ['fuel', 1, 0, 0], ['health', 1, 0, 0], ['rpm', 0, 1, 1], ['hand', 0, 0, 0], ['tyres', 0, 0, 0], ['doors', 0, 0, 0], ['wipers', 0, 0, 0], ['status', 0, 1, 0], ['engine', 0, 0, 0], ['body', 0, 0, 0], ['throttle', 0, 0, 0], ['brake', 0, 0, 0], ['steer', 0, 0, 0], ['clock', 0, 1, 0], ['play', 0, 1, 0]];
  const had = read('carbar', {});
  if (had.rows && !had.v) { // before 0.10: dials were the default, and small letters were allowed
    for (const x of had.rows) { if (x[0] == 'speed' || x[0] == 'rpm') x[3] = 1; x[4] = Math.max(1, x[4] || 1); }
    had.k = Math.max(140, had.k || 0);
  }
  const bar = { side: 'right', ...had, show: had.show || (had.on === false ? 'off' : 'full'), k: had.k || 140, v: 1 };
  delete bar.on; delete bar.w;
  bar.rows = (bar.rows || []).filter(r => W[r[0]]).map(r => [r[0], r[1], r[2], r[3] || 0, r[4] || 1]);
  for (const r of DEF) if (!bar.rows.some(x => x[0] == r[0])) bar.rows.push([...r, 1]);
  for (const k of Object.keys(c.items)) if (!bar.rows.some(x => x[0] == k)) bar.rows.push([k, 0, 0, 0, 1]);
  const saveBar = () => keep('carbar', bar);
  const row = r => bar.rows.find(x => x[0] == r);
  const flat = () => bar.side == 'top' || bar.side == 'bottom';
  const widgets = () => bar.rows.filter(r => r[1]).map(r => `<div class="w${r[2] ? '' : ' half'}" data-r="${r[0]}" style="--z:${r[4]};--n:${Math.max(1, Math.round((r[2] ? 4 : 2) * r[4]))}">${W[r[0]][1](r[3])}${S.view == 'bar' ? '<i class="rz"></i>' : ''}</div>`).join('') || '<p class="empty">Nothing is turned on.</p>';
  const sb = document.createElement('aside');
  sb.id = 'sb'; sb.setAttribute('aria-label', 'Car');
  $('#s').append(sb);
  let was = '';
  /** Everything grows with the bar as far as it all fits. Letters never get smaller than on the rest of the screen: what has no room then stays off. */
  let none = [];
  const fit = () => {
    const wide = sb.clientWidth / parseFloat(getComputedStyle($('#s')).fontSize), all = [...sb.querySelectorAll('.w')];
    none = [];
    all.forEach(e => { e.hidden = false; });
    const works = f => {
      const items = all.filter(e => !e.hidden), most = Math.max(4, ...items.map(e => +e.style.getPropertyValue('--n') || 4));
      const cols = Math.max(2, Math.floor((wide - .8 * f) / (4.1 * f)) * 2);
      sb.style.setProperty('--fit', f); sb.style.setProperty('--cols', cols);
      return !(sb.scrollHeight > sb.clientHeight + 1 || sb.scrollWidth > sb.clientWidth + 1 || (!flat() && cols < most) || items.some(e => e.scrollWidth > e.clientWidth + 1));
    };
    for (let f = bar.k / 100; f > .99; f = +(f - .05).toFixed(2)) if (works(f)) return;
    all.forEach(e => { e.hidden = true; });
    for (const e of all) { e.hidden = false; if (!works(1)) { e.hidden = true; none.push(e.dataset.r); } }
    works(1);
  };
  const always = () => bar.show == 'always' || S.view == 'bar';
  /** How much the page has to give up, in its own letter size. */
  const room = () => bar.show == 'off' && S.view != 'bar' || !always() || c.solo() ? [0, 0] : flat() ? [0, 6 * bar.k / 100] : [9 * bar.k / 100, 0];
  const drawn = full => {
    const on = S.view == 'bar' || (bar.rows.some(r => r[1]) && (bar.show == 'always' || (bar.show == 'full' && full == 'app')) && !c.solo());
    const s = $('#s'), edits = S.view == 'bar';
    for (const x of ['left', 'right', 'top', 'bottom']) s.classList.toggle('b-' + x, on && bar.side == x);
    sb.hidden = !on; sb.classList.toggle('flat', flat()); sb.classList.toggle('ed', edits);
    s.style.setProperty('--bk', bar.k / 100);
    const now = on ? edits + JSON.stringify(bar) + c.media().playing + s.style.fontSize + s.clientHeight : '', html = now != was;
    if (html) { was = now; sb.innerHTML = on ? widgets() : ''; }
    if (!on || !sb.contains(document.activeElement)) for (const i of sb.querySelectorAll('input')) i.value = i.dataset.v == 'vol' ? c.volume() : c.bright();
    paint();
    if (html && on) fit();
    if (edits) for (const e of document.querySelectorAll('.rw')) e.classList.toggle('nr', none.includes(e.dataset.r));
  };
  let pressed = false;
  const sized = v => { bar.k = v; saveBar(); c.fit(); };
  addEventListener('pointerdown', () => { pressed = true; }, true);
  for (const t of ['pointerup', 'pointercancel']) addEventListener(t, () => { pressed = false; }, true);
  document.addEventListener('change', e => { if (e.target.dataset?.v == 'size' && +e.target.value != bar.k) sized(+e.target.value); });
  document.addEventListener('input', e => {
    const k = e.target.dataset?.v;
    if (!k) return;
    if (k == 'size') { if (!pressed) sized(+e.target.value); } // with the pointer: once it lets go, or the slider would move away under it
    else (k == 'vol' ? c.setVolume : c.setBright)(+e.target.value);
    for (const i of document.querySelectorAll(`.dsp [data-v=${k}]`)) { i.value = e.target.value; const b = i.parentNode.querySelector('.ln b, .vv'); if (b) b.textContent = e.target.value + '%'; }
  });
  const SIZES = [1, 1.25, 1.5, 2];
  const LOOK = k => k == 'speed' || k == 'rpm' ? 'Dial' : 'Icon';
  const rowsHtml = () => bar.rows.map(([k, on, wide, text, z]) => { const n = W[k][0]; return `<div class="li rw${on ? '' : ' dim'}" data-r="${k}"><i class="grip" aria-hidden="true">${I('grip')}</i><div><b>${n}</b><small class="nrm">No room</small></div>${on ? `${k == 'play' ? '' : `<button class="pill" data-k="t-${k}" data-a="wtx:${k}" aria-label="${n}: ${text ? 'text' : LOOK(k)}">${text ? 'Text' : LOOK(k)}</button>`}<button class="pill" data-k="z-${k}" data-a="wsz:${k}" aria-label="${n}: ${wide ? 'wide' : 'half'}">${wide ? 'Wide' : 'Half'}</button><button class="pill" data-k="s-${k}" data-a="wz:${k}" aria-label="${n}: size ${Math.round(z * 100)}%">${Math.round(z * 100)}%</button>` : ''}<button class="ib" data-k="u-${k}" data-a="wup:${k}" aria-label="Move ${n} up">${I('up')}</button><button class="ib" data-k="n-${k}" data-a="wdn:${k}" aria-label="Move ${n} down">${I('down')}</button><button class="pill" data-k="o-${k}" data-a="won:${k}" aria-pressed="${!!on}" aria-label="${n}: ${on ? 'on' : 'off'}">${on ? 'On' : 'Off'}</button></div>`; }).join('');
  const choice = (t, a, now, o) => `<div class="li"><div><b>${t}</b></div>${o.map(([v, n]) => pill(n, a + ':' + v, now == v)).join('')}</div>`;
  views.bar = () => `<div class="bar"><h2>Sidebar</h2>${pill('Done', 'go:settings', 1)}</div><div class="g scr">${choice('Show', 'bon', bar.show, [['off', 'Off'], ['full', 'Full screen'], ['always', 'Always']])}${choice('Side', 'bsd', bar.side, [['left', 'Left'], ['top', 'Top'], ['bottom', 'Bottom'], ['right', 'Right']])}<div class="li"><div><b>Size</b><small class="vv">${bar.k}%</small></div><input type="range" data-v="size" data-k="bsize" min="100" max="220" step="10" value="${bar.k}" aria-label="Sidebar size"></div><div class="rows">${rowsHtml()}</div></div>`;
  const move = (a, to) => { const i = bar.rows.findIndex(r => r[0] == a), [r] = bar.rows.splice(i, 1); bar.rows.splice(Math.max(0, Math.min(bar.rows.length, to)), 0, r); };
  const redo = f => v => { f(v); saveBar(); };
  Object.assign(act, {
    bon: redo(v => { bar.show = v; }), bsd: redo(v => { bar.side = v; }),
    won: v => { row(v)[1] ^= 1; saveBar(); setTimeout(() => { if (row(v)[1] && none.length) toast('No room for ' + none.map(k => W[k][0].toLowerCase()).join(', ') + '. Try a bigger bar'); }); }, wsz: redo(v => { row(v)[2] ^= 1; }), wtx: redo(v => { row(v)[3] ^= 1; }), wz: redo(v => { row(v)[4] = SIZES.find(z => z > row(v)[4] + .01) || SIZES[0]; }),
    wup: redo(v => move(v, bar.rows.findIndex(r => r[0] == v) - 1)), wdn: redo(v => move(v, bar.rows.findIndex(r => r[0] == v) + 1)),
  });
  // Drag a row by its handle, or a tile in the sidebar itself, to its new place.
  let drag = null, size = null;
  document.addEventListener('pointerdown', e => {
    const g = e.target.closest('.rows .grip, #sb.ed .w');
    if (!g || e.button) return;
    if (e.target.closest('.rz')) { // a corner: the item's own size
      const el = g, b = el.getBoundingClientRect();
      e.preventDefault();
      size = { r: row(el.dataset.r), id: e.pointerId, x: b.left, y: b.top, d: Math.hypot(e.clientX - b.left, e.clientY - b.top), z: row(el.dataset.r)[4] };
      return;
    }
    const el = g.closest('[data-r]');
    e.preventDefault();
    drag = { el, box: el.parentNode, id: e.pointerId };
    el.classList.add('held');
  });
  addEventListener('pointermove', e => {
    if (size && e.pointerId == size.id) {
      const z = Math.round(Math.max(1, Math.min(2.5, size.z * Math.hypot(e.clientX - size.x, e.clientY - size.y) / size.d)) * 20) / 20;
      if (z != size.r[4]) { size.r[4] = z; c.fit(); }
      return;
    }
    if (!drag || e.pointerId != drag.id) return;
    const over = [...drag.box.children].find(x => { const r = x.getBoundingClientRect(); return x != drag.el && e.clientX > r.left && e.clientX < r.right && e.clientY > r.top && e.clientY < r.bottom; });
    if (!over) return;
    const r = over.getBoundingClientRect(), h = drag.el.getBoundingClientRect(), after = drag.el.compareDocumentPosition(over) & 4;
    const across = Math.abs(h.top - r.top) < r.height / 2; // beside each other
    const at = across ? (e.clientX - r.left) / r.width : (e.clientY - r.top) / r.height;
    if (after ? at > .3 : at < .7) over[after ? 'after' : 'before'](drag.el);
  });
  for (const t of ['pointerup', 'pointercancel']) addEventListener(t, e => {
    if (size && e.pointerId == size.id) { size = null; saveBar(); draw(); return; }
    if (!drag || e.pointerId != drag.id) return;
    const seen = [...drag.box.children].map(x => x.dataset.r).filter(Boolean);
    drag.el.classList.remove('held');
    drag = null;
    // Only the ones on show were in the sidebar: the others keep their places.
    const next = seen.map(row);
    bar.rows = bar.rows.map(r => seen.includes(r[0]) ? next.shift() : r);
    saveBar(); draw();
  });

  // --- telemetry ---
  const look = { ...read('carlook', {}) }; // what is shown as text
  // Words for speed and revs unless a dial is asked for; pictures for the rest.
  const text = k => k == 'speed' || k == 'rpm' ? look[k] !== 0 : !!look[k];
  let edits = false;
  act.look = k => { look[k] = text(k) ? 0 : 1; keep('carlook', look); };
  act.looks = () => { edits = !edits; };
  const { go } = act;
  act.go = a => { edits = false; go(a); };
  const TILES = [['fuel', 'Fuel', 'fuel', 1], ['health', 'Condition', 'wrench', 1], ['engine', 'Engine', 'engine', 1], ['body', 'Bodywork', 'car', 1], ['throttle', 'Throttle', 'pedal', 1], ['brake', 'Brake', 'brake', 1], ['temp', 'Temperature', 'heat', 1], ['steer', 'Steering', wheel], ['lights', 'Headlights', lamp], ['wipers', 'Wipers', wiper], ['hand', 'Handbrake', 'park'], ['tyres', 'Tyres', 'tyre'], ['doors', 'Doors', 'door'], ['odo', 'Odometer', 'road']];
  const chip = (k, n = 'Icon') => edits ? `<button class="chip" data-k="l-${k}" data-a="look:${k}">${text(k) ? 'Text' : n}</button>` : '';
  const tile = ([k, n, i, m]) => `<div class="g tl" data-has="${k}">${text(k) ? `<small>${n}</small><b data-t="${k}"></b>` : `<span class="ti" title="${n}">${i[0] == '<' ? i : sym(k, i)}${k == 'lights' || k == 'wipers' ? '' : `<b data-t="${SHORT[k] || k}"></b>`}</span>`}${m ? meter(k) : ''}${chip(k)}</div>`;
  const big = k => `<div class="hv">${text(k) ? k == 'speed' ? '<div class="sp"><b data-t="speed"></b><small data-t="speedUnit"></small></div>' : `<div class="rv"><small>Revs</small><b data-t="rpm"></b>${meter('rpm')}</div>` : dial(k)}${chip('' + k, 'Dial')}</div>`;
  views.car = there => `<div class="bar"><h2>Telemetry</h2><span class="nm" data-has="name" data-t="name"></span>${pill(edits ? 'Done' : 'Edit', 'looks', edits)}${pill('Units', 'go:units')}${c.tools(there)}</div>${c.game().car ? '' : '<div class="g"><p class="empty">Get in a car to see its data.</p></div>'}<div class="scr tele"${c.game().car ? '' : ' hidden'}>
<div class="g tl hero2">${big('speed')}<div class="mid">${text('ind') ? '<b data-t="ind"></b>' : arrows}${chip('ind')}<div class="gr"><b data-t="gear"></b><small>Gear</small></div></div>${big('rpm')}</div>
${TILES.map(tile).join('')}</div>`;
  views.units = () => `<div class="bar"><h2>Units</h2>${pill('Telemetry', 'go:car')}${pill('Done', 'go:settings', 1)}</div><div class="g scr">${UNITS.map(([k, t, o]) => `<div class="li"><div><b>${t}</b></div>${Object.entries(o).map(([v, n]) => pill(n, `unit:${k}=${v}`, units[k] == v)).join('')}</div>`).join('')}</div>`;

  // --- settings, by subject ---
  const slider = (t, d, k, v, a, b, st, by = 'v') => `<div class="li"><div><b>${t}</b><small class="vv">${d}</small></div><input type="range" ${by == 'v' ? `data-v="${k}"` : `id="${k}"`} data-k="s-${k}" min="${a}" max="${b}" step="${st}" value="${v}" aria-label="${t}"></div>`;
  const RATES = [8, 16, 24, 30].map(n => [n, n]);
  act.gpu = v => { localStorage.cargpu = v; toast('From the next start of the game'); };
  act.fui = n => c.setFps('ui', +n); act.fvid = n => c.setFps('video', +n);
  const PAGES = {
    'set-screen': ['Screen', 'sun', 'Brightness, background, full screen', () => (c.inCar ? slider('Brightness', c.bright() + '%', 'sun', c.bright(), 50, 300, 10) : '') + choice('Background', 'wall', S.wall, [...(window.SKIN?.wall ? [['skin', 'Skin']] : []), ['sunset', 'Sunset'], ['night', 'Night'], ['day', 'Day']])
      + slider('Glass tint', 'Darker is easier to read', 'gl', S.glass, 15, 85, 5, 'id') + choice('Video full screen when idle', 'idle', c.idle(), [[0, 'Off'], [6, '6 s'], [15, '15 s'], [30, '30 s']]) + choice('Button hints', 'hints', localStorage.carhints || 'on', [['off', 'Off'], ['on', 'On']]) + choice('Keyboard on the screen', 'kbd', mode, [['on', 'In text boxes'], ['pad', 'Controller only'], ['off', 'Only its button']])],
    'set-sound': ['Sound and now playing', 'vol', 'Volume, side and size of the panel', () => slider('Volume', c.volume() + '%', 'vol', c.volume(), 0, 100, 5) + choice('Now playing side', 'side', S.side, [['left', 'Left'], ['right', 'Right']]) + choice('Now playing size', 'slim', S.slim ? 1 : 0, [[0, 'Full'], [1, 'Slim']])],
    bar: ['Sidebar', 'side', 'Speed, lights, fuel and more, on any side'],
    units: ['Units', 'gauge', 'Speed, distance, fuel and clock'],
    'set-apps': ['Apps', 'grid', 'Built-in, or from your phone', () => choice('Run apps on', 'dev', S.dev == 'phone' ? 'phone' : 'pc', [['pc', 'Built-in'], ['phone', 'My phone']])],
    'set-speed': ['Performance', 'speedo', 'Updates a second and the graphics chip', () => choice('Screen updates a second', 'fui', c.fps.ui, RATES) + choice('Video pictures a second', 'fvid', c.fps.video, RATES) + choice('Draw and play video with the graphics chip', 'gpu', localStorage.cargpu || 'on', [['on', 'On'], ['off', 'Off']]) + '<div class="li"><small>Lower is easier on the game. While you use the screen it gets at least 24.</small></div>'],
  };
  P.speedo = P.gauge || 'M4 17a8 8 0 1 1 16 0M12 15l4-5'; P.next1 = 'M9 6l6 6-6 6';
  views.settings = () => `<div class="bar"><h2>Settings</h2></div><div class="g scr cats">${Object.entries({ ...PAGES, ...c.entry() }).map(([v, [t, i, d]]) => `<button class="li" data-k="g-${v}" data-a="go:${v}"><i class="ci">${I(i)}</i><div><b>${t}</b><small>${d}</small></div>${I('next1')}</button>`).join('')}</div>`;
  for (const [v, [t, , , rows]] of Object.entries(PAGES)) if (rows) views[v] = () => `<div class="bar"><h2>${t}</h2>${pill('Done', 'go:settings', 1)}</div><div class="g scr">${rows()}</div>`;

  // --- a keyboard for the controller ---
  const kb = document.createElement('div');
  kb.id = 'kb'; kb.hidden = true;
  $('#s').append(kb);
  let target = null, fresh = false, shift = false, marks = false;
  const ROWS = ['1234567890', 'qwertyuiop', 'asdfghjkl', 'zxcvbnm'], MARKS = ['1234567890', '@#&_-+()/', '.,:;!?\'"', '%=*$~'];
  const drawKb = () => {
    const f = document.activeElement?.dataset?.k;
    kb.innerHTML = `<div class="shown"></div>` + (marks ? MARKS : ROWS).map(r => `<div>${[...r].map(k => { const t = shift ? k.toUpperCase() : k; return `<button data-k="kb${esc(k)}" data-c="${esc(t)}">${esc(t)}</button>`; }).join('')}</div>`).join('')
      + `<div><button class="wd" data-k="kb-s" data-c="shift" aria-pressed="${shift}">Shift</button><button class="wd" data-k="kb-m" data-c="marks">${marks ? 'abc' : '?123'}</button><button class="sp" data-k="kb--" data-c=" ">Space</button><button data-k="kb-d" data-c=".">.</button><button data-k="kb-l" data-c="left" aria-label="Left">◂</button><button data-k="kb-r" data-c="right" aria-label="Right">▸</button><button class="wd" data-k="kb-b" data-c="del" aria-label="Delete">⌫</button><button class="wd" data-k="kb-c" data-c="clear">Clear</button><button class="wd go" data-k="kb-g" data-c="go">Go</button></div><button class="hide" data-k="kb-x" data-c="hide" aria-label="Hide the keyboard">${I('x')}</button>`;
    (kb.querySelector(`[data-k="${CSS.escape(f || '')}"]`) || kb.querySelector('[data-k=kbg]')).focus();
    told();
  };
  const told = () => { const e = kb.querySelector('.shown'); if (e) { e.textContent = target?.web ? c.text(target.s) : target?.el?.value || target?.el?.placeholder || ''; } };
  const shut = () => { if (kb.hidden) return; kb.hidden = true; const t = target; target = null; (t.web ? c.screens[t.s].cv : t.el.isConnected ? t.el : $('#dock button')).focus(); c.hint(); c.keys(); };
  /** `low`: the field is in the lower half, which the keyboard would cover. */
  const openKb = (t, low) => { target = t; fresh = t.el?.id == 'addr'; { const e = t.web ? c.screens[t.s].cv : t.el, up = c.keysUp(e); (up != null ? $('#s') : e.closest('.dsp') || $('#s')).append(kb); low = up ?? low; } shift = marks = false; kb.classList.toggle('up', !!low); kb.hidden = false; drawKb(); c.hint(); c.keys(); };
  const enterIt = () => { const t = target; shut(); if (t.web) send({ op: 'key', web: true, s: t.s, name: 'Enter' }); else t.el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); };
  const NAMED = { del: 'Backspace', left: 'ArrowLeft', right: 'ArrowRight' };
  kb.addEventListener('click', e => {
    const k = e.target.closest('button')?.dataset.c;
    if (!k || !target) return;
    e.stopPropagation();
    if (k == 'shift' || k == 'marks') { if (k == 'shift') shift = !shift; else marks = !marks; return drawKb(); }
    if (k == 'go') return enterIt();
    if (k == 'hide') return shut();
    if (target.web) { send(NAMED[k] ? { op: 'key', web: true, s: target.s, name: NAMED[k] } : k == 'clear' ? { op: 'clear', web: true, s: target.s } : { op: 'text', web: true, s: target.s, text: k }); if (shift) { shift = false; drawKb(); } return; }
    const el = target.el, v = el.value, all = fresh || el.selectionStart == null, from = fresh ? 0 : all ? v.length : el.selectionStart, to = all ? v.length : el.selectionEnd;
    if (k == 'left' || k == 'right') { fresh = false; if (!all) { const p = k == 'left' ? Math.max(0, from - 1) : Math.min(v.length, to + 1); el.setSelectionRange(p, p); } return; }
    fresh = false;
    const at = k == 'del' && from == to ? Math.max(0, from - 1) : from, put = k == 'del' || k == 'clear' ? '' : k;
    el.value = k == 'clear' ? '' : v.slice(0, at) + put + v.slice(to);
    if (el.selectionStart != null) { const p = k == 'clear' ? 0 : at + put.length; el.setSelectionRange(p, p); }
    target.el.dispatchEvent(new Event('input', { bubbles: true }));
    if (!target.el.isConnected) target.el = $('#' + target.el.id) || target.el;
    told();
    if (shift) { shift = false; drawKb(); }
  });
  const field = e => e?.tagName == 'INPUT' && e.type != 'range';
  addEventListener('keydown', e => {
    if (!kb.hidden && e.key == 'Escape') { e.preventDefault(); e.stopPropagation(); return shut(); }
    if (!kb.hidden && ([...e.key].length == 1 || e.key == 'Backspace') && !e.ctrlKey) { // a real keyboard: this one makes room for it
      const w = target, all = fresh;
      shut();
      if (all) w.el.select();
      if (w.web) { e.preventDefault(); e.stopPropagation(); send(e.key == 'Backspace' ? { op: 'key', web: true, s: w.s, name: e.key } : { op: 'text', web: true, s: w.s, text: e.key }); }
      return; // a field of ours has the highlight again, so the key goes there by itself
    }
    if (e.key == 'Enter' && e.isTrusted && pad() && field(document.activeElement)) { e.preventDefault(); e.stopPropagation(); openKb({ el: document.activeElement }, low(document.activeElement)); }
    if (e.key == 'Enter' && field(document.activeElement) && document.activeElement.id == 'newsite') { act.site(); draw(); }
  }, true);
  // By itself when a text field is pressed, with the pointer or a controller. A real keyboard sends it away with the first key.
  const pad = () => { const g = c.game(); return !!g.panel && (g.labels?.select || 'A').length < 2; };
  let mode = localStorage.carkb || 'on';
  act.kbd = v => { localStorage.carkb = mode = v; };
  const may = () => c.inCar && mode != 'off' && (mode == 'on' || pad());
  const low = e => { const r = e.getBoundingClientRect(), d = (e.closest('.dsp') || document.body).getBoundingClientRect(); return (r.top + r.bottom) / 2 > d.top + d.height * .5; };
  /** What a website said of its text field, now and before: `hits` counts the presses on one. */
  const ask = (a, now, was) => {
    const s = c.slotOf(a), up = !kb.hidden && target.web && target.s == s;
    if (up && was?.typing && !now.typing) return shut();
    const hit = now.hits && (now.hits != was?.hits || now.url != was?.url), came = pad() && !was?.typing;
    if (now.typing && kb.hidden && may() && (hit || came)) openKb({ web: true, s }, c.screens[s].low);
  };
  /** The button for it, at the top of an app. */
  act.keys = a => {
    const s = c.slotOf(a);
    if (s == null) return;
    if (!kb.hidden) return shut();
    c.toWeb('type', a);
    openKb({ web: true, s }, c.screens[s].low);
  };
  document.addEventListener('click', e => { if (e.isTrusted && e.detail && kb.hidden && may() && field(e.target)) openKb({ el: e.target }, low(e.target)); });
  let typing = false;
  setInterval(() => { const now = field(document.activeElement) || c.typing() || !kb.hidden; if (now != typing) send({ op: 'typing', on: typing = now }); }, 150);

  // --- hold an app of your own to change its icon ---
  const box = document.createElement('div');
  box.id = 'pick'; box.hidden = true;
  $('#s').append(box);
  const ICONS = ['', 'globe', 'video', 'note', 'mic', 'book', 'news', 'chat', 'mail', 'shop', 'map', 'cam', 'game', 'star', 'heart', 'sun'];
  let mine = null, timer = 0, eaten = false;
  const drawPick = () => {
    const w = mine, f = document.activeElement?.dataset?.k;
    box.innerHTML = `<div class="g"><div class="bar">${c.icon(w.id)}<h2>${esc(w.name)}</h2><button class="pill" data-k="pd" data-p="done" aria-pressed="true">Done</button></div><div class="ic2">${ICONS.map(i => `<button data-k="pi${i}" data-p="i:${i}" aria-pressed="${(w.icon || '') == i}" aria-label="${i || 'First letter'}">${i ? I(i) : '<b>A</b>'}</button>`).join('')}</div><div class="ic2">${C2.map((h, i) => `<button data-k="ph${i}" data-p="h:${i}" style="background:${h}" aria-pressed="${w.hue == i}" aria-label="Colour ${i + 1}"></button>`).join('')}</div></div>`;
    (box.querySelector(`[data-k="${f}"]`) || box.querySelector('[data-k=pd]')).focus();
  };
  const pick = id => { mine = c.own.find(w => w.id == id); if (!mine) return; eaten = true; box.hidden = false; drawPick(); };
  const done = () => { box.hidden = true; mine = null; c.keepWebs(); draw(); $('#view button')?.focus(); };
  box.addEventListener('click', e => {
    const p = e.target.closest('[data-p]')?.dataset.p;
    if (!p) return;
    e.stopPropagation();
    if (p == 'done') return done();
    if (p[0] == 'i') mine.icon = p.slice(2); else mine.hue = +p.slice(2);
    c.keepWebs(); drawPick();
  });
  const held = e => { const k = e?.closest?.('.app')?.dataset.k; clearTimeout(timer); eaten = false; if (k?.startsWith('a-web.c')) timer = setTimeout(() => pick(k.slice(2)), 550); };
  document.addEventListener('pointerdown', e => held(e.target));
  for (const t of ['pointerup', 'pointercancel']) document.addEventListener(t, () => clearTimeout(timer));
  document.addEventListener('contextmenu', e => { const k = e.target.closest('.app')?.dataset.k; if (k?.startsWith('a-web.c')) { e.preventDefault(); pick(k.slice(2)); eaten = false; } });
  addEventListener('click', e => { if (eaten && !box.contains(e.target)) { e.stopPropagation(); e.preventDefault(); } eaten = false; }, true);
  addEventListener('keydown', e => { if (e.key == 'F17' && !e.repeat) { e.preventDefault(); held(document.activeElement); } if (e.key == 'Escape' && !box.hidden) { e.preventDefault(); e.stopPropagation(); done(); } }, true);
  addEventListener('keyup', e => { if (e.key == 'F17') { clearTimeout(timer); setTimeout(() => { eaten = false; }); } }, true);

  const css = document.createElement('style');
  css.textContent = `
#off{position:absolute;inset:0;z-index:20;background:#000;display:grid;place-content:center;justify-items:center;gap:1.4em;font-size:1.6em}#off svg{font-size:5em;color:var(--good)}#off p{margin:0;font-size:1.5em}#off b{padding:.15em .6em;border-radius:.5em;background:var(--on);color:var(--onink)}
#off[hidden],#sb[hidden],#kb[hidden],#pick[hidden],[data-has][hidden],.tele[hidden]{display:none!important}
#sb{position:absolute;z-index:3;overflow:hidden;background:rgba(var(--deep,5,20,25),.94)}
.b-left #sb,.b-right #sb{top:0;bottom:0;width:calc(var(--bk)*9em)}.b-top #sb,.b-bottom #sb{left:0;right:0;height:calc(var(--bk)*6em)}
.b-left #sb{left:0}.b-right #sb{right:0}.b-top #sb{top:0}.b-bottom #sb{bottom:0}
#sb{display:grid;grid-template-columns:repeat(var(--cols,4),minmax(0,1fr));grid-auto-flow:dense;grid-auto-rows:max-content;align-content:space-evenly;gap:calc(var(--fit,1)*.7em) calc(var(--fit,1)*.3em);padding:calc(var(--fit,1)*.6em) calc(var(--fit,1)*.4em)}#sb.flat{display:flex;flex-wrap:wrap;align-items:center;align-content:space-evenly;justify-content:space-evenly;gap:calc(var(--fit,1)*.3em) calc(var(--fit,1)*1em)}#sb>*{font-size:calc(var(--fit,1)*var(--z,1)*1em)}
.w{position:relative;grid-column:span var(--n,4);display:grid;grid-template-columns:minmax(0,1fr);align-content:center;justify-items:center;gap:.35em;min-width:0;text-align:center;border-radius:1em}
.w[hidden]{display:none}.nrm{display:none!important}.nr .nrm{display:block!important;color:var(--warn)!important}.cats .li>svg{font-size:1.6em;opacity:.6}.cats .li{text-align:left}.ci{width:3.2em;height:3.2em;border-radius:1em;background:rgba(var(--lift),.122);display:grid;place-items:center;font-style:normal;flex:none}.ci svg{font-size:1.7em}
.w b{font-size:1.75em;font-weight:600;font-variant-numeric:tabular-nums;line-height:1.1}.w .big{font-size:4.2em}.w.half .big{font-size:2.6em}.w small{font-size:1.15em;color:var(--dim)}.w.half b:not(.big){font-size:1.4em}
.w .ln{display:flex;align-items:center;justify-content:center;gap:.4em}.w .ln svg{font-size:1.9em;flex:none}.w.half .ln{flex-direction:column;gap:.15em}
.w input[type=range]{width:100%;margin:0}.w button{width:3.6em;height:3.6em;border-radius:50%;background:var(--on);color:var(--onink);display:grid;place-items:center}.w button svg{font-size:1.7em}
#sb.ed .w{cursor:grab;outline:.1em dashed rgba(var(--lift),.251);outline-offset:.2em;touch-action:none}#sb.ed .w input,#sb.ed .w button{pointer-events:none}
.flat .w{flex:none;min-width:4em}.rz{position:absolute;right:0;bottom:0;width:1.7em;height:1.7em;cursor:nwse-resize;touch-action:none}.rz::after{content:'';position:absolute;right:.25em;bottom:.25em;width:.6em;height:.6em;border:solid #fff;border-width:0 .2em .2em 0}.flat .w .dial{width:5.2em}.flat .w.half .dial{width:4.2em}.flat .w .big{font-size:2.7em}.flat .w input{width:10em;height:1.6em}.flat .w button{width:3em;height:3em}.flat .inds{gap:1em}
.held{opacity:.6;background:rgba(var(--lift),.149)}
.rg{position:relative;width:6em;aspect-ratio:1;color:var(--ring,var(--ink))}.rg>svg{position:absolute;inset:0;width:100%;height:100%;fill:none;stroke:currentColor;stroke-width:7;stroke-linecap:round;overflow:visible}.rg circle:not(.lv){opacity:.18}.rg i{position:absolute;inset:0;display:grid;place-items:center;line-height:0}.rg i svg{width:1em;height:1em;font-size:2.7em}.rg.low{color:var(--ring-low,#ff3b30);filter:drop-shadow(0 0 .28em var(--ring-low,#ff3b30)) drop-shadow(0 0 .8em var(--ring-low,#ff3b30))}
.gd{position:relative}.gd .sy{position:absolute;inset:0;display:grid;place-items:center}.dial.gd .nd path{stroke-width:7}.dial.gd .tr{stroke-width:6}.dial.gd .sy svg{width:1em;height:1em;font-size:3.7em}.dial.gd .sy path{stroke:currentColor}.mt{width:100%;height:.5em;border-radius:1em;background:rgba(var(--lift),.180);overflow:hidden}.mt i{display:block;height:100%;width:0;background:var(--on);border-radius:1em}.mt i.low{background:var(--bad)}
.inds{display:flex;justify-content:space-around;width:100%}.ind{color:rgba(var(--lift),.188);font-style:normal;line-height:0}.ind svg{font-size:2.6em}.ind.on{color:var(--good);animation:blink .8s steps(1) infinite}
@keyframes blink{50%{color:rgba(var(--lift),.188)}}
.rw{gap:.5em}.rw>div{min-width:5.5em}.rw .pill{padding:0 .8em;min-width:0}.rw.dim>div b{opacity:.5}.grip{cursor:grab;touch-action:none;font-style:normal;padding:.6em;margin:-.6em 0}.grip svg{font-size:1.8em;stroke-width:3}.ib{width:2.6em;height:2.6em;border-radius:50%;display:grid;place-items:center;background:rgba(var(--lift),.122)}.ib svg{font-size:1.4em}
.tele{flex:1;min-height:0;overflow:auto;display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:.8em;align-content:start}.tl:not(#tl){padding:1em 1.1em;display:grid;gap:.4em;align-content:start}.tl>b{font-size:1.6em;font-weight:600}.tl small{font-size:1.1em;color:var(--dim)}
.sy{display:inline-block;position:relative;line-height:0;font-style:normal}.sy svg{font-size:2em}.sy u{text-decoration:none}.w .sy svg{font-size:2.5em}
[data-c=green]{color:var(--good)}[data-c=blue]{color:var(--info)}[data-c=red]{color:var(--bad)}[data-c=amber]{color:var(--warn)}
.lamp{color:rgba(var(--lift),.349)}.lamp[data-c=green]{color:var(--good)}.lamp[data-c=blue]{color:var(--info)}.lamp .hi,.lamp[data-c=blue] .lo{display:none}.lamp[data-c=blue] .hi{display:inline}.lamp em{position:absolute;right:-.45em;top:-.1em;font:700 1em/1 inherit;font-family:inherit;font-style:normal}.lamp:not(.wp) em{color:#fff;text-shadow:0 0 .35em #fff,0 0 .9em rgba(255,255,255,.7)}.lamp em[hidden]{display:none}.w .lamp svg{font-size:3.3em}
.dial{width:100%;max-width:calc(100% - .2em);aspect-ratio:1}.dial svg{display:block;width:100%;height:100%;overflow:visible}.dial .fc{fill:var(--fc,#04181dcc);stroke:var(--rim,rgba(var(--lift),.149));stroke-width:1}.dial path{stroke:var(--tk,rgba(var(--lift),.851));fill:none;stroke-linecap:round}.dial .tr{stroke:rgba(var(--lift),.200);stroke-width:3;stroke-linecap:butt}.dial .tl{stroke-linecap:butt}.dial .rd,.dial .tr.rd{stroke:var(--rdc,var(--bad))}.dial text{fill:var(--tk,rgba(var(--lift),.851));font-size:7.5px;font-weight:600;text-anchor:middle}.dial .v{font-size:var(--vs,17px);fill:var(--vc,var(--ink));font-variant-numeric:tabular-nums}.dial .v.n4{font-size:calc(var(--vs,17px)*.765)}.dial .un{font-size:8px;fill:var(--vc,rgba(var(--lift),.702))}.dial .nd{transform-origin:50px 50px}.dial .nd path{stroke:var(--nc,var(--bad));stroke-width:2.6}.dial .nd .fl{fill:var(--nc,var(--bad));stroke:none}.dial .hb{fill:var(--hub,#fff)}
.ti{display:flex;align-items:center;gap:.7em;min-height:2.6em}.ti b{white-space:nowrap;font-size:1.5em;font-weight:600}.chip{justify-self:start;height:2.4em;padding:0 1em;border-radius:1.2em;background:var(--on);color:var(--onink);font-weight:600}
.hv{display:grid;justify-items:center;gap:.5em}.hv .dial{width:min(100%,14em)}.hv{width:100%}.hv .rv{width:100%;display:grid;gap:.4em}.hv .rv b{font-size:2em}.mid{display:grid;justify-items:center;gap:1em}.mid>b{font-size:1.5em}
.hero2{grid-column:1/-1;grid-template-columns:minmax(0,1.4fr) minmax(0,1fr) minmax(0,1.4fr);gap:1.8em!important;align-items:center!important}.sp{display:flex;align-items:baseline;gap:.5em}.sp b{font-size:5em;font-weight:600;line-height:1;font-variant-numeric:tabular-nums;min-width:1.8em;text-align:right}.gr{display:grid;justify-items:center}.gr b{font-size:3em;line-height:1}.hero2 .inds{max-width:9em}.nm{font-size:1.3em;color:var(--dim);margin-left:.2em;flex:1 1 0;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.bar h2:has(+.nm:not([hidden])){flex:none!important}.parts .tele{grid-template-columns:repeat(auto-fill,minmax(8.6em,1fr))}.parts .hero2 .rv b{white-space:nowrap}.parts .hero2{container-type:inline-size}@container (max-width:32em){.parts .hero2 .rv b{font-size:1.4em}.parts .hero2 .sp b{font-size:4em}}:is(.tall,.split) .tele{gap:.6em}:is(.tall,.split) .tl:not(#tl,.hero2){padding:.7em 1em;gap:.3em}
#addr{flex:1;min-width:0;width:auto}
#kb{position:absolute;z-index:6;left:0;right:0;bottom:0;padding:.8em;display:grid;gap:.45em;background:rgba(var(--deep,4,22,27),.96)}#kb>div{display:flex;justify-content:center;gap:.45em}#kb button{min-width:4.4em;height:3em;border-radius:.8em;background:rgba(var(--lift),.122);font-size:1.15em;font-weight:500;display:grid;place-items:center}#kb .wd{min-width:5em}#kb .sp{min-width:12em}#kb :is([data-c='.'],[data-c=left],[data-c=right]){min-width:3.4em}#kb .go,#kb [aria-pressed=true]{background:var(--on);color:var(--onink)}#kb.up{bottom:auto;top:0}#kb .hide{position:absolute;right:.5em;top:.4em;min-width:0;width:2.4em;height:2.4em;border-radius:50%}#kb .hide svg{font-size:1.2em}#kb .shown{margin-right:3em;justify-content:flex-start!important;font-size:1.4em;min-height:1.3em;overflow:hidden;white-space:nowrap}#kb .shown[hidden]{display:none}
#pick{position:absolute;inset:0;z-index:7;display:grid;place-items:center;background:#0009}#pick>.g{padding:1.6em;display:grid;gap:1.2em;background:rgba(var(--deep,8,34,41),.97)}.ic2{display:grid;grid-template-columns:repeat(8,4em);gap:.8em}.ic2 button{width:4em;height:4em;border-radius:1em;background:rgba(var(--lift),.122);display:grid;place-items:center}.ic2 svg{font-size:2em}.ic2 b{font-size:1.8em}.ic2 [aria-pressed=true]{outline:.25em solid #fff;outline-offset:.15em}
#pick .bar .ic{width:3.4em;height:3.4em}:is(#s,#s2).pad #kb :focus,#s.pad #pick :focus{border-radius:.8em;background:var(--on);color:var(--onink)}
`;
  for (const x of ['left', 'right', 'top', 'bottom']) { // the page moves over for it
    const by = `calc(var(--bk)*${x == 'left' || x == 'right' ? 9 : 6}em`;
    css.textContent += `#s.b-${x}{padding-${x}:${by} + 1em)}#s#s.full.vid.b-${x}{padding-${x}:${by})}`;
  }
  document.head.append(css);
  // --- turned off: black, with a word on how to turn it on. The game shows it for a moment when asked ---
  const dark = document.createElement('div');
  dark.id = 'off'; dark.hidden = true;
  $('#s').append(dark);
  P.power = 'M12 4v8M7 7a7 7 0 1 0 10 0';
  const off = (on, k) => {
    if (dark.hidden == on) dark.hidden = !on;
    const h = `${I('power')}<p>Hold <b>${esc(k || 'the screen button')}</b> to turn the screen on</p>`;
    if (on && dark.dataset.h != h) { dark.dataset.h = h; dark.innerHTML = h; }
  };
  /** A small picture of a dial, for the list of skins. */
  const sample = (dials, k = 'speed') => { const l = { ...LOOKS, ...dials?.[k] }, d = document.createElement('div'); d.className = 'dial'; d.innerHTML = face({ max: l.max?.mph || TOP.mph, step: l.step || 20 }, l); aim(d, .45, l); d.querySelector('.v').textContent = 72; d.querySelector('.un').textContent = 'mph'; return d.outerHTML; };
  /** The field of ours that the keyboard writes in, and whether it writes in an app. */
  const writes = () => !kb.hidden && target?.el || null, typesIn = a => !kb.hidden && !!target?.web && target.s == c.slotOf(a);
  return { add: (k, v) => { W[k] = v; if (!row(k)) bar.rows.push([k, 0, 0, 0, 1]); },
    /** For a text field in an app: `el` is one of ours that stands for it, `down`: it is in the lower half. */
    write: (el, down) => { if (kb.hidden && may()) openKb({ el }, down); },
    edits: writes, typesIn, wiper, sample, W, dial, arrows, lamp, sym, meter, gauge, ring, off, room, heard, paint, drawn, ask, told, units, clock, bar: () => !sb.hidden };
};
