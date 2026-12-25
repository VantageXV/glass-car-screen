// The car's functions: a page that opens, locks, folds and switches things on the car, and the car status item for
// the dash cluster and the sidebar. The game says in `fn` what this car has and how it stands; what it leaves out isn't shown.
window.carFunctions = c => {
  const { $, P, I, esc, pill, views, act, send, toast } = c;
  Object.assign(P, {
    lock: 'M6 11h12v9H6zM8.500 11V8a3.500 3.500 0 0 1 7 0v3M12 14.500v2', unlock: 'M6 11h12v9H6zM8.500 11V7.500a3.500 3.500 0 0 1 6.800-1.200M12 14.500v2',
    ajar: 'M4 20V10l5-6h6v16zM4 11h11M15 8l6 3v9l-6-2', window: 'M4 19V11l6-7h10v15zM4 12h16M12 15.500l0 0M9 15.500h6', mirror: 'M4 7h11a4 4 0 0 1 4 4v1a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4zM17 15l3 4',
    bonnet: 'M3 17h18v-4l-6-2H8l-5 2zM8 11 19 4', boot: 'M3 17h18v-4l-5-2H9l-6 2zM16 11 5 4', roof: 'M3 17h18v-4l-3-1H4zM7 12c0-5 4-7 9-7', bulb: 'M9 17a6 6 0 1 1 6 0v2H9zM10 22h4',
    hazard: 'M12 4 3 20h18zM12 9.500 7.500 17.500h9z', siren: 'M7 19v-6a5 5 0 0 1 10 0v6zM4 19h16M12 4V3M5 7 4 6M19 7l1-1', enginef: P.engine || 'M7 9h3l2-2h4l2 3h2v7h-2l-2 2H9l-3-3H4M4 12v7M6 9v7M12 7V4M9 4h6',
  });
  const fn = () => c.game().fn || {};
  const list = v => Array.isArray(v) ? v : [];
  const has = v => v !== undefined && v !== null;
  const WHERE = ['Front left', 'Front right', 'Rear left', 'Rear right'];
  /** Whether a door, by its number, is open; null where the car has none. A door that came off can't be shut. */
  const door = i => { const v = list(fn().doors)[i]; return has(v) ? list(fn().gone)[i] ? 'gone' : v > .02 : null; };
  const glass = i => { const v = list(fn().windows)[i]; return has(v) ? !!v : null; };
  const many = (f, from, to) => Array.from({ length: to - from }, (_, i) => f(i + from)).filter(has);
  const does = (...cmd) => { if (send({ op: 'vehicle', cmd }) === false || !c.game().fn) toast('Get in a car to control it'); };

  // --- what there is to switch: name, what the game calls it, and its choices ---
  const YES = (a, b) => [[true, a], [false, b]];
  const ROWS = [
    ['Mirrors', 'mirrors', 'mirrors', [['auto', 'Automatic'], ['folded', 'Folded'], ['open', 'Open']], 'Automatic folds them with the lock'],
    ['Headlights', 'lights', 'lights', [['auto', 'Automatic'], ['off', 'Off'], ['low', 'Low'], ['high', 'High']]],
    ['Wipers', 'wipers', 'wipers', [['auto', 'Automatic'], ['off', 'Off'], ['on', 'On']], 'Automatic wipes when it rains'],
    ['Indicators', 'ind', 'ind', [['off', 'Off'], ['left', 'Left'], ['right', 'Right'], ['hazard', 'Hazards']]],
    ['Roof', 'roof', 'roof', [['up', 'Up'], ['down', 'Down']]],
    ['Interior light', 'interior', 'interior', YES('On', 'Off')],
    ['Engine', 'engine', 'engine', YES('On', 'Off'), 'Off also turns this screen off'],
    ['Horn', 'horn', 'horn', [[true, 'Sound it']]],
    ['Siren', 'siren', 'siren', YES('On', 'Off')],
  ];
  let sure = 0;
  act.fset = v => { const [k, at] = v.split('='), r = ROWS.find(x => x[1] == k), o = r[3][+at][0];
    // The screen lives on the engine, so it can't switch it on again.
    if (k == 'engine' && !o && Date.now() - sure > 5000) { sure = Date.now(); return toast('This turns the screen off too. Press Off again to go on'); }
    sure = 0;
    if (k == 'horn') setTimeout(() => send({ op: 'vehicle', cmd: ['horn', false] }), 700);
    does(r[2], k == 'roof' ? o == 'down' : o); };
  act.fdoor = v => { const i = +v, d = door(i); if (d == 'gone') return toast('That door has come off'); does('door', i, !d); };
  act.fwin = v => does('window', +v, !glass(+v));
  act.fall = k => does(k, -1, !any(k));
  act.flock = () => does('lock', !fn().locked);

  // --- the car from above. Doors swing out, glass is bright while it is up ---
  const plan = lying => `<svg class="plan" viewBox="${lying ? '6 -178 312 156' : '22 6 156 312'}" aria-hidden="true"><g${lying ? ' transform="rotate(-90)"' : ''}>
<path class="bd" d="M62 26Q100 8 138 26 150 34 150 60V272Q150 304 134 310 100 320 66 310 50 304 50 272V60Q50 34 62 26z"/>
<path class="ln" d="M60 100Q100 82 140 100L133 126Q100 114 67 126zM66 246Q100 256 134 246L140 270Q100 282 60 270z"/>
<path class="ln rf" d="M68 134H132V238H68z"/>
<path class="pt" data-p="d4" d="M62 32Q100 16 138 32L142 90Q100 74 58 90z"/><path class="pt" data-p="d5" d="M60 280Q100 290 140 280L132 304Q100 313 68 304z"/>
${[[0, 1, 118], [1, 0, 118], [2, 1, 184], [3, 0, 184]].map(([i, left, y]) => {
    const x = left ? 50 : 150, k = left ? -1 : 1, g = left ? 60 : 140;
    return `<path class="dr shut" data-p="d${i}" d="M${x} ${y}v58"/><path class="dr open" data-p="d${i}" d="M${x} ${y}l${k * 26} 48"/><path class="gl" data-p="w${i}" d="M${g} ${y + 6}v46"/>`;
  }).join('')}
<path class="mr" data-p="m0" d="M50 112 34 104"/><path class="mr" data-p="m1" d="M150 112 166 104"/><path class="mr fo" data-p="m0" d="M46 112v18"/><path class="mr fo" data-p="m1" d="M154 112v18"/></g></svg>`;
  const paintPlan = e => {
    for (const p of e.querySelectorAll('[data-p]')) {
      const [k, i] = p.dataset.p, v = k == 'd' ? door(+i) : k == 'w' ? glass(+i) : fn().mirrorsFolded;
      const t = !has(v) ? 'no' : v == 'gone' ? 'gone' : v ? 'on' : 'off';
      if (p.dataset.on != t) p.dataset.on = t;
    }
  };

  // --- the page: what opens, around the car, and what switches ---
  let tab = 'open';
  act.ftab = v => { tab = v; };
  const btn = (a, n, i, t) => `<button class="fb" data-k="${a}:${n}" data-a="${a}:${n}" data-f="${a}:${n}" aria-label="${t}">${I(i)}<b></b></button>`;
  const place = i => {
    const d = door(i), w = glass(i);
    return has(d) || has(w) ? `<div class="fp p${i}"><small>${WHERE[i]}</small><span>${has(d) ? btn('fdoor', i, 'ajar', WHERE[i] + ' door') : ''}${has(w) ? btn('fwin', i, 'window', WHERE[i] + ' window') : ''}</span></div>` : '';
  };
  const extra = () => many(i => has(glass(i)) ? i : null, 4, 12).map(i => `<div class="fp"><small>Window ${i + 1}</small><span>${btn('fwin', i, 'window', `Window ${i + 1}`)}</span></div>`).join('');
  const all = (k, f, n, i) => many(f, 0, 12).length > 1 ? `<button class="pill" data-k="fall:${k}" data-a="fall:${k}" data-f="fall:${k}">${I(i)}<b data-n="${n}"></b></button>` : '';
  /** What this car has: the page is made anew only when that changes. */
  const shape = () => { const f = fn(); return JSON.stringify([!!c.game().fn, tab == 'open' ? '' : c.extra(), ROWS.map(r => has(f[r[1]])), list(f.doors).map(has), list(f.windows).map(has)]); };
  let made = '';
  views.fn = () => {
    made = shape();
    if (!c.game().fn) return '<div class="bar"><h2>Car controls</h2></div><div class="g"><p class="empty">Get in a car to control its doors, windows, mirrors and lights.</p></div>';
    const f = fn(), body = many(door, 0, 6).length + many(glass, 0, 12).length;
    const head = `<div class="bar"><h2>Car controls</h2>${pill('Doors', 'ftab:open', tab == 'open')}${pill('Switches', 'ftab:switch', tab != 'open')}<button class="pill ico" data-k="fst" data-a="go:set-status" aria-label="Status icons">${I('gear')}</button>${c.mover('fn')}</div>`;
    if (tab == 'open') return head + `<div class="fns g fc">${body ? `<div class="car">${place(1)}${place(3)}${has(door(4)) ? `<div class="fp bn"><small>Bonnet</small>${btn('fdoor', 4, 'bonnet', 'Bonnet')}</div>` : ''}${plan(true)}${has(door(5)) ? `<div class="fp bt"><small>Boot</small>${btn('fdoor', 5, 'boot', 'Boot')}</div>` : ''}${place(0)}${place(2)}</div>` : '<p class="empty">This car has no doors to open.</p>'}<div class="ft">${has(f.locked) ? `<button class="pill" data-k="flock" data-a="flock" data-f="flock:0">${I('lock')}<b></b></button>` : ''}${all('door', door, 'doors', 'ajar')}${all('window', glass, 'windows', 'window')}${extra()}</div></div>`;
    return head + `<div class="fns g scr fl">${ROWS.filter(r => has(f[r[1]])).map(([t, k, , o, d]) => `<div class="fr"><div><b>${t}</b>${d ? `<small>${d}</small>` : ''}</div>${o.map(([, n], i) => `<button class="pill" data-k="fset:${k}=${i}" data-a="fset:${k}=${i}" data-f="fset:${k}=${i}" aria-pressed="false">${n}</button>`).join('')}</div>`).join('') || (c.extra() ? '' : '<p class="empty">This car has nothing to switch here.</p>')}${c.extra()}</div>`;
  };
  const words = { fdoor: v => v == 'gone' ? 'Off' : v ? 'Open' : 'Shut', fwin: v => v ? 'Open' : 'Shut', flock: v => v ? 'Locked' : 'Unlocked', fall: (v, n) => (v ? 'Shut all ' : 'Open all ') + n };
  /** Whether one of the doors or the windows is open: the button then shuts them all. */
  const any = k => many(k == 'door' ? door : glass, 0, 12).some(v => v && v != 'gone');
  const paint = () => {
    for (const e of document.querySelectorAll('.fns [data-f]')) {
      const [a, v] = e.dataset.f.split(':');
      let on;
      if (a == 'fset') { const [k, i] = v.split('='); on = ROWS.find(r => r[1] == k)[3][+i][0] === fn()[k]; }
      else {
        const now = a == 'fdoor' ? door(+v) : a == 'fwin' ? glass(+v) : a == 'flock' ? fn().locked : any(v), s = e.querySelector('b'), t = words[a](now, s.dataset.n);
        on = !!now;
        if (s.textContent != t) s.textContent = t;
      }
      if (e.getAttribute('aria-pressed') != String(on)) e.setAttribute('aria-pressed', on);
    }
    for (const p of document.querySelectorAll('.fns .plan')) paintPlan(p);
  };
  /** After each word from the game, and after the page is drawn. True if the page has to be made anew. */
  const heard = () => { if (!c.shown().includes('fn')) return false; if (shape() != made) return true; paint(); return false; };

  // --- the status: a row of symbols, for the cluster and the sidebar ---
  const open = (f, from, to) => many(f, from, to).filter(Boolean).length;
  /** Name, symbol, whether the car has it, whether it says something now, its words and its colour. */
  const SIGN = {
    lock: ['Locks', () => fn().locked ? 'lock' : 'unlock', () => has(fn().locked), () => fn().locked, () => fn().locked ? 'Locked' : 'Unlocked', 'green'],
    doors: ['Doors', () => 'ajar', () => many(door, 0, 4).length, () => open(door, 0, 4), () => { const n = open(door, 0, 4); return n ? n + (n > 1 ? ' doors open' : ' door open') : 'Doors shut'; }, 'red'],
    bonnet: ['Bonnet', () => 'bonnet', () => has(door(4)), () => door(4), () => door(4) ? 'Bonnet open' : 'Bonnet shut', 'red'],
    boot: ['Boot', () => 'boot', () => has(door(5)), () => door(5), () => door(5) ? 'Boot open' : 'Boot shut', 'red'],
    windows: ['Windows', () => 'window', () => many(glass, 0, 12).length, () => open(glass, 0, 12), () => { const n = open(glass, 0, 12); return n ? n + (n > 1 ? ' windows open' : ' window open') : 'Windows up'; }, 'amber'],
    mirrors: ['Mirrors', () => 'mirror', () => has(fn().mirrorsFolded), () => fn().mirrorsFolded, () => fn().mirrorsFolded ? 'Mirrors folded' : 'Mirrors out', 'amber'],
    roof: ['Roof', () => 'roof', () => has(fn().roof), () => fn().roof != 'up', () => ({ up: 'Roof up', down: 'Roof down', moving: 'Roof moving' })[fn().roof], 'blue'],
    hazard: ['Hazards', () => 'hazard', () => has(fn().ind), () => fn().ind == 'hazard', () => fn().ind == 'hazard' ? 'Hazards on' : 'Hazards off', 'red'],
    wipers: ['Wipers', () => 'wiper', () => has(fn().wipers) || has(fn().wiping), () => fn().wiping ?? fn().wipers == 'on', () => (fn().wiping ?? fn().wipers == 'on') ? 'Wipers on' : 'Wipers off', 'green'],
    interior: ['Interior light', () => 'bulb', () => has(fn().interior), () => fn().interior, () => fn().interior ? 'Cabin light on' : 'Cabin light off', 'amber'],
    siren: ['Siren', () => 'siren', () => has(fn().siren), () => fn().siren, () => fn().siren ? 'Siren on' : 'Siren off', 'blue'],
    engine: ['Engine', () => 'enginef', () => has(fn().engine), () => !fn().engine, () => fn().engine ? 'Engine on' : 'Engine off', 'amber'],
  };
  const set = { off: [], quiet: true, ...carRead('carstatus', {}) };
  const keep = () => { localStorage.carstatus = JSON.stringify(set); };
  act.fsg = k => { set.off = set.off.includes(k) ? set.off.filter(x => x != k) : [...set.off, k]; keep(); };
  act.fsq = v => { set.quiet = v == '1'; keep(); };
  views['set-status'] = () => `<div class="bar"><h2>Car status</h2>${pill('Done', 'go:settings', 1)}</div><div class="g scr"><div class="li"><div><b>Show</b><small>Used by Car status on the cluster and the sidebar</small></div>${pill('Only what is on', 'fsq:1', set.quiet)}${pill('Everything', 'fsq:0', !set.quiet)}</div>${
    Object.entries(SIGN).map(([k, [n, i]]) => `<div class="li"><i class="ci">${I(i())}</i><div><b>${n}</b></div>${pill(set.off.includes(k) ? 'Off' : 'On', 'fsg:' + k, !set.off.includes(k))}</div>`).join('')}</div>`;
  const LOOKS = ['Icons', 'Text', 'Car'];
  const html = look => look == 2 ? `<div class="cst car">${plan()}</div>` : `<div class="cst${look ? ' tx' : ''}" data-look="${look}"></div>`;
  const status = e => {
    e = e.matches('.cst') ? e : e.querySelector('.cst');
    if (!e) return;
    if (e.classList.contains('car')) return paintPlan(e);
    const text = e.dataset.look == 1, on = Object.entries(SIGN).filter(([k, s]) => !set.off.includes(k) && s[2]() && (!set.quiet || s[3]()));
    const t = on.map(([k, [n, i, , is, say, tone]]) => `<span data-c="${is() ? tone : ''}" title="${n}">${I(i())}${text ? `<b>${esc(say() || '')}</b>` : ''}</span>`).join('') || (text ? `<span>${I('car')}<b>All closed</b></span>` : `<span class="ok">${I('car')}</span>`);
    if (e.dataset.now != t) { e.dataset.now = t; e.innerHTML = t; }
  };

  const css = document.createElement('style');
  css.textContent = `
#s:not(.tall){grid-template-rows:minmax(0,1fr)}#s:not(.tall) #dock{padding:.7em 0}#s:not(.tall) #dock button{height:auto;flex:0 1 4.2em;min-height:0}
.fns{flex:1;min-height:0}.fc{container-type:inline-size;display:flex;flex-direction:column;gap:.8em;padding:1em 1.2em;overflow:hidden auto}
.fc .car{flex:1 0 15em;min-height:0;display:grid;grid-template:auto minmax(0,1fr) auto/7em minmax(0,1fr) minmax(0,1fr) 7em;gap:.5em .4em;align-items:center;justify-items:center}.fc .plan{grid-area:2/2/3/4;width:100%;height:100%;min-height:0}
.p1{grid-area:1/1/2/3}.p3{grid-area:1/3/2/5}.p0{grid-area:3/1/4/3}.p2{grid-area:3/3/4/5}.fp.bn{grid-area:2/1}.fp.bt{grid-area:2/4}
.fp{display:grid;justify-items:center;gap:.3em}.fp small{font-size:1.1em;color:var(--dim)}.fp span{display:flex;gap:.5em}
.fb{height:3.2em;min-width:6.4em;padding:0 .9em;border-radius:1.6em;background:rgba(var(--lift),.149);display:inline-flex;align-items:center;justify-content:center;gap:.5em}.fb svg{font-size:1.7em}.fb b{font-size:1.1em;font-weight:600}.fb[aria-pressed=true],.ft [aria-pressed=true]{background:var(--on);color:var(--onink)}
@container (max-width:32em){.fc .fb{min-width:5.6em;padding:0 .5em;gap:.3em}.fc .fp span{gap:.3em}}.ft{display:flex;flex-wrap:wrap;justify-content:center;gap:.6em;flex:none}.ft svg{font-size:1.6em}.ft b{font-weight:600}
#s.tall .fc .car{flex:none;height:21em}
.fl{padding:.3em 1.4em}.fr{padding:.75em 0;display:flex;align-items:center;flex-wrap:wrap;gap:.5em}.fr+.fr{border-top:1px solid rgba(var(--lift),.141)}.fr>div{flex:1}.fr b{display:block;font-size:1.3em;font-weight:600}.fr small{font-size:1.05em;color:var(--dim)}
.plan{display:block}.plan path{fill:none;stroke:rgba(var(--lift),.400);stroke-width:3;stroke-linecap:round;stroke-linejoin:round}.plan .bd{fill:rgba(var(--lift),.078);stroke:rgba(var(--lift),.651)}.plan .ln{stroke:rgba(var(--lift),.251)}
.plan .pt{stroke:none}.plan .pt[data-on=on],.plan .pt[data-on=gone]{fill:#ff6a4dcc}.plan .dr{stroke-width:7}.plan .dr.shut{stroke:#fff}.plan .dr.open{stroke:var(--bad)}.plan .dr.shut:not([data-on=off]),.plan .dr.open:not([data-on=on]){display:none}
.plan .gl{stroke:#7fd4ff;stroke-width:5}.plan .gl[data-on=on]{stroke:var(--warn);stroke-dasharray:1 11}.plan .gl[data-on=no]{display:none}.plan .mr{stroke:#fff;stroke-width:6}.plan .mr[data-on=no]:not(.fo),.plan .mr.fo:not([data-on=on]),.plan .mr:not(.fo)[data-on=on]{display:none}.plan .mr.fo{stroke:var(--warn)}
.cst{display:flex;flex-wrap:wrap;justify-content:center;gap:.5em}.cst span{display:inline-flex;align-items:center;gap:.4em;color:rgba(var(--lift),.451);line-height:0}.cst svg.i{font-size:2.2em}.cst b{font-size:1.15em;line-height:1.2;font-weight:600;white-space:nowrap}
.cst span[data-c=green]{color:var(--good)}.cst span[data-c=blue]{color:var(--info)}.cst span[data-c=red]{color:var(--bad)}.cst span[data-c=amber]{color:var(--warn)}.cst.tx{flex-direction:column;flex-wrap:nowrap;align-items:flex-start}.cst.car .plan{width:6em;height:9.9em}`;
  document.head.append(css);
  return {
    /** The item in the sidebar, which goes with the rest there. */
    painted: () => { for (const e of document.querySelectorAll('#sb .cst')) status(e); },
    items: { status: ['Car status', LOOKS, html, status] }, heard, paint,
    entry: () => ({ 'set-status': ['Car status', 'ajar', 'Which symbols show for doors, windows, locks'] }),
  };
};
