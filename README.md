# 👻 Ghostbook

A free and open-source (MIT), read-only, time-based Facebook feed client written in **multiplatform Rust**.

- Polished, smooth feed grouped by time (Today / Yesterday / weekday / date)
- Local fuzzy search over posts and follows
- Import follows from a Facebook **“Download your information” backup zip** or add them manually
- Multiplatform: **Linux, BSD, Android** (only Android is released for now)
- Privacy-first: token + follows + cache stay on your device

> **Important — no unauthenticated API:** Facebook does not offer a public, no-auth API for posts. Ghostbook uses the **official Graph API** with a user-supplied access token (stored locally). It does **not** scrape, bypass login, or violate Facebook’s Terms. Without a token it runs in demo mode with sample posts so the UI is fully usable offline.

## Features

- Read-only feed (no posting, liking, or commenting)
- Time-based grouping + relative timestamps (“5m ago”, “2h ago”)
- Search (fuzzy, local)
- Follows manager: import zip, manual add/remove, per-author filter
- Settings: token save/validate/clear (local only)
- Demo mode when no token is configured

## Quick start (Linux / BSD)

Download `ghostbook_0.1.2_amd64.deb` from the [Releases](https://github.com/PeterJenkins98/Ghostbook/releases) page, then:

```bash
sudo dpkg -i ghostbook_0.1.2_amd64.deb
ghostbook-app   # or launch "Ghostbook" from your app menu
```

Requirements: `libc6 >= 2.39` (Debian 13, Ubuntu 24.04, or newer) plus the
X11/Wayland libraries listed in the package — `apt` resolves those automatically.

Or build from source:

```bash
git clone https://github.com/PeterJenkins98/Ghostbook.git
cd Ghostbook
cargo run -p ghostbook-app
```

A `.deb` is produced by CI on every `v*` tag (`.github/workflows/deb.yml`).

## Android

Ghostbook is built with `egui`/`eframe` (winit) so the same Rust code runs on Android.

```bash
# Install Android NDK + cargo-apk (see docs/ANDROID.md)
cargo apk build --release --lib -p ghostbook-app
# APK lands in target/release/apk/
```

CI builds a release APK on every tag (`.github/workflows/android.yml`) and attaches it to the GitHub Release. Only Android and Debian packages are published as releases for now; other platforms build from source via `cargo build`.

## Getting a Graph API token

1. Go to [Facebook Graph API Explorer](https://developers.facebook.com/tools/explorer)
2. Create/select an app, generate a **User Access Token** with read permissions (e.g. `user_posts`, `pages_read_engagement` — subject to app review)
3. In Ghostbook: **Settings → paste token → Save → Refresh**

Your token is written to your local data dir (`settings.json`) and only sent to `graph.facebook.com`.

## Importing follows from a backup zip

1. Facebook → Settings → Download your information → JSON format → include friends/followers
2. Unzip not needed — in Ghostbook: **Follows → Import backup zip…**
3. Ghostbook scans for `friends_and_followers`, `followers`, `following`, `pages`, etc. (JSON + HTML fallback) and deduplicates by ID.

## Project layout

```
Cargo.toml                  # workspace
crates/
  ghostbook-core/           # feed, follows, search, backup import, Graph API client
  ghostbook-app/            # egui UI (Linux/BSD/Android)
android/                    # Android manifest reference (cargo-apk generates its own)
docs/                       # build docs
packaging/                  # .deb layout + build script
.github/workflows/          # CI (Linux), Android release, Debian package
```

## License

MIT — see [LICENSE](LICENSE).

## Disclaimer

Not affiliated with Meta Platforms, Inc. Facebook is a trademark of Meta. Use responsibly and in accordance with Facebook’s Terms and the Graph API policies.
