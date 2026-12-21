#!/usr/bin/env bash
# cargo-apk creates a NativeActivity APK without classes.dex; append our bridge,
# align and sign again with the exact same release keystore.
set -euo pipefail
APK=${1:?APK path required}
: "${CARGO_APK_RELEASE_KEYSTORE:?keystore required}"
: "${CARGO_APK_RELEASE_KEYSTORE_PASSWORD:?keystore password required}"
SDK=${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}
: "${SDK:?Android SDK required}"
TOOLS=$(find "$SDK/build-tools" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -1)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
cp "$APK" "$TMP/unsigned.apk"
zip -q -d "$TMP/unsigned.apk" 'META-INF/*' || true
cp "$ROOT/android/generated/classes.dex" "$TMP/classes.dex"
(cd "$TMP" && zip -q unsigned.apk classes.dex)
"$TOOLS/zipalign" -f 4 "$TMP/unsigned.apk" "$TMP/aligned.apk"
export GHOSTBOOK_APK_PASSWORD="$CARGO_APK_RELEASE_KEYSTORE_PASSWORD"
"$TOOLS/apksigner" sign --ks "$CARGO_APK_RELEASE_KEYSTORE" --ks-pass env:GHOSTBOOK_APK_PASSWORD --out "$TMP/signed.apk" "$TMP/aligned.apk"
"$TOOLS/apksigner" verify "$TMP/signed.apk"
cp "$TMP/signed.apk" "$APK"
