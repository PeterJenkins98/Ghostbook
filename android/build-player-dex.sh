#!/usr/bin/env bash
# Build the Android UI bridge with the SDK, not a checked-in binary.
set -euo pipefail
SDK=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}
: "${SDK:?Set ANDROID_SDK_ROOT or ANDROID_HOME to your Android SDK}"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
JAR="$SDK/platforms/android-34/android.jar"
D8=$(find "$SDK/build-tools" -mindepth 2 -maxdepth 2 -name d8 -type f | sort -V | tail -1)
[ -f "$JAR" ] && [ -x "$D8" ] || { echo 'Android SDK 34 and build-tools (d8) required' >&2; exit 1; }
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/classes" "$TMP/dex" "$ROOT/android/generated"
javac -source 8 -target 8 -bootclasspath "$JAR" -d "$TMP/classes" "$ROOT/android/java/org/ghostbook/VideoPlayer.java"
"$D8" --min-api 24 --lib "$JAR" --output "$TMP/dex" $(find "$TMP/classes" -name '*.class' -print)
cp "$TMP/dex/classes.dex" "$ROOT/android/generated/classes.dex"
