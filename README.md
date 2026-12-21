# 👻 Ghostbook

A free and open-source (MIT), read-only, time-based Facebook feed client written in **multiplatform Rust**.

- Polished, smooth feed grouped by time (Today / Yesterday / weekday / date)
- Local fuzzy search over posts and follows
- Import follows from a Facebook **“Download your information” backup zip** or add them manually
- Multiplatform: **Linux, BSD, Android** (only Android is released for now)
- Privacy-first: token + follows + cache stay on your device

> **Experimental public-page mode:** Add page usernames or simple Facebook page URLs under Follows, then press Refresh. Public-page mode is the default for new installs; existing token users can enable it in Settings. No token or Facebook login is used. The on-demand reader uses the Facebook Page Plugin (up to five recent posts), with a desktop HTML fallback; Facebook may return no posts, require login, block requests, or change its format. Meta’s [automated data collection terms](https://www.facebook.com/legal/automated_data_collection_terms) require prior written permission. Graph API and demo modes remain available.

## Features

- Read-only feed (no posting, liking, or commenting)
- Time-based grouping + relative timestamps (“5m ago”, “2h ago”)
- Search (fuzzy, local)
- Follows manager: import zip, manual add/remove, per-author filter
- Settings: token save/validate/clear (local only)
- Experimental public-page mode (no token; availability varies)
- Demo mode when no token is configured and public-page mode is off

## Quick start (Linux / BSD)

Download `ghostbook_0.1.10_amd64.deb` from the [Releases](https://github.com/PeterJenkins98/Ghostbook/releases) page, then:

```bash
sudo dpkg -i ghostbook_0.1.10_amd64.deb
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

MIT — see [LICENSE](LICENSE). The public-page reader adapts T-Post’s MIT-licensed bridge; see [attribution and license](docs/third-party/T-Post-NOTICE.md).

## Disclaimer

Not affiliated with Meta Platforms, Inc. Facebook is a trademark of Meta. Use responsibly and in accordance with Facebook’s Terms and the Graph API policies.

### Desktop video playback

When a post contains a video permalink or direct Facebook video stream, tap its play overlay. On Linux/BSD this uses `yt-dlp`, `ffmpeg` and `ffplay` from PATH; Debian installs these as recommended packages. You can paste a public video permalink into the player when the feed only supplies a preview. Videos that Facebook does not expose cannot be played. Android plays direct streams or Facebook’s embedded player in the post. Videos may require an additional play tap inside Facebook’s embed. To build the Android player, run `./android/build-player-dex.sh` before `cargo apk build`, then run `./android/attach-player-dex.sh <apk-path>` with the release keystore environment variables set; the release workflow performs these steps automatically.

Double-click a photo to view it full-screen; click again to close. The post’s options menu can save image attachments and directly available MP4 video attachments (up to 100 MB). Feed refreshes keep the current position; tap the new-post notification to jump to new items.
