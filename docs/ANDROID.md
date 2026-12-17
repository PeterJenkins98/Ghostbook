# Android build

Ghostbook uses `eframe`/`egui` + `winit`, so the same code runs on Android via
`cargo-apk` (which packages a NativeActivity cdylib).

## Prerequisites

- Rust stable with Android targets:
  `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`
- Android SDK (`ANDROID_SDK_ROOT`) with `platforms/` and `build-tools/`
- Android NDK (`ANDROID_NDK_ROOT` or `ANDROID_NDK_HOME`, r25+)
- `cargo install cargo-apk --version 0.10.0 --locked`

GitHub's `ubuntu-latest` runners ship the SDK/NDK preinstalled; the workflow
(`.github/workflows/android.yml`) only adds the Rust targets and cargo-apk.

## Build

```bash
cargo apk build --release --lib -p ghostbook-app
ls target/release/apk/     # ghostbook-app.apk
```

`--lib` is required: it makes cargo-apk package only the cdylib target
(`src/lib.rs` with the `android_main` entry point), not the desktop binary.

## How the Android entry point works

- `crates/ghostbook-app/src/lib.rs` builds as `crate-type = ["cdylib", "rlib"]`.
- On Android it exports `android_main(app)`, which hands the `AndroidApp` to
  winit through `NativeOptions.event_loop_builder` (required — winit panics
  without it), then starts the normal eframe app.
- `cargo-apk` generates `AndroidManifest.xml` from
  `[package.metadata.android]` in the crate's `Cargo.toml` (package name,
  label, theme, INTERNET permission, build targets). The file under
  `android/` is a reference only.

## Release signing

CI produces an APK signed with the debug keystore (fine for sideloading).
For Play Store, sign with your own keystore:

```bash
jarsigner -verbose -sigalg SHA256withRSA -digestalg SHA-256 \
  -keystore ghostbook.jks target/release/apk/ghostbook-app.apk ghostbook
zipalign -v 4 target/release/apk/ghostbook-app.apk ghostbook-aligned.apk
```

## Notes

- INTERNET permission is declared in Cargo.toml metadata (Graph API access).
- Data dir on Android falls back to app-private storage via `dirs::data_dir()`;
  if unavailable the app uses in-memory + `.ghostbook` fallback.
