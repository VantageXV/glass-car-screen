#!/bin/sh
# Builds media.jar, the part that runs on the phone. Needs javac, and in $1 the folder with
# android-all-17-robolectric-16653203.jar (Maven Central) and r8.jar (storage.googleapis.com/r8-releases).
set -e
here=$(cd "$(dirname "$0")" && pwd); out=$(mktemp -d)
javac -nowarn --release 11 -cp "$1/android-all-17-robolectric-16653203.jar" -d "$out" "$here/carscreen/Media.java"
java -cp "$1/r8.jar" com.android.tools.r8.D8 --release --min-api 30 --lib "$1/android-all-17-robolectric-16653203.jar" --output "$here/media.jar" "$out"/carscreen/*.class
rm -r "$out"
