#!/bin/sh
# Builds everything and packs the two zips that people download, into dist/
# On Linux, or in WSL on Windows. It needs Rust (rustup), curl, zip, unzip and mingw-w64:
#   sudo apt install mingw-w64 curl zip unzip && rustup target add x86_64-pc-windows-gnu
set -e
cd "$(dirname "$0")"; here=$PWD; target=x86_64-pc-windows-gnu
version=$(sed -n 's/^version = "\(.*\)"/\1/p' car-screen/Cargo.toml | head -1)
# No folder names of this PC in the programs.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$here=src"
(cd addon && cargo build --locked --release --target $target -p car-screen-addon --lib)
(cd car-screen && cargo build --locked --release --target $target)

# Two things by others, unchanged from their official downloads.
get() { [ -f "downloads/$1" ] || curl -fsSL -o "downloads/$1" "$2"; echo "$3  downloads/$1" | sha256sum -c -; }
mkdir -p downloads
get scrcpy.zip https://github.com/Genymobile/scrcpy/releases/download/v5.2/scrcpy-win64-v5.2.zip f5f70ed1f7fa09577f1b6d79743623bfd52f325c5e4d3c37eec6771d8234e0fa
get webview2.zip https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.3800.47/microsoft.web.webview2.1.0.3800.47.nupkg 56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db

out=dist/files; rm -rf dist; mkdir -p "$out/car-screen/scrcpy" "$out/car-screen/licenses"
cp car-screen/target/$target/release/car-screen.exe "$out/car-screen/"
cp car-screen/target/$target/release/open-car-screen.exe "$out/car-screen/Open car screen.exe"
cp -r car-screen/apps car-screen/skins car-screen/docs "car-screen/Try apps without the game.cmd" "$out/car-screen/"
cp package/MANUAL.txt "$out/car-screen/README.txt"
cp LICENSE "$out/car-screen/licenses/GPL-3.0.txt"; cp addon/ui/Inter-LICENSE-OFL-1.1.txt "$out/car-screen/licenses/"; cp CREDITS.md THIRD-PARTY.txt "$out/car-screen/licenses/"
unzip -qojp downloads/webview2.zip LICENSE.txt > "$out/car-screen/licenses/WebView2.txt"
unzip -qoj downloads/webview2.zip build/native/x64/WebView2Loader.dll -d "$out/car-screen"
unzip -qoj downloads/scrcpy.zip '*/adb.exe' '*/AdbWinApi.dll' '*/AdbWinUsbApi.dll' '*/scrcpy-server' '*/LICENSE.txt' -d "$out/car-screen/scrcpy"

# The same add-on twice: as VISE loads it, and as LarpMoreBetter does. Only its folder and ending differ.
pack() { # <name> <folder> <ending>
    mkdir -p "$out/$2"
    cp addon/target/$target/release/car_screen.dll "$out/$2/car_screen.$3"; cp addon/car_screen.txt "$out/$2/"
    cp "package/README-$1.txt" "$out/README - Glass Car Screen.txt"
    (cd "$out" && zip -qrX "$here/dist/glass-car-screen-$version-$1.zip" .)
    rm -r "${out:?}/$2" "$out/README - Glass Car Screen.txt"
}
pack VISE plugins asi
pack LarpMoreBetter mods dll
rm -r "$out"
(cd dist && sha256sum *.zip > SHA256SUMS.txt && cat SHA256SUMS.txt)
