#[cfg(target_os = "android")]
mod android_input;
mod export;
mod images;
#[cfg(not(target_os = "android"))]
mod player;
mod theme;

use std::path::PathBuf;

use eframe::egui;
use ghostbook_core::api::{demo_posts, GraphApiClient};
use ghostbook_core::feed::{
    plan_feed, prepare_posts, FeedEngine, FeedKind, FeedPlan, RefreshInbox, RequestGate,
};
use ghostbook_core::follows::{Follow, FollowSource};
use ghostbook_core::models::Post;
use ghostbook_core::search::{search_follows, search_posts};
use ghostbook_core::store::AppStore;
use theme::{G_ADD, G_ATTACH, G_CLEAR, G_EXTERNAL, G_IMPORT, G_REFRESH, G_SEARCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Feed,
    Follows,
    Settings,
    Help,
}

/// Severity of the last status-bar message (P0-4: errors must not be faint).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Info,
    Success,
    Error,
}

struct GhostbookApp {
    store: AppStore,
    images: images::Images,
    #[cfg(not(target_os = "android"))]
    player: player::Player,
    logo: egui::TextureHandle,
    next_refresh: Option<std::time::Instant>,
    startup_refresh: bool,
    feed_kind: FeedKind,
    clock_anchor: i64,
    selected_page: Option<String>,
    visible_posts: usize,
    older_cursors: std::collections::HashMap<String, String>,
    auto_paging_paused: bool,
    request_gate: RequestGate,
    request_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    feed_result: Option<
        std::sync::mpsc::Receiver<(
            u64,
            Vec<Post>,
            Vec<String>,
            std::collections::HashMap<String, String>,
            bool,
        )>,
    >,
    #[cfg(target_os = "android")]
    keyboard_visible: bool,
    #[cfg(target_os = "android")]
    video_input: Option<String>,
    #[cfg(target_os = "android")]
    android_inline_post: Option<String>,
    #[cfg(target_os = "android")]
    android_inline_rect: Option<egui::Rect>,
    #[cfg(target_os = "android")]
    android_inline_last: Option<([i32; 4], bool)>,
    #[cfg(target_os = "android")]
    android_inline_seen: bool,
    feed: FeedEngine,
    follows_cache: Vec<Post>,
    follows_cache_ready: bool,
    clock_prefetch: Option<std::sync::mpsc::Receiver<(String, Vec<Post>)>>,
    clock_cache: Option<(String, Vec<Post>)>,
    refresh_inbox: RefreshInbox,
    scroll_to_top: bool,
    fullscreen_image: Option<String>,
    fullscreen_opened: Option<std::time::Instant>,
    tab: Tab,
    search_query: String,
    follows_query: String,
    status: String,
    status_kind: StatusKind,
    is_loading: bool,
    export_result: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    new_follow_id: String,
    new_follow_name: String,
    token_input: String,
    show_token: bool,
    import_report: Option<(String, StatusKind)>,
    selected_author: Option<String>,
    import_path: String,
    /// Post id whose card stroke is brightened this frame (1-frame hover lag).
    hovered_card: Option<String>,
}

/// Deterministic per-author avatar color (matches the preview's varied dots).
const AVATAR_COLORS: [egui::Color32; 5] = [
    egui::Color32::from_rgb(70, 110, 180),
    egui::Color32::from_rgb(122, 92, 196),
    egui::Color32::from_rgb(63, 143, 106),
    egui::Color32::from_rgb(176, 122, 61),
    egui::Color32::from_rgb(168, 82, 108),
];

fn avatar_color(id: &str) -> egui::Color32 {
    let mut h: usize = 0;
    for b in id.bytes() {
        h = h.wrapping_mul(31).wrapping_add(b as usize);
    }
    AVATAR_COLORS[h % AVATAR_COLORS.len()]
}

/// Tab as text with an accent underline for the active tab (Option A top bar).
fn tab(ui: &mut egui::Ui, selected: bool, label: &str) -> bool {
    let color = if selected {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    let resp = ui
        .add(
            egui::Button::new(egui::RichText::new(label).size(16.0).color(color))
                .min_size(egui::vec2(64.0, 44.0))
                .frame(false),
        )
        .on_hover_text(format!("Open {label} tab"));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if selected {
        let r = resp.rect;
        ui.painter().line_segment(
            [
                egui::pos2(r.left(), r.bottom() - 1.0),
                egui::pos2(r.right(), r.bottom() - 1.0),
            ],
            egui::Stroke::new(2.0, theme::ACCENT),
        );
    }
    resp.clicked()
}

impl GhostbookApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Compact Native token layer — see theme.rs / docs/UI_AUDIT.md
        let mut style = egui::Style::default();
        theme::apply(&mut style);
        cc.egui_ctx.set_style(style);
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "noto-emoji-expanded".into(),
            egui::FontData::from_static(include_bytes!(
                "../../../assets/fonts/NotoEmoji-Regular.ttf"
            )),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("noto-emoji-expanded".into());
        }
        cc.egui_ctx.set_fonts(fonts);

        let store = AppStore::new().unwrap_or_else(|_| {
            // Fallback to in-memory if disk fails (e.g. Android sandbox)
            AppStore {
                settings: ghostbook_core::store::AppSettings::default_with_defaults(),
                follows: ghostbook_core::follows::FollowsStore::new(),
                data_dir: PathBuf::from(".ghostbook"),
            }
        });

        let token_input = store.settings.access_token.clone();
        let has_token = !store.settings.access_token.trim().is_empty();
        let public_mode = store.settings.public_page_mode;

        let initial_post_count = store.settings.posts_per_load.clamp(1, 50);
        let clock_anchor = chrono::Utc::now().timestamp()
            - i64::from(store.settings.clock_hours.clamp(1, 24)) * 3600;
        let logo_png = image::load_from_memory(include_bytes!(
            "../../../android/res/mipmap-xxxhdpi/ic_launcher.png"
        ))
        .expect("bundled logo")
        .to_rgba8();
        let logo_size = [logo_png.width() as usize, logo_png.height() as usize];
        let logo = cc.egui_ctx.load_texture(
            "ghostbook-logo",
            egui::ColorImage::from_rgba_unmultiplied(logo_size, logo_png.as_raw()),
            egui::TextureOptions::LINEAR,
        );
        Self {
            store,
            images: images::Images::default(),
            #[cfg(not(target_os = "android"))]
            player: player::Player::default(),
            logo,
            next_refresh: None,
            startup_refresh: true,
            feed_kind: FeedKind::Follows,
            clock_anchor,
            selected_page: None,
            visible_posts: usize::from(initial_post_count),
            older_cursors: Default::default(),
            auto_paging_paused: false,
            request_gate: RequestGate::default(),
            request_cancel: None,
            feed_result: None,
            #[cfg(target_os = "android")]
            keyboard_visible: false,
            #[cfg(target_os = "android")]
            video_input: None,
            #[cfg(target_os = "android")]
            android_inline_post: None,
            #[cfg(target_os = "android")]
            android_inline_rect: None,
            #[cfg(target_os = "android")]
            android_inline_last: None,
            #[cfg(target_os = "android")]
            android_inline_seen: false,
            feed: FeedEngine::new(if public_mode {
                Vec::new()
            } else {
                demo_posts()
            }),
            follows_cache: Vec::new(),
            follows_cache_ready: false,
            clock_prefetch: None,
            clock_cache: None,
            refresh_inbox: RefreshInbox::default(),
            scroll_to_top: false,
            fullscreen_image: None,
            fullscreen_opened: None,
            tab: Tab::Feed,
            search_query: String::new(),
            follows_query: String::new(),
            status: if public_mode {
                "Public pages — add a page under Follows.".to_string()
            } else if has_token {
                "Loading live posts…".to_string()
            } else {
                "Demo mode — add a Graph API token in Settings for live posts.".to_string()
            },
            status_kind: if has_token {
                StatusKind::Success
            } else {
                StatusKind::Info
            },
            is_loading: false,
            export_result: None,
            new_follow_id: String::new(),
            new_follow_name: String::new(),
            token_input,
            show_token: false,
            import_report: None,
            selected_author: None,
            import_path: String::new(),
            hovered_card: None,
        }
    }

    fn save_post_image(&mut self, post: Post) {
        if self.export_result.is_some() {
            self.set_status(StatusKind::Info, "A post image is already being saved.");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_result = Some(rx);
        self.set_status(StatusKind::Info, "Saving post image…");
        std::thread::spawn(move || {
            let result = export::render(&post).and_then(|data| {
                let name = format!(
                    "ghostbook-{}.png",
                    chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f")
                );
                #[cfg(target_os = "android")]
                {
                    if android_input::save_image(&data, &name) {
                        Ok(format!("Saved to Pictures/Ghostbook/{name}"))
                    } else {
                        Err("Could not save to Pictures. Android 10 or later is required.".into())
                    }
                }
                #[cfg(not(target_os = "android"))]
                {
                    let folder = dirs::picture_dir()
                        .or_else(dirs::home_dir)
                        .ok_or("Cannot locate the Pictures or home folder")?
                        .join("Ghostbook");
                    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                    let path = folder.join(&name);
                    std::fs::write(&path, &data).map_err(|e| e.to_string())?;
                    Ok(format!("Saved {}", path.display()))
                }
            });
            let _ = tx.send(result);
        });
    }

    fn save_attachment(&mut self, url: String, video: bool) {
        if self.export_result.is_some() {
            self.set_status(StatusKind::Info, "An image is already being saved.");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.export_result = Some(rx);
        self.set_status(StatusKind::Info, "Saving attachment…");
        std::thread::spawn(move || {
            let data = if video {
                images::download_video(&url)
            } else {
                images::download_png(&url)
            };
            let result = data
                .ok_or_else(|| {
                    if video {
                        "Could not load the MP4 video attachment (maximum 100 MB).".to_owned()
                    } else {
                        "Could not load the image attachment.".to_owned()
                    }
                })
                .and_then(|data| {
                    let name = format!(
                        "ghostbook-attachment-{}.{}",
                        chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f"),
                        if video { "mp4" } else { "png" }
                    );
                    #[cfg(target_os = "android")]
                    {
                        if if video {
                            android_input::save_video(&data, &name)
                        } else {
                            android_input::save_image(&data, &name)
                        } {
                            Ok(format!(
                                "Saved to {}/Ghostbook/{name}",
                                if video { "Movies" } else { "Pictures" }
                            ))
                        } else {
                            Err(
                                "Could not save attachment; Android 10 or later is required."
                                    .to_owned(),
                            )
                        }
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        let folder = if video {
                            dirs::video_dir()
                        } else {
                            dirs::picture_dir()
                        };
                        let folder = folder
                            .or_else(dirs::home_dir)
                            .ok_or("Cannot locate Pictures or home folder")?
                            .join("Ghostbook");
                        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                        let path = folder.join(name);
                        std::fs::write(&path, data).map_err(|e| e.to_string())?;
                        Ok(format!("Saved {}", path.display()))
                    }
                });
            let _ = tx.send(result);
        });
    }

    fn set_status(&mut self, kind: StatusKind, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_kind = kind;
    }

    fn current_plan(&self) -> FeedPlan {
        plan_feed(
            self.feed_kind,
            &self.store.follows.follows,
            &self.selected_page.iter().cloned().collect::<Vec<_>>(),
            &self.store.settings.muted_pages,
            chrono::Utc::now().timestamp(),
            self.clock_anchor,
        )
    }

    fn clock_cache_key(&self) -> String {
        let mut ids: Vec<_> = self
            .store
            .follows
            .follows
            .iter()
            .filter(|f| {
                self.store
                    .settings
                    .muted_pages
                    .get(&f.id)
                    .map_or(true, |until| *until <= chrono::Utc::now().timestamp())
            })
            .map(|f| f.id.clone())
            .collect();
        ids.sort();
        // Source and token are checked without emitting the key anywhere.
        format!(
            "{:?}:{:?}:{}:{:?}",
            self.store.settings.public_page_mode,
            self.store.settings.access_token,
            self.clock_anchor,
            ids
        )
    }
    fn preload_clock(&mut self) {
        if self.store.settings.public_page_mode
            || self.store.settings.access_token.trim().is_empty()
        {
            return;
        }
        let key = self.clock_cache_key();
        let plan = plan_feed(
            FeedKind::Clock,
            &self.store.follows.follows,
            &[],
            &self.store.settings.muted_pages,
            chrono::Utc::now().timestamp(),
            self.clock_anchor,
        );
        let token = self.store.settings.access_token.clone();
        let limit = self.store.settings.feed_limit.clamp(1, 50);
        let (tx, rx) = std::sync::mpsc::channel();
        self.clock_prefetch = Some(rx);
        std::thread::spawn(move || {
            let client = GraphApiClient::new(token);
            let mut posts = Vec::new();
            for follow in &plan.pages {
                if let Ok(mut page) = client.fetch_page_posts_until(&follow.id, limit, plan.until) {
                    for post in &mut page {
                        post.author.id = follow.id.clone();
                    }
                    posts.extend(page);
                }
            }
            let _ = tx.send((key, prepare_posts(posts, &plan)));
        });
    }

    /// Detach the previous worker before starting another feed. A generation ID
    /// also protects against accepting results from a superseded request.
    fn invalidate_feed(&mut self) {
        if let Some(cancel) = self.request_cancel.take() {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.feed_result = None;
        self.is_loading = false;
        self.request_gate.advance();
    }

    #[cfg(target_os = "android")]
    fn video_bounds(rect: egui::Rect, pixels_per_point: f32) -> [i32; 4] {
        [
            (rect.min.x * pixels_per_point).round() as i32,
            (rect.min.y * pixels_per_point).round() as i32,
            (rect.width() * pixels_per_point).round() as i32,
            (rect.height() * pixels_per_point).round() as i32,
        ]
    }
    #[cfg(target_os = "android")]
    fn start_android_video(&mut self, url: &str, ctx: &egui::Context) -> bool {
        let direct = ghostbook_core::public_pages::is_facebook_video_stream(url)
            && url::Url::parse(url)
                .ok()
                .and_then(|u| {
                    u.host_str()
                        .map(|h| h == "fbcdn.net" || h.ends_with(".fbcdn.net"))
                })
                .unwrap_or(false);
        let permalink = url::Url::parse(url).ok().is_some_and(|u| {
            u.scheme() == "https"
                && matches!(
                    u.host_str(),
                    Some(
                        "facebook.com" | "www.facebook.com" | "m.facebook.com" | "web.facebook.com"
                    )
                )
                && u.port().is_none()
                && u.username().is_empty()
                && u.password().is_none()
                && (u.path().contains("/videos/")
                    || u.path().contains("/reel/")
                    || u.path().contains("/posts/")
                    || (u.path().trim_end_matches('/') == "/watch"
                        && u.query_pairs().any(|(k, v)| k == "v" && !v.is_empty())))
        });
        if !direct && !permalink {
            self.set_status(
                StatusKind::Error,
                "Enter a public Facebook video permalink or video stream.",
            );
            return false;
        }
        let Some(rect) = self.android_inline_rect else {
            self.set_status(StatusKind::Error, "Video preview is no longer visible.");
            return false;
        };
        let bounds = Self::video_bounds(rect, ctx.pixels_per_point());
        if android_input::open_inline_video(url, direct, bounds) {
            self.android_inline_last = Some((bounds, true));
            true
        } else {
            self.set_status(StatusKind::Error, "Android player bridge unavailable.");
            false
        }
    }

    fn switch_feed(&mut self, kind: FeedKind) {
        if kind == self.feed_kind {
            return;
        }
        self.invalidate_feed();
        #[cfg(target_os = "android")]
        {
            android_input::close_inline_video();
            self.android_inline_post = None;
            self.android_inline_rect = None;
            self.android_inline_last = None;
        }
        self.feed_kind = kind;
        self.refresh_inbox = RefreshInbox::default();
        self.older_cursors.clear();
        self.scroll_to_top = true;
        self.selected_page = None;
        self.visible_posts = usize::from(self.store.settings.posts_per_load.clamp(1, 50));
        // Keep the same frozen Clock anchor while switching tabs.
        self.selected_author = None;
        self.feed.set_posts(Vec::new());
        if self.follows_cache_ready && matches!(kind, FeedKind::Follows | FeedKind::Clock) {
            let source = if kind == FeedKind::Clock {
                self.clock_cache
                    .as_ref()
                    .filter(|(key, _)| *key == self.clock_cache_key())
                    .map(|(_, p)| p.clone())
                    .unwrap_or_else(|| self.follows_cache.clone())
            } else {
                self.follows_cache.clone()
            };
            let posts = prepare_posts(source, &self.current_plan());
            self.refresh_inbox.seed(&posts);
            self.feed.set_posts(posts);
            self.schedule_refresh();
            if !self.store.settings.public_page_mode
                && kind == FeedKind::Clock
                && self.clock_prefetch.is_none()
                && self
                    .clock_cache
                    .as_ref()
                    .map_or(true, |(key, _)| *key != self.clock_cache_key())
            {
                self.refresh_feed();
            }
        } else if kind != FeedKind::Pages {
            self.refresh_feed();
        } else {
            self.set_status(StatusKind::Info, "Select a page to load its posts.");
            self.schedule_refresh();
        }
    }

    fn refresh_feed(&mut self) {
        if self.is_loading {
            return;
        }
        self.schedule_refresh();
        if self.feed_kind == FeedKind::Pages && self.selected_page.is_none() {
            self.schedule_refresh();
            return;
        }
        let plan = self.current_plan();
        if self.feed_kind == FeedKind::Follows {
            self.preload_clock();
        }
        if plan.pages.is_empty() {
            self.feed.set_posts(Vec::new());
            self.set_status(
                StatusKind::Info,
                if self.feed_kind == FeedKind::Pages {
                    "Select a page under Pages."
                } else {
                    "Add or unmute a page under Follows."
                },
            );
            return;
        }
        let public = self.store.settings.public_page_mode;
        let token = self.store.settings.access_token.clone();
        if !public && token.trim().is_empty() {
            self.feed.set_posts(prepare_posts(demo_posts(), &plan));
            self.set_status(StatusKind::Info, "Demo mode — no Graph API token configured. Sample posts are filtered to selected pages.");
            return;
        }
        self.auto_paging_paused = false;
        let request_id = self.request_gate.advance();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.request_cancel = Some(cancel.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        self.feed_result = Some(rx);
        self.is_loading = true;
        self.set_status(StatusKind::Info, "Loading selected pages…");
        let limit = self.store.settings.feed_limit.clamp(1, 50);
        let all_page_posts = self.feed_kind == FeedKind::Pages;
        std::thread::spawn(move || {
            let mut posts = Vec::new();
            let mut errors = Vec::new();
            let mut cursors = std::collections::HashMap::new();
            let client = GraphApiClient::new(token);
            for follow in &plan.pages {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                if public {
                    match ghostbook_core::public_pages::fetch_page(follow) {
                        Ok(mut page) => {
                            for post in &mut page {
                                post.author.id = follow.id.clone();
                            }
                            posts.append(&mut page);
                        }
                        Err(e) => errors.push(format!("{}: {}", follow.name, e)),
                    }
                } else {
                    let mut cursor: Option<String> = None;
                    let mut seen = std::collections::HashSet::new();
                    loop {
                        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                            return;
                        }
                        match client.fetch_page_posts_batch(
                            &follow.id,
                            limit,
                            plan.until,
                            cursor.as_deref(),
                        ) {
                            Ok(batch) => {
                                for mut post in batch.posts {
                                    post.author.id = follow.id.clone();
                                    posts.push(post);
                                }
                                if !all_page_posts {
                                    if let Some(next) = batch.next_cursor {
                                        cursors.insert(follow.id.clone(), next);
                                    }
                                    break;
                                }
                                match batch.next_cursor {
                                    Some(next)
                                        if seen.insert(next.clone()) && seen.len() < 1000 =>
                                    {
                                        cursor = Some(next)
                                    }
                                    Some(_) => {
                                        errors.push(format!("{}: pagination stopped (repeated cursor or safety limit)",follow.name));
                                        break;
                                    }
                                    None => break,
                                }
                            }
                            Err(e) => {
                                errors.push(format!("{}: {}", follow.name, e));
                                break;
                            }
                        }
                    }
                }
            }
            if !cancel.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = tx.send((
                    request_id,
                    prepare_posts(posts, &plan),
                    errors,
                    cursors,
                    false,
                ));
            }
        });
    }

    fn load_older(&mut self) {
        if self.is_loading || self.older_cursors.is_empty() || self.store.settings.public_page_mode
        {
            return;
        }
        let plan = self.current_plan();
        let cursors = self.older_cursors.clone();
        let token = self.store.settings.access_token.clone();
        let limit = self.store.settings.feed_limit.clamp(1, 50);
        let request_id = self.request_gate.advance();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.request_cancel = Some(cancel.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        self.feed_result = Some(rx);
        self.is_loading = true;
        self.set_status(StatusKind::Info, "Loading older posts…");
        std::thread::spawn(move || {
            let client = GraphApiClient::new(token);
            let mut posts = Vec::new();
            let mut errors = Vec::new();
            let mut next = std::collections::HashMap::new();
            for follow in &plan.pages {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                let Some(cursor) = cursors.get(&follow.id) else {
                    continue;
                };
                match client.fetch_page_posts_batch(&follow.id, limit, plan.until, Some(cursor)) {
                    Ok(batch) => {
                        for mut post in batch.posts {
                            post.author.id = follow.id.clone();
                            posts.push(post);
                        }
                        if let Some(c) = batch.next_cursor {
                            if c != *cursor {
                                next.insert(follow.id.clone(), c);
                            } else {
                                errors.push(format!("{}: repeated pagination cursor", follow.name));
                            }
                        }
                    }
                    Err(e) => {
                        errors.push(format!("{}: {}", follow.name, e));
                        next.insert(follow.id.clone(), cursor.clone());
                    }
                }
            }
            if !cancel.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = tx.send((request_id, prepare_posts(posts, &plan), errors, next, true));
            }
        });
    }

    fn schedule_refresh(&mut self) {
        self.next_refresh = if self.store.settings.refresh_seconds == 0 {
            None
        } else {
            Some(
                std::time::Instant::now()
                    + std::time::Duration::from_secs(
                        self.store.settings.refresh_seconds.clamp(30, 86400),
                    ),
            )
        };
    }

    fn save_token(&mut self) {
        self.store.settings.access_token = self.token_input.trim().to_string();
        let _ = self.store.save_settings();
        if self.store.settings.public_page_mode {
            self.set_status(
                StatusKind::Info,
                "Token saved. Disable public-page mode to use the Graph API.",
            );
        } else if self.store.settings.access_token.is_empty() {
            self.set_status(StatusKind::Info, "Token cleared. Demo mode.");
        } else {
            self.set_status(
                StatusKind::Success,
                "Token saved locally. Press Refresh to load live posts.",
            );
        }
    }

    fn import_backup(&mut self) {
        let path = PathBuf::from(self.import_path.trim());
        if self.import_path.trim().is_empty() {
            let msg = "Enter the path to your Facebook backup .zip file first.".to_string();
            self.import_report = Some((msg.clone(), StatusKind::Error));
            self.set_status(StatusKind::Error, msg);
            return;
        }
        match ghostbook_core::import_backup_zip(&path) {
            Ok((follows, report)) => {
                let added = self.store.follows.add_many(follows);
                let _ = self.store.save_follows();
                let msg = format!(
                    "Import complete: {added} new follows added ({} found in {} files scanned).",
                    report.follows_found, report.files_scanned
                );
                self.import_report = Some((msg.clone(), StatusKind::Success));
                self.set_status(StatusKind::Success, msg);
                if added > 0 {
                    self.invalidate_feed();
                    if self.feed_kind == FeedKind::Pages {
                        self.feed_kind = FeedKind::Follows;
                        self.selected_page = None;
                        self.refresh_inbox = RefreshInbox::default();
                        self.feed.set_posts(Vec::new());
                        self.older_cursors.clear();
                        self.scroll_to_top = true;
                    }
                    self.refresh_feed();
                }
            }
            Err(e) => {
                let msg = format!("Import failed: {e}");
                self.import_report = Some((msg.clone(), StatusKind::Error));
                self.set_status(StatusKind::Error, msg);
            }
        }
    }

    fn add_manual_follow(&mut self) {
        let id = self.new_follow_id.trim().to_string();
        let name = self.new_follow_name.trim().to_string();
        if id.is_empty() || name.is_empty() {
            self.set_status(StatusKind::Error, "Enter both ID and name to add a follow.");
            return;
        }
        let follow = Follow {
            id,
            name,
            profile_url: None,
            source: FollowSource::Manual,
        };
        if self.store.follows.add(follow) {
            let _ = self.store.save_follows();
            self.new_follow_id.clear();
            self.new_follow_name.clear();
            self.invalidate_feed();
            if self.feed_kind == FeedKind::Pages {
                self.feed_kind = FeedKind::Follows;
                self.selected_page = None;
                self.refresh_inbox = RefreshInbox::default();
                self.feed.set_posts(Vec::new());
                self.older_cursors.clear();
                self.scroll_to_top = true;
            }
            self.refresh_feed();
        } else {
            self.set_status(StatusKind::Error, "That ID is already in your follows.");
        }
    }
}

impl eframe::App for GhostbookApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.images.poll(ctx);
        if self.startup_refresh {
            self.startup_refresh = false;
            self.refresh_feed();
        } else if let Some(due) = self.next_refresh {
            let now = std::time::Instant::now();
            if now >= due && !self.is_loading {
                self.refresh_feed();
            } else {
                ctx.request_repaint_after(if now >= due {
                    std::time::Duration::from_secs(1)
                } else {
                    due.duration_since(now)
                });
            }
        }
        if let Some(rx) = &self.clock_prefetch {
            match rx.try_recv() {
                Ok((key, posts)) => {
                    self.clock_prefetch = None;
                    if key == self.clock_cache_key() {
                        self.clock_cache = Some((key, posts.clone()));
                        if self.feed_kind == FeedKind::Clock {
                            let posts = prepare_posts(posts, &self.current_plan());
                            if self.refresh_inbox.initialized() {
                                self.refresh_inbox.stage(posts);
                            } else {
                                self.refresh_inbox.seed(&posts);
                                self.feed.set_posts(posts);
                            }
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.clock_prefetch = None,
            }
        }
        if let Some(rx) = &self.export_result {
            match rx.try_recv() {
                Ok(result) => {
                    self.export_result = None;
                    match result {
                        Ok(message) => self.set_status(StatusKind::Success, message),
                        Err(e) => self.set_status(StatusKind::Error, format!("Save failed: {e}")),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.export_result = None;
                    self.set_status(StatusKind::Error, "Post image export stopped unexpectedly.");
                }
            }
        }
        if let Some(rx) = &self.feed_result {
            match rx.try_recv() {
                Ok((request_id, posts, errors, cursors, append)) => {
                    self.feed_result = None;
                    self.is_loading = false;
                    self.request_cancel = None;
                    if self.request_gate.accepts(request_id) {
                        // Apply current follows/mutes as well as the captured clock anchor.
                        let mut posts = prepare_posts(posts, &self.current_plan());
                        if self.feed_kind == FeedKind::Follows
                            && (!posts.is_empty() || errors.is_empty())
                        {
                            let mut combined = self.follows_cache.clone();
                            combined.extend(posts.clone());
                            self.follows_cache = prepare_posts(combined, &self.current_plan());
                            self.follows_cache_ready = true;
                        }
                        self.auto_paging_paused = append && !errors.is_empty();
                        if append {
                            self.refresh_inbox.remember(&posts);
                            posts.extend(self.feed.posts.clone());
                            self.feed
                                .set_posts(prepare_posts(posts, &self.current_plan()));
                            self.older_cursors = cursors;
                            self.visible_posts = self.visible_posts.saturating_add(usize::from(
                                self.store.settings.posts_per_load.clamp(1, 50),
                            ));
                        } else if !self.refresh_inbox.initialized() {
                            if !posts.is_empty() || errors.is_empty() {
                                self.refresh_inbox.seed(&posts);
                            }
                            self.feed.set_posts(posts);
                            self.older_cursors = cursors;
                        } else {
                            // Never change the displayed list beneath the reader.
                            // Newly discovered posts are staged until tapped.
                            self.refresh_inbox.stage(posts);
                        }
                        let count = self.feed.posts.len();
                        if !errors.is_empty() {
                            self.set_status(
                                StatusKind::Error,
                                format!(
                                    "Loaded {count} posts; {} page(s) failed. {}",
                                    errors.len(),
                                    errors.join("; ")
                                ),
                            );
                        } else if count == 0 && self.feed_kind == FeedKind::Clock {
                            self.set_status(StatusKind::Info, "No posts at or before the selected time in the recent posts Facebook returned.");
                        } else {
                            self.set_status(
                                StatusKind::Success,
                                format!("Feed updated — {count} posts."),
                            );
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200))
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.feed_result = None;
                    self.request_cancel = None;
                    self.is_loading = false;
                    self.set_status(StatusKind::Error, "Feed reader stopped unexpectedly.");
                }
            }
        }
        #[cfg(target_os = "android")]
        if let Some(mut video_url) = self.video_input.take() {
            let mut keep = true;
            egui::Window::new("Play Facebook video")
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label("Paste a public Facebook video or post link:");
                    let response = ui.text_edit_singleline(&mut video_url);
                    android_input::paste_menu(&response, &mut video_url);
                    ui.horizontal(|ui| {
                        if ui.button("Play").clicked() {
                            if self.start_android_video(video_url.trim(), ctx) {
                                keep = false;
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
            if keep {
                self.video_input = Some(video_url);
            }
        }
        #[cfg(not(target_os = "android"))]
        self.player.show(ctx);
        // --- Top bar: brand left; tabs + refresh right, refresh rightmost ---
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            // Keep controls below Android status bar / camera cutout.
            #[cfg(target_os = "android")]
            ui.add_space(40.0);
            ui.horizontal(|ui| {
                ui.add(egui::Image::new((self.logo.id(), egui::vec2(36.0, 36.0))));
                ui.label(egui::RichText::new("Ghostbook").strong().size(20.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !self.is_loading,
                            egui::Button::new(
                                egui::RichText::new(format!("{G_REFRESH} Refresh"))
                                    .size(16.0)
                                    .color(theme::ACCENT),
                            )
                            .min_size(egui::vec2(98.0, 44.0)),
                        )
                        .clicked()
                    {
                        self.refresh_feed();
                    }
                });
            });
            ui.horizontal(|ui| {
                if tab(ui, self.tab == Tab::Feed, "Feed") {
                    self.tab = Tab::Feed;
                }
                if tab(ui, self.tab == Tab::Follows, "Follows") {
                    self.tab = Tab::Follows;
                }
                if tab(ui, self.tab == Tab::Settings, "Settings") {
                    self.tab = Tab::Settings;
                }
                if tab(ui, self.tab == Tab::Help, "Help") {
                    self.tab = Tab::Help;
                }
            });
        });

        // --- Status bar: severity colors, caption size, never faint ---
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let color = match self.status_kind {
                    StatusKind::Info => theme::TEXT_SECONDARY,
                    StatusKind::Success => theme::SUCCESS,
                    StatusKind::Error => theme::ERROR,
                };
                ui.label(egui::RichText::new(&self.status).size(11.0).color(color));
                if self.is_loading {
                    ui.spinner();
                }
            });
        });

        #[cfg(target_os = "android")]
        if self.tab != Tab::Feed && self.android_inline_post.take().is_some() {
            android_input::close_inline_video();
            self.android_inline_last = None;
        }
        #[cfg(target_os = "android")]
        {
            self.android_inline_seen = false;
        }
        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Feed => self.show_feed(ui),
            Tab::Follows => self.show_follows(ui),
            Tab::Settings => self.show_settings(ui),
            Tab::Help => self.show_help(ui),
        });
        #[cfg(target_os = "android")]
        if self.android_inline_post.is_some() && !self.android_inline_seen {
            if let Some((bounds, true)) = self.android_inline_last {
                android_input::move_inline_video(bounds, false);
                self.android_inline_last = Some((bounds, false));
            }
        }
        if let Some(url) = self.fullscreen_image.clone() {
            if let Some(tex) = self.images.texture(&url) {
                let screen = ctx.screen_rect();
                let mut close = false;
                egui::Area::new(egui::Id::new("fullscreen-picture"))
                    .order(egui::Order::Tooltip)
                    .fixed_pos(screen.min)
                    .show(ctx, |ui| {
                        let (rect, response) =
                            ui.allocate_exact_size(screen.size(), egui::Sense::click());
                        ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
                        let size = tex.size_vec2();
                        let scale = (rect.width() / size.x).min(rect.height() / size.y);
                        let target = egui::Rect::from_center_size(rect.center(), size * scale);
                        ui.painter().image(
                            tex.id(),
                            target,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                        if response.clicked()
                            && self.fullscreen_opened.is_some_and(|t| {
                                t.elapsed() > std::time::Duration::from_millis(300)
                            })
                        {
                            close = true;
                        }
                    });
                if close {
                    self.fullscreen_image = None;
                    self.fullscreen_opened = None;
                }
            } else {
                self.fullscreen_image = None;
            }
        }
        #[cfg(target_os = "android")]
        {
            let focused = ctx.wants_keyboard_input();
            if focused != self.keyboard_visible {
                self.keyboard_visible = focused;
                if focused {
                    android_input::show_keyboard();
                } else {
                    android_input::hide_keyboard();
                }
            }
        }
    }
}

impl GhostbookApp {
    fn show_feed(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (kind, label) in [
                (FeedKind::Follows, "Follows"),
                (FeedKind::Clock, "Clock"),
                (FeedKind::Pages, "Pages"),
            ] {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(label).size(16.0))
                            .selected(self.feed_kind == kind)
                            .min_size(egui::vec2(75.0, 40.0)),
                    )
                    .clicked()
                {
                    self.switch_feed(kind);
                }
            }
        });
        if self.feed_kind == FeedKind::Clock {
            let mut hours = self.store.settings.clock_hours.clamp(1, 24);
            egui::ComboBox::from_id_source("clock_hours")
                .selected_text(format!(
                    "{}h ago · {}",
                    hours,
                    chrono::DateTime::from_timestamp(self.clock_anchor, 0)
                        .map(|d| d
                            .with_timezone(&chrono::Local)
                            .format("%b %d %H:%M")
                            .to_string())
                        .unwrap_or_default()
                ))
                .show_ui(ui, |ui| {
                    for h in 1..=24 {
                        ui.selectable_value(&mut hours, h, format!("{h}h ago"));
                    }
                });
            if hours != self.store.settings.clock_hours {
                self.store.settings.clock_hours = hours;
                self.clock_anchor = chrono::Utc::now().timestamp() - i64::from(hours) * 3600;
                self.invalidate_feed();
                self.refresh_inbox = RefreshInbox::default();
                self.scroll_to_top = true;
                self.feed.set_posts(Vec::new());
                if self.follows_cache_ready {
                    let cached = prepare_posts(self.follows_cache.clone(), &self.current_plan());
                    self.refresh_inbox.seed(&cached);
                    self.feed.set_posts(cached);
                }
                if let Err(e) = self.store.save_settings() {
                    self.set_status(StatusKind::Error, format!("Could not save clock: {e}"));
                }
                if !self.store.settings.public_page_mode || !self.follows_cache_ready {
                    self.refresh_feed();
                }
            }
            ui.label(theme::caption("Shows available posts at or before this fixed time; Facebook may only return recent posts."));
        }
        if self.feed_kind == FeedKind::Pages {
            if self.selected_page.is_none() {
                ui.heading("Followed pages");
                let follows = self.store.follows.sorted();
                if follows.is_empty() {
                    ui.label("Add a page under Follows to see it here.");
                }
                egui::ScrollArea::vertical()
                    .id_source("pages-list")
                    .show(ui, |ui| {
                        for follow in follows {
                            if ui
                                .add(
                                    egui::Button::new(egui::RichText::new(&follow.name).size(16.0))
                                        .min_size(egui::vec2(ui.available_width(), 48.0)),
                                )
                                .clicked()
                            {
                                self.invalidate_feed();
                                self.refresh_inbox = RefreshInbox::default();
                                self.older_cursors.clear();
                                self.scroll_to_top = true;
                                self.selected_page = Some(follow.id.clone());
                                self.feed.set_posts(Vec::new());
                                self.search_query.clear();
                                self.selected_author = None;
                                self.refresh_feed();
                            }
                        }
                    });
                return;
            }
            ui.horizontal(|ui| {
                if ui.button("← All pages").clicked() {
                    self.invalidate_feed();
                    self.selected_page = None;
                    self.feed.set_posts(Vec::new());
                    self.set_status(StatusKind::Info, "Select a page to load its posts.");
                }
                if let Some(id) = &self.selected_page {
                    if let Some(f) = self.store.follows.follows.iter().find(|f| &f.id == id) {
                        ui.label(egui::RichText::new(&f.name).strong());
                    }
                }
            });
            if self.selected_page.is_none() {
                return;
            }
        }
        if self.refresh_inbox.count() > 0 {
            let count = self.refresh_inbox.count();
            let pos = egui::pos2(ui.max_rect().center().x - 75.0, ui.max_rect().top() + 4.0);
            egui::Area::new(egui::Id::new("new-posts-notice"))
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .show(ui.ctx(), |ui| {
                    if ui
                        .button(format!(
                            "↑ {count} new post{}",
                            if count == 1 { "" } else { "s" }
                        ))
                        .clicked()
                    {
                        let mut posts = self.refresh_inbox.take();
                        posts.extend(self.feed.posts.clone());
                        self.feed
                            .set_posts(prepare_posts(posts, &self.current_plan()));
                        self.scroll_to_top = true;
                    }
                });
        }
        // Search: glyph pinned inside the field, clear button always allocated
        // (enabled-gated) so the row never reflows.
        theme::field(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(G_SEARCH)
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                );
                let resp = {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.search_query)
                            .frame(false)
                            .hint_text("Search posts, authors…")
                            .desired_width(f32::INFINITY),
                    );
                    #[cfg(target_os = "android")]
                    android_input::paste_menu(&response, &mut self.search_query);
                    response
                };
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.search_query.clear();
                }
                let clear = ui.add_enabled(
                    !self.search_query.is_empty(),
                    egui::Button::new(egui::RichText::new(G_CLEAR).color(theme::TEXT_SECONDARY))
                        .frame(false),
                );
                if clear.clicked() {
                    self.search_query.clear();
                }
            });
        });

        ui.horizontal(|ui| {
            ui.label(theme::caption("Sort feed:"));
            let changed_time = ui
                .selectable_value(&mut self.store.settings.group_by_page, false, "By time")
                .changed();
            let changed_page = ui
                .selectable_value(&mut self.store.settings.group_by_page, true, "By page")
                .changed();
            if changed_time || changed_page {
                if let Err(e) = self.store.save_settings() {
                    self.set_status(StatusKind::Error, format!("Could not save feed sort: {e}"));
                }
            }
        });
        if let Some(author) = self.selected_author.clone() {
            ui.horizontal(|ui| {
                ui.label(theme::caption(format!("Filtering by author: {author}")));
                let clear = ui.add(
                    egui::Button::new(
                        egui::RichText::new(format!("{G_CLEAR} Clear filter"))
                            .size(11.0)
                            .color(theme::ACCENT),
                    )
                    .frame(false),
                );
                if clear.clicked() {
                    self.selected_author = None;
                }
            });
        }

        let mut posts: Vec<Post> = if !self.search_query.trim().is_empty() {
            search_posts(&self.feed.posts, &self.search_query)
        } else {
            self.feed.posts.clone()
        };
        if let Some(author_id) = &self.selected_author {
            posts.retain(|p| &p.author.id == author_id);
        }
        let now = chrono::Utc::now().timestamp();
        posts.retain(|p| {
            self.feed_kind == FeedKind::Pages
                || self
                    .store
                    .settings
                    .muted_pages
                    .get(&p.author.id)
                    .map_or(true, |until| *until <= now)
        });
        posts.sort_by(|a, b| b.created_time.cmp(&a.created_time));

        let total_available = posts.len();
        if self.feed_kind == FeedKind::Follows {
            posts.truncate(self.visible_posts);
        }
        if posts.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.label(egui::RichText::new("No posts found").strong().size(16.0));
                ui.add_space(4.0);
                ui.label(theme::caption(
                    "Try a different search, or press Refresh to load the latest feed.",
                ));
                ui.add_space(8.0);
                let searching = !self.search_query.trim().is_empty();
                let label = if searching {
                    format!("{G_CLEAR} Clear search")
                } else {
                    format!("{G_REFRESH} Refresh")
                };
                if ui.button(label).clicked() {
                    if searching {
                        self.search_query.clear();
                    } else {
                        self.refresh_feed();
                    }
                }
            });
            return;
        }

        // Within each group posts remain newest-first. Pages are alphabetical;
        // chronological day groups are ordered by their newest post.
        let mut grouped: Vec<(String, Vec<Post>)> = Vec::new();
        for post in posts {
            // Runs rather than an alphabetic regroup keep global newest-first
            // order even when the existing page-group option is selected.
            let label = if self.store.settings.group_by_page {
                post.author.name.clone()
            } else {
                post.day_group()
            };
            if let Some((last, items)) = grouped.last_mut() {
                if *last == label {
                    items.push(post);
                    continue;
                }
            }
            grouped.push((label, vec![post]));
        }

        let mut scroll_area = egui::ScrollArea::vertical()
            .id_source("feed-posts")
            .auto_shrink([false; 2]);
        if self.scroll_to_top {
            scroll_area = scroll_area.vertical_scroll_offset(0.0);
            self.scroll_to_top = false;
        }
        let scroll = scroll_area.show(ui, |ui| {
            // Outer content margin — cards no longer touch the window edge (P0-3).
            egui::Frame::none()
                .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                .show(ui, |ui| {
                    for (day, day_posts) in &grouped {
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(day)
                                .strong()
                                .size(13.0)
                                .color(theme::ACCENT),
                        );
                        ui.add_space(4.0);
                        for post in day_posts {
                            self.post_card(ui, post);
                            ui.add_space(6.0);
                        }
                    }
                });
        });
        if self.feed_kind == FeedKind::Follows {
            let cached_more = self.visible_posts < total_available;
            let graph_more = !self.older_cursors.is_empty();
            let bottom =
                scroll.state.offset.y + scroll.inner_rect.height() >= scroll.content_size.y - 12.0;
            let has_scrolled = scroll.state.offset.y > 0.0;
            let clicked = if cached_more || graph_more {
                ui.add_enabled(!self.is_loading, egui::Button::new("Load older posts"))
                    .clicked()
            } else {
                false
            };
            if ((bottom && has_scrolled && !self.auto_paging_paused) || clicked) && !self.is_loading
            {
                if cached_more {
                    self.visible_posts = (self.visible_posts
                        + usize::from(self.store.settings.posts_per_load.clamp(1, 50)))
                    .min(total_available);
                    ui.ctx().request_repaint();
                } else if graph_more {
                    self.load_older();
                }
            }
            if !cached_more && !graph_more && !self.is_loading {
                ui.label(theme::caption(if self.store.settings.public_page_mode { "End of recent posts returned by Facebook’s public page feed; older pages are not available from this source." } else { "No more posts returned by Facebook." }));
            }
        } else if !self.is_loading {
            ui.label(theme::caption(if self.store.settings.public_page_mode {
                "End of recent posts returned by Facebook’s public page feed."
            } else {
                "No more posts returned by Facebook."
            }));
        }
    }

    fn post_card(&mut self, ui: &mut egui::Ui, post: &Post) {
        let hovered = self.hovered_card.as_deref() == Some(post.id.as_str());
        let mut post_action: Option<u8> = None;
        let mut attachment_to_save: Option<(String, bool)> = None;
        let inner = theme::card_frame(hovered).show(ui, |ui| {
            ui.horizontal(|ui| {
                // Avatar: 26 px, initials 11 px
                let initials: String = post
                    .author
                    .name
                    .chars()
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(rect.center(), 13.0, avatar_color(&post.author.id));
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    initials,
                    egui::FontId::proportional(11.0),
                    egui::Color32::WHITE,
                );

                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        // Author: clickable label (not link-styled) + relative time;
                        // absolute timestamp lives in the hover tooltip (P1-5).
                        let name = ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new(&post.author.name)
                                        .strong()
                                        .size(13.0)
                                        .color(theme::TEXT_PRIMARY),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_text(format!("Show only posts by {}", post.author.name));
                        if name.clicked() {
                            self.selected_author = Some(post.author.id.clone());
                        }
                        let time = ui
                            .label(
                                egui::RichText::new(post.time_ago())
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .on_hover_text(
                                post.created_time
                                    .with_timezone(&chrono::Local)
                                    .format("%b %d, %H:%M")
                                    .to_string(),
                            );
                        let _ = time;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.menu_button("⋯", |ui| {
                                if ui.button("Share post").clicked() {
                                    post_action = Some(1);
                                    ui.close_menu();
                                }
                                let label = if post.permalink.is_some() {
                                    "Open in Facebook"
                                } else {
                                    "Open page in Facebook"
                                };
                                if ui.button(label).clicked() {
                                    post_action = Some(2);
                                    ui.close_menu();
                                }
                                let photos: Vec<_> = post
                                    .attachments
                                    .iter()
                                    .filter(|a| {
                                        matches!(
                                            a.media_type.as_deref(),
                                            Some("photo" | "video_thumbnail")
                                        ) && a.url.is_some()
                                    })
                                    .collect();
                                if photos.len() == 1 {
                                    let label = if photos[0].media_type.as_deref()
                                        == Some("video_thumbnail")
                                    {
                                        "Save video preview image"
                                    } else {
                                        "Save attachment"
                                    };
                                    if ui.button(label).clicked() {
                                        attachment_to_save =
                                            photos[0].url.clone().map(|u| (u, false));
                                        ui.close_menu();
                                    }
                                } else if !photos.is_empty() {
                                    ui.menu_button("Save attachment", |ui| {
                                        for (i, att) in photos.iter().enumerate() {
                                            let name = if att.media_type.as_deref()
                                                == Some("video_thumbnail")
                                            {
                                                format!("Video preview {}", i + 1)
                                            } else {
                                                format!("Image {}", i + 1)
                                            };
                                            if ui.button(name).clicked() {
                                                attachment_to_save =
                                                    att.url.clone().map(|u| (u, false));
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                }
                                if let Some(video) = post.attachments.iter().find(|a| {
                                    a.media_type.as_deref() == Some("video_stream")
                                        && a.url.is_some()
                                }) {
                                    if ui.button("Save video attachment").clicked() {
                                        attachment_to_save = video.url.clone().map(|u| (u, true));
                                        ui.close_menu();
                                    }
                                }
                                if ui.button("Save post as image").clicked() {
                                    post_action = Some(3);
                                    ui.close_menu();
                                }
                            });
                        });
                    });

                    ui.add(egui::Label::new(egui::RichText::new(&post.message)).wrap());

                    #[cfg(not(target_os = "android"))]
                    let video_active = self.player.show_inline(ui, &post.id);
                    #[cfg(target_os = "android")]
                    let video_active = false;
                    let is_video = post.attachments.iter().any(|a| {
                        matches!(
                            a.media_type.as_deref(),
                            Some("video_thumbnail" | "video" | "video_stream")
                        )
                    });
                    let mut has_preview = false;
                    let mut play = false;
                    #[cfg(target_os = "android")]
                    let mut play_rect: Option<egui::Rect> = None;
                    for att in &post.attachments {
                        let kind = att.media_type.as_deref();
                        if matches!(kind, Some("photo" | "video_thumbnail")) {
                            if kind == Some("video_thumbnail") && video_active {
                                continue;
                            }
                            if let Some(url) = &att.url {
                                if let Some(response) = self.images.show(ui, url) {
                                    if kind == Some("video_thumbnail") {
                                        has_preview = true;
                                        #[cfg(target_os = "android")]
                                        {
                                            if self.android_inline_post.as_deref() == Some(&post.id)
                                            {
                                                self.android_inline_seen = true;
                                                self.android_inline_rect = Some(response.rect);
                                                let visible =
                                                    ui.clip_rect().contains_rect(response.rect)
                                                        && self.tab == Tab::Feed;
                                                let bounds = Self::video_bounds(
                                                    response.rect,
                                                    ui.ctx().pixels_per_point(),
                                                );
                                                if self.android_inline_last
                                                    != Some((bounds, visible))
                                                {
                                                    android_input::move_inline_video(
                                                        bounds, visible,
                                                    );
                                                    self.android_inline_last =
                                                        Some((bounds, visible));
                                                }
                                            }
                                        }
                                        let center = response.rect.center();
                                        let r = 26.0f32
                                            .min(response.rect.width() * 0.18)
                                            .min(response.rect.height() * 0.18);
                                        ui.painter().circle_filled(
                                            center,
                                            r,
                                            egui::Color32::from_black_alpha(140),
                                        );
                                        ui.painter().circle_stroke(
                                            center,
                                            r,
                                            egui::Stroke::new(3.0, egui::Color32::WHITE),
                                        );
                                        ui.painter().add(egui::Shape::convex_polygon(
                                            vec![
                                                center + egui::vec2(-r * 0.28, -r * 0.52),
                                                center + egui::vec2(-r * 0.28, r * 0.52),
                                                center + egui::vec2(r * 0.48, 0.0),
                                            ],
                                            egui::Color32::WHITE,
                                            egui::Stroke::NONE,
                                        ));
                                        if response.clicked() {
                                            play = true;
                                            #[cfg(target_os = "android")]
                                            {
                                                play_rect = Some(response.rect);
                                            }
                                        }
                                    } else if response.double_clicked() {
                                        #[cfg(target_os = "android")]
                                        {
                                            android_input::close_inline_video();
                                            self.android_inline_post = None;
                                            self.android_inline_last = None;
                                        }
                                        self.fullscreen_image = Some(url.clone());
                                        self.fullscreen_opened = Some(std::time::Instant::now());
                                    }
                                }
                            }
                        }
                    }
                    if is_video && !has_preview && !video_active {
                        let response = ui.add(
                            egui::Button::new("▶ Play video")
                                .min_size(egui::vec2(ui.available_width().min(460.0), 120.0)),
                        );
                        #[cfg(target_os = "android")]
                        if self.android_inline_post.as_deref() == Some(post.id.as_str()) {
                            self.android_inline_seen = true;
                            self.android_inline_rect = Some(response.rect);
                            let visible = ui.clip_rect().contains_rect(response.rect)
                                && self.tab == Tab::Feed;
                            let bounds =
                                Self::video_bounds(response.rect, ui.ctx().pixels_per_point());
                            if self.android_inline_last != Some((bounds, visible)) {
                                android_input::move_inline_video(bounds, visible);
                                self.android_inline_last = Some((bounds, visible));
                            }
                        }
                        if response.clicked() {
                            play = true;
                            #[cfg(target_os = "android")]
                            {
                                play_rect = Some(response.rect);
                            }
                        }
                    }
                    if play {
                        let direct = post
                            .attachments
                            .iter()
                            .find(|a| a.media_type.as_deref() == Some("video_stream"))
                            .and_then(|a| a.url.as_deref());
                        let link = post.permalink.as_deref().or(direct);
                        #[cfg(not(target_os = "android"))]
                        self.player.open_inline(&post.id, link);
                        #[cfg(target_os = "android")]
                        {
                            self.android_inline_post = Some(post.id.clone());
                            self.android_inline_rect = play_rect.or(Some(ui.min_rect()));
                            self.android_inline_last = None;
                            if let Some(url) = link {
                                if !self.start_android_video(url, ui.ctx()) {
                                    self.video_input = Some(url.to_owned());
                                }
                            } else {
                                self.video_input = Some(String::new());
                            }
                        }
                    }
                    if post.reaction_count.is_some()
                        || post.comment_count.is_some()
                        || post.share_count.is_some()
                        || post.like_count.is_some()
                    {
                        let mut metrics = Vec::new();
                        if let Some(n) = post.reaction_count {
                            metrics.push(format!("{n} reactions"));
                        } else if let Some(n) = post.like_count {
                            metrics.push(format!("{n} likes"));
                        }
                        if let Some(n) = post.comment_count {
                            metrics.push(format!("{n} comments"));
                        }
                        if let Some(n) = post.share_count {
                            metrics.push(format!("{n} shares"));
                        }
                        ui.label(theme::caption(metrics.join("  ·  ")));
                    }
                });
            });
        });

        if let Some((url, video)) = attachment_to_save {
            self.save_attachment(url, video);
        }
        match post_action {
            Some(1) => {
                let link = post.permalink.as_ref().or(post.author.profile_url.as_ref());
                let text = match link {
                    Some(url) => format!("{}\n\n{}\n\n{}", post.author.name, post.message, url),
                    None => format!("{}\n\n{}", post.author.name, post.message),
                };
                #[cfg(target_os = "android")]
                if !android_input::share_text(&text) {
                    self.set_status(StatusKind::Error, "Could not open the Android share sheet.");
                }
                #[cfg(not(target_os = "android"))]
                {
                    ui.output_mut(|o| o.copied_text = text);
                    self.set_status(
                        StatusKind::Success,
                        "Post text and available link copied to clipboard.",
                    );
                }
            }
            Some(2) => {
                if let Some(url) = post.permalink.as_ref().or(post.author.profile_url.as_ref()) {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                } else {
                    self.set_status(
                        StatusKind::Error,
                        "Facebook did not provide a link for this post.",
                    );
                }
            }
            Some(3) => self.save_post_image(post.clone()),
            _ => {}
        }

        // Card hover: brighten stroke (stored for the next frame).
        if inner.response.hovered() {
            self.hovered_card = Some(post.id.clone());
        } else if self.hovered_card.as_deref() == Some(post.id.as_str()) {
            self.hovered_card = None;
        }
    }

    fn show_follows(&mut self, ui: &mut egui::Ui) {
        ui.heading("Follows");
        ui.label(theme::caption(
            "Import from a Facebook backup zip or add manually. Follows are stored locally only.",
        ));
        ui.add_space(8.0);

        // Import row: stacks on narrow windows instead of overflowing (P0-2).
        let narrow = ui.available_width() < 420.0;
        if narrow {
            {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.import_path)
                        .hint_text("/path/to/facebook-backup.zip")
                        .desired_width(f32::INFINITY),
                );
                #[cfg(target_os = "android")]
                android_input::paste_menu(&response, &mut self.import_path);
                response
            };
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(format!("{G_IMPORT} Import backup zip")).clicked() {
                    self.import_backup();
                }
                ui.label(theme::caption(format!(
                    "{} follows",
                    self.store.follows.follows.len()
                )));
            });
        } else {
            ui.horizontal(|ui| {
                {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.import_path)
                            .hint_text("/path/to/facebook-backup.zip")
                            .desired_width(f32::INFINITY),
                    );
                    #[cfg(target_os = "android")]
                    android_input::paste_menu(&response, &mut self.import_path);
                    response
                };
                if ui.button(format!("{G_IMPORT} Import backup zip")).clicked() {
                    self.import_backup();
                }
                ui.label(theme::caption(format!(
                    "{} follows",
                    self.store.follows.follows.len()
                )));
            });
        }

        if let Some((report, kind)) = self.import_report.clone() {
            let color = match kind {
                StatusKind::Error => theme::ERROR,
                StatusKind::Success => theme::SUCCESS,
                StatusKind::Info => theme::TEXT_SECONDARY,
            };
            ui.label(egui::RichText::new(report).size(11.0).color(color));
        }

        ui.separator();
        ui.label(egui::RichText::new("Add manually").strong().size(13.0));
        ui.add_space(4.0);
        let narrow = ui.available_width() < 480.0;
        if narrow {
            {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.new_follow_id)
                        .hint_text("Page username or URL"),
                );
                #[cfg(target_os = "android")]
                android_input::paste_menu(&response, &mut self.new_follow_id);
                response
            };
            {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.new_follow_name).hint_text("Display name"),
                );
                #[cfg(target_os = "android")]
                android_input::paste_menu(&response, &mut self.new_follow_name);
                response
            };
            ui.add_space(6.0);
            if ui.button(format!("{G_ADD} Add")).clicked() {
                self.add_manual_follow();
            }
        } else {
            ui.horizontal(|ui| {
                {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.new_follow_id)
                            .hint_text("Page username or URL"),
                    );
                    #[cfg(target_os = "android")]
                    android_input::paste_menu(&response, &mut self.new_follow_id);
                    response
                };
                {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.new_follow_name)
                            .hint_text("Display name"),
                    );
                    #[cfg(target_os = "android")]
                    android_input::paste_menu(&response, &mut self.new_follow_name);
                    response
                };
                if ui.button(format!("{G_ADD} Add")).clicked() {
                    self.add_manual_follow();
                }
            });
        }

        ui.separator();

        // Follows search — same field style as the feed search.
        theme::field(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(G_SEARCH)
                        .size(12.0)
                        .color(theme::TEXT_SECONDARY),
                );
                {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.follows_query)
                            .frame(false)
                            .hint_text("Search follows…")
                            .desired_width(f32::INFINITY),
                    );
                    #[cfg(target_os = "android")]
                    android_input::paste_menu(&response, &mut self.follows_query);
                    response
                };
            });
        });

        let all = self.store.follows.sorted();
        let filtered = search_follows(&all, &self.follows_query);

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(10.0, 4.0))
                    .show(ui, |ui| {
                        for follow in filtered {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(&follow.name)
                                            .strong()
                                            .size(14.0)
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                    ui.label(theme::caption(&follow.id));
                                    if self.store.settings.muted_pages.get(&follow.id).is_some_and(
                                        |until| *until > chrono::Utc::now().timestamp(),
                                    ) {
                                        ui.label(theme::caption("Muted"));
                                    }
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.menu_button("Options", |ui| {
                                            for (label, seconds) in [
                                                ("Mute for 1 hour", 3600i64),
                                                ("Mute for 8 hours", 28800),
                                                ("Mute for 1 day", 86400),
                                                ("Mute for 1 week", 604800),
                                                ("Mute until unmuted", i64::MAX),
                                            ] {
                                                if ui.button(label).clicked() {
                                                    let until = if seconds == i64::MAX {
                                                        i64::MAX
                                                    } else {
                                                        chrono::Utc::now()
                                                            .timestamp()
                                                            .saturating_add(seconds)
                                                    };
                                                    self.store
                                                        .settings
                                                        .muted_pages
                                                        .insert(follow.id.clone(), until);
                                                    match self.store.save_settings() {
                                                        Ok(()) => self.set_status(
                                                            StatusKind::Success,
                                                            format!("{} muted.", follow.name),
                                                        ),
                                                        Err(e) => self.set_status(
                                                            StatusKind::Error,
                                                            format!("Could not save mute: {e}"),
                                                        ),
                                                    }
                                                    ui.close_menu();
                                                }
                                            }
                                            if ui.button("Unmute").clicked() {
                                                self.store.settings.muted_pages.remove(&follow.id);
                                                match self.store.save_settings() {
                                                    Ok(()) => self.set_status(
                                                        StatusKind::Success,
                                                        format!(
                                                            "{} unmuted; refresh to load posts.",
                                                            follow.name
                                                        ),
                                                    ),
                                                    Err(e) => self.set_status(
                                                        StatusKind::Error,
                                                        format!("Could not save unmute: {e}"),
                                                    ),
                                                }
                                                ui.close_menu();
                                            }
                                            if ui.button("View posts").clicked() {
                                                self.invalidate_feed();
                                                self.feed_kind = FeedKind::Pages;
                                                self.refresh_inbox = RefreshInbox::default();
                                                self.older_cursors.clear();
                                                self.scroll_to_top = true;
                                                self.selected_page = Some(follow.id.clone());
                                                self.feed.set_posts(Vec::new());
                                                self.selected_author = None;
                                                self.tab = Tab::Feed;
                                                self.refresh_feed();
                                                ui.close_menu();
                                            }
                                            if ui.button("Remove page").clicked() {
                                                self.store.follows.remove(&follow.id);
                                                self.store.settings.muted_pages.remove(&follow.id);
                                                self.store
                                                    .settings
                                                    .people_feed_pages
                                                    .retain(|id| id != &follow.id);
                                                self.feed
                                                    .posts
                                                    .retain(|post| post.author.id != follow.id);
                                                if self.selected_author.as_deref()
                                                    == Some(&follow.id)
                                                {
                                                    self.selected_author = None;
                                                }
                                                if let Err(e) = self.store.save_all() {
                                                    self.set_status(
                                                        StatusKind::Error,
                                                        format!("Could not save removal: {e}"),
                                                    );
                                                } else {
                                                    self.set_status(
                                                        StatusKind::Success,
                                                        format!("{} removed.", follow.name),
                                                    );
                                                }
                                                ui.close_menu();
                                            }
                                        });
                                    },
                                );
                            });
                            ui.add_space(4.0);
                        }
                    });
            });
    }

    fn show_help(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Help");
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Follow public pages").strong());
            ui.label("Open Follows. Enter a Facebook page username or page URL and a display name, then tap Add. Return to Feed and tap Refresh to load recent public posts. No Facebook login is needed. Search filters the loaded posts; tap an author to filter by page. Choose Follows for all followed pages, Clock for posts at or before a fixed time, or Pages to browse one followed page. Use By time or By page to change feed grouping.");
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Import a Facebook backup").strong());
            ui.label("In Facebook, open Accounts Center → Your information and permissions → Download your information. Request your information in JSON format, including friends and followers / pages. Download the resulting ZIP; do not extract it. In Ghostbook, open Follows, enter the ZIP file’s full local path, and tap Import backup zip. Imported entries are saved locally. Android currently requires a readable filesystem path; a Files app document URI is not supported.");
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Android typing and paste").strong());
            ui.label("Tap a text field to request the keyboard. To paste, long-press a text field and choose Paste. Some Android keyboards and devices may behave differently.");
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Settings and limitations").strong());
            ui.label("Public-page mode loads up to a few recent public posts and refreshes automatically while the app is open (interval is configurable in Settings). Facebook may restrict a page or stop returning posts. To use the official Graph API instead, turn off public-page mode and save an access token. Demo posts are shown in Graph API mode without a token. Ghostbook is read-only.");
        });
    }

    fn show_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.add_space(8.0);

        ui.label(egui::RichText::new("Automatic refresh").strong().size(16.0));
        let mut interval = self.store.settings.refresh_seconds;
        egui::ComboBox::from_id_source("refresh_interval")
            .selected_text(match interval {
                0 => "Off",
                30 => "30 seconds",
                60 => "1 minute",
                300 => "5 minutes",
                900 => "15 minutes",
                1800 => "30 minutes",
                3600 => "1 hour",
                _ => "Custom",
            })
            .show_ui(ui, |ui| {
                for (value, label) in [
                    (0, "Off"),
                    (30, "30 seconds"),
                    (60, "1 minute"),
                    (300, "5 minutes"),
                    (900, "15 minutes"),
                    (1800, "30 minutes"),
                    (3600, "1 hour"),
                ] {
                    ui.selectable_value(&mut interval, value, label);
                }
            });
        if interval != self.store.settings.refresh_seconds {
            self.store.settings.refresh_seconds = interval;
            self.schedule_refresh();
            if let Err(e) = self.store.save_settings() {
                self.set_status(StatusKind::Error, format!("Could not save settings: {e}"));
            }
        }
        ui.label(theme::caption("Feed loads on startup. Automatic refresh runs while the app is open; manual Refresh is always available."));
        ui.add_space(10.0);
        ui.label(egui::RichText::new("Posts per load").strong().size(16.0));
        let mut count = self.store.settings.posts_per_load.clamp(1, 50);
        if ui.add(egui::Slider::new(&mut count, 1..=50)).changed() {
            self.store.settings.posts_per_load = count;
            self.visible_posts = usize::from(count);
            if let Err(e) = self.store.save_settings() {
                self.set_status(StatusKind::Error, format!("Could not save post count: {e}"));
            }
        }
        ui.label(theme::caption(
            "Number of available posts shown initially and on each load.",
        ));
        ui.add_space(10.0);
        ui.label(egui::RichText::new("Feed source").strong().size(13.0));
        if ui
            .checkbox(
                &mut self.store.settings.public_page_mode,
                "Public Facebook pages (no login)",
            )
            .changed()
        {
            self.invalidate_feed();
            self.refresh_inbox = RefreshInbox::default();
            self.follows_cache.clear();
            self.follows_cache_ready = false;
            self.older_cursors.clear();
            self.scroll_to_top = true;
            self.feed.set_posts(Vec::new());
            if let Err(e) = self.store.save_settings() {
                self.set_status(StatusKind::Error, format!("Could not save settings: {e}"));
            }
            self.refresh_feed();
        }
        ui.label(theme::caption("Add page usernames or URLs under Follows, then Refresh. Results depend on Facebook’s public HTML; pages may block access or return no posts."));
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("Facebook Graph API access token")
                .strong()
                .size(13.0),
        );
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "For Graph API mode, get a token at \
                     developers.facebook.com/tools/explorer. It is stored only on this device.",
                )
                .size(11.0)
                .color(theme::TEXT_SECONDARY),
            )
            .wrap(),
        );
        ui.add_space(6.0);

        // Fluid field (P0-1): fills available width, never overflows at 360 px.
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut self.token_input)
                .password(!self.show_token)
                .desired_width(f32::INFINITY);
            let response = ui.add(field);
            #[cfg(target_os = "android")]
            android_input::paste_menu(&response, &mut self.token_input);
            if ui
                .button(if self.show_token { "Hide" } else { "Show" })
                .clicked()
            {
                self.show_token = !self.show_token;
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if theme::primary_button(ui, "Save token").clicked() {
                self.save_token();
            }
            if ui.button("Validate").clicked() {
                let client = GraphApiClient::new(self.token_input.clone());
                match client.validate_token() {
                    Ok(me) => {
                        self.set_status(
                            StatusKind::Success,
                            format!("Token valid — signed in as {}", me.name),
                        );
                    }
                    Err(e) => {
                        self.set_status(StatusKind::Error, format!("Token invalid: {e}"));
                    }
                }
            }
            if theme::destructive_button(ui, "Clear").clicked() {
                self.token_input.clear();
                self.save_token();
            }
        });

        ui.add_space(12.0);
        ui.separator();
        ui.label(egui::RichText::new("About").strong().size(13.0));
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(
                    "Ghostbook 0.1.10 — MIT licensed, read-only, time-based feed. \
                     Linux / BSD / Android. Data stays on your device.",
                )
                .size(11.0)
                .color(theme::TEXT_SECONDARY),
            )
            .wrap(),
        );
        ui.collapsing("Third-party license: T-Post", |ui| {
            ui.label(include_str!("../../../docs/third-party/T-Post-LICENSE"));
        });
        ui.collapsing("Third-party license: Ubuntu Font", |ui| {
            ui.label(include_str!("../../../assets/fonts/UbuntuFont-LICENSE.txt"));
        });
        ui.collapsing("Third-party license: Noto Emoji", |ui| {
            ui.label(include_str!("../../../assets/fonts/NotoEmoji-OFL.txt"));
        });
        ui.collapsing("Third-party license: egui-winit", |ui| {
            ui.label(include_str!("../../../vendor/egui-winit/LICENSE-MIT"));
        });
        ui.label(theme::caption(format!(
            "Data folder: {}",
            self.store.data_dir.display()
        )));
    }
}

fn native_options() -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Ghostbook")
            .with_inner_size([420.0, 760.0])
            .with_min_inner_size([360.0, 600.0]),
        ..Default::default()
    }
}

/// Desktop entry point (used by `main.rs`).
pub fn run() -> eframe::Result<()> {
    eframe::run_native(
        "Ghostbook",
        native_options(),
        Box::new(|cc| Ok(Box::new(GhostbookApp::new(cc)))),
    )
}

/// Android entry point: cargo-apk loads the cdylib and calls `android_main`.
/// The `AndroidApp` must be handed to winit via `event_loop_builder`,
/// otherwise creating the event loop panics on Android.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    android_input::init(app.clone());
    let mut options = native_options();
    options.event_loop_builder = Some(Box::new(move |builder| {
        builder.with_android_app(app);
    }));
    let _ = eframe::run_native(
        "Ghostbook",
        options,
        Box::new(|cc| Ok(Box::new(GhostbookApp::new(cc)))),
    );
}
