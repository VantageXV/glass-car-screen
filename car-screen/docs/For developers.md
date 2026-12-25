# Glass car screen for developers

Everything here is plain files and plain text. There is nothing to compile, no key to ask for, and no file of the game or of the car screen to change.

| You want to | You make | Start from |
| --- | --- | --- |
| Put places, houses or areas on the map | One text file | `apps\Example - Map places` |
| Add an app with a page of its own | A folder with HTML | `apps\Example - Trip` |
| Add a function that works by itself | A folder with a script | `apps\Example - Speed warning` |
| Hook up a mod that runs in the game | A few lines in the mod | [Mods](#4-mods), `docs\mods` |
| Change colours, dials and icons | A skin | `skins\README.txt` |
| Replace the home screen, Telemetry or the dash cluster | A skin with pages | `skins\Example redesign` |

- To share something, share its folder. People put it in `car-screen\apps` or `car-screen\skins`, and it shows within two seconds, also while the game runs.
- The examples are off until you turn them on in **Settings > Apps and mods**. That page also says what is wrong, and in which file and line.
- You don't need the game to work on an app. Open `Try apps without the game.cmd` in the `car-screen` folder: the car screen opens as a window on your desktop, with a made-up car that drives. Save a file and the app starts anew. (There is no place on the map in there, and what you ask of the car does nothing. A skin's home page has a button on the first page.)
- Copy an example before you change it, under a new name and with another `id`. A new version of the car screen puts its own examples back.

---

## 1. Your first app

Make the folder `car-screen\apps\Hello` with two files.

`app.json`
```json
{
  "name": "Hello",
  "icon": "star",
  "color": "#8d4fe0",
  "page": "index.html"
}
```

`index.html`
```html
<!DOCTYPE html>
<meta charset="utf-8">
<link rel="stylesheet" href="/car-screen.css">
<script src="/car-screen.js"></script>

<div class="panel fill center">
  <div class="value huge" data-car="speed"></div>
  <small data-car="speedUnit"></small>
</div>
<div class="bar"><button class="main" data-do="lock true">Lock car</button></div>
```

Open **Apps** on the car screen and it is there. Locking the car needs one more line in `app.json`: `"uses": ["car"]`. The person is then asked once whether that is fine.

### app.json

Lines that start with `//` are notes. Everything but `name` is optional.

| Name | What it is |
| --- | --- |
| `name`, `author`, `about`, `version` | What people see. |
| `id` | Small letters, digits and dashes. Left out, it is made from the folder's name. It ties an app to what it saved and to its mod, so don't change it later. |
| `icon`, `color` | See [Icons](#icons). The colour is behind the icon, and is used for its places on the map. |
| `page` | The `.html` file that shows when the app is opened. |
| `background` | A `.js` file that always works while the car screen is on, seen or not. |
| `map` | Places and areas: a `.json` file, or the same thing written here. |
| `uses` | `"car"` to control the car, `"music"` to see and control what plays. |
| `internet` | The sites that it may reach: `["api.example.com", "*.example.org", "localhost:5000"]`. |
| `example` | `true`: off until somebody turns it on. |

An app can have a page, a background script, a map and a panel, or only one of them.

---

## 2. Places, houses and areas on the map

Without any code: `"map": "map.json"` in `app.json`, and this in `map.json`.

```json
{
  "places": [
    { "id": "home", "x": -312.5, "y": 1204, "name": "My house", "owned": true, "icon": "home", "color": "#f2b33d", "near": "always" },
    { "id": "meet", "x": 220, "y": -140, "name": "Car meet", "note": "Fridays at 10 PM", "icon": "car" }
  ],
  "areas": [
    { "x": 220, "y": -140, "r": 120, "name": "Meet", "color": "#4c9dff" },
    { "points": [[-400, -300], [-150, -330], [-120, -80]], "name": "Stay out", "color": "#e0574f", "dashed": true }
  ]
}
```

`x` and `y` are the game's own world coordinates, in metres, the same that its scripts and a trainer show. East is `+x`, north is `+y`.

**A place**

| Name | What it is |
| --- | --- |
| `id` | Any text. A place with the same `id` takes the old one's place. |
| `x`, `y`, `z` | Where. `z` is optional. |
| `name`, `note` | The name, and a line below it on its card. |
| `icon`, `color` | Left out: the app's own. |
| `owned` | `true` lights up the whole building that the place is in. Meant for houses that the player has. The building comes from the game's own map. |
| `near` | From how close it shows: the metres across the map's view. Default 1100. `"always"`: however far out the map is. |
| `big` | `true`: a larger sign, with its name from farther away. |
| `buttons` | Up to three on its card: `[{ "id": "garage", "name": "Garage" }]`. The app or mod hears which was pressed. |

People can search for places, set a waypoint to them, save them, and turn each app's places off in the map's filters.

**An area** is a circle (`x`, `y`, `r` in metres) or `points`. `color`, `name`, `dashed`, and `"line": true` for a line that isn't closed, such as a race track.

From a script or a mod it is the same, with changes as they happen: see below.

---

## 3. Scripts: `car`

`<script src="/car-screen.js"></script>` gives a page `car`. A background script has it by itself.

### Hearing things

```js
car.on('car', c => { if (c) show(car.speed(c.speed)); }); // now, and with each change
car.now.place?.street;                                     // the newest of what is listened to
```

| `car.on(…)` | What comes |
| --- | --- |
| `'car'` | `null` outside a car, or `speed` (metres a second), `gear` (-1 is reverse), `revs`, `maxRevs`, `rpm` (0 to 1), `fuel`, `engineHealth`, `bodyHealth` (0 to 1), `throttle`, `brake`, `steer` (-1 to 1), `handbrake`, `left`, `right`, `lights`, `lightsAuto`, `beam`, `tyres`, `doors`, `name`, `in` (is the player in it), `engine` (does it run) |
| `'place'` | `x`, `y`, `heading`, `street`, `limit` (the road's speed limit in m/s, or `null`), `waypoint` (`[x, y]` or `null`), `left` (metres to go) |
| `'time'` | `minute` of the game's day, `day` (0 is Sunday) |
| `'controls'` | What the car has and how it stands: `locked`, `doors`, `windows`, `mirrors`, `wipers`, `roof`, `lights`, `ind`, `interior`, `engine`, `siren` |
| `'radio'` | `on`, `station`, `title`, `artist`, `art`. Needs `"uses": ["music"]` |
| `'media'` | `title`, `artist`, `playing`, `at`, `length` (seconds), `art`. Needs `"uses": ["music"]` |
| `'apps'` | The person's apps, for a home screen: `id`, `name`, `html` (its icon) |

Whatever the game doesn't tell for a car is left out, so write `c.fuel ?? 0` where it matters.

Also: `'shown'` (true when the page comes into view), `'theme'`, `'mod'` (its mod came or went), `'rest'` (nobody sees the screen now).

### Doing things

```js
car.say('Oil changed');                       // a short word at the bottom; { chime: true } for a sound
car.say('Over 80 mph', { chime: true });
if (await car.ask({ title: 'Garage near', note: 'Honk to open', button: 'Open', honk: true })) open();
                                              // a question in the corner, gone after `seconds` (10)
car.open('maps');                             // maps, telemetry, controls, tv, home, or an app's name
car.do('door', 0, true);                      // needs "uses": ["car"]
car.radio('next');                            // on, off, next, previous; needs "uses": ["music"]
car.media('pause');                           // play, pause, toggle, next, previous; car.media('seek', 60)
```

| `car.do(…)` | |
| --- | --- |
| `'door', which, open` | 0 to 3 are the doors, 4 the bonnet, 5 the boot, -1 all |
| `'window', which, open` | 0 to 3, or -1 for all |
| `'lock' \| 'roof' \| 'interior' \| 'engine' \| 'siren' \| 'horn', true or false` | `roof` true is down |
| `'lights', …` | `'auto'`, `'off'`, `'low'`, `'high'` |
| `'ind', …` | `'off'`, `'left'`, `'right'`, `'hazard'` |
| `'mirrors', …` | `'auto'`, `'folded'`, `'open'` |
| `'wipers', …` | `'auto'`, `'on'`, `'off'` |

What a car hasn't got does nothing.

### The map

```js
car.map.places([{ id: 'h1', x: 60, y: 40, name: 'Beach house', owned: true }]); // all of them
car.map.place({ id: 'h1', note: 'Garage open' });   // changes one, or adds it
car.map.remove('h1');
car.map.areas([{ x: 60, y: 40, r: 200, name: 'Mission' }]);
car.map.go({ x: 60, y: 40, name: 'Beach house' });  // the game's waypoint; car.map.stop() takes it away
car.map.show({ x: 60, y: 40, name: 'Beach house' }); // opens Maps there
car.on('pressed', p => { if (p.place == 'h1' && p.button == 'garage') … });
```

### A panel instead of a page

Buttons, switches and sliders that the car screen draws itself, in every skin and size, with controller, keys and pointer. An app without a `page` shows its panel when it is opened.

```js
car.panel({ title: 'Suspension', rows: [
  { type: 'title', name: 'Height' },
  { id: 'low', type: 'toggle', name: 'Lowered', on: false, car: true },
  { id: 'stiff', type: 'slider', name: 'Stiffness', min: 0, max: 10, step: 1, value: 5 },
  { id: 'mode', type: 'choice', name: 'Mode', options: ['Comfort', 'Sport'], value: 'Sport' },
  { id: 'oil', type: 'bar', name: 'Oil', value: .8 },
  { id: 'plate', type: 'input', name: 'Plate', value: '', hint: 'Up to 8 letters' },
  { id: 'reset', type: 'button', name: 'Back to normal', label: 'Reset' },
  { type: 'text', name: 'Tuned by', value: 'Rosa' },
] });
car.on('changed', (row, value) => { … });   // a toggle, slider, choice or input
car.on('pressed', p => { … });              // p.row
car.row('oil', { value: .7 });              // changes one row
```

Every row can also have `note`, `icon`, `color`, `off: true` (greyed out) and `buttons: [{ id, name, icon }]` at its end. `car: true` shows the row in **Car controls > Switches** too, beside the car's own.

### Items for the sidebar and the dash cluster

```js
car.item({ id: 'boost', name: 'Boost', icon: 'gauge', text: '1.2 bar', value: .6, tone: 'green' });
```

People add it in **Settings > Sidebar** or **Settings > Screens > Customise**, and can move and size it like any other. Call it again to change it. `value` (0 to 1) is a bar, `tone` is `green`, `blue`, `red` or `amber`.

### Keeping things

`car.save('best', 42)` and `car.load('best', 0)`. Up to 32 KB for each app, shared by its page and its background script. (`localStorage` and cookies don't exist in an app.)

### Helpers

`car.speed(metresPerSecond)`, `car.speedUnit()`, `car.distance(metres)` and `car.clock(minute)` follow the person's units. `car.icon('fuel')` is an icon as HTML. `car.screen` is `{ w, h, on: 'main' | 'second' | 'cluster' }`.

### Without a script

| In HTML | What it does |
| --- | --- |
| `data-car="speed"` | Fills in the words: `speed speedUnit gear revs fuel engine body name clock day street left title artist station` |
| `data-car-bar="fuel"` | Sets `--v` from 0 to 1, and fills a `class="meter"`: `speed revs fuel engine body throttle brake steer media` |
| `data-car-on="left"` | Has the class `on` while it is so: `left right lights beam handbrake engine in radio playing locked waypoint lowFuel doors` |
| `<img data-car-art>` | The picture of what plays |
| `data-icon="fuel"` | An icon |
| `data-do="door 0 true"` | On a button: `car.do('door', 0, true)` |
| `data-open="maps"`, `data-radio="next"`, `data-media="toggle"`, `data-tell="buy"` | The same for the others |

### Looks

`/car-screen.css` makes a page look like the rest, whatever skin is on. It is optional.

- Parts: `bar`, `panel`, `fill` (takes the room that is left), `scroll`, `grid`, `center`, `row`, `value`, `value huge`, `meter`, `dim`, `good warn bad info`. Buttons: `main`, `on`, `icon`, `big`, `plain`.
- Colours: `--ink --dim --on --onink --good --warn --bad --info`, and as three numbers `--panel --lift --deep`: `rgba(var(--lift), .2)`.
- `1rem` is the car screen's own letter size on that display. Use it for everything and the page fits every car: 1280 x 480 in the Paragon, 960 x 1044 in the Schafter, and halves of those.
- Every change on the screen costs the game a little time. Change what changed, and leave out endless animations and blur.

---

## 4. Mods

A mod in the game, or any program on the same PC, connects to `127.0.0.1:47818` (TCP) and sends one JSON object per line, in UTF-8. The first line says who it is:

```json
{"hello":"My garage","id":"my-garage","author":"You","icon":"home","color":"#2f7d5b"}
{"op":"place","id":"h1","x":60,"y":40,"name":"Beach house","owned":true,"buttons":[{"id":"door","name":"Garage"}]}
```

That is a whole integration: the house is on the map, its building lights up, and its card has a button. When it is pressed, this line comes back:

```json
{"op":"pressed","place":"h1","button":"door"}
```

When the link ends, everything of the mod goes from the screen by itself.

`docs\mods` has a garage with houses to buy, ready to try:

| File | |
| --- | --- |
| `car_screen.h` | For C++ mods: one header with nothing else needed. It has a thread of its own, never makes the game wait, and connects again by itself. |
| `garage.cpp` | The garage with it. |
| `garage.rs` | In Rust. |
| `garage.py` | In Python. |
| `garage.ps1` | In PowerShell, which every Windows has: `powershell -ExecutionPolicy Bypass -File garage.ps1` |

With the header it is this much:

```cpp
#include "car_screen.h"
static CarScreen screen("my-garage", "My garage", "home", "#2f7d5b");

void on_load() {
    screen.start([] {   // each time a link is made: tell everything
        screen.send(R"({"op":"place","id":"h1","x":60,"y":40,"name":"Beach house","owned":true,"buttons":[{"id":"door","name":"Garage"}]})");
    });
}
void on_tick() {        // from your mod's own loop, so that you may call the game here
    for (std::string line; screen.next(line);)
        if (line.find("\"button\":\"door\"") != std::string::npos) open_garage();
}
```

### What a mod can send

The same things as a script, each as one line:

| Line | As in a script |
| --- | --- |
| `{"op":"places","list":[…]}` | `car.map.places` |
| `{"op":"place","id":…}` | `car.map.place` |
| `{"op":"remove","id":…}` | `car.map.remove` |
| `{"op":"areas","list":[…]}` | `car.map.areas` |
| `{"op":"waypoint","x":…,"y":…,"name":…}` | `car.map.go`; without `x` and `y`: `car.map.stop` |
| `{"op":"show","x":…,"y":…}` | `car.map.show` |
| `{"op":"panel","title":…,"rows":[…]}` | `car.panel`; it shows as an app of its own |
| `{"op":"row","id":…,"value":…}` | `car.row` |
| `{"op":"item","id":…,"text":…}` | `car.item` |
| `{"op":"say","text":…,"chime":true}` | `car.say` |
| `{"op":"ask","id":…,"title":…,"button":…,"honk":true}` | `car.ask` |
| `{"op":"open","app":"maps"}` | `car.open` |
| `{"op":"car","do":["door",0,true]}` | `car.do` |
| `{"op":"radio","do":"next"}`, `{"op":"media","do":"pause"}` | `car.radio`, `car.media` |
| `{"op":"listen","to":["car","place"]}` | `car.on` |
| `{"op":"tell","data":…}` | To the mod's own app, see below |

### What comes back

| Line | When |
| --- | --- |
| `{"op":"hello","id":…,"version":1,"carScreen":"0.34.1"}` | The link is made |
| `{"op":"now","car":{…},"place":{…}}` | Something that you listen to changed. Only the topics that changed are there |
| `{"op":"pressed","place":…,"button":…}` or `{"op":"pressed","row":…,"button":…}` | A button on a card or in the panel |
| `{"op":"changed","row":…,"value":…}` | A switch, slider, choice or field in the panel |
| `{"op":"answer","id":…,"yes":true}` | The answer to `ask` |
| `{"op":"told","data":…}` | From the mod's own app |
| `{"op":"error","text":…}` | Something was wrong with a line. The rest still works |

Answers and `now` only come while the car screen is on. What the mod sends meanwhile is kept, and shows once it is on again.

### A mod with a page of its own

Give the mod and an app in `car-screen\apps` the same `id`. Then the two can send each other anything:

```js
car.on('told', data => draw(data.houses));     // from the mod's {"op":"tell","data":{"houses":[…]}}
car.tell({ do: 'buy', id: 2 });                // arrives there as {"op":"told","data":{"do":"buy","id":2}}
car.on('mod', here => { if (here) car.tell({ want: 'houses' }); });
```

`apps\Example - Garage` is the page of the garage in `docs\mods`.

---

## 5. Skins and redesigns

`skins\README.txt` has colours, pictures, dials, icons and `skin.css`. A skin can also bring pages in place of the car screen's own:

```json
{
  "name": "My redesign",
  "colors": { "buttons": "#ffb54d" },
  "pages": { "home": "home.html", "telemetry": "telemetry.html", "cluster": "cluster.html" }
}
```

Leave out the ones that stay as they are. The pages are written like an app's, with the same `car`, the same attributes and `/car-screen.css`. They may control the car and what plays, and never reach the internet. `skins\Example redesign` has all three.

- **home**: `car.on('apps', …)` has the apps, and `car.open(id)` opens one.
- **telemetry**: the page of the Telemetry app.
- **cluster**: the whole dash cluster, about 3 to 1 (1536 x 496, and 816 x 312 in the Paragon). Nobody can press anything there. Paint a background, or it stays black.

People can keep a skin's colours and turn its pages off in **Settings > Skins**.

---

## Icons

An `icon` is one of these:

1. A name: `ahead ajar arms bag basket big bin bonnet book boot brake brush bulb cam car cash chat clock cut dash door down drink edit engine find flag flip food fuel game gauge gear globe go grid grip gym half hazard head heart heat high home keys layers left lock low mail many map mic minus mirror news next next1 north note off one pair park pause pedal phone pin play plug plus power prev radio recent right road roof sharp shifter shop shrink side siren star sun swap target turnl turnr tyre unlock up user video vol wheel whole wide window wiper wrench x`
2. A drawing: the path of an SVG on a square of 24 x 24, drawn as a line: `"M4 19h16M5 16 17 6"`
3. A picture in the app's folder: `"icons/garage.png"` (.png, .jpg, .webp, .svg)
4. A picture as text, for a mod without a folder: `"data:image/png;base64,…"`, up to 90,000 letters

## What an app can't do

An app is boxed in, so that people can try one without having to trust it. It can't:

- read files on the PC, other apps, the person's logins or the websites that are open
- reach a site that isn't named in `internet`. The person sees the names and is asked once. The site has to allow other pages (CORS), as with any web page. `localhost:PORT` works for a program of your own
- open other pages, windows or downloads

A mod is a program and can do what programs can. Only mods on the same PC can connect.

## Limits

| | |
| --- | --- |
| Places | 3,000 for each app or mod |
| Areas | 300, with 400 points each |
| Rows in a panel | 80 |
| Items | 20 |
| Kept by an app | 32 KB, 600 KB for all together |
| A mod's line | 1 MB, and 200 lines a second |
| Mods connected | 32 |

## When something doesn't work

- **Settings > Apps and mods** has the last error of every app.
- `console.log` and errors show in the browser's tools: open `Try apps without the game.cmd`, and press F12 in its window.
- A mod gets `{"op":"error"}` with the reason. Any telnet program can be a mod for a try.
- Nothing connects: the car screen runs only while the game does, or when it was opened by hand. Try again every few seconds, as the examples do.
