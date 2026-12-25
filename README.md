<div align="center">

# Glass Car Screen

**A real, working touchscreen for the dashboards of GTA VI's cars.**
Maps with the game's own streets, YouTube and Spotify through the car's speakers, the game's radio, live telemetry, and switches for the doors, windows and lights.

![Version](https://img.shields.io/badge/version-0.34.1_beta-2f8bff)
![Game](https://img.shields.io/badge/game-1.0.2.1-444)
![Platform](https://img.shields.io/badge/Windows-10_%7C_11-444)
![Loads with](https://img.shields.io/badge/loads_with-VISE_%7C_LarpMoreBetter-1fae7a)
![License](https://img.shields.io/badge/license-GPL--3.0--or--later-444)

[**Download**](../../releases) · [Install](#install) · [Controls](#controls) · [Make your own apps](#make-your-own) · [Help](#help)

<img src="docs/images/home.png" width="820" alt="The home screen: the game's time, apps and the radio">

</div>

It is a separate add-on. **No file of the game, of your build or of a mod loader is changed or replaced**, and taking it out is deleting a few files.

> [!NOTE]
> This is a beta. With LarpMoreBetter, versions up to 0.31 have been played in the game. Loading it with VISE, and what is new since then, such as the split screen and the speed limit sign, have so far been tested outside the game only. If something is off, [please say so](../../issues/new/choose).

The pictures here are the screen itself, showing a made-up town and a made-up radio station. In the game, both are the game's own.

## What it does

### Maps

<img align="right" width="430" src="docs/images/maps.png" alt="Maps with a route, street names, shops and buildings">

- The game's own roads, street names, shops and buildings, read from your running game. Buildings you can go into stand out.
- Your waypoint and the game's route to it, with the next turn, the distance and the time left.
- The speed limit of the road you are on, red while you are too fast.
- Search for streets, shops, or kinds of places from the nearest.
- Save places with a name and an icon, and put them on the map as one-press buttons.
- North up or turning with the car, a button that follows you, filters, and a light or dark map.
- Low on fuel? It offers the way to the nearest gas station. One honk accepts.

<br clear="right">

### Music, video, TV and the web

<img align="right" width="430" src="docs/images/animus.png" alt="The Animus with its two screens: home above, Maps below">

- YouTube, Spotify and a full browser. Any website can become an app.
- The sound comes from the car, and only from there.
- The game's own TV channels, live, with adverts, news and shows.
- The game's radio with station logos, song names and on-demand episodes. Radio, TV and apps never play over each other.
- Sign in on your desktop with your own mouse and keyboard, before you start the game.
- A miniplayer, and a music mode.
- Your own Android phone on the screen, over USB, if you want.

<br clear="right">

### Up to four apps at once

<img align="right" width="430" src="docs/images/split-screen.png" alt="Car controls, Maps and Telemetry beside each other">

- Split the screen into two, three or four parts, each with an app of its own, in every car.
- Drag an app by its title to another part, and the lines between the parts to give one more room.
- One press gives an app the whole screen, and another brings the rest back.

<br clear="right">

### The car

<img align="right" width="430" src="docs/images/car-controls.png" alt="Car controls: doors, windows, bonnet, boot and locks">

- Every door and window, the bonnet and the boot, locks, mirrors, lights, wipers, indicators, roof, engine and horn. Only what the car really has is shown.
- Telemetry: speed, revs, gear, fuel, engine, bodywork and more, as icons, dials or text.
- A sidebar with the readings you pick.

<br clear="right">

### Your own dash cluster

Behind the wheel, keep the car's own gauges or use these. Move, resize, add and remove everything on them.

<p>
<img width="49%" src="docs/images/dash-cluster.png" alt="The dash cluster">
<img width="49%" src="docs/images/dash-cluster-paragon.png" alt="The dash cluster in the Paragon">
</p>

### Skins

Colours, backgrounds, icons, dials, or whole pages. Several come with it, and a skin is just a folder with a text file and pictures.

<p>
<img width="49%" src="docs/images/skin-blue-glow.png" alt="The skin Blue glow">
<img width="49%" src="docs/images/skin-neon.png" alt="The skin Neon">
</p>

## Cars

| Car | Screens | Dash cluster |
| --- | --- | --- |
| **Benefactor Dubsta** | One wide screen | Yes |
| **Obey Animus** | Two, one above the other. Any app can go on either | Yes |
| **Benefactor Schafter S** | One tall screen, with room for apps above and beside each other | Yes |
| **Enus Paragon** | One wide screen | Yes, over both dials and the two small ones |

<p align="center"><img height="420" src="docs/images/tall-screen.png" alt="The Schafter S's tall screen with Maps above and Telemetry below"></p>

## Install

You need the game in version **1.0.2.1**, on Windows 10 or 11, with Microsoft Edge, Chrome or another Chromium browser. Close the game first, then pick **one** way:

### Any build, with VISE

[VISE](https://github.com/letilav0/VISE) loads plugins into the Windows builds it supports, so this way isn't tied to one of them.

1. Install [VISE for Windows](https://github.com/letilav0/VISE/releases) 0.9.10 or newer, as its page says: its files go beside your build's own `.exe`.
2. Get `glass-car-screen-0.34.1-VISE.zip` from [Releases](../../releases).
3. Put its `plugins` and `car-screen` folders in that same folder, and let Windows merge `plugins`.

```
the folder with your build's .exe
├── xinput1_4.dll, vise_core.dll          from VISE
├── plugins\car_screen.asi, car_screen.txt
└── car-screen\
```

### LarpMoreBetter 0.8.1, without VISE

1. Get `glass-car-screen-0.34.1-LarpMoreBetter.zip` from [Releases](../../releases).
2. Put its `mods` and `car-screen` folders beside `larp-launcher.exe`.

Then start the game as always, get in one of the four cars, start the engine and press **F2** or **LB + RB**.

**Updating:** copy the new files over the old ones. Your settings, logins and own skins stay.

**Removing:** delete `car_screen.*` and `car-screen.json` in `plugins` (or `mods`), and the `car-screen` folder. Settings and logins are in `%LOCALAPPDATA%\Glass car screen`.

## Controls

| | Keyboard and mouse | Controller |
| --- | --- | --- |
| Camera to the screen and back | F2 | LB + RB |
| Screen off or on | Hold F2 | Hold LB + RB |
| Move | Arrow keys, or the mouse | D-pad |
| Select | Enter, or left click | A |
| Back | Backspace, or right click | B |
| Home | Home | Y |
| Play or pause | P | X |
| Previous, next | Page Up, Page Down | LB, RB |
| Switch apps | Tab | View |
| Scroll | Wheel | Right stick |
| Pointer | Mouse | Press the right stick |

Xbox, PlayStation and Steam controllers work. You keep driving with the left stick and the triggers. Text boxes take what you type on your keyboard.

Every key and button can be changed in `car_screen.txt`, and parts of the add-on can be switched off there.

> [!TIP]
> With VISE, its mouse and keyboard plugin uses **F2** too, and its mods menu can use **LB + RB**. If one press does two things, take away the `#` before `toggle` in `plugins\car_screen.txt` and put another key there, such as `toggle = F6, PAD_LB+PAD_RB`.

The full manual is in [`car-screen\README.txt`](package/MANUAL.txt) of the download.

## Make your own

Apps, map places, skins, and links from other mods. Plain files, nothing to compile.

| You want to | You make |
| --- | --- |
| Put places or houses on the map | One text file |
| Add an app | A folder with HTML |
| Add a function that works by itself | A folder with a script |
| Hook up a mod that runs in the game | A few lines in your mod, in any language |
| Change the looks, or replace whole pages | A skin |

Start with the **[guide for developers](car-screen/docs/For%20developers.md)**. There are examples for each, and *Try apps without the game.cmd* opens the car screen on your desktop with a made-up car.

Apps are boxed in: they can't read your files or logins, and one that wants the internet or the car's controls has to ask you first.

## Help

<details>
<summary><b>Nothing happens in the car</b></summary>

- Is it one of the four cars, with its engine running? The screen is black until then.
- Is the game version 1.0.2.1? With any other, the add-on does nothing.
- **With VISE:** `vise.log`, beside the `.exe`, should say `loaded plain ASI 'car_screen.asi'`. No `vise.log` means that VISE isn't loaded.
- **With LarpMoreBetter:** if there is no `mods\car_screen.log`, the `mods` folder isn't beside `larp-launcher.exe`.
- `car_screen.log`, beside the add-on, says what it did and why not if it didn't.

</details>

<details>
<summary><b>The log says the program was not found</b></summary>

The `car-screen` folder isn't where the add-on looks. Put it back as shown under [Install](#install), or write its place after `program =` in `car_screen.txt`.

</details>

<details>
<summary><b>The map is empty</b></summary>

It fills in from around you while you drive, and is then kept on your PC.

</details>

<details>
<summary><b>It costs too much performance</b></summary>

On the car screen: *Settings > Performance* for fewer updates a second, and *Settings > Resolution* for fewer pixels. When the screen or the engine is off, it uses next to nothing.

</details>

<details>
<summary><b>I see the car's own screen for a moment</b></summary>

That can happen while a car loads. It is known, and harmless.

</details>

When you [report a problem](../../issues/new/choose), add `car_screen.log`. Look through it first: folder names in it can hold your Windows user name.

## Your privacy

- Nothing is collected and there are no accounts. The internet is used only for what you open, for the font (Google Fonts), and for logos and pictures of what you play.
- Logins are kept by the browser, on your PC, in `%LOCALAPPDATA%\Glass car screen`. **Never share that folder.**
- The map comes from your own game while it runs, and stays on your PC. The TV is the game's own, played by your game. No file, map, video or picture of the game is in this repository or in the downloads.

## Known limits

- Game version 1.0.2.1 only, and Windows only. A new game version needs a new version of this.
- Four cars so far.
- Do not use both downloads at once. If you do, the second one stays off.
- A LarpMoreBetter that already has a car screen built in and turned on keeps its own.

## Building

`./build.sh` makes both downloads, on Linux or in WSL. See [BUILDING.md](BUILDING.md).

## Credits and license

By **VantageXV**. Free software under the [GNU GPL, version 3 or later](LICENSE). Large parts of the add-on come from [LarpMoreBetter](https://github.com/larp-more-better/larp-more-better), and VISE by letilav0 makes it work across builds. Everyone else is in [CREDITS.md](CREDITS.md).

This is a fan project. It is not made, approved or supported by Rockstar Games, Take-Two Interactive, or the makers of the apps it can open. All names belong to their owners. You need your own copy of the game.
