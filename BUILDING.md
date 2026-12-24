# Building

On Linux, or in WSL on Windows:

```sh
sudo apt install mingw-w64 curl zip unzip
rustup target add x86_64-pc-windows-gnu
./build.sh
```

`dist/` then has both downloads and their checksums. The script gets two things from their official pages, scrcpy and Microsoft's WebView2 loader, and checks them.

| Folder | What it is |
| --- | --- |
| `addon/` | The add-on that the game loads, in Rust: finds the screens and draws on them, controls, camera, sound, and what the car screen knows about the car, the radio and the map. `addon/addon` is where it starts. |
| `car-screen/` | The program that draws the screen: `src/` in Rust, `ui/` is the page itself, `apps/`, `skins/`, `docs/`. |
| `package/` | The texts that go into the downloads. |

The add-on is one file for both ways of loading. Its ending decides: `car_screen.asi` waits until the game is in memory, because VISE loads it while the game is starting; `car_screen.dll` starts at once, because LarpMoreBetter waits for it.

## The page without the game

```sh
cd car-screen && cargo run --release --bin car-screen -- --demo
```

It opens the car screen in a window with a made-up car. Changes in `ui/` need a new start.
