// Joins the car screen to a real phone. The program puts this ahead of the page's own script,
// which calls carLink with its parts; without it the page is the clickable concept.
// The settings live in a file of the program's, so that every browser and version finds them.
const carKeys = () => Object.fromEntries(Object.keys(localStorage).filter(k => k.startsWith('car')).sort().map(k => [k, localStorage[k]]));
if (window.CARSTATE) { for (const k of Object.keys(carKeys())) delete localStorage[k]; for (const [k, v] of Object.entries(CARSTATE)) if (k.startsWith('car')) localStorage[k] = v; }
const carRead = (k, or) => { try { return JSON.parse(localStorage[k]) ?? or; } catch { return or; } };
window.carLink = ({ H, $, S, A, P, I, C, art, pill, esc, views, act, draw, toast }) => {
  const STORE = 'com.android.vending';
  const KNOWN = {
    'com.spotify.music': ['note', '#16834a'], 'com.google.android.youtube': ['video', '#c9281c'],
    'com.google.android.apps.maps': ['map', '#1f8a70'], 'com.samsung.android.dialer': ['phone', '#2b7fd0'],
    'com.google.android.dialer': ['phone', '#2b7fd0'], 'com.google.android.apps.messaging': ['chat', '#3f6fd8'],
    'com.samsung.android.messaging': ['chat', '#3f6fd8'], 'com.google.android.apps.youtube.music': ['note', '#c9281c'],
    [STORE]: ['bag', '#1f8a70'],
  };
  // On the car screen from the start, in this order, when the phone has them.
  const FIRST = ['com.google.android.youtube', 'com.spotify.music', 'com.apple.android.music', 'com.google.android.apps.maps'];
  // Our own pictures for those four, not the makers' logos.
  const line = 'fill="none" stroke="#fff" stroke-linecap="round" stroke-linejoin="round"';
  const THUMB = {
    [FIRST[0]]: ['#ff6a55,#b3121d', `<rect x="9" y="13" width="30" height="20" rx="5" fill="#fff"/><path d="M21 18.500v9l8-4.500z" fill="#c9281c"/><path d="M14 38h20" ${line} stroke-width="2.500" opacity=".6"/>`],
    [FIRST[1]]: ['#3fd07f,#0c5f36', `<path d="M10 21v6M17 15v18M24 10v28M31 17v14M38 21v6" ${line} stroke-width="3.600"/>`],
    [FIRST[2]]: ['#ff7aa2,#c2185b', `<path d="M18 33V14l17-3.500V29M18 20l17-3.500" ${line} stroke-width="3.200"/><circle cx="14.500" cy="33" r="4.200" fill="#fff"/><circle cx="31.500" cy="29.500" r="4.200" fill="#fff"/>`],
    [FIRST[3]]: ['#4fc3a1,#14566b', `<path d="M5 40Q14 28 22 34T43 26" ${line} stroke-width="3" stroke-dasharray="1 6" opacity=".75"/><path d="M24 31s-9-7.500-9-14a9 9 0 0 1 18 0c0 6.500-9 14-9 14z" fill="#fff"/><circle cx="24" cy="17" r="3.600" fill="#14766b"/>`],
  };
  P.plus = 'M12 5v14M5 12h14';
  P.layers = 'M4 8h12v12H4zM8 8V4h12v12h-4';
  P.big = 'M14 4h6v6M20 4l-7 7M10 20H4v-6M4 20l7-7';
  P.globe = 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18';
  P.gauge = 'M4 18a9 9 0 1 1 16 0M12 14l4-5';
  const dock = () => [['home', 'home', 'Home'], ['apps', 'grid', 'Apps'], ['recents', 'layers', 'Open apps'], local() ? [BROWSER, 'globe', 'Browser'] : ['store', 'bag', 'Get apps'], ['radio', 'radio', 'Game radio'], ['fn', 'ajar', 'Car controls'], ['settings', 'gear', 'Settings']].flatMap(d => d[0] == 'settings' && dsp.parts.on() ? [['layouts', 'l4', 'Split the screen', 'layouts'], d] : [d]);
  Object.defineProperty(H, 'dock', { get: dock });
  const C2 = ['#c9372c', '#2b7fd0', '#16834a', '#a03c78', '#a8691c', '#3b5bb5', '#1f8a70', '#5a6670'];
  const hash = t => [...t].reduce((n, c) => (n * 31 + c.codePointAt(0)) >>> 0, 7);
  const names = {};
  let full = '', lent = '', state = { s: 'connecting' }, media = {}, added = null, find = '', store = false, events, loaded = false, failed = false;
  try { added = JSON.parse(localStorage.carapps || 'null'); } catch {}
  if (!Array.isArray(added)) added = [...FIRST];

  // The built-in system: websites in a browser of the program's own, so that no phone is needed.
  const local = () => S.dev != 'phone', isWeb = a => a.startsWith('web.');
  const BROWSER = 'web.browser';
  const WEB = {
    'web.youtube': { name: 'YouTube', url: 'https://www.youtube.com/' }, 'web.spotify': { name: 'Spotify', url: 'https://open.spotify.com/' },
    [BROWSER]: { name: 'Browser', url: 'https://www.google.com/', icon: 'globe', hue: 1 },
  };
  const BUILT = Object.keys(WEB);
  const own = carRead('carweb', []).filter(w => w?.id && w.url);
  let webs = carRead('carwebs', ['web.youtube', 'web.spotify', 'map', BROWSER, 'car']);
  if (!localStorage.carmaps) { localStorage.carmaps = '1'; if (!webs.includes('map')) webs.splice(2, 0, 'map'); } // new in 0.23, once
  if (!localStorage.cartv) { localStorage.cartv = '1'; if (!webs.includes('tv')) {
    webs.splice(3, 0, 'tv');
    // Home has room for five in the car. The browser is in the dock too, so it is what makes room.
    const i = webs.indexOf(BROWSER), j = webs.indexOf('car');
    if (j == 5 && i >= 0 && i < 5) [webs[i], webs[j]] = ['car', BROWSER];
  } } // new in 0.31, once
  const web = a => WEB[a] || own.find(w => w.id == a);
  THUMB['web.youtube'] = THUMB[FIRST[0]]; THUMB['web.spotify'] = THUMB[FIRST[1]];
  const hostOf = u => { try { return new URL(u).hostname.replace(/^www\./, ''); } catch { return ''; } };
  const keepWebs = () => { localStorage.carweb = JSON.stringify(own); localStorage.carwebs = JSON.stringify(webs); list(); };
  for (const a of Object.keys(A)) if (a != 'radio') delete A[a];
  const nameWebs = () => { for (const a of [...BUILT, ...own.map(w => w.id)]) { names[a] = web(a).name; A[a] = [esc(names[a]), '', '', '']; } };
  A.car = ['Telemetry', 'gauge', '#3b5bb5', '']; A.map = ['Maps', 'map', '#1f8a70', '']; A.tv = ['TV', 'tv', '#a8324f', ''];
  names.map = 'Maps'; names.tv = 'TV';
  names.fn = 'Car controls';
  nameWebs();
  Object.assign(S, { apps: [], view: 'home', src: 'phone', on: false });

  const send = m => events?.readyState == 1 && (events.send(JSON.stringify(m)), true);
  const nameOf = a => names[a] || A[a]?.[0] || a;

  // --- the page's parts ---
  const SAY = {
    none: ['Plug in your phone', 'Connect it by USB with USB debugging turned on.'],
    unauthorized: ['Allow this PC on your phone', 'Unlock it, then tap Allow on the USB debugging message.'],
    several: ['More than one device is connected', 'Unplug the ones you don’t want to use.'],
    connecting: ['Connecting to your phone', 'This takes a few seconds.'],
    error: ['The phone link stopped', 'Trying again.'],
    closed: ['The car screen program has closed', 'Start it again to go on.'],
  };
  const say = () => {
    const [t, d] = SAY[state.s] || SAY.none;
    return `<div class="g li">${`<div class="ic" style="background:#2b7fd0">${I('phone')}</div>`}<div><b>${t}</b><small>${d}${state.s == 'error' && state.name ? ' ' + esc(state.name) : ''}</small></div></div>`;
  };
  const waiting = () => failed
    ? `<div class="g li"><div class="ic" style="background:#a8380f">${I('grid')}</div><div><b>Couldn’t read your phone’s apps</b><small>Keep the phone unlocked and try again.</small></div>${pill('Try again', 'reload', 1)}</div>`
    : `<div class="g li"><div class="ic" style="background:#2b7fd0">${I('grid')}</div><div><b>Getting your apps</b><small>This can take a few seconds.</small></div></div>`;
  const ready = () => state.s == 'ready' || (local() && state.s != 'closed');
  const have = () => loaded || local();

  const looks = {}; // set further down
  H.icon = a => looks.app?.(a) || guests.icon(a) || plainIcon(a);
  const plainIcon = a => {
    const th = THUMB[a];
    if (th) return `<div class="ic" style="overflow:hidden;background:linear-gradient(160deg,${th[0]})"><svg viewBox="0 0 48 48" style="width:100%;height:100%;font-size:1em" aria-hidden="true">${th[1]}</svg></div>`;
    const w = isWeb(a) && web(a);
    if (w) return `<div class="ic" style="background:${C2[(w.hue ?? hash(hostOf(w.url))) % C2.length]}">${w.icon && P[w.icon] ? I(w.icon) : `<b style="font-size:2.4em;font-weight:600">${esc((hostOf(w.url)[0] || '?').toUpperCase())}</b>`}</div>`;
    const k = KNOWN[a] || (a == 'car' && ['gauge', '#3b5bb5']) || (a == 'map' && ['map', '#1f8a70']) || (a == 'tv' && ['tv', '#a8324f']) || (a == 'radio' && ['radio', '#d9622b']);
    const c = k ? k[1] : `hsl(${hash(a) % 360} 45% 38%)`;
    return `<div class="ic" style="background:${c}">${k ? I(k[0]) : `<b style="font-size:2.4em;font-weight:600">${esc([...nameOf(a)][0].toUpperCase())}</b>`}</div>`;
  };
  const air = () => S.src == 'radio' && S.on; // the game's radio is what plays
  const cast = () => { const d = game.demand; return air() && d?.now && d.of ? d : null; }; // and of it, an on demand episode
  /** The TV is what is heard, or nothing else could be. */
  const telly = () => tv.on() && (tv.loud() || S.src != 'radio' && !media.title);
  H.now = () => {
    if (telly()) return { t: tv.name(), a: tv.plays() ? tv.words() + ' on TV' : tv.words(), p: 0, on: tv.loud(), app: 'tv', hue: hash(tv.name()) % 7 };
    if (S.src == 'radio') {
      const { station = 'Game radio', title, artist } = game.radio || {};
      return { t: title || station, a: cast() && title ? artist || 'On demand' : title ? [artist, station].filter(Boolean).join(' on ') : artist || (game.radio?.station ? 'Game radio' : ''), p: 0, on: S.on, app: 'radio', hue: hash(station) % 7, pic: logo() };
    }
    if (!media.title) return { t: 'Nothing playing', a: ready() ? 'Play something in an app' : 'No phone connected', p: 0, on: false, app: S.view, hue: 0 };
    return { t: media.title, a: [media.artist, nameOf(media.app)].filter(Boolean).join(' on '), p: media.at, on: media.playing, pic: picture(), app: esc(media.app), hue: hash(media.title) % 7 };
  };
  // The station's own picture, which the game lends while it runs.
  const lost = new Set();
  const logo = () => {
    const id = game.radio?.art;
    if (!id || lost.has(id)) return '';
    if (!frosted.has(id)) frost(id);
    const back = frosted.get(id);
    return (back ? `<img class="bk ready" src="${back}" alt="">` : '') + `<img class="logo${cast() ? ' cover' : ''}" data-id="${esc(id)}" src="/art/${encodeURIComponent(id)}?k=${window.CAR}" alt="">`;
  };
  // Behind it: the same picture, much larger and frosted. Made once for each station, because a live blur costs the game time.
  const frosted = new Map();
  const frost = async id => {
    frosted.set(id, '');
    const i = new Image();
    i.src = `/art/${encodeURIComponent(id)}?k=${window.CAR}`;
    try { await i.decode(); } catch { return frosted.delete(id); }
    const w = 240, h = 180, c = Object.assign(document.createElement('canvas'), { width: w, height: h }), g = c.getContext('2d', { willReadFrequently: true });
    const k = Math.min(w / i.width, h / i.height);
    g.drawImage(i, 0, 0, i.width * k, i.height * k);
    const sum = [0, 0, 0, 0], d = g.getImageData(0, 0, w, h).data;
    for (let p = 0; p < d.length; p += 4) { for (let n = 0; n < 3; n++) sum[n] += d[p + n] * d[p + 3]; sum[3] += d[p + 3]; }
    if (!sum[3]) return;
    const mean = sum.slice(0, 3).map(x => x / sum[3]), photo = sum[3] > 242 * i.width * k * i.height * k, dark = !photo && mean[0] * .3 + mean[1] * .59 + mean[2] * .11 < 70;
    // Always far enough from the logo's own brightness that the logo stands out.
    g.fillStyle = `rgb(${mean.map(x => Math.round(dark ? 150 + x * .4 : x * .5))})`;
    g.fillRect(0, 0, w, h);
    const big = (photo ? 1.15 : 1.9) * Math.max(w / i.width, h / i.height), bw = i.width * big, bh = i.height * big;
    g.filter = 'blur(13px)' + (photo ? '' : ' saturate(1.5)');
    g.globalAlpha = dark ? .35 : 1;
    g.drawImage(i, (w - bw) / 2, (h - bh) / 2, bw, bh);
    g.filter = 'none'; g.globalAlpha = 1;
    if (!dark) { g.fillStyle = 'rgba(6,18,24,.5)'; g.fillRect(0, 0, w, h); }
    frosted.set(id, c.toDataURL('image/jpeg', .92));
    draw();
  };
  document.addEventListener('error', e => { if (e.target.classList?.contains('logo')) { lost.add(e.target.dataset.id); draw(); } }, true);
  // The player takes on the colours of what plays: found once for each picture, not drawn from it all the time.
  const moods = new Map();
  let mood = '';
  const RGB = m => m.map(x => Math.round(x)).join();
  /** A picture's own colour, the strong ones counting most, never so light that white letters are lost on it. */
  const colours = async (key, src) => {
    moods.set(key, null);
    const i = new Image();
    if (src.startsWith('https:')) { i.crossOrigin = 'anonymous'; i.referrerPolicy = 'no-referrer'; }
    i.src = src;
    try {
      await i.decode();
      const c = Object.assign(document.createElement('canvas'), { width: 24, height: 24 }), g = c.getContext('2d', { willReadFrequently: true });
      g.drawImage(i, 0, 0, 24, 24);
      const d = g.getImageData(0, 0, 24, 24).data, half = [[0, 0, 0, 0], [0, 0, 0, 0]];
      for (let p = 0; p < d.length; p += 4) {
        const s = half[p < d.length / 2 ? 0 : 1], w = (Math.max(d[p], d[p + 1], d[p + 2]) - Math.min(d[p], d[p + 1], d[p + 2]) + 12) * d[p + 3];
        for (let n = 0; n < 3; n++) s[n] += d[p + n] * w; s[3] += w;
      }
      const deep = (s, most) => { const m = s.slice(0, 3).map(x => x / (s[3] || 1)), l = m[0] * .3 + m[1] * .59 + m[2] * .11; return m.map(x => x * Math.min(1, most / (l || 1))); };
      if (!half[0][3] && !half[1][3]) return;
      moods.set(key, [deep(half[0][3] ? half[0] : half[1], 78), deep(half[1][3] ? half[1] : half[0], 40)].map(RGB));
    } catch { return; } // no picture, or one that may not be read: it stays plain glass
    if (moods.size > 60) moods.delete(moods.keys().next().value);
    tint();
  };
  const tint = () => {
    const i = $('#art img:not(.bk)'), key = i && (i.dataset.id || i.getAttribute('src'));
    if (key && !moods.has(key)) { colours(key, i.src); return; }
    const m = key && moods.get(key), now = m ? m.join(' ') : '';
    if (now == mood) return;
    mood = now;
    const np = $('#np');
    np.classList.toggle('mood', !!m);
    if (m) { np.style.setProperty('--art', m[0]); np.style.setProperty('--art2', m[1]); }
  };
  // A title that is too long rolls to its end and back.
  const rolls = {};
  /** Nobody reads a long title at speed, and the game needs the time. */
  const busy = () => (game.car?.speed || 0) > 3 && !game.panel;
  const roll = () => {
    for (const q of ['#tt', '#ta']) window.rolling($(q), rolls[q] ||= {}, busy());
  };
  const picture = () => {
    if (!media.art) return '';
    const u = media.art.startsWith('https://') ? esc(media.art) : `/art/${encodeURIComponent(media.art)}?k=${window.CAR}`;
    // The whole picture shows, whatever its shape, over a blurred copy that fills the rest.
    // YouTube's older thumbnails come with black bars above and below.
    const bars = /ytimg\.com\/.*\/(hq|sd)?default[^/]*\.jpg/.test(u) ? ' bars' : ''; // not mqdefault, hq720 or maxresdefault
    return `<img class="bk${bars}" src="${u}" alt="" referrerpolicy="no-referrer"><img class="${bars}" src="${u}" alt="" referrerpolicy="no-referrer">`;
  };
  const appView = (title, a) => !inCar && isWeb(a)
    ? `<div class="bar"><h2>${title}</h2></div><div class="g ph">${H.icon(a)}<p>It is open in a window of its own. Sign in there if you like, and close that window when you are done.</p></div>`
    : ready()
    ? `<div class="bar"><h2>${title}</h2>${pill('Back', 'back:' + a)}${keysFor(a)}${a == STORE ? '' : dsp.mover(a)}</div><div id="slot" data-app="${a}"></div>`
    : `<div class="bar"><h2>${title}</h2></div>${say()}`;
  /** The keyboard's button at the top of a website: it stands out while the site has a text field in use. */
  P.keys = 'M3 6h18v12H3zM7 10h.01M11 10h.01M15 10h.01M18 10h.01M8 14h8';
  const keysFor = a => inCar && isWeb(a) ? `<button class="pill ico" data-k="keys" data-a="keys:${a}" aria-label="Keyboard" aria-pressed="${os.typesIn(a)}"${site(a)?.typing ? ' data-want' : ''}>${I('keys')}</button>` : '';
  const keys = () => { for (const b of document.querySelectorAll('[data-a^="keys:"]')) { const a = b.dataset.a.slice(5); b.setAttribute('aria-pressed', os.typesIn(a)); b.toggleAttribute('data-want', !!site(a)?.typing); } };
  H.typing = () => os.edits();
  H.other = a => {
    if (a != BROWSER) return appView(A[a][0], a);
    return appView('', a).replace('<h2></h2>', `<button class="pill" data-k="wb" data-a="back:${a}" aria-label="Back">‹</button><input type="search" id="addr" data-k="addr" placeholder="Search or type an address" aria-label="Address" value="${esc(site(a)?.url || '')}">`)
      .replace(pill('Back', 'back:' + a), pill('Add as app', 'pin'));
  };
  const { home, apps } = views;
  // On the desktop the first page is for signing in: there is a keyboard, and the game is not running yet.
  P.user = 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM4 20c1-4 4-6 8-6s7 2 8 6';
  act.signin = a => { const u = a == 'google' ? 'https://accounts.google.com/' : web(a).url; if (window.CARSITES) send({ op: 'signin', url: u }); else window.open(u, '_blank'); };
  const signIn = () => {
    const row = (i, t, d, a) => `<button class="li" data-k="si-${a}" data-a="signin:${a}">${i}<div><b>${t}</b><small>${d}</small></div>${I('next1')}</button>`;
    return `<div class="bar"><h2>Sign in to your apps</h2></div><div class="g scr"><div class="li"><div><small>Pick one, sign in with your own mouse and keyboard, and close its window. The car screen in the game stays signed in. You can leave this open: it closes by itself when the game's car screen starts.</small></div></div>${
      row(`<div class="ic" style="background:${C2[0]}">${I('user')}</div>`, 'Google account', 'For YouTube and every site with “Sign in with Google”', 'google')}${
      webs.filter(isWeb).map(a => row(H.icon(a), esc(nameOf(a)), esc(hostOf(web(a).url)), a)).join('')}</div>`;
  };
  const plus = `<button class="app" data-k="plus" data-a="go:add"><div class="ic" style="background:rgba(var(--lift),.149)">${I('plus')}</div><span>Add apps</span></button>`;
  // Telemetry comes from the game, so it is there without a phone too.
  const gauge = () => state.s == 'closed' ? '' : `<button class="app" data-k="a-car" data-a="go:car">${H.icon('car')}<span>${A.car[0]}</span></button><button class="app" data-k="a-map" data-a="go:map">${H.icon('map')}<span>${A.map[0]}</span></button>`;
  const phoneless = () => ready() ? waiting() : say();
  views.home = () => !inCar && local() ? signIn() : ready() && have() ? home().replace(/<div class="g row">/, dsp.pairs() + '$&').replace(/<\/div>$/, (S.apps.length < 6 ? plus : '') + '</div>') : home().replace(/<div class="g row">[^]*$/, '') + `<div class="early">${phoneless()}${gauge()}</div>`;
  views.apps = () => {
    if (!ready() || !have()) return `<div class="bar"><h2>Apps</h2></div>${phoneless()}<div class="g scr"><div class="apps">${gauge()}</div></div>`;
    return apps().replace(pill('Get apps', 'go:store'), pill('Add apps', 'go:add')).replace(/<\/div><\/div>$/, plus + '</div></div>');
  };
  const rows = () => all.filter(a => names[a].toLowerCase().includes(find.trim().toLowerCase())).map(a =>
    `<div class="li">${H.icon(a)}<div><b>${A[a][0]}</b></div>${added.includes(a) ? pill('Added', 'rm:' + a, 1) : pill('Add', 'add:' + a)}</div>`).join('')
    || '<p class="empty">No apps on your phone match that search.</p>';
  views.add = () => {
    if (local()) return `<div class="bar"><h2>Add apps</h2></div><div class="g scr"><div class="li"><div><b>Add a website</b><small>Type its address, or open it in Browser and press Add as app</small></div></div><div class="li"><input type="search" id="newsite" data-k="newsite" placeholder="example.com" aria-label="Website address" style="flex:1;width:auto">${pill('Add', 'site', 1)}</div>${[...BUILT, 'map', 'tv', 'car', ...Object.keys(A).filter(guests.is)].filter(a => !webs.includes(a)).map(a => `<div class="li">${H.icon(a)}<div><b>${A[a][0]}</b></div>${pill('Add', 'addweb:' + a)}</div>`).join('')}</div>`;
    if (!ready() || !loaded) return `<div class="bar"><h2>Add apps</h2></div>${ready() ? waiting() : say()}`;
    return `<div class="bar"><h2>Add apps</h2><input type="search" id="find" data-k="find" placeholder="Search your phone" aria-label="Search the apps on your phone" value="${esc(find)}">${pill('Play Store', 'go:store')}</div><div class="g scr">${rows()}</div>`;
  };
  document.addEventListener('input', e => { if (e.target.id == 'find') { find = e.target.value; $('#view .scr').innerHTML = rows(); } });
  views.store = () => appView('Get apps', STORE);
  views.radio = () => {
    const r = game.radio;
    if (!r) return `<div class="bar"><h2>Game radio</h2></div><div class="g ph">${H.icon('radio')}<p>Get in a car to use its radio.</p></div>`;
    return `<div class="bar"><h2>Game radio</h2>${demand == 'on' ? [['previous', 'prev'], ['next', 'next']].map(([c, i]) => `<button class="pill" data-k="st-${c}" data-a="tune:${c}" aria-label="${c == 'next' ? 'Next' : 'Previous'} station">${I(i, 1)}</button>`).join('') : ''}${pill(r.on ? 'Turn off' : 'Turn on', 'tune:' + (r.on ? 'off' : 'on'), r.on)}<button class="pill" data-k="dots" data-a="dots" aria-label="More options" aria-expanded="${dots}">•••</button></div>${options()}${demand == 'on' ? episodes() : `<div class="g ph">${H.icon('radio')}<p>${r.on ? esc(r.station || 'Radio is on') : 'Radio is off'}</p><div class="bar">${pill('Previous station', 'tune:previous')}${pill('Next station', 'tune:next')}</div></div>`}`;
  };
  // --- the radio's on demand episodes: a section of the radio's page, off until it is switched on behind the dots ---
  let demand = localStorage.cardemand || 'off', dots = false, shelf = null, wanted = null;
  const tellDemand = () => send({ op: 'demand', on: demand == 'on' });
  act.dots = () => { dots = !dots; };
  act.demand = v => { localStorage.cardemand = demand = v; tellDemand(); };
  act.shelf = n => { shelf = shows()[+n]; };
  act.ep = id => { wanted = { id, at: Date.now() }; act.tune('play ' + id); };
  const options = () => dots ? `<div class="g" id="rmore"><div class="li"><div><b>On demand</b><small>Choose from the podcasts and mixes on the game’s radio</small></div>${pill(demand == 'on' ? 'On' : 'Off', 'demand:' + (demand == 'on' ? 'off' : 'on'), demand == 'on')}</div></div>` : '';
  const shows = () => [...new Set((game.demand?.list || []).map(e => e[1]))];
  /** What plays, or what was just chosen and hasn't started yet. */
  const playingNow = () => wanted && Date.now() - wanted.at < 6000 ? wanted.id : cast()?.now;
  const minutes = s => s >= 3600 ? `${s / 3600 | 0} h ${Math.round(s % 3600 / 60)} min` : `${Math.max(1, Math.round(s / 60))} min`;
  const cover = id => id && !lost.has(id) ? `<img class="ep" data-id="${esc(id)}" src="/art/${encodeURIComponent(id)}?k=${window.CAR}" alt="">` : `<div class="ep">${I('mic')}</div>`;
  const episodes = () => {
    const all = game.demand?.list || [], id = playingNow(), names = shows();
    const of = names.includes(shelf) ? shelf : all.find(e => e[0] == id)?.[1] ?? names[0];
    return all.length ? `<div class="bar" id="shelf">${names.map((n, i) => pill(esc(n || 'Others'), 'shelf:' + i, n == of)).join('')}</div><div class="g scr" id="eps">${all.filter(e => e[1] == of).map(e => `<button class="li" data-k="ep-${e[0]}" data-a="ep:${e[0]}" aria-current="${e[0] == id}">${cover(e[4])}<div><b>${esc(e[2])}</b><small>${e[0] == id ? 'Playing' : minutes(e[3])}</small></div>${I(e[0] == id ? 'radio' : 'play', e[0] != id)}</button>`).join('')}</div>`
        : `<div class="g ph">${H.icon('radio')}<p>No episodes to choose from yet. The game adds them as you play.</p></div>`;
  };
  /** The game's word on them: whether the page has to change, not only the seek bar. */
  const heardDemand = was => {
    const now = game.demand, same = was?.now == now?.now && JSON.stringify(was?.list) == JSON.stringify(now?.list);
    if (wanted && (now?.now == wanted.id || Date.now() - wanted.at > 6000)) { wanted = null; return true; }
    if (!same) { if (now?.now != was?.now) { sliding = 0; if (now?.now) shelf = null; } return true; }
    if (was?.at != now?.at) drawSeek();
    return false;
  };

  // On the dashboard it is seen from the driver's seat, so everything is larger.
  const inCar = location.hash == '#screen-game';

  // --- the open apps: two at most, the last used first, each on a display of its own ---
  let open = [], slot = {}, away = false;
  const appOf = v => v == 'store' ? STORE : v.includes('.') ? v : '';
  const use = p => { open = [p, ...open.filter(a => a != p)]; away = false; };
  let info = [null, null, null, null]; // what each website last said of itself
  const site = a => a in slot ? info[slot[a]] : null;
  const last = carRead('carurls', {});
  const toWeb = (what, a, more) => a in slot && send({ op: 'web', do: what, s: slot[a], ...more });
  const launch = p => {
    if (isWeb(p) && !inCar) { // on the PC it is a plain window: the place to sign in, with a real keyboard
      if (window.CARSITES) send({ op: 'signin', url: web(p).url }); else window.open(web(p).url, '_blank');
      return toast('Sign in there if you like. The car stays signed in.');
    }
    if (!(p in slot)) {
      const near = open.filter(a => !dsp.keeps(a)), old = near.length > 1 && !dsp.keeps(p) || open.length > 3 ? near.at(-1) || open.at(-1) : null; // two, and one on another display
      open = open.filter(a => a != old);
      slot[p] = old ? slot[old] : [0, 1, 2, 3].find(n => !open.some(a => slot[a] == n));
      if (old) { delete slot[old]; dsp.closed(old); }
    }
    const fresh = open.includes(p) && info[slot[p]];
    use(p);
    if (!isWeb(p)) return send({ op: 'app', s: slot[p], app: p });
    if (fresh) return;
    info[slot[p]] = null;
    screens[slot[p]].sent = '';
    requestAnimationFrame(() => { if (!(p in slot)) return; screens[slot[p]].measure(); send({ op: 'web', do: 'open', s: slot[p], url: last[p] || web(p).url, w: 1000, h: 600 }); screens[slot[p]].sent = ''; measure(); });
  };
  const close = p => {
    if (media.playing && media.app == p) pause();
    if (isWeb(p)) { toWeb('close', p); screens[slot[p]].release(); info[slot[p]] = null; delete last[p]; localStorage.carurls = JSON.stringify(last); if (media.app == p) media = {}; }
    open = open.filter(a => a != p); delete slot[p]; dsp.closed(p);
    away = true; // the other one does not jump in where this one was
    if (appOf(S.view) == p) S.view = 'home';
  };
  const show = p => { use(p); S.view = p == STORE ? 'store' : p; };
  const mini = () => {
    if (!ready() || away || ['recents', 'settings', 'bar', 'units', 'add', 'fn', 'map', 'tv'].includes(S.view) || guests.is(S.view) || S.view.startsWith('set-') || (S.view == 'car' && !media.playing) || full == 'card' || lent || dsp.solo() || dsp.parts.on()) return '';
    const m = appOf(S.view);
    return open.find(a => a != m && a != dsp.app() && a != dsp.capp()) || '';
  };
  views.recents = () => `<div class="bar"><h2>Open apps</h2>${dsp.parts.can() ? dsp.icon('l4', 'layouts', 'Split the screen') : ''}</div>` + (!ready() ? say() : open.length
    ? `<div id="cards">${open.map(a => `<div class="g card"><div class="hd">${H.icon(a)}<b>${esc(nameOf(a))}</b>${dsp.mover(a)}<button class="x" data-k="x-${a}" data-a="close:${a}" aria-label="Close ${esc(nameOf(a))}">${I('x')}</button></div><div class="shot" data-live="${a}">${dsp.parts.has(a) ? `<p class="empty">In the ${dsp.parts.name(a)}</p>` : a == dsp.app() ? `<p class="empty">On the ${dsp.name()}</p>` : a == dsp.capp() ? '<p class="empty">On the dash cluster</p>' : ''}</div><button class="over" data-k="o-${a}" data-a="show:${a}" aria-label="Open ${esc(nameOf(a))}"></button></div>`).join('')}</div>`
    : '<div class="g"><p class="empty">No apps are open. The last two you use show here.</p></div>');
  const { go } = act;
  act.go = a => { if (!a || !(a in views || A[a]) || dsp.there(a)) return; if (S.view == 'store' && a != 'store') { store = true; send({ op: 'apps' }); } if (a != 'add') find = ''; go(a); if (appOf(a)) { launch(appOf(a)); if (game.panel == 'pad') setTimeout(enter); } };
  act.addweb = a => { webs.push(a); keepWebs(); };
  const pin = (url, name) => {
    const w = { id: 'web.c' + Date.now().toString(36), url, name: (name || hostOf(url)).slice(0, 40) };
    own.push(w); webs.push(w.id); nameWebs(); keepWebs();
    toast(w.name + ' added to your apps');
  };
  act.pin = () => { const i = site(BROWSER); if (i?.url) pin(i.url, i.name); };
  const address = t => { t = t.trim(); return !t ? '' : /^https?:\/\//i.test(t) ? t : /^[^\s/]+\.[^\s]{2,}$/.test(t) ? 'https://' + t : 'https://www.google.com/search?q=' + encodeURIComponent(t); };
  act.site = () => { const u = address($('#newsite').value); if (u && !u.includes('/search?q=')) { pin(u); S.view = 'apps'; } else toast('Type an address such as example.com'); };
  act.rm = a => {
    if (local()) { const was = [...webs]; webs = webs.filter(x => x != a); keepWebs(); return toast(nameOf(a) + ' taken off the car screen', () => { webs = was; keepWebs(); }); } const was = [...added]; added = added.filter(x => x != a); list(); toast(nameOf(a) + ' taken off the car screen', () => { added = was; list(); }); };
  act.add = a => { if (!added.includes(a)) added.push(a); list(); };
  act.reload = () => { failed = false; send({ op: 'apps' }); };
  act.back = v => { const a = v || appOf(S.view); if (isWeb(a)) return toWeb('back', a); if (a in slot) send({ op: 'key', s: slot[a], code: 4 }); };
  act.show = a => { if (dsp.there(a)) return; show(a); if (game.panel == 'pad') setTimeout(enter); };
  act.close = close;
  // One source at a time: the game's radio, or the phone.
  // `said` is what the phone last told us; media.playing also holds what we have just asked for.
  let said = false, pausing = null, back = 0, asked = 0;
  const order = (cmd, at) => isWeb(media.app || '') ? toWeb(cmd, media.app, { at }) : send({ op: 'media', cmd, at });
  const pause = () => {
    if (!said && !media.playing) return;
    order('pause');
    pausing = { at: Date.now(), tries: 1 };
    media = { ...media, playing: false };
  };
  const play = () => { pausing = null; const n = slot[media.app]; if (n != null) chosen(n); order('play'); };
  /** The phone's word on what it plays. A pause is asked for again until the phone has stopped. */
  const heard = m => {
    said = !!m.playing;
    if (!pausing) return m;
    if (!said) { pausing = null; return m; }
    if (pausing.tries > 5) { pausing = null; return m; } // it won't, so the page doesn't pretend
    return { ...m, playing: false };
  };
  const insist = () => {
    if (!pausing || !said || Date.now() - pausing.at < 1000) return;
    if (pausing.tries++ > 5) return;
    pausing.at = Date.now();
    order('pause');
  };
  const tune = cmd => send({ op: 'radio', cmd });
  act.tune = cmd => { if (cmd != 'off') { S.src = 'radio'; pause(); tv.hush(); } tune(cmd); };
  const toPhone = () => { S.src = 'phone'; if (game.radio?.on) { tune('off'); asked = Date.now(); } };
  /** Never both at once: the phone started while the radio plays, or the radio has not gone off yet. */
  const oneOnly = () => {
    insist();
    if (said && !pausing) tv.hush();
    if (tv.loud() && game.radio?.on && Date.now() - asked > 2000) toPhone();
    // Something plays, so the panel and its button are for that, and not for a radio that is off.
    if (said && !pausing && S.src == 'radio' && !game.radio?.on) { S.src = 'phone'; draw(); }
    if (!said || pausing || !game.radio?.on) return;
    if (S.src == 'radio' || Date.now() - asked > 2000) { const was = S.src; toPhone(); if (was == 'radio') draw(); }
  };
  const radio = was => {
    const r = game.radio;
    S.on = !!r?.on;
    if (!r) { S.src = 'phone'; return; }
    if (!r.on || (was?.on && was.station == r.station)) return;
    // On by itself, with the engine or on getting in, is not a choice.
    if (Date.now() < back || (!was && (tv.loud() || said && !pausing))) return toPhone();
    tv.hush();
    S.src = 'radio';
    pause();
  };
  act.pp = () => { if (telly()) return act.tvmute(); if (S.src == 'radio') return act.tune(S.on ? 'off' : 'on'); if (!media.title) return; if (media.playing) return pause(); play(); toPhone(); media = { ...media, playing: true }; };
  act.step = d => {
    if (telly()) return tv.step(d);
    const c = demand == 'on' && cast(), mine = c && c.list.find(e => e[0] == playingNow());
    if (mine) { // the show's next or previous episode
      const all = c.list.filter(e => e[1] == mine[1]), next = all[all.indexOf(mine) + (d > 0 ? 1 : -1)];
      return next ? act.ep(next[0]) : toast(d > 0 ? 'That was the last episode' : 'This is the first episode');
    }
    return S.src == 'radio' ? act.tune(d > 0 ? 'next' : 'previous') : media.title && order(d > 0 ? 'next' : 'previous');
  };
  act.dev = v => {
    if (v == S.dev) return;
    for (const a of [...open]) close(a);
    S.dev = v; media = {}; said = false; pausing = null; away = false;
    send({ op: 'mode', local: local() });
    if (!local()) { state = { s: 'connecting' }; loaded = false; }
    list();
  };
  act.src = v => {
    if (v == S.src) return;
    if (v == 'radio') { if (game.radio) act.tune('on'); else toast('Get in a car to use its radio'); return; }
    toPhone();
    if (media.title && !media.playing) act.pp();
  };

  let all = [];
  function list() {
    A.car[4] = A.map[4] = A.tv[4] = !local(); // on phone apps it always stays, so Edit has nothing to take off
    if (local()) { S.apps = webs.filter(a => A[a]); return; }
    localStorage.carapps = JSON.stringify(added);
    S.apps = added.filter(a => all.includes(a));
    S.apps.splice(3, 0, 'map', 'tv', 'car'); // among the first five, which is what Home shows in the car
    S.apps.push(...Object.keys(A).filter(guests.is));
  }
  function setApps(l) {
    // Something just installed from the Play Store goes straight on the car screen.
    const fresh = store && loaded ? l.filter(x => x[1] != STORE && !names[x[1]]) : [];
    store = false;
    for (const a of all) delete A[a];
    for (const [n, a] of l) { names[a] = n; A[a] = [esc(n), '', '', '']; }
    all = l.map(x => x[1]).filter(a => a != STORE).sort((a, b) => names[a].localeCompare(names[b]));
    for (const [n, a] of fresh) { act.add(a); toast(n + ' added to the car screen'); }
    loaded = true; failed = false;
    list();
  }

  // --- the phone's picture ---
  /** The player over the whole of a display. */
  const card = where => `@ #np{container-type:size;display:grid;grid-template:1fr auto auto auto 1fr/auto minmax(0,1fr);gap:1.2em 3.2em;padding:2.6em;align-items:center}
@ #np .src{display:none}
@ #art{grid-row:1/-1;width:min(38cqw,100cqh);height:auto;aspect-ratio:1;min-height:0;border-radius:2em}
@ #tx{display:block;grid-area:2/2;min-width:0}
@ #tl{display:block;grid-area:3/2}.radio:not(.cast) #np #tl{display:none}
@ #tt{font-size:min(8cqw,17cqh)}@ #ta{font-size:min(4cqw,8.5cqh);margin-top:.4em}@ .tm{font-size:min(3cqw,6cqh)}
@ .ct{flex-direction:row;justify-content:flex-start;gap:2.4em;grid-area:4/2}@ .ct button{font-size:min(2.6cqw,4.4cqh)}
@container (max-aspect-ratio:1){@ #art{grid-area:1/1/2/3;width:min(100cqw,36cqh);justify-self:center;align-self:end}@ #tx{grid-area:2/1/3/3;text-align:center}@ #tl{grid-area:3/1/4/3}@ .ct{grid-area:4/1/5/3;justify-content:center}}`.replaceAll('@', where);
  const css = document.createElement('style');
  css.textContent = ':is(#slot,#slot2,[id^=slotp]){flex:1;min-height:0;border-radius:1.8em;overflow:hidden;background:#000}:is(#slot,#slot2,[id^=slotp]) canvas{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;display:block;touch-action:none}:is(#slot,#slot2,[id^=slotp]) canvas:focus-visible{outline-offset:-3px}.bar .pill:focus-visible{outline-offset:-3px}'
    + '#slot,#slot2,[id^=slotp],.shot,#mini .in{position:relative}.shot canvas,#mini canvas{width:100%;height:100%;object-fit:contain;display:block}'
    + 'body.only #s{aspect-ratio:auto;width:100vw;height:100vh}';
  css.textContent += `
.early{display:flex;gap:1em;align-items:stretch}.early>.li{flex:1;min-width:0}.early>.app{flex:none;width:7em}
#s#s.full{grid-template:minmax(0,1fr)/minmax(0,1fr)}
#s#s.full #dock{display:none}
#s.full:not(.vid) #view{display:none}
#s#s.full.vid #np,#s.full.vid .bar{display:none}
#s#s.vtop{grid-template:auto minmax(0,1fr) auto/minmax(0,1fr)}#s#s.vtop #view{margin:-1em -1em 0;gap:.8em}#s.vtop #view .bar{display:none}#s#s.vtop :is(#slot,.tvs){flex:none;width:100%;height:auto;aspect-ratio:var(--vs,1.778);border-radius:0}#s.vtop .tvc{margin:0 1em}#s.vtop .hop{display:none}
#s#s#s#s.vtop:not(.nonp) #np{display:grid;grid-template:minmax(0,1fr) auto auto minmax(0,1fr)/auto minmax(0,1fr);gap:.5em 1.6em;padding:1em;align-items:center;container-type:size;border-radius:1.8em}#s#s#s#s.vtop:not(.nonp) #np .src{display:none}
#s#s#s#s.vtop:not(.nonp) #art{grid-area:1/1/5/2;width:min(42cqw,100cqh);height:auto;aspect-ratio:1;max-height:none;border-radius:1.2em}#s#s#s#s.vtop:not(.nonp) #tx{grid-area:1/2/2/3;align-self:end;margin:0}#s#s#s#s.vtop:not(.nonp) #tt{font-size:1.7em}#s#s#s#s.vtop:not(.nonp) #ta{font-size:1.2em}
#s#s#s#s.vtop:not(.nonp) .ct{grid-area:2/2/3/3;margin:0;justify-content:center;flex-direction:row}#s#s#s#s.vtop:not(.nonp) #tl{grid-area:3/2/4/3;display:none;margin:0}@container (min-height:11em){#s#s#s#s.vtop:not(.nonp) #tl:not([hidden]){display:grid}}
#s#s.full.vid{padding:0}#s#s.full.vid #view{align-self:stretch}#s.full.vid #slot{border-radius:0}
${card('#s#s.full')}${card('#s2#s2.card')}
#np{container-type:inline-size}#art{max-height:100cqw}:is(#s#s.full,#s2#s2.card) #art{max-height:none}#np .ct{margin-top:auto}:is(#s#s.full,#s2#s2.card) .ct{margin-top:0}
#tt,#ta{display:block;white-space:nowrap;overflow:hidden;text-overflow:clip}#tt i,#ta i{font-style:normal;display:inline-block;will-change:transform}
#art .logo{inset:9%;width:82%;height:82%}#art .logo.cover{inset:0;width:100%;height:100%}
#shelf{flex-wrap:wrap}#eps .li{text-align:left}#eps .li>div:not(.ep){flex:1;min-width:0}#eps .li b{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;display:block}#eps [aria-current=true]{background:rgba(var(--lift),.149)}#eps svg{font-size:1.5em;flex:none}
.ep{width:3.4em;height:3.4em;flex:none;border-radius:.7em;object-fit:cover;background:rgba(var(--lift),.149)}#eps div.ep{flex:none;display:grid;place-items:center}#art:has(.logo){background:linear-gradient(160deg,#31454f,#0d171c)}
:is(#s#s.full,#s2#s2.card) #seek{font-size:1.4em}
#art img{position:absolute;inset:0;width:100%;height:100%;object-fit:contain}#art .bk{object-fit:cover;filter:blur(1.4em) brightness(.7);transform:scale(1.2)}#art .bk.ready{filter:none;transform:none}#art .bk.bars{transform:scale(1.6)}
#art{container-type:size}#art img.bars:not(.bk){inset:0;margin:auto;width:min(100cqw,181cqh);height:auto;aspect-ratio:1.81;object-fit:cover}
#bar{display:none}
#seek{appearance:none;display:block;width:100%;height:1.6em;margin:0;background:none;cursor:pointer}
#seek::-webkit-slider-runnable-track{height:.4em;border-radius:1em;background:linear-gradient(90deg,#fff var(--at),rgba(var(--lift),.251) var(--at))}
#seek::-webkit-slider-thumb{appearance:none;width:1.3em;height:1.3em;margin-top:-.45em;border-radius:50%;background:#fff;box-shadow:0 1px 4px #0006}
#seek:not(:hover,:focus,:active)::-webkit-slider-thumb{visibility:hidden}
#np{isolation:isolate}#np.mood::before{content:'';position:absolute;inset:0;z-index:-1;border-radius:inherit;background:linear-gradient(165deg,rgba(var(--art),.86),rgba(var(--art2),.8) 75%);box-shadow:inset 0 1px 0 rgba(var(--lift),.25),inset 0 0 0 1px rgba(var(--lift),.09)}
#np .src{background:rgba(0,0,0,.2);padding:.25em}#np .src button{color:var(--dim)}#np .src [aria-pressed=true]{background:rgba(var(--lift),.2);color:var(--ink);box-shadow:inset 0 0 0 1px rgba(var(--lift),.12)}
#art{border-radius:1.2em;box-shadow:0 .7em 1.8em #0005}#tt{font-weight:700;letter-spacing:-.01em}#np.mood #ta,#np.mood .tm,#np.mood .src button:not([aria-pressed=true]){color:rgba(var(--lift),.8)}
.ct{justify-content:center;gap:1.6em}.ct .pp{box-shadow:0 .4em 1.2em #0004}.radio:not(.cast) #np #tl{display:none}
#seek:disabled{cursor:default;opacity:1}#seek:disabled::-webkit-slider-thumb{visibility:hidden}
#float{position:absolute;pointer-events:none;z-index:3}
#mini{position:absolute;pointer-events:auto;display:flex;flex-direction:column;border-radius:1.4em;overflow:hidden;background:rgba(var(--deep,6,26,31),.88);box-shadow:inset 0 0 0 1px rgba(var(--lift),.251),0 1em 3em #0009;touch-action:none}
#mini[hidden]{display:none}
.hd{display:flex;align-items:center;gap:.7em;padding:.5em .6em .5em .9em;flex:none}
.hd b{flex:1;font-size:1.15em;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.hd .ic{width:2em;height:2em;border-radius:.6em}.hd .ic svg{font-size:1em}.hd .ic b{font-size:1.1em!important}
.hd button{width:2.8em;height:2.8em;border-radius:50%;display:grid;place-items:center;flex:none}.hd button:hover{background:rgba(var(--lift),.149)}.hd button svg{font-size:1.4em}
#mini .hd{cursor:move}#mini .in{flex:1;min-height:0;background:#000}
#mini .sz{position:absolute;width:2em;height:2em;touch-action:none}
#mini .sz[data-c=se]{right:0;bottom:0;cursor:nwse-resize}#mini .sz[data-c=nw]{left:0;top:0;cursor:nwse-resize;width:.8em;height:.8em}
#mini .sz[data-c=sw]{left:0;bottom:0;cursor:nesw-resize}#mini .sz[data-c=ne]{right:0;top:0;cursor:nesw-resize;width:.8em;height:.8em}
#mini .sz[data-c=se]::after{content:'';position:absolute;right:.5em;bottom:.5em;width:.8em;height:.8em;border:solid #fff;border-width:0 .2em .2em 0;border-radius:0 0 .4em 0;filter:drop-shadow(0 0 2px #000)}
#hint{position:absolute;z-index:4;left:0;bottom:0;height:2.5em;max-width:100%;overflow:hidden;align-items:center;display:flex;gap:1.4em;padding:0 1.1em;border-radius:2em;background:rgba(var(--deep,4,22,27),.92);font-size:1.1em;font-weight:500;white-space:nowrap;visibility:hidden;pointer-events:none}.strip #hint{background:none;padding:0 .6em}#s.strip:not(.vid) #view{padding-bottom:3.7em}#s2.strip:not(.vid){padding-bottom:4.2em}#s2>#hint{left:1em;bottom:.7em}#s.strip #toast{left:8em;bottom:.9em;transform:none;padding:.4em 1.2em}#s.strip.left #toast{left:auto;right:8em}#s.strip:has(#toast:not([hidden])) #hint{visibility:hidden}
input[type=range].grab{outline:.25em solid var(--good)!important;outline-offset:.3em;border-radius:1em}#hint.on{visibility:visible}#hint span{display:flex;align-items:center;gap:.5em}
#hint .k{font-style:normal;font-weight:700;font-size:.85em;min-width:1.7em;height:1.7em;border-radius:1em;display:grid;place-items:center;background:var(--on);color:var(--onink)}#hint .k.w{padding:0 .5em}
:is(#s,#s2).pad :focus{outline:.28em solid #fff;outline-offset:.2em;box-shadow:0 0 1.6em rgba(var(--lift),.451);border-radius:1.4em}
:is(#s,#s2).pad #dock :focus,:is(#s,#s2).pad .pill:focus,:is(#s,#s2).pad .li:focus,:is(#s,#s2).pad .over:focus,:is(#s,#s2).pad canvas:focus,:is(#s,#s2).pad #art:focus{outline-offset:-.28em}
:is(#s,#s2).pad #dock [aria-current=true]:focus{outline-offset:.25em}:is(#s,#s2).pad canvas:focus{border-radius:1.8em}:is(#s,#s2).pad .ct :focus{border-radius:50%}:is(#s,#s2).pad #seek:focus{outline:0;box-shadow:none}:is(#s,#s2).pad #seek:focus::-webkit-slider-thumb{box-shadow:0 0 0 .3em rgba(var(--lift),.502)}
#cards{flex:1;min-height:0;display:grid;grid-template-columns:1fr 1fr;gap:1em}
.card{display:flex;flex-direction:column;overflow:hidden}.card .shot{flex:1;min-height:0;background:#000}
.card .over{position:absolute;inset:3.8em 0 0;border-radius:0 0 1.8em 1.8em}.card .over:focus-visible{outline-offset:-3px}
#np{view-transition-name:np}#slot{view-transition-name:slot}
[data-a^='keys:'][data-want]:not([aria-pressed=true]){box-shadow:inset 0 0 0 .18em var(--on)}
::view-transition-group(*){animation-duration:.35s}`;
  document.head.append(css);
  const role = p => !p ? '' : dsp.parts.has(p) ? 'part' : p == dsp.app() ? 'other' : p == dsp.capp() ? 'cluster' : p == appOf(S.view) ? 'main' : p == mini() ? 'mini' : '';
  class Screen {
    constructor(n) {
      this.n = n; this.sent = ''; this.dec = null; this.codec = ''; this.down = new Set();
      this.cv = Object.assign(document.createElement('canvas'), { tabIndex: 0, width: 1240, height: 952 });
      this.cv.setAttribute('aria-label', 'Phone app');
      this.g = this.cv.getContext('2d', { alpha: false });
      this.input();
    }
    get web() { return isWeb(this.app); }
    /** Shows a website's window, which the browser shares with this page. */
    async caught(stream) {
      this.release();
      this.stream = stream;
      const [v] = stream.getVideoTracks();
      if (stream.getAudioTracks().length) hearSite(stream);
      // Without this page, its sound would come out of the PC itself.
      for (const t of stream.getTracks()) t.onended = () => { if (this.stream == stream) send({ op: 'web', do: 'lost', s: this.n }); };
      const from = new MediaStreamTrackProcessor({ track: v }).readable.getReader();
      for (;;) {
        const { value, done } = await from.read();
        if (done) return;
        if (this.cv.isConnected) this.frame(value); else value.close();
      }
    }
    /** Shows a website that the program has: its pictures come as they are. */
    watch() {
      this.release();
      const w = this.view = new WebSocket(`ws://${location.host}/site${this.n}?k=${window.CAR}`);
      w.binaryType = 'arraybuffer';
      this.rate = 0;
      w.onmessage = ({ data }) => {
        if (this.view != w || !this.cv.isConnected) return;
        const [codedWidth, codedHeight] = new Uint32Array(data, 0, 2);
        this.frame(new VideoFrame(new Uint8Array(data, 16), { format: 'I420', codedWidth, codedHeight, timestamp: 0, colorSpace: { primaries: 'bt709', transfer: 'bt709', matrix: 'bt709', fullRange: false } }));
      };
      w.onclose = () => { if (this.view == w) setTimeout(() => this.view == w && this.watch(), 500); };
      this.film(30); measure();
    }
    /** A website that doesn't show is hardly filmed. */
    film(n) {
      if (this.view) { if (this.rate != n) { this.rate = n; send({ op: 'web', do: 'rate', s: this.n, n }); } return; }
      const t = this.stream?.getVideoTracks()[0], as = n + ' ' + this.sent;
      if (!t || t.as == as) return;
      t.as = as; t.n = n;
      t.applyConstraints(this.limits(n)).catch(() => {});
    }
    /** With room to spare, the browser would draw and film the website at up to twice its size. */
    limits(n) {
      const [w, h] = this.sent.split('x').map(Number);
      return { width: { max: w || 1000 }, height: { max: h || 600 }, frameRate: { max: n } };
    }
    release() { this.stream?.getTracks().forEach(t => t.stop()); this.stream = null; const v = this.view; this.view = null; v?.close(); this.blank(); }
    get app() { return open.find(a => slot[a] == this.n) || ''; }
    /** Puts the picture where its app shows now. */
    place() {
      const a = this.app, r = a && role(a);
      const to = r == 'part' ? dsp.parts.slot(a) : r == 'other' ? $('#slot2') : r == 'cluster' ? $('#slot3') : r == 'main' ? $('#slot') : r == 'mini' ? $('#mini .in') : S.view == 'recents' && [...document.querySelectorAll('.shot')].find(e => e.dataset.live == a);
      if (!to) return this.cv.remove();
      if (this.cv.parentNode != to) { const f = document.activeElement == this.cv; to.append(this.cv); if (f) this.cv.focus({ preventScroll: true }); }
    }
    /** A steady width keeps text the same size in any window; only the shape follows the layout. */
    measure() {
      const r = this.cv.parentNode?.getBoundingClientRect(), as = this.app && role(this.app);
      if (!as || !r?.width || !r.height || drag) return;
      // A website gets a window near its size here, so that its text stays readable.
      // On a display drawn larger or smaller than by itself it has the same size, and only its points are finer or coarser.
      const by = this.web ? dsp.scale(as) : 1;
      const w = this.web ? Math.min(2560, Math.max(['mini', 'cluster', 'part'].includes(as) ? 560 : 800, Math.round(r.width / by * (as == 'cluster' || (as == 'other' ? dsp.full() : full || dsp.parts.isFull(this.app)) ? 1 : 1.25) / 8) * 8)) : as == 'mini' ? 720 : 1240, h = Math.min(2560, Math.max(200, Math.round(w * r.height / r.width / 8) * 8));
      const k = Math.min(by, 4096 / Math.max(w, h)), [pw, ph] = [w, h].map(n => Math.round(n * k / 2) * 2);
      if (this.sent != pw + 'x' + ph || this.by != k) { this.sent = pw + 'x' + ph; this.by = k; send({ op: 'size', s: this.n, w: pw, h: ph, k: Math.round(k * 100), web: this.web }); this.film((this.view ? this.rate : this.stream?.getVideoTracks()[0]?.n) || 30); }
    }
    blank() { this.g.fillRect(0, 0, this.cv.width, this.cv.height); }
    drop() { if (this.dec && this.dec.state != 'closed') this.dec.close(); this.dec = null; this.codec = ''; }
    connect() {
      this.ws = new WebSocket(`ws://${location.host}/video${this.n}?k=${window.CAR}`);
      this.ws.binaryType = 'arraybuffer';
      this.ws.onmessage = e => this.packet(e.data);
      this.ws.onclose = () => { this.drop(); setTimeout(() => this.connect(), 1000); };
    }
    packet(data) {
      const b = new Uint8Array(data);
      if (b[0] == 0) return this.drop(); // a new size: the next picture is a key frame
      const key = b[0] == 2;
      if (key) {
        const c = codecOf(b.subarray(9));
        if (c && (c != this.codec || !this.dec)) {
          this.drop();
          this.dec = new VideoDecoder({ output: f => this.frame(f), error: x => { console.warn('video', x.message); this.dec = null; this.ws.close(); } });
          this.dec.configure({ codec: this.codec = c, optimizeForLatency: true });
        }
      }
      this.dec?.decode(new EncodedVideoChunk({ type: key ? 'key' : 'delta', timestamp: Number(new DataView(data).getBigUint64(1)), data: b.subarray(9) }));
    }
    frame(f) {
      const { cv } = this;
      if (cv.width != f.displayWidth || cv.height != f.displayHeight) { cv.width = f.displayWidth; cv.height = f.displayHeight; }
      this.g.drawImage(f, 0, 0); f.close();
    }
    at(e) {
      const { cv } = this, r = cv.getBoundingClientRect(), k = Math.min(r.width / cv.width, r.height / cv.height);
      const x = (e.clientX - r.left - (r.width - cv.width * k) / 2) / k, y = (e.clientY - r.top - (r.height - cv.height * k) / 2) / k;
      return { x: Math.round(Math.max(0, Math.min(cv.width - 1, x))), y: Math.round(Math.max(0, Math.min(cv.height - 1, y))), w: cv.width, h: cv.height };
    }
    input() {
      const { cv, down } = this, say = m => send({ s: this.n, web: this.web, ...m });
      const touch = (e, a) => { const p = this.at(e); this.low = p.y > p.h / 2; say({ op: 'touch', a, id: e.pointerId, ...p }); };
      cv.addEventListener('pointerdown', e => { if (e.button) return; cv.setPointerCapture(e.pointerId); chosen(this.n); down.add(e.pointerId); touch(e, 0); });
      cv.addEventListener('pointermove', e => down.has(e.pointerId) ? touch(e, 2) : this.web && touch(e, 3));
      for (const t of ['pointerup', 'pointercancel']) cv.addEventListener(t, e => down.delete(e.pointerId) && touch(e, 1));
      cv.addEventListener('wheel', e => { e.preventDefault(); say({ op: 'scroll', v: -e.deltaY / (e.deltaMode ? 3 : 100), ...this.at(e) }); }, { passive: false });
      cv.addEventListener('contextmenu', e => { e.preventDefault(); this.web ? act.back(this.app) : say({ op: 'key', code: 4 }); });
      cv.addEventListener('keydown', e => {
        e.stopPropagation(); chosen(this.n);
        if (e.key == 'Home') { e.preventDefault(); return dsp.inOther() ? $('#v2 button').focus() : $('#dock button').focus(); }
        if (this.web && e.key == 'Escape') { e.preventDefault(); return act.back(this.app); }
        if (KEYS[e.key]) { e.preventDefault(); return say({ op: 'key', code: KEYS[e.key], name: e.key }); }
        if ([...e.key].length == 1 && !e.ctrlKey && !e.altKey && !e.metaKey) { e.preventDefault(); say({ op: 'text', text: e.key }); }
      });
      cv.addEventListener('paste', e => {
        const t = [...e.clipboardData.getData('text')];
        for (let i = 0; i < t.length; i += 70) say({ op: 'text', text: t.slice(i, i + 70).join('') });
      });
    }
  }
  const KEYS = { Escape: 4, ArrowUp: 19, ArrowDown: 20, ArrowLeft: 21, ArrowRight: 22, Tab: 61, Enter: 66, Backspace: 67 };
  const codecOf = b => {
    for (let i = 0; i + 7 < b.length && i < 512; i++)
      if (!b[i] && !b[i + 1] && b[i + 2] == 1 && (b[i + 3] & 31) == 7)
        return 'avc1.' + [b[i + 4], b[i + 5], b[i + 6]].map(x => x.toString(16).padStart(2, '0')).join('');
  };
  const measure = () => screens.forEach(s => s.measure());

  // --- the miniplayer: the other open app, in a window that stays between the side panels ---
  const float = document.createElement('div');
  float.id = 'float';
  const hint = document.createElement('div');
  hint.id = 'hint';
  hint.setAttribute('aria-hidden', 'true');
  float.innerHTML = `<div id="mini" hidden><div class="hd"></div><div class="in"></div>${['nw', 'ne', 'sw', 'se'].map(c => `<i class="sz" data-c="${c}"></i>`).join('')}</div>`;
  $('#s').append(float);
  float.append(hint);
  const box = $('#mini');
  let at = { x: .56, y: .12, w: .42, h: .5 }, drag = null, head = '';
  try { at = { ...at, ...JSON.parse(localStorage.carmini || '{}') }; } catch {}
  const fit = () => {
    const W = float.clientWidth, H0 = float.clientHeight, em = parseFloat($('#s').style.fontSize) || 12;
    at.w = Math.min(1, Math.max(Math.min(1, 15 * em / W), at.w)); at.h = Math.min(1, Math.max(Math.min(1, 12 * em / H0), at.h));
    at.x = Math.min(1 - at.w, Math.max(0, at.x)); at.y = Math.min(1 - at.h, Math.max(0, at.y));
    Object.assign(box.style, { left: at.x * 100 + '%', top: at.y * 100 + '%', width: at.w * 100 + '%', height: at.h * 100 + '%' });
  };
  const drawMini = () => {
    const a = mini();
    box.hidden = !a;
    const v = $('#s').classList.contains('vid') ? $('#s') : $('#view');
    Object.assign(float.style, v.id == 's' ? { left: 0, top: 0, width: '100%', height: '100%' } : { left: v.offsetLeft + 'px', top: v.offsetTop + 'px', width: v.offsetWidth + 'px', height: v.offsetHeight + 'px' });
    if (!a) { head = ''; return; }
    const key = a + dsp.name() + dsp.two() + dsp.dash();
    if (head != key) {
      head = key;
      $('#mini .hd').innerHTML = `${H.icon(a)}<b>${esc(nameOf(a))}</b>${keysFor(a).replace('pill ico', '')}${dsp.two() ? `<button data-a="move:${a}" aria-label="${dsp.high() ? 'Snap' : 'Move'} ${esc(nameOf(a))} to the ${dsp.name()}">${I(dsp.high() ? 'half' : 'swap')}</button>` : ''}${dsp.dash() ? `<button data-a="dash:${a}" aria-label="Show ${esc(nameOf(a))} on the dash cluster">${I('dash')}</button>` : ''}<button data-a="show:${a}" aria-label="Make ${esc(nameOf(a))} the main app">${I('big')}</button><button data-a="close:${a}" aria-label="Close ${esc(nameOf(a))}">${I('x')}</button>`;
    }
    fit();
  };
  box.addEventListener('pointerdown', e => {
    const c = e.target.dataset.c;
    if (e.button || (!c && (!e.target.closest('.hd') || e.target.closest('button')))) return;
    e.preventDefault();
    box.setPointerCapture(e.pointerId);
    drag = { c, x: e.clientX, y: e.clientY, from: { ...at } };
  });
  box.addEventListener('pointermove', e => {
    if (!drag) return;
    const dx = (e.clientX - drag.x) / float.clientWidth, dy = (e.clientY - drag.y) / float.clientHeight, f = drag.from, c = drag.c;
    const em = parseFloat($('#s').style.fontSize), mw = Math.min(1, 15 * em / float.clientWidth), mh = Math.min(1, 12 * em / float.clientHeight);
    if (!c) { at.x = f.x + dx; at.y = f.y + dy; dsp.dropping(mini(), e.clientY); }
    else {
      const l = c[1] == 'w' ? Math.min(f.x + f.w - mw, Math.max(0, f.x + dx)) : f.x, r = c[1] == 'e' ? Math.max(f.x + mw, Math.min(1, f.x + f.w + dx)) : f.x + f.w;
      const t = c[0] == 'n' ? Math.min(f.y + f.h - mh, Math.max(0, f.y + dy)) : f.y, b = c[0] == 's' ? Math.max(f.y + mh, Math.min(1, f.y + f.h + dy)) : f.y + f.h;
      at = { x: l, y: t, w: r - l, h: b - t };
    }
    fit();
  });
  for (const t of ['pointerup', 'pointercancel']) box.addEventListener(t, e => {
    if (!drag) return;
    const { c, from } = drag;
    drag = null;
    if (!c && dsp.dropping(mini(), e.clientY, true)) at = from;
    localStorage.carmini = JSON.stringify(at); measure();
  });

  // --- the seek bar ---
  const seek = Object.assign(document.createElement('input'), { type: 'range', id: 'seek', min: 0, step: 1 });
  seek.setAttribute('aria-label', 'Position');
  let sliding = 0;
  const clock = s => (s >= 3600 ? (s / 3600 | 0) + ':' + String((s / 60 | 0) % 60).padStart(2, '0') : s / 60 | 0) + ':' + String(s % 60 | 0).padStart(2, '0');
  const drawSeek = () => {
    const c = !telly() && cast();
    for (const d of [$('#s'), dsp.el]) d.classList.toggle('cast', !!c);
    seek.style.visibility = telly() || S.src == 'radio' && !c ? 'hidden' : '';
    if (telly()) { $('#t1').textContent = $('#t2').textContent = ''; return; }
    if (S.src == 'radio' && !c) { $('#t1').textContent = $('#t2').textContent = ''; if (!S.on) $('#ta').textContent = ''; return; }
    const d = c ? c.of : media.dur || 0, place = c ? c.at : media.at, held = Date.now() < sliding;
    seek.max = Math.max(1, Math.round(d)); seek.disabled = !d || !c && media.seek === false;
    if (!held) seek.value = d ? place : 0;
    seek.style.setProperty('--at', d ? seek.value / d * 100 + '%' : '0%');
    seek.setAttribute('aria-valuetext', clock(+seek.value));
    $('#t1').textContent = c || media.title ? clock(held ? +seek.value : place || 0) : '';
    $('#t2').textContent = d ? clock(d) : '';
  };
  // --- the controller: the game says when it holds the panel, and sends keys ---
  H.stops = '.hop, #dock button, :is(#view,#v2,.part) button, :is(#view,#v2,.part) input, :is(#slot,#slot2,[id^=slotp]) canvas, #layouts button, #mini button, #split button, #snap button, #ask button, #np button, #np input, #kb button, #pick button, #sb:not(.ed) input, #sb:not(.ed) button, .xf:not([hidden])';
  const LABELS = { select: 'A', back: 'B', menu: 'Y', play: 'X', cursor: 'R3' };
  const key = k => esc(game.labels?.[k] || LABELS[k]);
  const btn = (k, t) => `<span><i class="k${k.length > 1 ? ' w' : ''}">${k}</i>${t}</span>`;
  const nameFor = e => {
    const t = (e.getAttribute('aria-label') || (e.querySelector(e.matches('.li') ? 'b' : ':scope.app>span') || e).textContent || e.placeholder || '').trim();
    return t.length > 26 ? t.slice(0, 25) + '…' : t;
  };
  let faded = 0, seenBy = null, hints = localStorage.carhints || 'on';
  act.hints = v => { localStorage.carhints = hints = v; };
  /** The hints have a strip of their own under the page, so that they never cover a button. A website keeps its size:
   *  there they only show for a moment, when the highlight comes to it. */
  const drawHint = () => {
    const p = game.panel, e = document.activeElement, app = e?.tagName == 'CANVAS';
    const there = dsp.inOther(), host = there ? dsp.el : float, asks = maps.asking();
    if (app && e != seenBy) faded = Date.now() + 4000;
    seenBy = e;
    let moved = false;
    for (const [d, on] of [[$('#s'), !!(p && !there || asks) && hints != 'off' | asks], [dsp.el, !!p && there && hints != 'off']]) {
      d.classList.toggle('pad', p == 'pad');
      const strip = !!on && !d.querySelector(d == dsp.el ? '#slot2' : '#view #slot');
      if (d.classList.contains('strip') != strip) { d.classList.toggle('strip', strip); moved = true; }
    }
    if (moved) { drawMini(); requestAnimationFrame(measure); }
    if (hint.parentNode != host) host.append(hint);
    const strip = (there ? dsp.el : $('#s')).classList.contains('strip');
    hint.classList.toggle('on', !!p && hints != 'off' && !(there ? dsp.full() : full) && !(asks && !there) && (strip || Date.now() < faded));
    if (!p) return;
    if (p == 'cursor') { hint.innerHTML = btn(key('select'), 'Press or drag') + btn(key('back'), 'Back'); return; }
    hint.innerHTML = (app ? btn(key('select'), 'Select') + btn(key('back'), 'Back') + btn(key('menu'), 'Leave app') + btn(key('cursor'), 'Cursor')
      : maps.looking() ? btn('◄►', 'Move the map') + btn(key('select'), 'Drop a pin') + btn(key('back'), 'Back to the car')
      : e?.type == 'range' ? (H.grab() ? btn('◄►', esc(nameFor(e))) + btn(key('select'), 'Done') : btn(key('select'), 'Change ' + esc(nameFor(e).toLowerCase())) + btn(key('menu'), 'Menu'))
        : btn(key('select'), esc(e?.closest?.('.dsp') ? nameFor(e) : 'Select')) + btn(key('play'), S.src == 'radio' ? (S.on ? 'Radio off' : 'Radio on') : media.playing ? 'Pause' : 'Play') + btn(key('menu'), 'Menu'));
  };
  const setPanel = was => {
    if (game.panel == was) return;
    touched = Date.now(); faded = Date.now() + 4000;
    if (game.panel && full && !big) setFull('');
    if (game.panel == 'pad' && !document.activeElement?.closest('.dsp')) enter();
    if (!game.panel) document.activeElement?.blur();
    drawHint();
  };
  // Off with the engine, or when the player is too far away to hear it: what plays stops, and carries on after.
  let running = false, stopped = '';
  const power = () => {
    const now = game.power !== false && (game.hear ?? !!game.engine);
    if (!inCar || now == running) { if (inCar && !now && said && isWeb(media.app || '') && !pausing) { stopped = media.app; pause(); } return; }
    running = now;
    if (!now) {
      stopped = media.playing ? media.app : '';
      if (stopped) pause();
    } else {
      if (stopped && stopped == media.app && !media.playing) { play(); back = Date.now() + 4000; }
      stopped = '';
    }
    touched = Date.now();
    draw();
  };
  /** Where the highlight starts: in the app that shows, or on the first thing in the page. */
  const enter = () => {
    if (dsp.solo()) return $('#view button').focus();
    const s = screens.find(s => s.app && s.app == appOf(S.view));
    (s && s.cv.isConnected ? s.cv : guests.frameIn($('#view')) || $('#view button') || $('#dock button')).focus();
    drawHint();
  };
  // A slider is taken hold of first: until then left and right move on to the next thing.
  let grab = '';
  const sliderName = e => e.dataset.k || e.id || 'bar-' + e.dataset.v;
  const held = () => { for (const e of document.querySelectorAll('.dsp input[type=range]')) e.classList.toggle('grab', !!grab && sliderName(e) == grab); };
  const hold = k => { grab = k; held(); drawHint(); };
  H.grab = () => { const f = document.activeElement; return grab && f?.type == 'range' && sliderName(f) == grab ? f : null; };
  addEventListener('focusin', e => { if (grab && sliderName(e.target) != grab) hold(''); });
  addEventListener('pointerdown', e => { if (grab && e.target.type != 'range') hold(''); });
  addEventListener('click', e => { if (e.target.type == 'range') hold(sliderName(e.target)); });
  const PAD = { F13: () => { S.view = 'recents'; draw(); ([...document.querySelectorAll('#view .over')].at(-1) || $('#dock button')).focus(); }, F14: () => act.pp(), F15: () => act.step(-1), F16: () => act.step(1), F18: () => dsp.inOther() ? enter() : dsp.enterOther() };
  addEventListener('keydown', e => {
    if (maps.key(e)) { e.preventDefault(); e.stopImmediatePropagation(); return drawHint(); }
    if (game.panel) setTimeout(drawHint);
    const f = document.activeElement;
    if (PAD[e.key]) { e.preventDefault(); e.stopPropagation(); PAD[e.key](); if (e.key != 'F13' && e.key != 'F18') draw(); }
    else if (f?.type == 'range' && e.key == 'Enter') { e.preventDefault(); e.stopPropagation(); hold(grab == sliderName(f) ? '' : sliderName(f)); }
    else if (grab && e.key == 'Escape') { e.preventDefault(); e.stopPropagation(); hold(''); }
    else if (grab && (e.key == 'ArrowUp' || e.key == 'ArrowDown')) { e.preventDefault(); e.stopPropagation(); }
    else if (e.key == 'Home' && f?.tagName != 'INPUT') { e.preventDefault(); e.stopPropagation(); [dsp.inOther() && $('#v2 button'), $('#dock [aria-current=true]'), $('#dock button'), $('#view button')].find(b => b?.offsetParent)?.focus(); }
    else if (e.key == 'Escape' && f?.tagName != 'CANVAS' && $('#kb').hidden && $('#pick').hidden) { // back from a page of ours
      e.preventDefault();
      if (dsp.inOther()) return enter();
      if (S.view != 'home') { act.go(S.view == 'bar' || S.view == 'units' || S.view.startsWith('set-') ? 'settings' : 'home'); draw(); }
    } else if (f == seek && grab && (e.key == 'ArrowLeft' || e.key == 'ArrowRight')) {
      e.preventDefault(); e.stopPropagation();
      seek.value = +seek.value + (e.key == 'ArrowLeft' ? -10 : 10);
      seek.dispatchEvent(new Event('change'));
    }
  }, true);

  // The clock is the game's, never this PC's.
  let game = {};
  const drawClock = () => {
    const c = $('#clock'), known = game.min != null;
    if (!c) return;
    // Only when it changes: writing the same text again would still draw the page again.
    const put = (e, t) => { if (e.textContent != t) e.textContent = t; };
    put(c, known ? os.clock(game.min) : '--:--');
    put($('#date'), !known ? 'Waiting for the game' : game.day == null ? '' : new Date(2026, 0, 4 + game.day).toLocaleDateString([], { weekday: 'long' }));
  };
  // A new address takes the place of the old one.
  let came = 0;
  document.addEventListener('focusin', e => { if (e.target.id == 'addr') { came = Date.now(); e.target.select(); } });
  document.addEventListener('pointerup', e => { if (e.target.id == 'addr' && Date.now() - came < 600) setTimeout(() => e.target.select()); });
  document.addEventListener('keydown', e => {
    if (e.key != 'Enter' || e.target.id != 'addr') return;
    const u = address(e.target.value);
    if (u) { toWeb('go', BROWSER, { url: u }); e.target.blur(); setTimeout(enter); }
  });
  H.ticked = () => { for (const d of [$('#s'), dsp.el]) d.classList.toggle('radio', S.src == 'radio'); drawSeek(); drawClock(); drawHint(); roll(); };
  seek.addEventListener('input', () => { sliding = Date.now() + 60000; drawSeek(); });
  seek.addEventListener('change', () => {
    if (cast()) { sliding = Date.now() + 2500; tune('seek ' + Math.min(+seek.value, +seek.max - 1)); drawSeek(); return; }
    media = { ...media, at: +seek.value };
    sliding = Date.now() + 1200; // until the phone has caught up
    order('seek', +seek.value);
    drawSeek();
  });

  H.hold = () => ready() && $('#slot') && $('#slot').dataset.app == appOf(S.view);
  H.drawn = () => {
    const f = document.activeElement == document.body && seekFocus;
    $('#tl').prepend(seek);
    tint();
    if (f) seek.focus({ preventScroll: true });
    dsp.drawn();
    letters();
    os.drawn(full);
    fn.paint();
    maps.drawn();
    tv.drawn();
    guests.drawn();
    glass();
    drawMini();
    held();
    screens.forEach(s => s.place());
    requestAnimationFrame(() => { measure(); guests.fit(); });
  };
  let seekFocus = false;
  seek.addEventListener('focus', () => { seekFocus = true; });
  addEventListener('focusin', e => { if (e.target != seek) seekFocus = false; });
  if (inCar) css.textContent += '.row{grid-template-columns:repeat(5,minmax(0,1fr))}.row .app:nth-child(n+6){display:none}.app span{font-size:1em}';
  /** The size of the letters, which sets all other sizes. A sidebar that always shows takes its share. */
  const letters = () => {
    const [x, y] = os.room(), [w, h] = dsp.dims(), many = dsp.parts.count(), tall = $('#s').classList.contains('tall'); // higher than wide
    const f = Math.min(w / ((inCar ? tall ? 34 : many > 1 ? w < h * 1.1 ? 60 : many > 2 ? 80 : 74 : 62 : 84) + x), h / ((inCar ? tall ? 46 : many > 1 ? w < h * 1.1 ? 60 : many > 2 ? 44 : 38 : 31 : 47.25 * (w / h > 1.9 ? 0.86 : 1)) + y)) + 'px', st = $('#s').style;
    if (st.fontSize != f) st.fontSize = f;
  };
  // Blurring what is behind the glass again for every picture is most of the work, and nothing
  // moves there. So in the car the glass shows a blurred copy of it, made once.
  let pane = '';
  const glass = async () => {
    const [w, h] = dsp.dims(), svg = $('#wall').cloneNode(true), what = [svg.innerHTML, w, h] + '';
    if (!inCar || what == pane) return;
    pane = what;
    svg.setAttribute('xmlns', 'http://www.w3.org/2000/svg'); svg.setAttribute('width', w); svg.setAttribute('height', h); svg.removeAttribute('style');
    const i = new Image();
    i.src = 'data:image/svg+xml,' + encodeURIComponent(new XMLSerializer().serializeToString(svg));
    try { await i.decode(); } catch { return; } // the glass stays as it was
    const c = Object.assign(document.createElement('canvas'), { width: w, height: h }), g = c.getContext('2d'), r = 1.6 * parseFloat($('#s').style.fontSize);
    g.filter = `blur(${r}px) saturate(1.5)`;
    g.drawImage(i, -r, -r, w + 2 * r, h + 2 * r);
    if (pane != what) return;
    document.documentElement.style.setProperty('--pane', `url(${c.toDataURL('image/jpeg', .95)})`);
    if (!$('#pane')) document.head.append(Object.assign(document.createElement('style'), { id: 'pane', textContent: '.g{-webkit-backdrop-filter:none!important;backdrop-filter:none!important;background:linear-gradient(rgba(var(--panel),var(--glass)),rgba(var(--panel),var(--glass))),var(--pane) var(--rx,0) var(--ry,0)/var(--rw,100vw) var(--rh,100vh) no-repeat fixed}' }));
  };
  H.size = () => {
    letters();
    clearTimeout(H.t); drawMini(); H.t = setTimeout(() => { drawMini(); measure(); }, 200);
  };

  // --- full screen when nobody has touched the car screen for a while ---
  const VIDEO = /^(com\.google\.android\.youtube|com\.netflix\.|com\.amazon\.avod|com\.disney\.|tv\.twitch\.|com\.plexapp\.|org\.videolan\.|bbc\.iplayer|com\.zhiliaoapp\.)/;
  let wait = +(localStorage.caridle ?? 6), touched = Date.now(), quiet = 0, swallow = false, mouse = '';
  // Not in the car: the game could be left with a picture from halfway.
  const change = f => !inCar && document.startViewTransition && !matchMedia('(prefers-reduced-motion:reduce)').matches ? document.startViewTransition(f) : f();
  /** The page on which music was made the full screen app: only then does it ever take the whole display. */
  let big = '';
  /** How wide the video that has the full screen is for its height, if it is one. */
  const videoShape = () => {
    const a = appOf(S.view);
    if (!a) return S.view == 'tv' ? 16 / 9 : 0;
    return media.app != a || !media.title ? 0 : isWeb(a) ? media.video && (media.shape || 16 / 9) : VIDEO.test(a) ? 16 / 9 : 0;
  };
  /** On a display that is higher than wide a video would be a band in its middle: there it fills the top from edge to edge, and what is below stays. */
  let top = false;
  const look = () => {
    const v = full == 'app' && dsp.high() && !dsp.split() ? videoShape() : 0, s = $('#s');
    top = v > 1.2;
    s.classList.toggle('full', !!full && !top);
    s.classList.toggle('vid', full == 'app' && !top);
    s.classList.toggle('vtop', top);
    if (top) s.style.setProperty('--vs', Math.min(2.4, Math.max(1.6, v)).toFixed(3));
  };
  const setFull = (to, a) => {
    // A part of a split display is all that a video gets there.
    if (dsp.parts.on()) { if (to == 'app') return dsp.parts.fill(a || appOf(S.view) || S.view); if (to || !full) return; }
    return wholly(to, a);
  };
  const wholly = (to, a) => change(() => {
    // A video may have been left playing behind another page, and is lent the screen.
    if (a && a != appOf(S.view)) { lent = S.view; S.view = a == STORE ? 'store' : a; }
    else if (!to && lent) { S.view = lent; lent = ''; }
    full = to;
    look();
    const w = appOf(S.view);
    if (isWeb(w)) toWeb(to == 'app' && media.video && media.app == w ? 'full' : 'small', w);
    draw();
  });
  const clip = () => ready() && media.title && media.playing && !air() && (isWeb(media.app) ? media.video : VIDEO.test(media.app)) && media.app in slot && media.app != dsp.app() && media.app != dsp.capp();
  const fillWithMusic = () => { quiet = 0; if (clip()) setFull('app', media.app); else setFull('card'); };
  act.big = () => {
    if (big) { big = ''; if (full) setFull(''); return; }
    if (!air() && !(ready() && media.title)) return toast('Play something first');
    big = S.view; fillWithMusic();
  };
  setInterval(() => {
    oneOnly();
    if (full == 'app' && !lent && !appOf(S.view) && !(S.view == 'tv' && tv.on())) setFull(''); // it was for the app that showed
    if (big && !full && S.view != big) { big = ''; draw(); }
    dsp.idle();
    if (dsp.parts.on()) { if (full) wholly(''); return dsp.parts.idle(); }
    if (full) look(); // the video may have come later, or another display is in use now
    const on = air() || (ready() && media.title && media.playing);
    if (on) quiet = 0;
    if (full) { if ((!ready() && full == 'app') || ((full == 'card' || lent) && !on && ++quiet > 6)) setFull(''); return; } // a gap between songs is not the end
    const fills = dsp.fills(), after = wait || (fills ? 6 : 0);
    if (!after || drag || S.view == 'bar' || dsp.solo() || Date.now() - touched < after * 1000) return;
    if (S.view == 'tv') { if (tv.plays()) setFull('app'); return; }
    if (big || fills && on) { if (on && !dsp.music() && !dsp.split()) fillWithMusic(); return; }
    const a = ready() && appOf(S.view), video = clip() && a == media.app;
    if (game.panel && !video) return; // in use: a press would only wake it
    if (a && (video || !(on && !air() && a == media.app))) setFull('app'); // the app in use, unless it is the one playing music
  }, 500);
  let wide = false; // full screen was asked for: a nudge of the pointer does not end it
  const woke = e => {
    if (drag) touched = Date.now();
    if (e.type == 'keydown' && full && S.view == 'tv' && tv.key(e.key)) { e.preventDefault(); e.stopPropagation(); return; }
    if (wide && (full || dsp.full()) && e.type == 'pointermove') return;
    if (e.type != 'pointermove') wide = false;
    if (e.type == 'pointermove') {
      const at = e.screenX + ',' + e.screenY, moved = mouse && at != mouse; // a layout change alone also sends this
      mouse = at;
      if (!moved) return;
    }
    if (dsp.parts.on()) { // its parts wake together
      touched = Date.now();
      const hid = dsp.parts.wake();
      if (e.type == 'pointerdown') swallow = hid;
      if (hid) { if (e.type != 'pointermove') { e.preventDefault(); e.stopPropagation(); } setTimeout(draw); }
      return;
    }
    if (e.type == 'keydown' ? dsp.inOther() : dsp.isThere(e)) { // the other display keeps its own time
      let hid = dsp.touch();
      if (dsp.split()) { touched = Date.now(); if (full) { hid = true; setFull(''); } } // the halves of one display wake together
      if (e.type == 'pointerdown') swallow = hid;
      if (hid && e.type != 'pointermove') { e.preventDefault(); e.stopPropagation(); }
      return;
    }
    touched = Date.now();
    if (top && e.type != 'keydown' && e.target.closest?.('#np,#dock,.tvc')) { // what is below a video is there to be used
      if (e.type == 'pointerdown') swallow = false;
      return;
    }
    const both = dsp.split() && dsp.touch();
    // The bar beside a full screen app is there to be used, and the pointer has to get to it.
    if (full && big && e.type == 'pointermove') return; // asked for: a nudge of the pointer does not end it
    if (full && os.bar() && (e.type == 'pointermove' || e.target.closest?.('#sb'))) return;
    if (e.type == 'pointerdown') swallow = !!full || both;
    if (full) { if (e.type != 'pointermove') { e.preventDefault(); e.stopPropagation(); } setFull(''); }
  };
  for (const t of ['pointerdown', 'pointermove', 'wheel', 'keydown']) addEventListener(t, woke, { capture: true, passive: false });
  // The touch that wakes the screen does nothing else.
  addEventListener('click', e => {
    if (!top) return;
    const was = S.view, dock = e.target.closest?.('#dock');
    setTimeout(() => { if (full && (dock || S.view != was)) setFull(''); });
  }, true);
  addEventListener('click', e => { if (swallow && e.detail) { e.stopPropagation(); e.preventDefault(); } swallow = false; }, true);
  // The picture alone cannot get brighter than white: the game turns the screen's own light up.
  let bright = Math.min(300, Math.max(50, +localStorage.carbright || 100));
  act.idle = n => { wait = +n; localStorage.caridle = n; };

  let volume = Math.min(100, Math.max(0, +(localStorage.carvol ?? 100)));
  const setVolume = v => { volume = v; localStorage.carvol = v; send({ op: 'volume', at: v }); };
  const setBright = v => { bright = v; localStorage.carbright = v; send({ op: 'brightness', at: v }); };
  const screens = [0, 1, 2, 3].map(n => new Screen(n));
  // --- how many pictures a second: each one costs the game time ---
  const fps = { ui: 16, video: 30, ...carRead('carfps', {}) };
  let paced = 0;
  const pace = () => {
    const seen = screens.filter(s => s.app && s.cv.isConnected);
    const video = tv.on() || seen.some(s => !s.web || site(s.app)?.m?.playing);
    const n = Math.max(fps.ui, video ? fps.video : 0, game.panel ? 24 : 0); // pressing a button at 8 a second feels broken
    if (n != paced) { paced = n; send({ op: 'fps', at: n }); }
    for (const s of screens) s.film(s.cv.isConnected ? fps.video : 1);
  };
  setInterval(pace, 500);
  const dsp = window.carDisplays({ guest: a => guests.is(a),
    H, $, S, P, I, esc, pill, views, act, draw, toast, send, inCar, appOf, show, nameOf, ready, enter: () => enter(),
    game: () => game, isOpen: a => a in slot, fill: () => { const on = air() || (ready() && !!media.title); if (on) fillWithMusic(); return on; }, big: () => !!big, watching: a => a == 'tv' ? tv.plays() : ready() && !!media.playing && !!media.video && media.app == a, isFull: () => !!full, wait: () => wait, dash: () => dash,
    leaveFull: () => { if (full) setFull(''); }, measure: () => measure(),
    /** The open app that was used before `a`; and none of those that don't show comes up by itself. */
    behind: a => open.find(x => x != a && x != dsp.app() && x != dsp.capp() && !dsp.parts.has(x)), aside: () => { away = true; },
    known: a => a in A, open: a => launch(a),
    video: (a, on) => { if (isWeb(a)) toWeb(on && media.video && media.app == a ? 'full' : 'small', a); },
    /** A car with one display has room for two apps. */
    fewer: () => { for (;;) { const l = open.filter(a => !dsp.keeps(a)); if (dsp.two() || l.length < 3) return; close(l.at(-1)); } },
  });
  // --- apps, redesigns and mods by others ---
  /** The picture of what plays, small, as a frame can have it: it reaches nothing outside of its own folder. */
  const covers = new Map();
  const lentCover = () => {
    const i = $('#art img:not(.bk)'), src = i?.getAttribute('src');
    if (!src) return '';
    if (!covers.has(src)) {
      covers.set(src, ''); if (covers.size > 20) covers.delete(covers.keys().next().value);
      (async () => {
        const p = new Image(); if (src.startsWith('https:')) { p.crossOrigin = 'anonymous'; p.referrerPolicy = 'no-referrer'; } p.src = i.src;
        try { await p.decode(); const k = Math.min(1, 320 / Math.max(p.naturalWidth, p.naturalHeight)), q = Object.assign(document.createElement('canvas'), { width: Math.round(p.naturalWidth * k), height: Math.round(p.naturalHeight * k) }); q.getContext('2d').drawImage(p, 0, 0, q.width, q.height); covers.set(src, q.toDataURL('image/webp', .85)); guests.feed(); } catch { /* one that may not be read */ }
      })();
    }
    return covers.get(src) || '';
  };
  let drewLast = 0;
  const guests = window.carGuests({
    $, S, P, I, H, esc, pill, views, act, draw, toast, send, game: () => game, media: () => media, cover: lentCover, units: () => os.units, shown: () => dsp.shown(), mover: a => dsp.mover(a),
    name: (a, n) => { names[a] = n; A[a] = [esc(n), '', '', '']; }, unname: a => { delete A[a]; }, add: a => { if (!webs.includes(a)) { webs.push(a); keepWebs(); } }, listed: () => list(),
    known: t => { const n = t.toLowerCase(); return Object.keys(A).find(a => a == t || nameOf(a).toLowerCase() == n || a == 'web.' + n) || ''; },
    /** For a home screen of one's own. A skin's pictures of apps are not a frame's to load. */
    apps: () => S.apps.map(a => ({ id: a, name: names[a] || (A[a] ? A[a][0].replace(/&(amp|lt|gt|quot|#39);/g, (_, k) => ({ amp: '&', lt: '<', gt: '>', quot: '"', '#39': "'" })[k]) : a), html: guests.is(a) ? guests.icon(a) : plainIcon(a) })),
    me: () => maps.me(), goTo: p => maps.goTo(p), show: p => maps.show(p), placed: () => maps.placed(), later: () => maps.later(), offer: q => maps.offer(q), chime: () => maps.chime(),
    play: (what, at) => {
      if (what == 'toggle') act.pp(); else if (what == 'play') { if (!media.playing) { if (S.src == 'radio') toPhone(); act.pp(); } } else if (what == 'pause') pause(); else if (what == 'next' || what == 'previous') act.step(what == 'next' ? 1 : -1);
      else if (what == 'seek' && at != null) { media = { ...media, at }; order('seek', at); } else return false;
      draw(); return true;
    },
    /** A frame has changed: the film goes by this page alone, so a speck in it changes too, now and once the frame is surely there. */
    drew: () => { nudge(); clearTimeout(drewLast); drewLast = setTimeout(nudge, 130); },
    touched: el => { touched = Date.now(); if (dsp.el.contains(el)) dsp.touch(); dsp.look(el); },
    keyboard: (el, low) => os.write(el, low), newItem: (k, side, clus) => { os.add(k, side); dash.add(k, clus); }, skinFont: () => window.SKIN?.font || '',
  });
  const os = window.carOS({ items: guests.items, keysUp: e => dsp.keysUp(e), painted: d => { fn.painted(); dash.paint(d); }, solo: () => dsp.solo(), tools: t => dsp.tools(t), entry: () => ({ ...skins.entry(), ...guests.entry(), ...dsp.entry(), ...fn.entry(), ...maps.entry() }), status: t => fn.items.status[2](t ? 1 : 0), fit: () => { letters(); os.drawn(full); measure(); },
    H, $, S, P, I, C2, esc, pill, views, act, draw, toast, send, screens, hint: () => drawHint(),
    idle: () => wait, fps, setFps: (k, n) => { fps[k] = n; localStorage.carfps = JSON.stringify(fps); pace(); },
    game: () => game, media: () => media, volume: () => volume, bright: () => bright, setVolume, setBright, inCar,
    web, own, nameWebs, keepWebs, icon: H.icon, slotOf: a => slot[a], names,
    text: n => info[n]?.text || '',
    toWeb, keys: () => keys(),
    typing: () => { const c = screens.find(s => s.cv == document.activeElement); return !!(c?.web && info[c.n]?.typing) || guests.typing(); },
  });
  const fn = window.carFunctions({ extra: () => guests.controls(), shown: () => dsp.shown(), mover: a => dsp.mover(a), $, P, I, esc, pill, views, act, draw, toast, send, sym: os.sym, game: () => game });
  const maps = window.carMaps({ sign: i => guests.sign(i, 'pin'), layers: () => guests.layers(), areas: () => guests.areas(), press: (g, p, b) => guests.press(g, p, b), $, P, S, I, esc, pill, views, act, draw, toast, send, units: os.units, icon: H.icon, volume: () => volume, fps: () => fps.ui, game: () => game,
    shown: () => dsp.shown(), mover: a => dsp.mover(a), pad: () => game.panel && (game.labels?.select || 'A').length < 2, enter: () => enter(), changed: () => drawHint() });
  const tv = window.carTV({ $, P, I, esc, pill, views, act, draw, send, inCar, game: () => game, icon: H.icon, volume: () => volume, shown: () => dsp.shown(), mover: a => dsp.mover(a),
    audible: () => game.power !== false && (game.hear ?? !!game.engine), quiet: () => { if (said || media.playing) pause(); toPhone(); }, changed: () => later(),
    full: () => { wide = true; if (dsp.parts.has('tv')) dsp.parts.fill('tv'); else if (dsp.app() == 'tv') dsp.fill(); else setFull('app'); } });
  let soon = 0; // (what draws may be what asked)
  const later = () => { if (!soon) soon = setTimeout(() => { soon = 0; draw(); drawSeek(); }); };
  const dash = window.carCluster({ more: { ...fn.items, ...guests.kinds }, own: () => inCar && guests.own('cluster'), $, P, I, esc, pill, views, act, draw, toast, W: os.W, dial: os.dial, arrows: os.arrows, lamp: os.lamp, wiper: os.wiper, sym: os.sym, meter: os.meter, gauge: os.gauge, ring: os.ring,
    game: () => game, icon: H.icon, app: () => dsp.capp(), size: () => dsp.size2(), again: () => dsp.tell(), appGone: () => dsp.uncap(),
    /** What plays, or what was playing before it was paused. */
    now: () => {
      if (telly()) return { t: tv.name(), a: 'TV', pic: art(hash(tv.name()) % 7), id: 'tv|' + tv.name() };
      if (S.src == 'radio' ? !S.on : !media.title) return null;
      const n = H.now(), pic = n.pic || art(n.hue);
      return { t: n.t, a: n.a, pic: pic.replace(/<img class="bk[^>]*>/, ''), id: S.src == 'radio' ? [game.radio?.station, game.radio?.title].join('|') : media.app + '|' + media.title };
    },
  });
  const skins = window.carSkins({ guests, ownPages: () => guests.pagesOn(), $, P, S, H, I, esc, pill, views, act, draw, toast, sample: os.sample, nameOf: a => nameOf(a), web });
  looks.app = skins.app;
  { const { home, car } = views;
    let preview = false; // on the desktop, home is where one signs in; a skin's home can be looked at from there
    act.ownhome = v => { preview = v == '1'; };
    views.home = () => {
      const own = ready() && guests.own('home');
      if (!own || inCar) return own || home();
      return preview ? `<div class="bar"><h2>Home</h2>${pill('Sign in to your apps', 'ownhome:0')}</div>${own}` : home().replace('</h2>', '</h2>' + pill('Look at the skin’s home', 'ownhome:1'));
    };
    views.car = there => { const own = guests.own('telemetry'); return own ? `<div class="bar"><h2>Telemetry</h2>${dsp.mover('car')}</div>${own}` : car(there); }; }
  // Everything that is set goes to the program's file soon after it changes.
  let saved = '';
  const store2 = () => { const k = carKeys(), t = JSON.stringify(k); if (t != saved && events?.readyState == 1) { saved = t; send({ op: 'save', state: k }); } };
  setInterval(store2, 1000);
  list();
  guests.start();
  const sockets = {};
  const socket = (path, on, again) => {
    const w = new WebSocket(`ws://${location.host}/${path}?k=${window.CAR}`);
    w.binaryType = 'arraybuffer';
    w.onmessage = on;
    sockets[path] = { w, on, again };
    w.onclose = () => { again?.(); setTimeout(() => socket(path, on, again), 1000); };
    if (path == 'events') { events = w; w.onopen = () => { saved = ''; paced = 0; pace(); dsp.fresh(); send({ op: 'mode', local: local() }); send({ op: 'volume', at: volume }); tellDemand(); tv.fresh(); if (inCar) send({ op: 'brightness', at: bright }); if (state.s == 'closed') { state = { s: 'connecting' }; draw(); } screens.forEach(s => { s.sent = ''; }); measure(); }; }
    return w;
  };

  // --- rest: the program halts this page while nobody can see or hear it ---
  // Everything that sends is let go first, so that nothing piles up; the program tells all of it again later.
  let rested = '';
  /** The open apps and where they were, for the next time. */
  const note = () => { localStorage.caropen = JSON.stringify(open.map(a => [a, media.app == a ? media.at || 0 : site(a)?.m?.at || 0])); };
  setInterval(note, 15000);
  const sleep = () => {
    tv.rest(true); rested = stopped; note(); store2(); guests.rest(true);
    for (const s of Object.values(sockets)) { s.w.onclose = null; s.w.close(); }
    for (const s of screens) { s.ws.onclose = null; s.ws.close(); s.drop(); if (s.nap = !!s.view) { s.view.onclose = null; s.view.close(); } }
    if (filmWs) { filmWs.onclose = null; filmWs.close(); filmWs = null; }
    ac.suspend(); // the mixer stays on: after a pause of its own it sometimes hears nothing of the websites
  };
  const wake = () => {
    touched = Date.now(); guests.rest(false); tv.rest(false);
    for (const [path, s] of Object.entries(sockets)) socket(path, s.on, s.again);
    screens.forEach(s => { s.connect(); if (s.nap) s.watch(); s.nap = false; });
    ac.resume();
  };
  window.carRest = on => { on ? sleep() : wake(); };
  const hushed = [0, 0, 0]; // until when a website that opens anew is kept from playing by itself
  /** The person does something with it. */
  const chosen = n => { hushed[n] = 0; if (again[n]) again[n].play = null; };
  const again = [null, null, null]; // for a website that opens anew: where it was, and whether it played
  let first = true;
  // The browser films only what changes, and the game wants a picture as soon as the page is back.
  const speck = document.createElement('i');
  speck.style.cssText = 'position:fixed;left:0;top:0;width:1px;height:1px;z-index:99;pointer-events:none';
  document.body.append(speck);
  const nudge = () => { speck.style.background = speck.style.background ? '' : 'rgba(0,0,0,.01)'; };
  const revive = live => {
    for (const t of [0, 60, 200]) setTimeout(nudge, t);
    if (!local() || !inCar) return;
    if (first) { // the program has just started: open what was open last time, but don't play it
      first = false;
      for (const [a, at] of carRead('caropen', []).slice(0, 4).reverse()) {
        if (!isWeb(a) || !webs.includes(a)) continue;
        launch(a);
        again[slot[a]] = { at, play: false };
      }
      if (isWeb(S.view) && !(S.view in slot)) { if (webs.includes(S.view)) launch(S.view); else S.view = 'home'; }
      return draw();
    }
    for (const a of open) {
      const n = slot[a], was = info[n];
      if (!isWeb(a) || live[n] || !was) continue;
      again[n] = { at: was.m?.at || 0, play: rested == a };
      info[n] = null; screens[n].release();
      send({ op: 'web', do: 'open', s: n, url: last[a] || web(a).url, w: 1000, h: 600 });
      screens[n].sent = '';
    }
    measure();
  };

  // --- a website's news: its address, whether it wants text, and what it plays ---
  const heardSite = m => {
    const a = open.find(x => slot[x] == m.s && isWeb(x));
    if (!a) return;
    const was = info[m.s];
    info[m.s] = m;
    if (/^https?:/.test(m.url) && !m.url.startsWith(location.origin) && last[a] != m.url) { last[a] = m.url; localStorage.carurls = JSON.stringify(last); }
    if (m.text != was?.text) os.told();
    const addr = $('#addr');
    if (!/^https?:/.test(m.url)) m.url = was?.url || last[a] || ''; // an error page has no address of its own
    if (addr && a == BROWSER && document.activeElement != addr && os.edits() != addr) addr.value = m.url;
    if (role(a) == 'cluster' && m.m?.video && !m.full && !was?.full) toWeb('full', a); // it only shows, so a video fills it
    if (role(a) == (dsp.main() ? 'main' : 'other') || role(a) == 'part') os.ask(a, m, was);
    if (!!m.typing != !!was?.typing) keys();
    const p = m.m;
    // A site that starts by itself after it was opened again is no choice: it doesn't turn the radio off.
    if (p?.playing && Date.now() < hushed[m.s] || p?.playing && again[m.s]?.play === false) { if (Date.now() < hushed[m.s]) toWeb('pause', a); p.playing = false; }
    if (p?.playing && !was?.m?.playing) for (const o of open) if (o != a && site(o)?.m?.playing) toWeb('pause', o); // one at a time
    if (!p) { if (media.app == a) { media = {}; said = false; draw(); } return; }
    const r = again[m.s];
    if (r && p.dur) {
      again[m.s] = null;
      if (r.at > 5 && Math.abs(p.at - r.at) > 5 && r.at < p.dur - 5) toWeb('seek', a, { at: r.at });
      if (r.play != null && r.play != p.playing) toWeb(r.play ? 'play' : 'pause', a);
      if (r.play === false) hushed[m.s] = Date.now() + 4000;
      if ((role(a) == 'main' && full || dsp.parts.isFull(a) || role(a) == 'other' && dsp.full()) && p.video) toWeb('full', a);
    }
    if (media.app != a && !(p.playing && !was?.m?.playing) && media.title && site(media.app)?.m) return;
    const now = heard({ ...p, app: a }), same = ['title', 'artist', 'playing', 'app', 'art'].every(k => now[k] == media[k]);
    media = now;
    power(); oneOnly();
    if (same) drawSeek(); else draw();
  };
  window.carCapture = async n => {
    let ok = true;
    try {
      const st = await navigator.mediaDevices.getDisplayMedia({
        video: screens[n].limits(30),
        audio: { suppressLocalAudioPlayback: true, echoCancellation: false, noiseSuppression: false, autoGainControl: false },
      });
      screens[n].caught(st);
    } catch (e) { ok = false; console.warn('share', e); }
    send({ op: 'web', do: 'caught', s: n, ok });
  };
  // --- the car's picture: this page films itself, and sends the pictures as they are ---
  let film = null, selfie = null, filmWs = null, older = null, after = 0;
  // The browser names the wrong kind of colours for some of its pictures. A green corner, seen for a moment, tells which it is.
  const patch = document.createElement('i');
  patch.style.cssText = 'position:fixed;left:0;bottom:0;width:12px;height:12px;z-index:100;pointer-events:none;background:#0f0';
  const checked = (y, w, h) => {
    if (w != innerWidth || h != innerHeight) return false;
    const at = y[(h - 6) * w + 5], green = Math.abs(at - 145) < 6 ? 1 : Math.abs(at - 173) < 6 ? 0 : null;
    if (patch.isConnected && green != null) { older = green; after = 0; patch.remove(); }
    return older != null && !patch.isConnected && (green != older || ++after > 3); // not the pictures that still have it
  };
  const filmTo = () => {
    if (!film || filmWs) return;
    const w = filmWs = new WebSocket(`ws://${location.host}/film?k=${window.CAR}`);
    w.onclose = () => { if (filmWs == w) { filmWs = null; setTimeout(filmTo, 1000); } };
    w.onopen = () => { 
      nudge();
      if (older != null) return;
      document.body.append(patch);
      // Colours that nobody can tell are left alone: the browser's own screencast goes on instead.
      setTimeout(() => { if (patch.isConnected) { patch.remove(); console.warn('film: no colours'); film?.getTracks().forEach(t => t.stop()); film = null; w.close(); send({ op: 'web', do: 'filming', s: 0 }); } }, 4000);
    };
  };
  // No more than the page's own size, or the browser films it at up to twice that.
  const mine = () => ({ width: { max: innerWidth }, height: { max: innerHeight }, frameRate: { max: 30 } });
  addEventListener('resize', () => film?.getVideoTracks()[0].applyConstraints(mine()).catch(() => {}));
  window.carFilm = async () => {
    if (!inCar || selfie) return filmTo();
    selfie = 'asked';
    const st = film = await navigator.mediaDevices.getDisplayMedia({ preferCurrentTab: true, selfBrowserSurface: 'include', audio: false, video: { ...mine(), cursor: 'never' } }).catch(e => { console.warn('film', e); });
    if (!st) return; // not asked again: the screencast goes on
    send({ op: 'web', do: 'filming', s: 0 }); // the browser may give the page another size for it
    filmTo();
    // Only the newest picture waits, so the last one always gets there.
    const from = new MediaStreamTrackProcessor({ track: st.getVideoTracks()[0], maxBufferSize: 1 }).readable.getReader();
    const rest = ms => new Promise(r => setTimeout(r, ms));
    for (let sent = 0; ;) {
      const early = paced < 30 && sent + 960 / paced - performance.now(); // at 30 the browser itself keeps the time
      if (early > 0) await rest(early);
      while (filmWs?.bufferedAmount > 1.5e6) await rest(4); // one picture may be on its way
      const { value: f, done } = await from.read();
      if (done) break;
      sent = performance.now();
      try {
        if (filmWs?.readyState == 1 && (f.format == 'I420' || f.format == 'NV12')) {
          const { width, height } = f.visibleRect, b = new Uint8Array(16 + f.allocationSize());
          new Uint32Array(b.buffer, 0, 4).set([width, height, +(f.format == 'NV12'), 0]);
          await f.copyTo(b.subarray(16));
          if (checked(b.subarray(16), width, height)) { new Uint32Array(b.buffer, 12, 1)[0] = older; filmWs?.send(b); }
        }
      } catch (e) { console.warn('film', e); }
      f.close();
    }
    film = null; filmWs?.close();
    send({ op: 'web', do: 'filming', s: 0 });
  };
  // Its sound goes to the program, which gives it to the game or back to this page.
  let mixer = null, soundOut = null;
  const hearSite = async stream => {
    mixer ??= (async () => {
      const c = new AudioContext({ sampleRate: 48000 });
      const code = `registerProcessor('out',class extends AudioWorkletProcessor{constructor(){super();this.b=new Int16Array(1920);this.n=0;this.loud=0}
process([i]){const l=i[0];if(!l)return true;const r=i[1]||l;for(let k=0;k<l.length;k++){const x=l[k],y=r[k];if(x||y)this.loud=50;this.b[this.n++]=Math.max(-1,Math.min(1,x))*32767;this.b[this.n++]=Math.max(-1,Math.min(1,y))*32767;
if(this.n==1920){if(this.loud>0){this.loud--;this.port.postMessage(this.b.slice().buffer)}this.n=0}}return true}})`;
      await c.audioWorklet.addModule(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
      const out = new AudioWorkletNode(c, 'out', { numberOfOutputs: 1, channelCount: 2, channelCountMode: 'explicit' });
      out.port.onmessage = e => soundOut?.readyState == 1 && soundOut.bufferedAmount < 1e5 && soundOut.send(e.data);
      out.connect(c.destination); // it puts out silence; this keeps it running
      const link = () => { soundOut = new WebSocket(`ws://${location.host}/sound?k=${window.CAR}`); soundOut.onclose = () => setTimeout(link, 1000); };
      link();
      return { c, out };
    })();
    const { c, out } = await mixer;
    c.createMediaStreamSource(stream).connect(out);
  };

  // --- the phone's sound: 48 kHz stereo, 16 bit ---
  const ac = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' });
  let next = 0, soundInGame = false;
  addEventListener('pointerdown', () => ac.state == 'suspended' && ac.resume());
  const onAudio = e => {
    const n = e.data.byteLength >> 2;
    if (!n || ac.state != 'running' || soundInGame) return; // the game plays it, from the car
    const t = ac.currentTime;
    if (next < t) next = t + 0.06;
    if (next > t + 0.3) return;
    const v = new Int16Array(e.data, 0, n * 2), b = ac.createBuffer(2, n, 48000);
    for (let c = 0; c < 2; c++) { const d = b.getChannelData(c); for (let i = 0; i < n; i++) d[i] = v[i * 2 + c] / 32768; }
    const s = ac.createBufferSource();
    s.buffer = b; s.connect(ac.destination); s.start(next);
    next += n / 48000;
  };

  socket('events', e => {
    const m = JSON.parse(e.data);
    if (m.op == 'sound') { soundInGame = m.game; return; }
    if (m.op == 'site') return heardSite(m);
    if (m.op == 'view') return screens[m.s].watch();
    if (m.op == 'webs') return revive(m.live);
    if (m.op == 'displays') return dsp.heard(m);
    if (m.op == 'game') { const was = game; game = m; dsp.heard(m); os.off(m.power === false, m.labels?.power); power(); dsp.tell(); if (JSON.stringify(was.radio) != JSON.stringify(m.radio)) { radio(was.radio); draw(); } if (heardDemand(was.demand)) draw(); drawClock(); os.heard(); if (fn.heard() | tv.heard()) draw(); for (const q of ['#tt', '#ta']) for (const a of $(q).firstElementChild?.getAnimations() || []) if (busy() != (a.playState == 'paused')) busy() ? a.pause() : a.play(); if (maps.heard(m)) draw(); guests.feed(); return setPanel(was.panel); }
    if (['roads', 'houses', 'place', 'way', 'stations', 'names', 'shops'].includes(m.op)) { if (maps.heard(m)) draw(); if (m.op == 'place') guests.feed(); return; }
    if (['mod', 'mods', 'appfolder'].includes(m.op)) return guests.heard(m);
    if (local() && (m.op == 'state' || m.op == 'media' || m.op == 'apps')) return;
    if (m.op == 'state') { state = m; if (!ready()) { media = {}; said = false; pausing = null; loaded = failed = false; open = []; slot = {}; } else if (appOf(S.view)) launch(appOf(S.view)); }
    else if (m.op == 'apps') setApps(m.list);
    else if (m.op == 'gone') { const a = open.find(x => slot[x] == m.s); if (a && isWeb(a) == !!m.web) { if (m.web) { screens[m.s].release(); info[m.s] = null; if (media.app == a) { media = {}; said = false; } } open = open.filter(x => x != a); delete slot[a]; dsp.closed(a); if (appOf(S.view) == a) S.view = 'home'; toast(nameOf(a) + ' closed: ' + m.why); } }
    else if (m.op == 'noapps') { if (loaded) return; failed = true; }
    else if (m.op == 'media') {
      if (isWeb(media.app || '')) media = {};
      const now = heard(m);
      const same = ['title', 'artist', 'playing', 'app', 'art'].every(k => now[k] == media[k]);
      media = now;
      oneOnly();
      if (same) return drawSeek();
    }
    draw();
  }, () => { if (state.s != 'closed') { state = { s: 'closed' }; media = {}; draw(); } });
  screens.forEach(s => s.connect());
  socket('audio', onAudio);
};
