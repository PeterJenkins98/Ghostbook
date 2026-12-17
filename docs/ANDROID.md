# Android build

Ghostbook uses `eframe`/`egui` + `winit`, so the same binary runs on Android via `cargo-apk`.

## Prerequisites

- Rust stable + `cargo-apk` (`cargo install cargo-apk`)
- Android NDK (r25+) + SDK platform 34
- `ANDROID_NDK_HOME` env var pointing at the NDK

## Build

```bash
export ANDROID_NDK_HOME=/path/to/android-ndk
cargo apk build --release -p ghostbook-app
ls target/android/artifacts/
```

## Release signing

CI produces an unsigned APK for testing. For Play Store, sign with your own keystore:

```bash
jarsigner -verbose -sigalg SHA256withRSA -digestalg SHA-256 \
  -keystore ghostbook.jks target/android/artifacts/ghostbook-app.apk ghostbook
zipalign -v 4 target/android/artifacts/ghostbook-app.apk ghostbook-aligned.apk
```

## Notes

- `android/AndroidManifest.xml` declares INTERNET (for Graph API) and NativeActivity.
- Data dir on Android falls back to app-private storage via `dirs::data_dir()`; if unavailable the app uses in-memory + `.ghostbook` fallback.
