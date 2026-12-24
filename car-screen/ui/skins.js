// Skins: how everything looks. Each is a folder in `skins` beside the program, with a skin.json; skins/README.txt says
// what can be in it. The default is what the page looks like without one, so it can't be changed or lost.
// Everything in a skin is checked here: a colour must be a colour, and a file one of the skin's own.
window.carSkins = c => {
  const { $, S, I, esc, pill, views, act, draw, toast } = c;
  c.P.brush = 'M20 4c-6 1-10 5-12 9l3 3c4-2 8-6 9-12zM8 13c-3 0-4 2-4 4s-1 3-2 3c3 1 9 1 9-4';
  const root = document.documentElement.style;
  let all = [], on = localStorage.carskin || '', stamp = 0, busy = false;
  const color = window.carColor;
  /** A colour as three numbers, for where the page mixes its own strength in. */
  const triple = v => {
    if (!color(v)) return '';
    const g = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true });
    g.fillStyle = v; g.fillRect(0, 0, 1, 1);
    return [...g.getImageData(0, 0, 1, 1).data].slice(0, 3).join(',');
  };
  const file = (id, v, kinds) => typeof v == 'string' && new RegExp(`^[^\\\\:*?"<>|]+\\.(${kinds})$`, 'i').test(v) && !v.split('/').some(p => !p || p.startsWith('.')) ? `/skin/${window.CAR}/${[id, ...v.split('/')].map(p => encodeURIComponent(p).replace(/['()]/g, h => '%' + h.charCodeAt(0).toString(16))).join('/')}?v=${stamp}` : '';
  const PIC = 'png|jpe?g|webp|gif|svg';
  /** The same file for a frame, which has a key of its own. */
  const lent = u => u && u.replace(`/skin/${window.CAR}/`, window.CARAPPS + 's/');
  const obj = v => v && typeof v == 'object' && !Array.isArray(v) ? v : {};

  // --- the dials ---
  const NUM = { start: [-360, 360], sweep: [20, 360], step: [.5, 100], red: [0, 400], numberRadius: [0, 60], numberSize: [2, 20], valueY: [0, 100], valueSize: [2, 40], unitY: [0, 100], glowWidth: [2, 47], barWidth: [1, 40], barRadius: [5, 50] };
  const dialOf = (id, v, bad) => {
    const d = {};
    for (const [k, x] of Object.entries(obj(v))) {
      if (k in NUM) { if (k == 'red' && x === false) d.red = false; else if (Number.isFinite(x) && x >= NUM[k][0] && x <= NUM[k][1]) d[k] = x; else bad(k, `a number from ${NUM[k][0]} to ${NUM[k][1]}`); }
      else if (['ticks', 'numbers', 'value', 'unit'].includes(k)) typeof x == 'boolean' ? d[k] = x : bad(k, 'true or false');
      else if (['color', 'faceColor', 'rimColor', 'needleColor', 'redColor', 'hubColor', 'valueColor', 'glow', 'bar'].includes(k)) color(x) ? d[k] = x : x && bad(k, 'a colour');
      else if (['face', 'needlePicture', 'hub'].includes(k)) { const f = file(id, x, PIC); f ? d[k] = f : x && bad(k, 'a picture in this folder'); }
      else if (k == 'needle') ['line', 'long', 'short', 'wedge', 'none'].includes(x) ? d.needle = x : bad(k, 'line, long, short, wedge or none');
      else if (k == 'max') { if (Number.isFinite(x) && x > 0 && x < 1000) d.max = x; else if (Object.values(obj(x)).length && Object.values(x).every(n => Number.isFinite(n) && n > 0 && n < 2000)) d.max = x; else bad(k, 'a number, or one for each unit'); }
      else bad(k);
    }
    return d;
  };

  // --- a skin.json made into what the page uses. What is wrong is left out, and said ---
  const KEYS = { text: '--ink', dim: '--dim', buttons: '--on', buttonText: '--onink', good: '--good', warning: '--warn', bad: '--bad', info: '--info' }, MIX = { panel: '--panel', lines: '--lift', bars: '--deep' };
  const made = ({ id, skin: s, css }) => {
    const wrong = [], bad = where => (k, want) => wrong.push(`${where}${k}${want ? ' should be ' + want : ' isn’t known'}`), vars = {}, m = { id, name: String(s.name || id).slice(0, 40), by: String(s.author || '').slice(0, 40), vars, icons: {}, apps: {}, wrong };
    for (const [k, v] of Object.entries(obj(s.colors))) { if (k in KEYS || k in MIX) { const x = k in KEYS ? color(v) : triple(v); x ? vars[KEYS[k] || MIX[k]] = x : bad('colors: ')(k, 'a colour such as "#2f8bff"'); } else bad('colors: ')(k); }
    if (Number.isFinite(s.corners) && s.corners >= 0 && s.corners <= 4) m.corners = s.corners; else if (s.corners != null) bad('')('corners', 'a number from 0 to 4');
    const both = dialOf(id, s.dials, bad('dials: '));
    const one = k => { const d = { ...both, ...dialOf(id, s[k], bad(k + ': ')) }; if (k == 'speed' && Number.isFinite(d.max)) d.max = { mph: d.max, kmh: d.max, kn: d.max }; if (k == 'rpm' && d.max && !Number.isFinite(d.max)) delete d.max; return d; };
    if (Number.isFinite(both.max)) delete both.max;
    m.dials = { speed: one('speed'), rpm: one('rpm') };
    for (const [k, v] of Object.entries(obj(s.icons))) { const f = file(id, v, PIC); f ? m.icons[k] = f : bad('icons: ')(k, 'a picture in this folder'); }
    for (const [k, v] of Object.entries(obj(s.apps))) { const f = file(id, v, PIC); f ? m.apps[k.toLowerCase()] = f : bad('apps: ')(k, 'a picture in this folder'); }
    const b = s.background;
    if (Array.isArray(b) ? b.length > 1 && b.length < 7 && b.every(color) : color(b)) m.shades = [b].flat(); else if (file(id, b, PIC)) m.back = file(id, b, PIC); else if (b) bad('')('background', 'a picture in this folder, a colour or a list of colours');
    for (const [k, to] of [['cover', 'cover'], ['clusterBackground', 'cbg']]) { const f = file(id, s[k], PIC); if (f) m[to] = f; else if (s[k]) bad('')(k, 'a picture in this folder'); }
    if (file(id, s.font, 'woff2?|ttf|otf')) m.font = file(id, s.font, 'woff2?|ttf|otf'); else if (s.font) bad('')('font', 'a font file in this folder');
    for (const [k, v] of Object.entries(obj(s.pages))) if (!(k in c.guests.PAGES)) bad('pages: ')(k); else if (file(id, v, 'html')) (m.pages ||= {})[k] = v; else bad('pages: ')(k, 'an .html file in this folder');
    if (css) m.css = file(id, 'skin.css', 'css');
    for (const k of Object.keys(s)) if (!['name', 'author', 'colors', 'corners', 'dials', 'speed', 'rpm', 'icons', 'apps', 'background', 'cover', 'clusterBackground', 'font', 'pages'].includes(k)) bad('')(k);
    return m;
  };

  // --- putting one on ---
  /** The background is kept in the page as a picture of the right size: the glass makes its blurred copy from it. */
  const wallOf = async m => {
    if (m.shades) return `<defs><linearGradient id="skn" x2="0" y2="1">${m.shades.map((x, i, l) => `<stop offset="${l.length > 1 ? i / (l.length - 1) : 0}" stop-color="${x}"/>`).join('')}</linearGradient></defs><rect width="1600" height="900" fill="url(#skn)"/>`;
    if (!m.back) return '';
    const i = new Image(); i.src = m.back;
    try { await i.decode(); } catch { m.wrong.push('background can’t be read'); return ''; }
    const w = i.naturalWidth || 1600, h = i.naturalHeight || 900, k = Math.min(1, 1920 / w), g = Object.assign(document.createElement('canvas'), { width: Math.round(w * k), height: Math.round(h * k) });
    g.getContext('2d').drawImage(i, 0, 0, g.width, g.height);
    return `<image href="${g.toDataURL('image/jpeg', .93)}" width="1600" height="900" preserveAspectRatio="xMidYMid slice"/>`;
  };
  const USED = [...Object.values(KEYS), ...Object.values(MIX), '--font', '--cbg'], sheet = document.createElement('style');
  let link = null, face = null, turn = 0;
  const wear = async () => {
    const t = ++turn, it = all.find(s => s.id == on), m = it && !it.error ? made(it) : null;
    const wall = m ? await wallOf(m) : '';
    if (t != turn) return null;
    for (const k of USED) m?.vars[k] ? root.setProperty(k, m.vars[k]) : root.removeProperty(k);
    if (m?.cbg) root.setProperty('--cbg', `url("${m.cbg}")`);
    if (face) { document.fonts.delete(face); face = null; }
    if (m?.font) { try { face = await new FontFace('CarSkin', `url("${m.font}")`).load(); document.fonts.add(face); root.setProperty('--font', 'CarSkin'); } catch { m.wrong.push('font can’t be read'); } }
    if (t != turn) return null;
    // An SVG icon takes the colour that the icon has at that moment, as ours do. Another picture keeps its own.
    sheet.textContent = !m ? '' : (m.corners != null ? `.g{border-radius:${m.corners}em}.pill,input[type=search]{border-radius:${Math.min(1.7, m.corners)}em}` : '') + Object.entries(m.icons).filter(([n]) => /^\w+$/.test(n)).map(([n, f]) => {
      const e = `.dsp svg.i[data-n="${n}"]`, to = `url("${f}") center/contain no-repeat`;
      return `${e}>*{display:none}${e}{${/\.svg\?/i.test(f) ? `background:currentColor;-webkit-mask:${to};mask:${to}` : `background:${to}`}}`;
    }).join('');
    document.head.append(sheet);
    link?.remove(); link = null;
    if (m?.css) { link = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: m.css }); document.head.append(link); }
    window.SKIN = m && { v: stamp + '/' + m.id, name: m.name, dials: m.dials, wall, cover: m.cover || '', font: lent(m.font || '') };
    c.guests.wear(m && { ...m, stamp });
    look = m;
    // The skin's own background comes with it, and goes with it.
    if (wall && localStorage.carskinwall != m.id) { if (S.wall != 'skin') localStorage.carwallwas = S.wall; localStorage.carskinwall = m.id; S.wall = 'skin'; }
    else if (!wall) { delete localStorage.carskinwall; if (S.wall == 'skin') S.wall = localStorage.carwallwas || 'sunset'; }
    act.wall(S.wall);
    draw();
    return m;
  };
  let look = null;
  const load = async () => {
    const l = await (await fetch(`/skins?k=${window.CAR}`)).json();
    stamp = Date.now(); all = l;
  };
  /** Reads every skin from its folder again. What plays plays on. */
  const refresh = async say => {
    if (busy) return;
    busy = true;
    try { await load(); const m = await wear(); if (say) toast(on && !m ? all.find(s => s.id == on)?.error || 'That skin’s folder is gone' : m?.wrong.length ? `${m.name}: ${m.wrong[0]}` : 'Skins refreshed'); }
    catch (e) { console.warn('skins', e); if (say) toast('Couldn’t read the skins folder'); }
    busy = false; draw();
  };
  act.skin = v => { on = v; localStorage.carskin = v; wear().then(m => m?.wrong.length && toast(m.wrong[0])); };
  act.skinnew = () => { refresh(true); };

  const LIST = () => [{ id: '', name: 'Default', by: 'Always here' }, ...all.map(s => s.error ? { id: s.id, name: s.id, error: s.error } : made(s))];
  views['set-skin'] = () => `<div class="bar"><h2>Skins</h2>${look?.pages ? pill('Its own pages', 'xpages:' + (c.ownPages() ? 0 : 1), c.ownPages()) : ''}${pill('Refresh', 'skinnew')}${pill('Done', 'go:settings', 1)}</div><div class="g scr"><div class="skl">${LIST().map(s =>
    `<button class="skb" data-k="sk-${esc(encodeURIComponent(s.id))}" data-n="${esc(s.id)}" data-a="skinat" aria-pressed="${on == s.id}"${s.error ? ' disabled' : ''}><span class="skd" style="${DEF}${Object.entries(s.vars || {}).map(x => ';' + x.join(':')).join('')}${s.shades ? `;background:linear-gradient(${[...s.shades, s.shades.at(-1)].join(',')})` : s.back ? `;background:url('${s.back}') center/cover` : ''}">${s.error ? I('x') : c.sample(s.dials)}</span><b>${esc(s.name)}</b><small>${esc(s.error || (s.wrong?.length ? s.wrong[0] : [s.by, s.pages && 'with its own ' + Object.keys(s.pages).map(k => c.guests.PAGES[k].toLowerCase()).join(', ')].filter(Boolean).join(', ')) || '')}</small></button>`).join('')}</div><p class="empty">Your own go in the skins folder beside the program. README.txt in there says how. Press Refresh to see your changes.</p></div>`;
  // The name of a folder can hold anything, so it doesn't go through the page's own way of naming what to do.
  act.skinat = () => {};
  document.addEventListener('click', e => { const b = e.target.closest?.('.skb'); if (b && !b.disabled) act.skin(b.dataset.n); });
  const DEF = '--ink:#fff;--on:#fff;--bad:#ff6a4d;--lift:255,255,255';

  const css = document.createElement('style');
  css.textContent = `
.skl{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:1em;padding:1.2em}.skb{display:grid;justify-items:center;align-content:start;gap:.35em;padding:.9em;border-radius:1.4em;text-align:center}.skb[aria-pressed=true]{background:rgba(var(--lift),.18);box-shadow:inset 0 0 0 .2em var(--on)}
.skd{width:100%;aspect-ratio:1.7;border-radius:1em;background:#0b3540;display:flex;align-items:center;justify-content:center;overflow:hidden}.skd .dial{width:52%;flex:none}.skd>svg.i{font-size:3em}.skb b{font-size:1.25em;font-weight:600}.skb small{font-size:1em;color:var(--dim)}`;
  document.head.append(css);

  /** An app's own picture: by its name, or by the word that its id ends with. */
  const app = a => {
    const l = look?.apps; if (!l) return '';
    const f = [String(c.nameOf(a)).toLowerCase(), a.split('.').at(-1).toLowerCase()].map(k => Object.hasOwn(l, k) && l[k]).find(Boolean);
    return f ? `<div class="ic" style="background:url('${f}') center/cover"></div>` : '';
  };
  setTimeout(refresh);
  return { app, entry: () => ({ 'set-skin': ['Skins', 'brush', 'Dials, icons, colours, your own'] }) };
};
