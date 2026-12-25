// Maps: the game's roads, buildings, streets, shops and stations, where the car is, the waypoint, saved places, search, and the low
// fuel prompt. None of the map is part of this program: the game's side collects it while the game runs, `src/roads.rs`
// keeps the roads and buildings, and says what is in them. North is up unless the map is to turn with the car. Everything is drawn only
// when something moved, since it costs the game time.
window.carMaps = c => {
  const { $, P, S, I, esc, pill, views, act, draw, toast, send } = c;
  Object.assign(P, {
    minus: P.minus || 'M5 12h14', north: 'M12 3l5 17-5-4-5 4z', target: 'M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10zM12 3v4M12 17v4M3 12h4M17 12h4', flag: 'M6 21V4h12l-3 4 3 4H6', pin: 'M12 21s-7-6-7-11a7 7 0 0 1 14 0c0 5-7 11-7 11zM12 8a2 2 0 1 0 0 4 2 2 0 0 0 0-4z',
    edit: 'M4 20l1-5L16 4l4 4L9 19zM14 6l4 4', bin: 'M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13', go: 'M4 12 20 4l-6 16-3-7z',
    find: 'M10.500 4a6.500 6.500 0 1 0 0 13 6.500 6.500 0 0 0 0-13zM15.500 15.500 20 20', layers: 'M12 4 3 9l9 5 9-5zM3 14l9 5 9-5', food: 'M7 3v7a2 2 0 0 0 4 0V3M9 12v9M16 3c-2 2-2.500 5-2.500 9H16zM16 3v18', drink: 'M4 5h16l-8 8zM12 13v7M8 20h8M15 5l3-3',
    basket: 'M4 9h16l-2 11H6zM8 9l3-5M16 9l-3-5M10 13v3M14 13v3', arms: 'M3 7h18v4h-8.500l-1 3H8.500L7 20H3.500L5 13 3 11zM11.500 11v3', cash: 'M3 7h18v10H3zM12 9.500a2.500 2.500 0 1 0 0 5 2.500 2.500 0 0 0 0-5zM6 12h.01M18 12h.01', cut: 'M7 4l10 13M17 4 7 17M6 16a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM18 16a2 2 0 1 0 0 4 2 2 0 0 0 0-4z',
    gym: 'M8 12h8M6 7v10M18 7v10M3 10v4M21 10v4', many: 'M4 9h10l-1 9H5zM7 9V7.500a2 2 0 0 1 4 0V9M14 6h6l-1 8h-3M16 6V5a1.500 1.500 0 0 1 3 0v1', whole: 'M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5', turnl: 'M18 20v-6a5 5 0 0 0-5-5H5M9 4.500 4.500 9 9 13.500', turnr: 'M6 20v-6a5 5 0 0 1 5-5h8M15 4.500 19.500 9 15 13.500', ahead: 'M12 20V5M6 11l6-6 6 6', recent: 'M12 4a8 8 0 1 1-7.500 5M4 4v5h5M12 8v4l3 2',
  });
  const read = (k, or) => { try { return JSON.parse(localStorage[k]) ?? or; } catch { return or; } };
  const before2 = read('carmap', {});
  // (The first Maps turned with the car, had fewer steps of zoom, and gas stations were all that could be left out.)
  if (!before2.v) { delete before2.north; delete before2.zoom; if (before2.gas === false) before2.off = ['fuel']; delete before2.gas; }
  const set = { north: true, zoom: 2, off: [], streets: true, limit: true, names: true, group: true, houses: true, inside: true, style: 'night', warn: 15, chime: true, ...before2, v: 2 };
  delete set.follow; // (kept up to 0.32)
  const keep = () => { localStorage.carmap = JSON.stringify(set); };
  let places = read('carplaces', []).filter(p => p && Number.isFinite(p.x) && Number.isFinite(p.y));
  const keepPlaces = () => { localStorage.carplaces = JSON.stringify(places); };
  let recent = read('carrecent', []).filter(p => p && Number.isFinite(p.x) && Number.isFinite(p.y));

  // --- what is on the map besides the roads: for each layer its name, icon, colour, and from how close it shows (the
  // metres from the middle to the edge); then the game's kinds of places, by their names in the game ---
  const LAYERS = {
    fuel: ['Gas stations', 'fuel', '#1fa463', 1100], garage: ['Car services', 'wrench', '#4f7df0', 750], arms: ['Weapons', 'arms', '#d9483b', 750], food: ['Food', 'food', '#ec7f2d', 500], bar: ['Bars and clubs', 'drink', '#a457e8', 500],
    store: ['Convenience stores', 'basket', '#159a8c', 340], shop: ['Shops', 'bag', '#2f8fd8', 340], money: ['Banks and ATMs', 'cash', '#5c9e31', 500], care: ['Barbers and tattoos', 'cut', '#df5a9b', 340], fun: ['Gyms and activities', 'gym', '#c99412', 750],
  };
  const KINDS = {
    gasstation: ['fuel', 'Gas station'], carwash: ['garage', 'Car wash'], payandspray: ['garage', "Pay 'n' Spray"], convenience: ['store', 'Convenience store'], deli: ['food', 'Deli'], deliambient: ['food', 'Deli'], kiosk: ['store', 'Kiosk', 160], liquor: ['store', 'Liquor store'], bargainstore: ['store', 'Bargain store'],
    fastfood: ['food', 'Fast food'], fastfoodambient: ['food', 'Fast food'], drivethru: ['food', 'Drive-through'], fastfooddrivethru: ['food', 'Fast food drive-through'], foodtruck: ['food', 'Food truck', 230], deliicecream: ['food', 'Ice cream'], juicebarambient: ['food', 'Juice bar'],
    bar: ['bar', 'Bar'], barambient: ['bar', 'Bar'], barambientinterior: ['bar', 'Bar'], bartankard: ['bar', 'Bar'], bartankardambient: ['bar', 'Bar'], nightclub: ['bar', 'Nightclub', 750], stripclub: ['bar', 'Strip club', 750],
    clothing: ['shop', 'Clothes shop'], clothessports: ['shop', 'Sportswear'], clothesthrift: ['shop', 'Thrift shop'], clothesformal: ['shop', 'Formal wear'], shoe: ['shop', 'Shoe shop'], jewelry: ['shop', 'Jeweller'], jewelrypawn: ['shop', 'Pawn shop'], electronics: ['shop', 'Electronics'], electronicsambient: ['shop', 'Electronics'], electronicspawn: ['shop', 'Pawn shop'],
    souvenir: ['shop', 'Souvenirs', 230], souvenirambient: ['shop', 'Souvenirs', 230], pawn: ['shop', 'Pawn shop'], pawnweapon: ['arms', 'Pawn shop with weapons'], ammunation: ['arms', 'Gun shop'], ammunationstandard: ['arms', 'Gun shop'], ammunationhunting: ['arms', 'Hunting shop'], shootingrange: ['fun', 'Shooting range'],
    bank: ['money', 'Bank'], loan: ['money', 'Loans', 340], atms_interior: ['money', 'ATM', 160], barber: ['care', 'Barber'], tattoo: ['care', 'Tattoo shop'], gym: ['fun', 'Gym'],
  };

  // --- what the game says ---
  let me = null, way = [], stations = [], names = {}, shops = [], learnt = read('cargas', []);
  /** All places but the saved ones: `n` its name, `l` what it is, `c` its layer. */
  let spots = [], zones = [], owned = [], told = 0;
  const layerOf = k => LAYERS[k] || ['', 'pin', '#51606f', 0], markOf = p => p.ic || { n: p.c ? layerOf(p.c)[1] : p.i || 'pin' }, backOf = p => p.k || (p.c ? layerOf(p.c)[2] : 'rgba(var(--lift),.122)'), layerSign = k => c.sign(layerOf(k)[4] || { n: layerOf(k)[1] });
  /** The places of apps and mods: a layer for each of them. */
  let extra = [];
  const gather = () => {
    const near = (p, m) => q => q.l == p.l && Math.hypot(q.x - p.x, q.y - p.y) < m, out = [];
    for (const p of shops) if (!out.some(near(p, 12))) out.push(p);
    for (const [x, y] of [...stations, ...learnt.map(p => [p.x, p.y])]) { const p = { x, y, c: 'fuel', l: 'Gas station', n: 'Gas station', r: LAYERS.fuel[3] }; if (!out.some(near(p, 60))) out.push(p); }
    spots = [...out, ...extra];
  };
  gather();
  const placed = () => {
    const l = c.layers();
    for (const k of Object.keys(LAYERS)) if (k.startsWith('x-') && !l.some(g => g.key == k)) { delete LAYERS[k]; if (only == k) only = ''; }
    for (const g of l) LAYERS[g.key] = [g.name, g.icon?.n || 'pin', g.color, 1100, g.icon];
    extra = l.flatMap(g => g.places.map(p => ({ ...p, c: g.key })));
    owned = extra.filter(p => p.home); zones = c.areas(); told++;
    gather();
    if (pin?.g) { const p = extra.find(p => p.g == pin.g && p.id == pin.pid); if (p) pin = { ...pinned(p), s: pin.s }; }
  };
  const gas = () => spots.filter(p => p.c == 'fuel');
  const far = p => me ? Math.hypot(p.x - me.x, p.y - me.y) : null;
  /** A distance in the person's own unit. */
  const dist = m => {
    if (m == null) return '';
    if (c.units.dist == 'mi') return m < 160 ? Math.round(m * 3.28084 / 50) * 50 + ' ft' : (m / 1609.344).toFixed(m < 16093 ? 1 : 0) + ' mi';
    return m < 950 ? Math.round(m / 10) * 10 + ' m' : (m / 1000).toFixed(m < 1e4 ? 1 : 0) + ' km';
  };

  // --- the roads: regions of 512 m, 60 across and 80 up (src/roads.rs) ---
  const SIZE = 512, COLS = 60, WEST = -15360, SOUTH = -20480;
  const regions = new Map();
  let count = 0, there = 0, getting = false;
  const parse = v => {
    let at = 0;
    const u16 = () => { at += 2; return v.getUint16(at - 2, true); }, u32 = () => { at += 4; return v.getUint32(at - 4, true); };
    const n = u16(), many = u16(), x0 = WEST + n % COLS * SIZE, y0 = SOUTH + (n / COLS | 0) * SIZE;
    const r = { n, x: new Float32Array(many), y: new Float32Array(many), z: new Float32Array(many), kind: new Uint8Array(many), sort: new Uint8Array(many), name: new Uint32Array(many), paths: null, runs: null, lacks: [] };
    for (let i = 0; i < many; i++) { r.x[i] = x0 - 128 + u16() / 64; r.y[i] = y0 - 128 + u16() / 64; r.z[i] = v.getInt16(at, true) / 8; r.kind[i] = v.getUint8(at + 2); r.sort[i] = v.getUint8(at + 3); r.name[i] = v.getUint32(at + 4, true); at += 8; }
    r.links = Array.from({ length: u32() }, () => { const l = [u16(), u16(), u16(), v.getUint8(at), v.getUint8(at + 1)]; at += 2; return l; });
    return r;
  };
  /** Fetches the regions that are new, a few MB at a time. */
  const get = async () => {
    if (getting) return;
    getting = true;
    try {
      while (count < there) {
        const a = await fetch(`/roads/${count}?k=${window.CAR}`), b = await a.arrayBuffer(), v = new DataView(b);
        if (!a.ok || !b.byteLength) break;
        for (let at = 0; at < b.byteLength;) {
          const n = v.getUint32(at, true);
          try { const r = parse(new DataView(b, at + 4, n)); regions.set(r.n, r); } catch { /* one that is not whole is left out */ }
          at += 4 + n; count++;
        }
        for (const r of regions.values()) if (r.lacks.some(n => regions.has(n))) r.paths = null;
        shot.key = '';
        later();
      }
    } catch { /* the program has gone: it tells again when it is back */ }
    getting = false;
  };
  // --- the buildings: a tile of the game's own map at a time, first as boxes, then in their shapes (hle/src/carhouses.rs) ---
  const tiles = new Map();
  let homes = 0, homesThere = 0, homing = false, inside = 0;
  const parseHouses = v => {
    const n = v.getUint16(0, true), many = v.getUint16(2, true), t = { n: n >> 1, exact: n & 1, x: v.getFloat32(4, true), y: v.getFloat32(8, true), w: 0, h: 0, inside: 0, all: [], paths: null };
    let at = 12;
    for (let i = 0; i < many; i++) {
      const into = v.getUint8(at) & 1, lines = [];
      let big = 0;
      for (let l = v.getUint8(at + 1), k = (at += 2, 0); k < l; k++) {
        const p = new Float32Array(v.getUint8(at++) * 2);
        for (let j = 0; j < p.length; j++, at += 2) p[j] = v.getUint16(at, true) / 8;
        let area = 0;
        for (let j = 0, q = p.length - 2; j < p.length; q = j, j += 2) { area += p[q] * p[j + 1] - p[j] * p[q + 1]; t.w = Math.max(t.w, p[j]); t.h = Math.max(t.h, p[j + 1]); }
        big += area / 2; lines.push(p);
      }
      t.inside += into; t.all.push({ into, big, lines });
    }
    return t;
  };
  const getHouses = async () => {
    if (homing) return;
    homing = true;
    try {
      while (homes < homesThere) {
        const a = await fetch(`/houses/${homes}?k=${window.CAR}`), b = await a.arrayBuffer(), v = new DataView(b);
        if (!a.ok || !b.byteLength) break;
        for (let at = 0; at < b.byteLength;) {
          const n = v.getUint32(at, true);
          try { const t = parseHouses(new DataView(b, at + 4, n)); if (t.exact || !tiles.get(t.n)?.exact) tiles.set(t.n, t); } catch { /* one that is not whole is left out */ }
          at += 4 + n; homes++;
        }
        inside = [...tiles.values()].reduce((n, t) => n + t.inside, 0);
        shot.key = '';
        later();
      }
    } catch { /* as with the roads */ }
    homing = false;
  };
  /** A tile's buildings as shapes, in metres from its corner, north up: all large ones, the smaller ones, and both of those with an interior. */
  const housesOf = t => {
    if (t.paths) return t.paths;
    const p = [new Path2D(), new Path2D(), new Path2D(), new Path2D()];
    for (const { into, big, lines } of t.all) for (const l of lines) {
      const q = p[into * 2 + (big < 260)];
      for (let j = 0; j < l.length; j += 2) q[j ? 'lineTo' : 'moveTo'](l[j], -l[j + 1]);
      q.closePath();
    }
    return t.paths = p;
  };
  /** The buildings around a place, as `streets` below. Those with an interior stand out. */
  const houses = (g, x, y, reach, k, em, half) => {
    if (!set.houses || half > 2600) return;
    const seen = [...tiles.values()].filter(t => t.x < x + reach && t.x + t.w > x - reach && t.y < y + reach && t.y + t.h > y - reach).map(t => [housesOf(t), t]);
    // (From farther away only the large ones, and those with an interior.)
    const into = set.inside ? 'inside' : 'house', of = half > 1700 ? [[2, into], [3, into]] : [[0, 'house'], ...half > 750 ? [] : [[1, 'house']], [2, into], [3, into]];
    g.lineJoin = 'miter';
    for (const [i, name] of of) for (const [p, t] of seen) {
      g.save(); g.translate(t.x - x, y - t.y); g.fillStyle = tint[name]; g.fill(p[i]);
      if (half <= 230 || name == 'inside') { g.strokeStyle = tint[name + '-edge']; g.lineWidth = (name == 'inside' ? .13 : .08) * em / k; g.stroke(p[i]); }
      g.restore();
    }
    for (const p of owned) {
      if (Math.abs(p.x - x) > reach + 60 || Math.abs(p.y - y) > reach + 60) continue;
      const s = shapeOf(p);
      if (!s) continue;
      g.save(); g.translate(s.t.x - x, y - s.t.y); g.fillStyle = g.strokeStyle = p.k || tint.mine; g.globalAlpha = .8; g.fill(s.path); g.globalAlpha = 1; g.lineWidth = .18 * em / k; g.stroke(s.path); g.restore();
    }
  };
  /** The building that a place is in, or right beside: so a house that a mod says is the player's stands out as one. */
  const shapeOf = p => {
    if (p.shape && p.shape.of == homes) return p.shape.is;
    let best = null, least = 1e9;
    for (const t of tiles.values()) {
      const px = p.x - t.x, py = p.y - t.y;
      if (px < -15 || py < -15 || px > t.w + 15 || py > t.h + 15) continue;
      for (const { lines, big } of t.all) for (const l of lines) {
        let into = false, near = 1e9;
        for (let j = 0, q = l.length - 2; j < l.length; q = j, j += 2) {
          const [ax, ay, bx, by] = [l[q], l[q + 1], l[j], l[j + 1]], dx = bx - ax, dy = by - ay, u = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy || 1)));
          near = Math.min(near, Math.hypot(ax + u * dx - px, ay + u * dy - py));
          if (ay > py != by > py && px < dx * (py - ay) / (dy || 1e-9) + ax) into = !into;
        }
        // (Inside the smallest one counts most; else the nearest within a few steps.)
        const d = into ? -1e6 + Math.abs(big) : near;
        if (d < 12 && d < least) { least = d; best = { t, l }; }
      }
    }
    const is = best && { t: best.t, path: new Path2D() };
    if (is) { for (let j = 0; j < best.l.length; j += 2) is.path[j ? 'lineTo' : 'moveTo'](best.l[j], -best.l[j + 1]); is.path.closePath(); }
    p.shape = { of: homes, is };
    return is;
  };
  const MINOR = 0, WIDE = 1, DIRT = 2;
  /** The region's streets as shapes, in metres from its corner, north up. */
  const pathsOf = r => {
    if (r.paths) return r.paths;
    const x0 = WEST + r.n % COLS * SIZE, y0 = SOUTH + (r.n / COLS | 0) * SIZE, p = [new Path2D(), new Path2D(), new Path2D()];
    r.lacks = [];
    for (const [a, n, b, lanes] of r.links) {
      const o = n == r.n ? r : regions.get(n);
      if (!o) { if (!r.lacks.includes(n)) r.lacks.push(n); continue; }
      if (r.kind[a] & 1 || o.kind[b] & 1) continue; // on water
      const all = (lanes & 15) + (lanes >> 4), k = r.sort[a] == 5 && o.sort[b] == 5 ? DIRT : r.sort[a] == 0 && o.sort[b] == 0 || all > 2 ? WIDE : MINOR;
      p[k].moveTo(r.x[a] - x0, y0 - r.y[a]); p[k].lineTo(o.x[b] - x0, y0 - o.y[b]);
    }
    return r.paths = p;
  };
  /** The street point nearest to a place: its height is what the waypoint gets. */
  const height = (x, y) => {
    const r = regions.get(Math.floor((y - SOUTH) / SIZE) * COLS + Math.floor((x - WEST) / SIZE));
    let z = 0, d = 1e9;
    if (r) for (let i = 0; i < r.x.length; i++) { const e = (r.x[i] - x) ** 2 + (r.y[i] - y) ** 2; if (e < d) { d = e; z = r.z[i]; } }
    return z;
  };

  // --- drawing ---
  const cv = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }), g = cv.getContext('2d', { alpha: false });
  /** Metres from the middle to the nearer edge. */
  const ZOOM = [70, 110, 160, 230, 340, 500, 750, 1100, 1700, 2600, 5000, 11000];
  if (!(set.zoom in ZOOM)) set.zoom = 2;
  /** Whether the map sticks to the car; `look`: a pin is being placed; `only`: a layer that shows from any distance. */
  let at = null, follow = true, look = false, only = '', due = 0, drawn = 0, tint = null;
  const shown = () => cv.isConnected && cv.offsetParent;
  const NIGHT = { map: '#18222d', edge: '#101820', road: '#3a4a5b', wide: '#66798d', dirt: '#4b4639', way: '#4c9dff', 'way-edge': '#1c4f94', me: '#4c9dff', text: '#c3d0dc', halo: '#101820', house: '#293949', 'house-edge': '#394c5e', inside: '', 'inside-edge': '', mine: '#f2b33d' };
  const DAY = { map: '#eceae4', edge: '#cdcac2', road: '#ffffff', wide: '#ffd97d', dirt: '#dccfb2', way: '#2f7bf6', 'way-edge': '#1a55b8', me: '#2f7bf6', text: '#46505a', halo: '#ffffff', house: '#dbd7cd', 'house-edge': '#c9c4b8', inside: '', 'inside-edge': '', mine: '#e08a00' };
  const day = () => { const m = c.game().min; return set.style == 'day' || set.style == 'auto' && m >= 390 && m < 1170; };
  const colors = () => {
    const s = getComputedStyle(cv), d = day(), t = { day: d, font: s.fontFamily };
    for (const k in NIGHT) t[k] = s.getPropertyValue((d ? '--day-map' : '--map') + (k == 'map' ? '' : '-' + k)).trim() || (d ? DAY : NIGHT)[k];
    // (Buildings with an interior: the skin's own bright colour, if it has one, on the colour of the ground.)
    const on = rgb(s.getPropertyValue('--on').trim() || '#fff'), high = Math.max(...on) - Math.min(...on) > 70 ? on : d ? [16, 150, 132] : [56, 205, 184], low = rgb(t.map), mix = f => `rgb(${high.map((v, i) => Math.round(v * f + low[i] * (1 - f)))})`;
    t.inside ||= mix(.5); t['inside-edge'] ||= mix(.95);
    return tint = t;
  };
  const rgb = c => { const q = document.createElement('canvas').getContext('2d', { willReadFrequently: true }); q.fillStyle = c; q.fillRect(0, 0, 1, 1); return [...q.getImageData(0, 0, 1, 1).data.slice(0, 3)]; };
  /** Streets around a place, drawn with 1 unit for 1 m. `k`: pixels for a metre. */
  const streets = (g, x, y, reach, k, em) => {
    const t = tint, seen = [];
    for (let row = Math.floor((y - reach - SOUTH) / SIZE); row <= (y + reach - SOUTH) / SIZE; row++) for (let col = Math.floor((x - reach - WEST) / SIZE); col <= (x + reach - WEST) / SIZE; col++) {
      const r = col >= 0 && col < COLS && regions.get(row * COLS + col);
      if (r) seen.push([pathsOf(r), WEST + col * SIZE, SOUTH + row * SIZE]);
    }
    g.lineCap = g.lineJoin = 'round';
    const wide = (m, px) => Math.max(m, px * em / k);
    const LOOK = [[DIRT, t.dirt, wide(4, .07), 0], [MINOR, t.road, wide(8, k < .05 ? .06 : .16), .1], [WIDE, t.wide, wide(12, k < .05 ? .13 : .3), .14]];
    // First the edges of all, so that crossings are open.
    for (const edge of [true, false]) for (const [n, color, w, e] of LOOK) {
      if (edge && (!e || k < .12) || n == DIRT && k < .06) continue;
      g.strokeStyle = edge ? t.edge : color; g.lineWidth = edge ? w + 2 * e * em / k : w;
      for (const [p, px, py] of seen) { g.save(); g.translate(px - x, y - py); g.stroke(p[n]); g.restore(); }
    }
  };
  // From far away, or with buildings, there are too many to draw each time: then a larger picture of them is kept, and moved.
  const shot = { cv: document.createElement('canvas'), key: '', x: 0, y: 0 };
  /** An icon on its round sign, made once for each size. */
  const signs = new Map();
  const sign = (icon, size, back, ink = '#fff') => {
    const key = [icon, size | 0, back, ink].join();
    let s = signs.get(key);
    if (!s) {
      if (signs.size > 200) signs.clear();
      s = document.createElement('canvas'); s.width = s.height = Math.ceil(size * 2 + 4);
      const q = s.getContext('2d'), m = s.width / 2;
      q.fillStyle = back; q.strokeStyle = tint.day ? '#fff' : 'rgba(0,0,0,.45)'; q.lineWidth = Math.max(1, size * .13); q.beginPath(); q.arc(m, m, size - q.lineWidth / 2, 0, 7); q.fill(); q.stroke();
      q.translate(m, m); q.scale(size / 20, size / 20); q.translate(-12, -12); q.strokeStyle = ink; q.lineWidth = 2.1; q.lineCap = q.lineJoin = 'round'; q.stroke(new Path2D(P[icon] || P.star));
      signs.set(key, s);
    }
    return s;
  };
  /** A picture that an app or a mod brought, once it is there. */
  const pictures = new Map();
  const picture = src => { let i = pictures.get(src); if (!i) { if (pictures.size > 100) pictures.clear(); pictures.set(src, i = new Image()); i.onload = () => { i.ok = i.naturalWidth > 0; later(); }; i.src = src; } return i.ok ? i : null; };
  const symbolOf = (ic, x, y, size, back) => {
    if (!ic.src) return symbol(ic.n, x, y, size, back);
    const i = picture(ic.src);
    if (!i) return symbol('pin', x, y, size, back);
    const f = size * 2.3 / Math.max(i.naturalWidth, i.naturalHeight), w = i.naturalWidth * f, h = i.naturalHeight * f;
    g.imageSmoothingQuality = 'high'; g.drawImage(i, x - w / 2, y - h / 2, w, h);
  };
  const symbol = (icon, x, y, size, back, ink) => { const s = sign(icon, size, back, ink); g.drawImage(s, Math.round(x - s.width / 2), Math.round(y - s.height / 2)); };
  /** From places in the game to places on the picture, and back. */
  let view = null;
  const to = (x, y) => { const { k, cx, cy, cos, sin } = view, dx = (x - at.x) * k, dy = (at.y - y) * k; return [cx + dx * cos - dy * sin, cy + dx * sin + dy * cos]; };
  const from = (px, py) => { const { k, cx, cy, cos, sin } = view, dx = px - cx, dy = py - cy; return { x: at.x + (dx * cos + dy * sin) / k, y: at.y - (dy * cos - dx * sin) / k }; };

  // --- the streets' names: along each straight piece of a street that is long enough for it ---
  /** The number of a road's name. A crossing has the name of only one of its streets. */
  const nameOf = (r, a, o, b) => { const x = r.name[a], y = o.name[b]; return x == y || !y ? x : !x ? y : o.kind[b] & 2 && !(r.kind[a] & 2) ? x : r.kind[a] & 2 && !(o.kind[b] & 2) ? y : 0; };
  /** The region's straight pieces: the name's number, the middle, the way it goes, how long, and whether it is a main road. */
  const runsOf = r => {
    if (r.runs) return r.runs;
    const by = new Map(), out = [], next = (m, a) => m.get(a) || m.set(a, []).get(a);
    for (const [a, n, b, lanes] of r.links) {
      if (n != r.n || r.kind[a] & 1 || r.kind[b] & 1) continue;
      const name = nameOf(r, a, r, b);
      if (!name) continue;
      const m = by.get(name) || by.set(name, new Map()).get(name), l = { a, b, done: false, wide: r.sort[a] == 0 && r.sort[b] == 0 || (lanes & 15) + (lanes >> 4) > 2 };
      next(m, a).push(l); next(m, b).push(l);
    }
    const angle = (a, b) => Math.atan2(r.y[b] - r.y[a], r.x[b] - r.x[a]), off = (a, b) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));
    for (const [name, m] of by) for (const ls of m.values()) for (const first of ls) {
      if (first.done) continue;
      first.done = true;
      const points = [first.a, first.b], dir = angle(first.a, first.b);
      let wide = first.wide ? 1 : 0;
      for (const back of [false, true]) for (;;) {
        const end = back ? points[0] : points.at(-1), d = back ? dir + Math.PI : dir;
        const l = m.get(end).filter(l => !l.done).map(l => [l, l.a == end ? l.b : l.a]).map(([l, o]) => [l, o, off(angle(end, o), d)]).filter(x => x[2] < .3).sort((a, b) => a[2] - b[2])[0];
        if (!l) break;
        l[0].done = true; wide += l[0].wide ? 1 : 0;
        if (back) points.unshift(l[1]); else points.push(l[1]);
      }
      const [a, b] = [points[0], points.at(-1)], long = Math.hypot(r.x[b] - r.x[a], r.y[b] - r.y[a]);
      if (long > 20) out.push({ name, x: (r.x[a] + r.x[b]) / 2, y: (r.y[a] + r.y[b]) / 2, a: angle(a, b), long, wide: wide * 2 >= points.length - 1 });
    }
    return r.runs = out.sort((a, b) => b.wide - a.wide || b.long - a.long);
  };
  const widths = new Map();
  const widthOf = (t, font) => { const k = font + t; let w = widths.get(k); if (w == null) { if (widths.size > 2000) widths.clear(); g.font = font; w = g.measureText(t).width; widths.set(k, w); } return w; };
  const text = (t, x, y) => { g.lineJoin = 'round'; g.strokeStyle = tint.halo; g.strokeText(t, x, y); g.fillStyle = tint.text; g.fillText(t, x, y); };
  /** `taken`: circles on the picture that are not to be written over. */
  const streetNames = (reach, turn, em, taken) => {
    const half = ZOOM[set.zoom], font = `600 ${(1.02 * em).toFixed(1)}px ${tint.font}`, had = [];
    if (!set.streets || half > 1700) return;
    g.font = font; g.textAlign = 'center'; g.textBaseline = 'middle'; g.lineWidth = .32 * em;
    for (let row = Math.floor((at.y - reach - SOUTH) / SIZE); row <= (at.y + reach - SOUTH) / SIZE; row++) for (let col = Math.floor((at.x - reach - WEST) / SIZE); col <= (at.x + reach - WEST) / SIZE; col++) {
      const r = col >= 0 && col < COLS && regions.get(row * COLS + col);
      if (r) for (const run of runsOf(r)) if (run.long * view.k > 3 * em && names[run.name] && (run.wide || half <= 500)) had.push(run);
    }
    had.sort((a, b) => b.wide - a.wide || b.long - a.long);
    const put = [];
    for (const run of had) {
      const t = names[run.name], w = widthOf(t, font);
      if (w + em > run.long * view.k) continue;
      const [x, y] = to(run.x, run.y);
      if (x < -w || y < -w || x > view.w + w || y > view.h + w || put.some(p => Math.hypot(p.x - x, p.y - y) < (p.t == t ? 26 * em : (p.w + w) / 2 + em) && (p.t == t || near(p, x, y, w, em)))) continue;
      let a = -run.a + turn; a = Math.atan2(Math.sin(a), Math.cos(a)); if (a > Math.PI / 2 + .01) a -= Math.PI; else if (a <= -Math.PI / 2 + .01) a += Math.PI;
      const cos = Math.cos(a), sin = Math.sin(a);
      // (Along the name, whether something is in the way.)
      if (taken.some(([tx, ty, tr]) => { const dx = tx - x, dy = ty - y, u = Math.max(-w / 2, Math.min(w / 2, dx * cos + dy * sin)); return Math.hypot(dx - u * cos, dy - u * sin) < tr + .55 * em; })) continue;
      put.push({ t, x, y, w, cos, sin });
      if (put.length > 40) break;
    }
    for (const p of put) { g.save(); g.translate(p.x, p.y); g.transform(p.cos, p.sin, -p.sin, p.cos, 0, 0); text(p.t, 0, 0); g.restore(); }
    for (const p of put) for (let u = -p.w / 2; u <= p.w / 2; u += em) taken.push([p.x + u * p.cos, p.y + u * p.sin, .6 * em]);
  };
  /** Whether another name would be too near a written one, looked at as rows of circles. */
  const near = (p, x, y, w, em) => { for (let u = -p.w / 2; u <= p.w / 2; u += em) if (Math.hypot(p.x + u * p.cos - x, p.y + u * p.sin - y) < w / 2 + .6 * em) return true; return false; };

  // --- shops and the like: only from close by, and those next to each other as one sign with their number ---
  let marks = [];
  const join = (o, x, y, all) => { const n = o.all.length, m = all.length; o.x = (o.x * n + x * m) / (n + m); o.y = (o.y * n + y * m) / (n + m); o.all.push(...all); };
  const lay = (reach, em) => {
    const half = ZOOM[set.zoom], gap = 2.5 * em, out = [];
    for (const p of spots) {
      if (Math.abs(p.x - at.x) > reach || Math.abs(p.y - at.y) > reach || !(only ? p.c == only : !set.off.includes(p.c) && half <= p.r)) continue;
      const [x, y] = to(p.x, p.y), alone = (p.c == 'fuel' || p.big) && !only;
      const o = set.group && !alone && out.find(o => !o.alone && Math.hypot(o.x - x, o.y - y) < gap);
      if (o) join(o, x, y, [p]); else out.push({ x, y, alone, all: [p] });
    }
    // (A sign is in the middle of its places, and so may have come near another.)
    for (let i = 0; set.group && i < out.length; i++) for (let j = out.length - 1; j > i; j--) {
      const a = out[i], b = out[j];
      if (!a.alone && !b.alone && Math.hypot(a.x - b.x, a.y - b.y) < gap) { join(a, b.x, b.y, b.all); out.splice(j, 1); j = out.length; }
    }
    return out.filter(o => o.x > -gap && o.y > -gap && o.x < view.w + gap && o.y < view.h + gap);
  };
  const paint = () => {
    due = 0;
    if (!shown() || !me && !at) return;
    const s = devicePixelRatio || 1, w = Math.round(cv.clientWidth * s), h = Math.round(cv.clientHeight * s), em = parseFloat(getComputedStyle(cv).fontSize) * s;
    if (!w || !h) return;
    if (cv.width != w || cv.height != h) { cv.width = w; cv.height = h; shot.key = ''; }
    if (!tint || tint.day != day()) { colors(); signs.clear(); }
    drawn = performance.now();
    if (me && (follow || !at)) at = { x: me.x, y: me.y };
    if (follow) set.zoom = close();
    const turn = set.north || !me ? 0 : -me.h * Math.PI / 180, ahead = follow && !set.north;
    const k = Math.min(w, h) / 2 / ZOOM[set.zoom];
    view = { w, h, k, cx: w / 2, cy: h * (ahead ? .66 : .5), cos: Math.cos(turn), sin: Math.sin(turn) };
    g.setTransform(1, 0, 0, 1, 0, 0);
    g.fillStyle = tint.map; g.fillRect(0, 0, w, h);
    const reach = Math.hypot(Math.max(view.cx, w - view.cx), Math.max(view.cy, h - view.cy)) / k;
    g.translate(view.cx, view.cy); g.rotate(turn);
    if (reach < (!homes || !set.houses ? 1100 : turn ? 700 : 420)) { g.scale(k, k); houses(g, at.x, at.y, reach, k, em, ZOOM[set.zoom]); streets(g, at.x, at.y, reach, k, em); }
    else {
      const side = Math.ceil(reach * k * 2.5), key = [k, side, count, homes, told, tint.road, tint.inside, set.houses, set.inside].join();
      if (shot.key != key || Math.max(Math.abs(at.x - shot.x), Math.abs(at.y - shot.y)) > reach * .24) {
        Object.assign(shot, { key, x: at.x, y: at.y }); shot.cv.width = shot.cv.height = side;
        const q = shot.cv.getContext('2d'); q.translate(side / 2, side / 2); q.scale(k, k); houses(q, at.x, at.y, reach * 1.25, k, em, ZOOM[set.zoom]); streets(q, at.x, at.y, reach * 1.25, k, em);
      }
      // (Point for point while north is up, so that it stays sharp.)
      const sharp = (v, c) => turn ? v : Math.round(v + c) - c;
      g.drawImage(shot.cv, sharp((shot.x - at.x) * k - side / 2, view.cx), sharp((at.y - shot.y) * k - side / 2, view.cy));
    }
    g.setTransform(1, 0, 0, 1, 0, 0);
    for (const a of zones) { // areas and lines of apps and mods
      if (set.off.includes('zones')) break;
      g.beginPath();
      if (a.points) { for (const p of a.points) g.lineTo(...to(p[0], p[1])); if (!a.line) g.closePath(); } else g.arc(...to(a.x, a.y), a.r * k, 0, 7);
      g.lineJoin = g.lineCap = 'round'; g.setLineDash(a.dashed ? [.8 * em, .9 * em] : []); g.strokeStyle = g.fillStyle = a.k;
      if (!a.line) { g.globalAlpha = .18; g.fill(); }
      g.globalAlpha = .9; g.lineWidth = (a.line ? .42 : .2) * em; g.stroke(); g.globalAlpha = 1; g.setLineDash([]);
    }
    if (me?.way && way.length > 1) {
      g.beginPath(); for (const p of ahead_of(way)) g.lineTo(...to(p[0], p[1]));
      g.lineCap = g.lineJoin = 'round'; g.strokeStyle = tint['way-edge']; g.lineWidth = .86 * em; g.stroke(); g.strokeStyle = tint.way; g.lineWidth = .56 * em; g.stroke();
    }
    marks = lay(reach + 3 * em / k, em);
    const saved = places.map(p => [...to(p.x, p.y), p]).filter(([x, y]) => x > -em && y > -em && x < w + em && y < h + em), car = me && to(me.x, me.y);
    const taken = [...marks.map(m => [m.x, m.y, 1.2 * em]), ...saved.map(([x, y]) => [x, y, 1.3 * em]), ...car ? [[...car, 1.7 * em]] : [], ...covered];
    streetNames(reach, turn, em, taken);
    for (const { x, y, all } of marks) {
      const one = all.length == 1, same = all.every(p => p.c == all[0].c), size = (!one ? 1.2 : all[0].big ? 1.45 : ZOOM[set.zoom] > all[0].r * .7 && !only ? .85 : 1.08) * em;
      symbolOf(one ? markOf(all[0]) : same ? layerOf(all[0].c)[4] || { n: layerOf(all[0].c)[1] } : { n: 'many' }, x, y, size, one ? all[0].k || layerOf(all[0].c)[2] : same ? layerOf(all[0].c)[2] : '#51606f');
      if (all.length > 1) {
        const t = all.length > 99 ? '99+' : '' + all.length, font = `700 ${(.86 * em).toFixed(1)}px ${tint.font}`, half = Math.max(.62 * em, widthOf(t, font) / 2 + .3 * em), bx = x + .95 * em, by = y - .85 * em;
        g.fillStyle = tint.text; g.beginPath(); g.roundRect(bx - half, by - .62 * em, half * 2, 1.24 * em, .62 * em); g.fill();
        g.font = font; g.textAlign = 'center'; g.textBaseline = 'middle'; g.fillStyle = tint.halo; g.fillText(t, bx, by + .05 * em);
      }
    }
    for (const [x, y, p] of saved) symbol(p.i, x, y, 1.25 * em, '#fff', '#16324a');
    const near = ZOOM[set.zoom] <= 160 || only;
    if (set.names && (near || ZOOM[set.zoom] <= 1100 && marks.some(m => m.all[0].big))) {
      const font = `600 ${(.92 * em).toFixed(1)}px ${tint.font}`;
      g.textAlign = 'center'; g.textBaseline = 'middle';
      for (const [x, y, t] of [...(near ? saved.map(([x, y, p]) => [x, y, p.n]) : []), ...marks.filter(m => m.all.length == 1 && (near || m.all[0].big)).map(m => [m.x, m.y, m.all[0].n])]) {
        const half = widthOf(t, font) / 2, row = y + 1.95 * em;
        if (taken.some(([tx, ty, r]) => Math.abs(tx - x) < half + r && Math.abs(ty - row) < r + .5 * em && (tx != x || ty != y))) continue;
        g.font = font; g.lineWidth = .3 * em; text(t, x, row);
        for (let u = -half; u <= half; u += em) taken.push([x + u, row, .55 * em]);
      }
    }
    const drop = (p, color) => {
      const [x, y] = to(p.x, p.y), r = 1.05 * em;
      g.fillStyle = color; g.strokeStyle = tint.halo; g.lineWidth = .16 * em;
      g.beginPath(); g.moveTo(x, y); g.bezierCurveTo(x - r * .5, y - r * 1.1, x - r, y - r * 1.4, x - r, y - r * 2); g.arc(x, y - r * 2, r, Math.PI, 0); g.bezierCurveTo(x + r, y - r * 1.4, x + r * .5, y - r * 1.1, x, y); g.fill(); g.stroke();
      g.fillStyle = tint.halo; g.beginPath(); g.arc(x, y - r * 2, r * .38, 0, 7); g.fill();
    };
    if (me?.way) drop({ x: me.way[0], y: me.way[1] }, '#ea4f47');
    if (pin && !pin.id) drop(pin, '#ea4f47');
    if (me) {
      g.save(); g.translate(...car);
      g.globalAlpha = .22; g.fillStyle = tint.me; g.beginPath(); g.arc(0, 0, 2.1 * em, 0, 7); g.fill(); g.globalAlpha = 1;
      g.fillStyle = '#fff'; g.beginPath(); g.arc(0, 0, 1.28 * em, 0, 7); g.fill(); g.fillStyle = tint.me; g.beginPath(); g.arc(0, 0, 1.06 * em, 0, 7); g.fill();
      g.rotate(me.h * Math.PI / 180 + turn); g.fillStyle = '#fff'; g.beginPath(); g.moveTo(0, -.72 * em); g.lineTo(.54 * em, .54 * em); g.lineTo(0, .26 * em); g.lineTo(-.54 * em, .54 * em); g.closePath(); g.fill(); g.restore();
    }
    if (look) { // where the pin would go
      g.strokeStyle = tint.text; g.lineWidth = .18 * em; g.beginPath(); g.arc(view.cx, view.cy, .8 * em, 0, 7);
      for (const [a, b] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) { g.moveTo(view.cx + a * .8 * em, view.cy + b * .8 * em); g.lineTo(view.cx + a * 1.7 * em, view.cy + b * 1.7 * em); }
      g.stroke();
    }
    words(em);
  };
  /** How close the map is that sticks to the car: farther when it is fast. (Not back and forth at one speed.) */
  let quick = false;
  const close = () => { const v = c.game().car?.speed || 0; quick = v > (quick ? 20 : 26); return quick ? 4 : 2; };
  /** Soon, and not more often than the page is to change. */
  const later = () => { if (!due && shown()) due = setTimeout(paint, Math.max(0, 1000 / c.fps() - (performance.now() - drawn))); };
  new ResizeObserver(later).observe(cv);

  /** What is left of the way: from the car on. */
  const ahead_of = l => {
    if (!me) return l;
    let best = 1e12, n = 0, on = null;
    for (let i = 1; i < l.length; i++) {
      const [ax, ay] = l[i - 1], dx = l[i][0] - ax, dy = l[i][1] - ay, t = Math.max(0, Math.min(1, ((me.x - ax) * dx + (me.y - ay) * dy) / (dx * dx + dy * dy || 1)));
      const p = [ax + t * dx, ay + t * dy], d = (p[0] - me.x) ** 2 + (p[1] - me.y) ** 2;
      if (d < best) { best = d; n = i; on = p; }
    }
    // Whichever end the waypoint is at.
    const end = p => me.way ? Math.hypot(p[0] - me.way[0], p[1] - me.way[1]) : 0;
    return end(l[0]) < end(l.at(-1)) ? [on, ...l.slice(0, n).reverse()] : [on, ...l.slice(n)];
  };
  const left = () => {
    if (!me?.way) return null;
    const l = way.length > 1 ? ahead_of(way) : [[me.x, me.y], me.way];
    return l.slice(1).reduce((n, p, i) => n + Math.hypot(p[0] - l[i][0], p[1] - l[i][1]), 0);
  };
  // --- the way there ---
  /** The number and the place of the street nearest to a place. */
  const streetAt = (x, y, most = 60) => {
    const col = (x - WEST) / SIZE, row = (y - SOUTH) / SIZE;
    let d = most * most, name = 0;
    // (Also in the regions beside, near their edge.)
    for (const n of new Set([[0, 0], [-1, 0], [1, 0], [0, -1], [0, 1]].map(([a, b]) => Math.floor(row + b * most / SIZE) * COLS + Math.floor(col + a * most / SIZE)))) {
      const r = regions.get(n);
      if (r) for (let i = 0; i < r.x.length; i++) if (r.name[i] && !(r.kind[i] & 1)) { const e = (r.x[i] - x) ** 2 + (r.y[i] - y) ** 2; if (e < d) { d = e; name = r.name[i]; } }
    }
    return names[name] || '';
  };
  /** The next turn: which way, how far, and into what; or the end. A road that only bends is none. */
  const nextTurn = () => {
    const l = way.length > 1 ? ahead_of(way) : null;
    if (!l) return null;
    let gone = 0;
    const heading = (i, step) => { // over some 25 m, since a turn is several points
      let j = i;
      while (l[j + step] && Math.hypot(l[j][0] - l[i][0], l[j][1] - l[i][1]) < 25) j += step;
      return step > 0 ? Math.atan2(l[j][1] - l[i][1], l[j][0] - l[i][0]) : Math.atan2(l[i][1] - l[j][1], l[i][0] - l[j][0]);
    };
    for (let i = 1; i < l.length - 1; i++) {
      gone += Math.hypot(l[i][0] - l[i - 1][0], l[i][1] - l[i - 1][1]);
      if (gone > 3000) return { icon: 'ahead', far: gone, on: '' };
      const a = heading(i, 1) - heading(i, -1), by = Math.atan2(Math.sin(a), Math.cos(a));
      if (Math.abs(by) < .6) continue;
      const h = heading(i, 1), into = streetAt(l[i][0] + Math.cos(h) * 30, l[i][1] + Math.sin(h) * 30), was = streetAt(l[i][0] - Math.cos(heading(i, -1)) * 30, l[i][1] - Math.sin(heading(i, -1)) * 30);
      if (into && into == was && Math.abs(by) < 1.1) continue;
      return { icon: by > 0 ? 'turnl' : 'turnr', far: gone, on: into };
    }
    return { icon: 'flag', far: left(), on: '' };
  };
  /** Minutes to the waypoint: from how fast the car went lately, and what is usual. */
  let pace = 14;
  const minutes = m => Math.max(1, Math.round(m / Math.max(6, (pace + 14) / 2) / 60));
  const put = (q, t) => { for (const e of document.querySelectorAll(q)) if (e.textContent != t) e.textContent = t; };
  /** The road's speed limit in the person's unit, as a sign would have it; 0: none is known. */
  const PER = { mph: 2.23694, kmh: 3.6, kn: 1.94384 };
  const limit = () => set.limit && me?.limit > 0 ? Math.round(me.limit * PER[c.units.speed] / 5) * 5 : 0;
  const limitSign = () => {
    const n = limit(), over = n > 0 && (c.game().car?.speed || 0) * PER[c.units.speed] > n + 3;
    for (const e of document.querySelectorAll('.map .mapv')) {
      if (e.hidden != !n) e.hidden = !n;
      e.classList.toggle('over', over);
      if (!n) continue;
      const t = String(n), b = e.querySelector('b'), u = e.querySelector('i'), w = c.units.speed == 'mph' ? '' : c.units.speed == 'kmh' ? 'km/h' : 'kn';
      if (b.textContent != t) b.textContent = t;
      if (u.textContent != w) u.textContent = w;
      if (u.hidden != !w) u.hidden = !w;
    }
  };
  /** The words on the map, without making it anew. */
  let turning = null, looked = 0;
  const words = em => {
    put('.map [data-m=street]', me?.street || '');
    limitSign();
    put('.map [data-m=note]', me && me.of > me.have ? `Learning the roads: ${Math.floor(me.have / me.of * 100)}%` : '');
    for (const e of document.querySelectorAll('.map [data-k=mnorth] svg')) { const t = set.north || !me ? '' : `rotate(${Math.round(-me.h)}deg)`; if (e.style.transform != t) e.style.transform = t; }
    // The scale: a round number of the person's units.
    if (em && view) {
      const mi = c.units.dist == 'mi', most = 7 * em / view.k, unit = !mi ? 1 : most > 500 ? 1609.344 : .3048, n = most / unit, p = 10 ** Math.floor(Math.log10(n)), r = [5, 2, 1].map(f => f * p).find(f => f <= n) || n;
      const t = mi ? r + (unit > 1 ? ' mi' : ' ft') : r >= 1000 ? r / 1000 + ' km' : r + ' m';
      for (const e of document.querySelectorAll('.map .maps')) { const w = (r * unit * view.k / em).toFixed(2) + 'em'; if (e.style.width != w) e.style.width = w; if (e.textContent != t) e.textContent = t; }
    }
    if (!me?.way) { turning = null; return; }
    const m = left();
    put('.map [data-m=left]', `${minutes(m)} min`); put('.map [data-m=far]', dist(m));
    if (Date.now() - looked > 400 || !turning) { looked = Date.now(); turning = nextTurn() || { icon: 'ahead', far: m, on: '' }; }
    put('.map [data-m=turn]', dist(turning.far)); put('.map [data-m=into]', turning.icon == 'flag' ? 'Your waypoint' : turning.on || (turning.icon == 'ahead' ? 'Straight on' : turning.icon == 'turnl' ? 'Turn left' : 'Turn right'));
    for (const e of document.querySelectorAll('.map .mapt svg')) if (e.dataset.n != turning.icon) e.outerHTML = I(turning.icon);
  };

  // --- the page ---
  let mode = 'map', pin = null, edited = null, asked = '', res = [], title = '';
  const ICONS = ['star', 'home', 'heart', 'car', 'shop', 'flag', 'game', 'fuel', 'wrench', 'note'];
  const ico = (i, a, t, on) => `<button class="pill ico" data-k="${a}" data-a="${a}" aria-label="${t}"${on == null ? '' : ` aria-pressed="${on}"`}>${I(i)}</button>`;
  const short = (p, i) => `<button class="pill" data-k="mto:${i}" data-a="mto:${i}" aria-label="Go to ${esc(p.n)}">${I(p.i)}<b>${esc(p.n)}</b></button>`;
  const shape = () => JSON.stringify([!!me || !!at, !!me?.way]);
  let made = '';
  const said = p => [p.l && p.l != p.n ? p.l : '', dist(far(p)), p.s && p.s != p.n ? p.s : ''].filter(Boolean).join(' · ');
  const card = () => {
    const saved = pin.id && places.find(p => p.id == pin.id);
    return `<div class="mapc">${pin.c ? `<i class="ci mk" style="background:${backOf(pin)}">${c.sign(markOf(pin))}</i>` : ''}<div><b>${esc(saved?.n || pin.n || 'Dropped pin')}</b><small>${esc(said(pin))}</small></div>${(pin.buttons || []).map((b, i) => pill(esc(b.name), 'mpress:' + i)).join('')}${pill('Go', 'mgo', 1)}${saved ? ico('edit', 'medit:' + saved.id, 'Edit') : ico('star', 'msave', 'Save this place')}${ico('x', 'mshut', 'Close')}</div>`;
  };
  const map = () => {
    if (!me && !at) return `<div class="bar"><h2>Maps</h2>${c.mover('map')}</div><div class="g ph">${c.icon('map')}<p>${there ? 'Get in a car to see where you are.' : 'The map comes from the game. Get in a car, and the roads appear while you drive.'}</p></div>`;
    const quick = places.map((p, i) => [p, i]).filter(x => x[0].q).slice(0, 4), going = !!me?.way;
    return `<div class="map g${day() ? ' day' : ''}"><button class="mapb" data-k="mapb" aria-label="${look ? 'Drop a pin' : 'Move the map'}"></button>
<div class="mapi">${going ? `<div class="mapt">${I('ahead')}<div><b data-m="turn"></b><small data-m="into"></small></div></div>` : `<button class="pill mapf" data-k="mmode:find" data-a="mmode:find">${I('find')}<b>Search</b></button>`}${only ? `<button class="pill" data-k="monly" data-a="monly" aria-label="Stop showing only ${LAYERS[only][0]}">${layerSign(only)}<b>${LAYERS[only][0]}</b>${I('x')}</button>` : ''}<small data-m="note"></small></div>
<div class="mapr">${ico('target', 'mfollow', follow ? 'The map follows the car' : 'Follow the car', follow)}${ico('plus', 'mz:-1', 'Zoom in')}${ico('minus', 'mz:1', 'Zoom out')}${ico('north', 'mnorth', set.north ? 'North is up. Turn the map with the car' : 'The map turns with the car. Keep north up', set.north)}${ico('layers', 'mmode:layers', 'What the map shows')}</div>
<div class="mapq">${set.limit ? '<div class="mapv" role="img" aria-label="Speed limit" hidden><small>Speed<br>limit</small><b></b><i hidden></i></div>' : ''}${pin ? card() : `<div class="mapu">${going ? '' : '<span class="maps"></span>'}<b data-m="street"></b></div>${going ? `<div class="mapc"><div><b data-m="left"></b><small data-m="far"></small></div>${ico('whole', 'mwhole', 'The whole way')}${ico('find', 'mmode:find', 'Search')}<button class="pill" data-k="mend" data-a="mend" aria-label="Clear the waypoint">End</button></div>` : ''}${ico('star', 'mmode:places', 'Places')}${going ? '' : quick.map(([p, i]) => short(p, i)).join('')}${c.mover('map')}`}</div></div>`;
  };
  const line = (p, i) => `<div class="li"><i class="ci mk" style="background:${backOf(p)}">${c.sign(markOf(p))}</i><div><b>${esc(p.n)}</b><small>${esc(said(p))}</small></div>${ico('map', 'mres:' + i, esc(p.n) + ' on the map')}${pill('Go', 'mrgo:' + i, 1)}</div>`;
  // --- search: saved places, shops and the like by their name or what they are, and streets ---
  const plain = t => t.toLowerCase().normalize('NFD').replace(/[^a-z0-9 ]/g, '');
  /** The nearest place of each street; looked for again when the search opens. */
  let roadsBy = null;
  const nearRoads = () => {
    const by = new Map(), o = me || at || { x: 0, y: 0 };
    for (const r of regions.values()) for (let i = 0; i < r.x.length; i++) {
      const t = names[r.name[i]];
      if (!t || r.kind[i] & 1) continue;
      const d = (r.x[i] - o.x) ** 2 + (r.y[i] - o.y) ** 2, was = by.get(t);
      if (!was || d < was.d) by.set(t, { n: t, l: 'Street', x: r.x[i], y: r.y[i], z: r.z[i], i: 'go', d });
    }
    return [...by.values()];
  };
  const search = q => {
    q = plain(q).trim();
    if (!q) return [];
    const rank = t => { t = plain(t || ''); const i = t.indexOf(q); return i < 0 ? 9 : i == 0 ? 0 : t[i - 1] == ' ' ? 1 : 2; };
    roadsBy ||= nearRoads();
    const all = [...places.map(p => [Math.min(rank(p.n), 9), p]), ...roadsBy.map(p => [rank(p.n) + .5, p]), ...spots.map(p => [Math.min(rank(p.n), rank(p.l) + .2, rank(layerOf(p.c)[0]) + .4), p])];
    return all.filter(x => x[0] < 9).sort((a, b) => a[0] - b[0] || far(a[1]) - far(b[1])).slice(0, 30).map(x => x[1]);
  };
  const byFar = l => [...l].sort((a, b) => far(a) - far(b));
  const found = () => {
    if (title) return `${res.map(line).join('') || '<p class="empty">None known yet.</p>'}`;
    if (asked.trim()) { res = search(asked); return res.map(line).join('') || '<p class="empty">Nothing found by that name.</p>'; }
    res = recent.slice(0, 8);
    return `<div class="mapn">${Object.entries(LAYERS).filter(([k]) => spots.some(p => p.c == k)).map(([k, [n]]) => `<button class="pill" data-k="mcat:${k}" data-a="mcat:${k}">${layerSign(k)}<b>${n}</b></button>`).join('')}</div>${res.length ? `<h3>Recent</h3>${res.map((p, i) => line({ ...p, i: p.i || 'recent' }, i)).join('')}` : ''}`;
  };
  const finder = () => `<div class="bar">${title ? `<h2>${title}</h2>${res[0]?.c && res.every(p => p.c == res[0].c) ? pill('Show on the map', 'mshow:' + res[0].c) : ''}` : `<input type="search" id="mapfind" data-k="mapfind" placeholder="Shops, streets, saved places" aria-label="Search the map" value="${esc(asked)}">`}${pill(title ? 'Back' : 'Map', title ? 'mmode:find' : 'mmode:map', 1)}</div><div class="g scr mapl">${found()}</div>`;
  const layers = () => {
    const row = (t, d, k, of) => `<div class="li"><div><b>${t}</b>${d ? `<small>${d}</small>` : ''}</div>${of.map(([x, n]) => pill(n, `mset:${k}=${x}`, +set[k] == x || set[k] === x)).join('')}</div>`, ON = [[0, 'Off'], [1, 'On']];
    return `<div class="bar"><h2>On the map</h2>${pill('All', 'mall:1')}${pill('None', 'mall:')}${pill('Done', 'mmode:map', 1)}</div><div class="g scr mapl"><div class="mapn">${Object.entries(LAYERS).map(([k, [n, , color]]) => { const on = !set.off.includes(k); return `<button class="pill mapy" data-k="mlay:${k}" data-a="mlay:${k}" aria-pressed="${on}"><i class="mk" style="background:${on ? color : 'rgba(var(--lift),.122)'}">${layerSign(k)}</i><b>${n}</b></button>`; }).join('')}${zones.length ? `<button class="pill mapy" data-k="mlay:zones" data-a="mlay:zones" aria-pressed="${!set.off.includes('zones')}"><i class="mk">${I('layers')}</i><b>Areas</b></button>` : ''}</div>
${row('Buildings', homesThere ? '' : 'They come from the game while you drive', 'houses', ON)}${set.houses ? row('Buildings you can go into', `Stand out in another colour${inside ? `. ${inside} known` : ''}`, 'inside', ON) : ''}${row('Street names', '', 'streets', ON)}${row('Speed limit sign', 'Of the road you are on, red while you are over it', 'limit', ON)}${row('Names of places', 'From close by', 'names', ON)}${row('Close together as one', 'One sign with their number, until you zoom in', 'group', ON)}${row('Look', 'Automatic goes by the time in the game', 'style', [['night', 'Dark'], ['day', 'Light'], ['auto', 'Automatic']])}${row('Map direction', '', 'north', [[1, 'North up'], [0, 'With the car']])}</div>`;
  };
  const list = () => {
    const near = nearest();
    return `<div class="bar"><h2>Places</h2>${ico('find', 'mmode:find', 'Search')}${ico('gear', 'go:set-map', 'Map settings')}${pill('Map', 'mmode:map', 1)}</div><div class="g scr">
<div class="li"><i class="ci">${I('target')}</i><div><b>Where I am</b><small>${esc(me?.street || 'Save this place')}</small></div>${pill('Save', 'mhere')}</div>
<div class="li"><i class="ci">${I('fuel')}</i><div><b>Nearest gas station</b><small>${near ? dist(far(near)) : 'None known yet. One you fill up at is remembered'}</small></div>${near ? pill('Go', 'mgas', 1) : ''}</div>
${places.map((p, i) => `<div class="li"><i class="ci">${I(p.i)}</i><div><b>${esc(p.n)}</b><small>${dist(far(p))}</small></div>${ico('star', 'mquick:' + i, `${esc(p.n)}: button on the map`, !!p.q)}${ico('edit', 'medit:' + p.id, 'Edit ' + esc(p.n))}${pill('Go', 'mto:' + i, 1)}</div>`).join('')}</div>`;
  };
  const edit = () => {
    const p = edited;
    return `<div class="bar"><h2>Edit place</h2>${ico('bin', 'mdel', 'Delete')}${pill('Done', 'mdone', 1)}</div><div class="g scr"><div class="li"><div><b>Name</b></div><input type="search" id="mapname" data-k="mapname" maxlength="24" placeholder="Name" aria-label="Name" value="${esc(p.n)}"></div>
<div class="li"><div><b>Icon</b></div><div class="mapn">${ICONS.map(i => ico(i, 'mic:' + i, i, p.i == i)).join('')}</div></div>
<div class="li"><div><b>Button on the map</b><small>One press sets the waypoint. The first four show</small></div>${pill('Off', 'mq:0', !p.q)}${pill('On', 'mq:1', !!p.q)}</div></div>`;
  };
  /** Each time Maps opens, and in each car, the map starts on the car again, unless it was opened to show a place. */
  let opened = false;
  views.map = () => { if (!opened && !pin) follow = true; made = shape(); return mode == 'places' ? list() : mode == 'find' ? finder() : mode == 'layers' ? layers() : mode == 'edit' && edited ? edit() : map(); };
  views['set-map'] = () => {
    const row = (t, d, k, v, of) => `<div class="li"><div><b>${t}</b>${d ? `<small>${d}</small>` : ''}</div>${of.map(([x, n]) => pill(n, `mset:${k}=${x}`, v == x)).join('')}</div>`, ON = [[0, 'Off'], [1, 'On']];
    return `<div class="bar"><h2>Maps and fuel</h2>${pill('Done', 'go:settings', 1)}</div><div class="g scr">${row('Map direction', '', 'north', +set.north, [[1, 'North up'], [0, 'With the car']])}${row('Look', 'Automatic goes by the time in the game', 'style', set.style, [['night', 'Dark'], ['day', 'Light'], ['auto', 'Automatic']])}${row('Street names', '', 'streets', +set.streets, ON)}${row('Speed limit sign', 'Of the road you are on, red while you are over it', 'limit', +set.limit, ON)}${row('Low fuel warning', 'Offers the way to the nearest gas station', 'warn', set.warn, [[0, 'Off'], [10, '10%'], [15, '15%'], [25, '25%']])}${row('Low fuel sound', '', 'chime', +set.chime, ON)}</div>`;
  };
  act.mset = v => { const [k, x] = v.split('='); set[k] = k == 'warn' ? +x : k == 'style' ? x : x == '1'; keep(); armed = true; tint = null; if (k == 'chime' && set.chime) chime(); };
  act.mlay = k => { set.off = set.off.includes(k) ? set.off.filter(o => o != k) : [...set.off, k]; keep(); };
  act.mall = v => { set.off = v ? [] : Object.keys(LAYERS); keep(); };
  /** A hand moved or zoomed the map: it no longer sticks to the car. */
  const free = () => { follow = false; };
  const stick = () => { follow = true; look = false; pin = null; };
  act.mfollow = () => { if (follow) free(); else stick(); };
  act.mz = v => { free(); set.zoom = Math.max(0, Math.min(ZOOM.length - 1, set.zoom + +v)); keep(); };
  act.mnorth = () => { set.north = !set.north; keep(); };
  act.mmode = v => { mode = v; look = false; pin = null; title = ''; if (v == 'find') { asked = ''; roadsBy = null; setTimeout(() => $('#mapfind')?.focus()); } };
  act.mshut = () => { pin = null; };
  act.monly = () => { only = ''; };
  act.mcat = k => { title = LAYERS[k][0]; res = byFar(spots.filter(p => p.c == k)).slice(0, 30); };
  /** So that all of these are on the picture, but no closer than it needs. */
  const fit = l => {
    const xs = l.map(p => p.x), ys = l.map(p => p.y), x = [Math.min(...xs), Math.max(...xs)], y = [Math.min(...ys), Math.max(...ys)], wide = view ? view.w / Math.min(view.w, view.h) : 1, high = view ? view.h / Math.min(view.w, view.h) : 1;
    free(); at = { x: (x[0] + x[1]) / 2, y: (y[0] + y[1]) / 2 };
    const need = Math.max((x[1] - x[0]) / 2 / wide, (y[1] - y[0]) / 2 / high) * 1.45, z = ZOOM.findIndex(m => m >= Math.max(need, 160));
    set.zoom = z < 0 ? ZOOM.length - 1 : z;
  };
  act.mshow = k => { only = k; mode = 'map'; title = ''; pin = null; const l = byFar(spots.filter(p => p.c == k)).slice(0, 5); fit(me ? [me, ...l] : l); };
  act.mwhole = () => { if (me?.way) fit([me, { x: me.way[0], y: me.way[1] }, ...way.map(p => ({ x: p[0], y: p[1] }))]); };
  const show = p => { mode = 'map'; title = ''; pin = { ...pinned(p), s: streetAt(p.x, p.y) }; free(); at = { x: p.x, y: p.y }; set.zoom = Math.min(set.zoom, 3); setTimeout(() => $('.mapc button')?.focus()); };
  act.mres = i => res[i] && show(res[i]);
  act.mrgo = i => res[i] && goTo(res[i]);
  const goTo = p => {
    send({ op: 'waypoint', at: [p.x, p.y, p.z ?? height(p.x, p.y)] }); toast(`Waypoint set${p.n ? ': ' + p.n : ''}`); mode = 'map'; title = ''; stick();
    if (p.n && !p.id && !p.g) { recent = [{ x: Math.round(p.x), y: Math.round(p.y), n: p.n, l: p.l, c: p.c }, ...recent.filter(q => q.n != p.n || Math.hypot(q.x - p.x, q.y - p.y) > 30)].slice(0, 8); localStorage.carrecent = JSON.stringify(recent); }
  };
  act.mgo = () => goTo(pin);
  act.mpress = i => { const b = pin?.buttons?.[i]; if (b) c.press(pin.g, pin.pid, b.id); };
  /** A guest's place as a pin. It is none of the saved ones, so its id goes by another name. */
  const pinned = ({ id, shape, ...p }) => p.g ? { ...p, pid: id } : { id, ...p };
  act.mto = i => places[i] && goTo(places[i]);
  act.mend = () => send({ op: 'waypoint' });
  const nearest = () => gas().map(p => ({ ...p, d: far(p) })).filter(p => p.d != null).sort((a, b) => a.d - b.d)[0];
  act.mgas = () => { const p = nearest(); if (p) goTo(p); shutAsk(); };
  const save = (p, n) => { const s = { id: Date.now().toString(36), n: (n || `Place ${places.length + 1}`).slice(0, 24), i: 'star', x: Math.round(p.x), y: Math.round(p.y), z: p.z ?? height(p.x, p.y), q: places.filter(p => p.q).length < 4 }; places.push(s); keepPlaces(); pin = null; look = false; act.medit(s.id); };
  act.msave = () => save(pin, pin.n || streetAt(pin.x, pin.y));
  act.mhere = () => me ? save(me, me.street) : toast('Get in a car first');
  act.medit = id => { edited = places.find(p => p.id == id); if (edited) { mode = 'edit'; setTimeout(() => $('#mapname')?.focus()); } };
  act.mdone = () => { if (!edited.n.trim()) edited.n = 'Place'; keepPlaces(); mode = 'places'; };
  act.mdel = () => { const p = edited, i = places.indexOf(p); places.splice(i, 1); keepPlaces(); mode = 'places'; toast(`${p.n} deleted`, () => { places.splice(i, 0, p); keepPlaces(); }); };
  act.mic = i => { edited.i = i; keepPlaces(); };
  act.mq = v => { edited.q = v == '1'; keepPlaces(); };
  act.mquick = i => { places[i].q = !places[i].q; keepPlaces(); };
  document.addEventListener('input', e => { if (e.target.id == 'mapfind') { asked = e.target.value; const l = $('.mapl'); if (l) { l.innerHTML = found(); l.scrollTop = 0; } } else if (e.target.id == 'mapname') { edited.n = e.target.value.slice(0, 24); keepPlaces(); } });

  // --- a hand on the map: drag to move it, press for a pin; with a controller press it first, then move it ---
  const pinAt = (px, py) => {
    const p = from(px, py), em = view.k ? parseFloat(getComputedStyle(cv).fontSize) * (devicePixelRatio || 1) : 12;
    const over = (x, y) => Math.hypot(x - px, y - py), saved = places.map(q => [over(...to(q.x, q.y)), q]), signs = marks.map(m => [over(m.x, m.y), m]);
    const hit = [...saved, ...signs].filter(x => x[0] < 1.9 * em).sort((a, b) => a[0] - b[0])[0]?.[1];
    if (hit?.all?.length > 1) return open(hit.all, em);
    const one = hit?.all?.[0] || hit;
    pin = one ? { ...pinned(one), s: streetAt(one.x, one.y) } : { ...p, n: '', s: streetAt(p.x, p.y) };
    free();
  };
  /** Several under one sign: closer, until each has its own; those too near for that as a list. */
  const open = (all, em) => {
    const gap = Math.min(...all.flatMap((p, i) => all.slice(i + 1).map(q => Math.hypot(p.x - q.x, p.y - q.y)))), side = Math.min(view.w, view.h) / 2;
    let z = set.zoom - 1;
    while (z > 0 && gap * side / ZOOM[z] < 2.6 * em) z--;
    if (z < 0 || gap * side / ZOOM[0] < 2.6 * em && set.zoom < 2) { mode = 'find'; title = `${all.length} places here`; res = byFar(all); return; }
    free(); set.zoom = z; at = { x: all.reduce((n, p) => n + p.x, 0) / all.length, y: all.reduce((n, p) => n + p.y, 0) / all.length }; keep();
  };
  let drag = null;
  document.addEventListener('pointerdown', e => {
    if (e.button || !e.target.closest?.('.mapb') || !view) return;
    drag = { x: e.clientX, y: e.clientY, far: 0, id: e.pointerId };
    e.target.closest('.mapb').setPointerCapture(e.pointerId);
  });
  document.addEventListener('pointermove', e => {
    if (!drag || drag.id != e.pointerId) return;
    const s = devicePixelRatio || 1, dx = (e.clientX - drag.x) * s, dy = (e.clientY - drag.y) * s;
    drag.far += Math.hypot(dx, dy);
    if (drag.far < 6 * s) return;
    if (follow) { free(); paint(); draw(); }
    at = from(view.cx - dx, view.cy - dy); drag.x = e.clientX; drag.y = e.clientY; later();
  });
  for (const t of ['pointerup', 'pointercancel']) document.addEventListener(t, e => {
    if (!drag) return;
    const still = t == 'pointerup' && drag.far < 6 * (devicePixelRatio || 1);
    drag = null; look = false;
    if (still) { const r = cv.getBoundingClientRect(), s = devicePixelRatio || 1; pinAt((e.clientX - r.left) * s, (e.clientY - r.top) * s); draw(); }
  });
  document.addEventListener('wheel', e => { if (e.target.closest?.('.mapb')) { act.mz(Math.sign(e.deltaY)); draw(); } }, { passive: true });
  /** A key while the map is in use: true if it was for the map. */
  const key = e => {
    const f = document.activeElement;
    if (f?.id == 'mapname' && e.key == 'Enter' && (!e.isTrusted || !c.pad())) { act.mdone(); draw(); return true; }
    if (f?.id == 'mapname' && e.key == 'Escape' && $('#kb').hidden) { act.mdone(); draw(); return true; }
    if (f?.id == 'mapfind' && e.key == 'Enter' && (!e.isTrusted || !c.pad())) { $('.mapl button')?.focus(); return true; }
    if (f?.className != 'mapb') {
      if (e.key == 'Escape' && f?.closest?.('.mapc')) { pin = null; draw(); return true; }
      if (e.key == 'Escape' && mode != 'map' && $('#kb').hidden && c.shown().some(v => v == 'map') && f?.closest?.('#view,#v2,.part')) { if (title) title = ''; else mode = mode == 'edit' ? 'places' : 'map'; draw(); return true; }
      return false;
    }
    if (e.key == 'Enter') {
      if (e.repeat) return true;
      if (!look) { look = true; pin = null; at = { ...at }; free(); }
      else { pinAt(view.cx, view.cy); look = false; }
      draw();
      if (pin) $('.mapc button')?.focus();
      return true;
    }
    if (!look) return false;
    if (e.key == 'Escape') { stick(); draw(); return true; }
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!d) return false;
    const step = Math.min(view.w, view.h) * .09;
    at = from(view.cx + d[0] * step, view.cy + d[1] * step); later();
    return true;
  };
  /** What of the picture is under buttons, as circles: no names there. */
  let covered = [];
  const cover = b => {
    const o = b.getBoundingClientRect(), s = devicePixelRatio || 1;
    covered = [...b.parentNode.querySelectorAll('.mapi>*,.mapr>*,.mapq>:not(.mapu),.mapu>*')].flatMap(e => {
      const q = e.getBoundingClientRect(), r = q.height / 2, out = [];
      if (r) for (let x = q.left + r; ; x += r) { const l = x >= q.right - r; out.push([((l ? Math.max(q.left + r, q.right - r) : x) - o.left) * s, (q.top + r - o.top) * s, r * s]); if (l) break; }
      return out;
    });
  };
  /** After each drawing of the page. */
  const drawnPage = () => {
    const now = c.shown().includes('map');
    if (opened && !now) { pin = null; look = false; }
    opened = now;
    const b = [...document.querySelectorAll('.mapb')].find(e => e.offsetParent);
    if (b && cv.parentNode != b) b.append(cv);
    tint = null;
    if (b) { clearTimeout(due); paint(); cover(b); paint(); }
    placeAsk();
  };

  // --- low fuel: a sound and a sign that blinks, then the way to the nearest gas station is offered ---
  const ask = document.createElement('div');
  ask.id = 'ask'; ask.hidden = true; ask.setAttribute('role', 'status');
  $('#s').append(ask);
  let armed = true, whose = '', gone = 0, blinks = 0, honks = null, before = null, rises = 0;
  const chime = () => send({ op: 'chime', loud: c.volume() / 100 });
  const shutAsk = () => { if (ask.hidden) return; clearTimeout(gone); clearInterval(blinks); const f = ask.contains(document.activeElement); ask.hidden = true; honks = null; c.changed(); if (f) c.enter(); if (taken) { const t = taken; taken = null; t(false); } };
  act.askno = shutAsk;
  /** Something offered in the corner for a while: `then` hears whether it was taken, by its button or with the horn. */
  let taken = null;
  const settle = yes => { const f = taken; taken = null; shutAsk(); f?.(yes); };
  act.asktake = () => settle(true);
  const prompt = q => {
    if (taken) { const f = taken; taken = null; f(false); }
    clearInterval(blinks); taken = q.then;
    ask.className = 'open' + (q.warn ? '' : ' calm'); ask.hidden = false;
    ask.innerHTML = `<i>${c.sign(q.icon)}</i><div><b>${esc(q.title)}</b><small>${esc(q.note)}</small></div>${q.button ? `<button class="pill" data-k="askgo" data-a="asktake" aria-pressed="true">${esc(q.button)}</button>` : ''}<button class="pill ico" data-k="askno" data-a="askno" aria-label="Close">${I('x')}</button>`;
    c.changed(); placeAsk();
    honks = q.honk ? me?.honks ?? null : null;
    clearTimeout(gone); gone = setTimeout(shutAsk, q.secs * 1000);
  };
  const offer = () => {
    const p = nearest();
    prompt({ icon: { n: 'fuel' }, warn: true, title: 'Low fuel', note: p ? `Gas station, ${dist(p.d)}. Honk to go` : 'No gas station known yet', button: p ? 'Set waypoint' : '', honk: !!p, secs: 10, then: yes => { if (yes) act.mgas(); } });
  };
  const warn = () => {
    if (set.chime) chime();
    ask.className = ''; ask.innerHTML = `<i>${I('fuel')}</i>`; ask.hidden = false; c.changed(); placeAsk();
    let n = 0;
    clearInterval(blinks);
    blinks = setInterval(() => { ask.firstChild.style.visibility = ++n % 2 ? 'hidden' : ''; if (n >= 8) { clearInterval(blinks); offer(); } }, 400);
  };
  /** In the strip under the page, or in the corner of what fills the screen. */
  const placeAsk = () => {
    if (ask.hidden) return;
    const v = $('#view'), s = $('#s'), whole = !v.offsetWidth || s.classList.contains('vid'), l = whole ? '1.4em' : v.offsetLeft + 'px', b = whole ? '1.4em' : s.clientHeight - v.offsetTop - v.offsetHeight + 'px';
    if (ask.style.left != l) ask.style.left = l;
    if (ask.style.bottom != b) ask.style.bottom = b;
  };
  const fuel = game => {
    const d = game.car, f = d?.fuel;
    if (typeof f != 'number' || !game.invehicle || game.engine === false && game.power === false) return;
    if (whose != d.name) { whose = d.name; armed = true; before = null; }
    // Where the tank fills up while the car stands is a gas station: for those that the game's own list doesn't give.
    if (before != null && me && (d.speed || 0) < .5 && f > before + .001 && f < before + .15) {
      if (++rises == 3 && !gas().some(p => far(p) < 60)) { learnt.push({ x: Math.round(me.x), y: Math.round(me.y) }); learnt = learnt.slice(-60); localStorage.cargas = JSON.stringify(learnt); gather(); }
    } else if (f < before || (d.speed || 0) > 1) rises = 0;
    before = f;
    const low = set.warn / 100;
    if (f > low + .04) armed = true;
    else if (armed && f <= low && f > 0 && game.power !== false) { armed = false; warn(); }
  };

  /** After each word from the game: true if the page has to be made anew. */
  const heard = m => {
    if (m.op == 'game') { fuel(m); const v = m.car?.speed; if (v > 4) pace += (v - pace) * .01; if (shown()) limitSign(); return false; }
    if (m.op == 'roads') { if (m.n < count) { regions.clear(); count = 0; } there = m.n; get(); return false; }
    if (m.op == 'houses') { if (m.n < homes) { tiles.clear(); homes = 0; } homesThere = m.n; getHouses(); return false; }
    if (m.op == 'way') { way = Array.isArray(m.v) ? m.v : []; turning = null; later(); return false; }
    if (m.op == 'stations') { stations = Array.isArray(m.v) ? m.v : []; gather(); later(); return false; }
    if (m.op == 'names') { names = m.v && typeof m.v == 'object' ? m.v : {}; roadsBy = null; later(); return false; }
    if (m.op == 'shops') {
      const kinds = m.v?.kinds || [];
      shops = (m.v?.at || []).map(([k, x, y, n]) => { const [c, l, r] = KINDS[kinds[k]] || []; return c && { x, y, c, l, n: n || l, r: r || LAYERS[c][3] }; }).filter(Boolean);
      gather(); later(); return false;
    }
    if (m.op != 'place') return false;
    const had = !!me;
    me = m.v && Number.isFinite(m.v.x) && Number.isFinite(m.v.y) ? m.v : null;
    if (!me) way = [];
    else if (!had && !pin && !follow) { stick(); if (shown()) return true; }
    // The horn, pressed since the way to a gas station is offered, takes it.
    if (honks != null && !ask.hidden && me?.honks > honks) settle(true);
    if (!shown()) return c.shown().includes('map') && mode == 'map' && shape() != made;
    later();
    return shape() != made;
  };
  const css = document.createElement('style');
  css.textContent = `
.map{flex:1;min-height:0;overflow:hidden;container-type:size}@container (max-height:17em){.mapi>small{display:none}}.mapb{position:absolute;inset:0;width:100%;height:100%;touch-action:none;border-radius:1.8em;overflow:hidden}.mapb canvas{position:absolute;inset:0;width:100%;height:100%;display:block}
.map .pill{background:rgba(var(--deep,6,26,31),.9);box-shadow:inset 0 0 0 1px rgba(var(--lift),.161)}.map .pill[aria-pressed=true]{background:var(--on);color:var(--onink)}.map .pill b{max-width:8em;overflow:hidden;text-overflow:ellipsis;font-weight:600}.map .pill svg{flex:none}
.map .pill:not(.ico) svg{font-size:1.4em}
.mapi{position:absolute;left:1em;top:1em;max-width:calc(100% - 6.4em);display:flex;flex-direction:column;align-items:flex-start;gap:.6em;pointer-events:none}.mapi>*{pointer-events:auto}.mapi>small{font-size:1.05em;padding:.35em .8em;border-radius:1em;background:rgba(var(--deep,6,26,31),.86);color:var(--dim);pointer-events:none}.mapi>small:empty{display:none}.map .mapf{min-width:12em;justify-content:flex-start}
.mapt{display:flex;align-items:center;gap:.8em;padding:.6em 1.2em .6em .8em;border-radius:1.4em;background:var(--map-turn,#1c6b4a);color:#fff;max-width:100%}.mapt>svg{font-size:2.9em;flex:none}.mapt>div{min-width:0}.mapt b{display:block;font-size:1.65em;font-weight:700;line-height:1.1}.mapt small{display:block;font-size:1.2em;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.mapr{position:absolute;right:1em;top:1em;bottom:1em;display:flex;flex-flow:column wrap-reverse;align-content:flex-start;gap:.5em;pointer-events:none}.mapr>*{pointer-events:auto}
.mapq{position:absolute;left:1em;right:5.4em;bottom:1em;display:flex;flex-wrap:wrap;align-items:flex-end;gap:.6em;pointer-events:none}.mapq>*{pointer-events:auto}
.mapv{margin-right:calc(100% - 4.4em);width:4.4em;box-sizing:border-box;padding:.3em 0 .25em;text-align:center;border-radius:.55em;background:var(--map-limit,#fff);color:var(--map-limit-ink,#14181c);box-shadow:inset 0 0 0 .14em var(--map-limit,#fff),inset 0 0 0 .26em currentColor,0 .15em .7em rgba(0,0,0,.35);pointer-events:none!important}.mapv[hidden],.mapv i[hidden]{display:none}.mapv small{display:block;font-size:.72em;line-height:1.05;font-weight:700;text-transform:uppercase}.mapv b{display:block;font-size:2.1em;line-height:1;font-weight:800;font-variant-numeric:tabular-nums}.mapv i{display:block;font-size:.72em;font-style:normal;font-weight:700;line-height:1}.mapv.over{background:var(--map-limit-over,#c4231c);color:var(--map-limit-over-ink,#fff);box-shadow:inset 0 0 0 .14em var(--map-limit-over,#c4231c),inset 0 0 0 .26em currentColor,0 .15em .7em rgba(0,0,0,.35)}
@container (max-height:17em){.mapv{font-size:.8em}}
.mapu{flex:0 0 100%;display:flex;align-items:center;gap:.9em;pointer-events:none!important;color:#c3d0dc;text-shadow:0 0 .3em #101820,0 0 .3em #101820}.day .mapu{color:#333c45;text-shadow:0 0 .3em #fff,0 0 .3em #fff}.mapu b{font-size:1.2em;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.maps{border:solid currentColor;border-width:0 .15em .15em;text-align:center;font-size:1em;line-height:1.35;white-space:nowrap;flex:none}
.mapc{display:flex;align-items:center;gap:.5em;padding:.5em .5em .5em 1.1em;border-radius:1.6em;background:rgba(var(--deep,6,26,31),.94);box-shadow:inset 0 0 0 1px rgba(var(--lift),.161);max-width:100%}.mapc>div{margin-right:.6em;min-width:0}.mapc b{display:block;font-size:1.3em;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.mapc small{display:block;font-size:1.1em;color:var(--dim);white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.mapc>.ci{margin-left:-.5em}
.mk{color:#fff}.mapl .mapn{justify-content:flex-start;padding:1.1em 1.2em}.mapl .mapn .pill{gap:.6em}.mapl .mapn .pill svg{font-size:1.4em}.mapl h3{font-size:1.1em;font-weight:600;color:var(--dim);padding:.2em 1.3em .3em}.mapl .li .ico{background:rgba(var(--lift),.08)}
.mapl .mapy{padding-left:.4em}.mapl .mapy[aria-pressed=true]{background:rgba(var(--lift),.2);color:var(--ink)}.mapl .mapy[aria-pressed=false]{opacity:.62}.mapy .mk{display:grid;place-items:center;width:2.5em;height:2.5em;border-radius:50%;line-height:0}
#mapfind{flex:1;width:auto;min-width:0;font-size:1.2em;height:2.833em;outline-offset:-.2em}.mapn{display:flex;flex-wrap:wrap;gap:.5em;justify-content:flex-end;flex:3!important}#mapname{width:20em}
:is(#s,#s2).pad .mapb:focus{outline-offset:-.28em;border-radius:1.8em}
#ask{position:absolute;z-index:5;display:flex;align-items:center;gap:.9em;height:3.4em;color:var(--ink)}#ask[hidden]{display:none}#ask i{color:var(--warn);line-height:0}#ask.calm i{color:var(--ink)}#ask .xim{width:2.2em;height:2.2em}#ask i svg{font-size:2.2em}
#ask.open{padding:0 .3em 0 1em;border-radius:1.7em;background:rgba(var(--deep,6,26,31),.94);box-shadow:inset 0 0 0 1px rgba(var(--lift),.161)}#ask div{line-height:1.15;margin-right:.6em}#ask b{display:block;font-size:1.15em}#ask small{font-size:1em;color:var(--dim);white-space:nowrap}#ask .pill{height:2.8em}#ask .ico{width:2.8em}`;
  document.head.append(css);
  return { placed: () => { placed(); }, later, show: p => { show(p); S.view = 'map'; }, goTo: p => p ? goTo(p) : act.mend(), offer: q => { if (q.chime) chime(); prompt(q); }, chime,
    me: () => me && { x: me.x, y: me.y, heading: me.h, street: me.street || '', limit: me.limit > 0 ? me.limit : null, waypoint: me.way ? [me.way[0], me.way[1]] : null, left: me.way ? Math.round(left()) : null },
    heard, key, drawn: drawnPage, asking: () => !ask.hidden, looking: () => look, entry: () => ({ 'set-map': ['Maps and fuel', 'map', 'Map direction, look, street names, low fuel warning'] }) };
};
