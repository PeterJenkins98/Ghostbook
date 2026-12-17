use std::path::PathBuf;

use eframe::egui;
use ghostbook_core::api::{demo_posts, GraphApiClient};
use ghostbook_core::feed::FeedEngine;
use ghostbook_core::follows::{Follow, FollowSource};
use ghostbook_core::models::Post;
use ghostbook_core::search::{search_follows, search_posts};
use ghostbook_core::store::AppStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Feed,
    Follows,
    Settings,
}

struct GhostbookApp {
    store: AppStore,
    feed: FeedEngine,
    tab: Tab,
    search_query: String,
    follows_query: String,
    status: String,
    is_loading: bool,
    new_follow_id: String,
    new_follow_name: String,
    token_input: String,
    show_token: bool,
    import_report: Option<String>,
    selected_author: Option<String>,
    import_path: String,
}

impl GhostbookApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Dark theme by default for polish
        let mut style = egui::Style::default();
        style.visuals.dark_mode = true;
        style.visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(24, 24, 28);
        style.visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(38, 38, 44);
        style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(52, 52, 60);
        style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(66, 66, 78);
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        cc.egui_ctx.set_style(style);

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
        let feed = if has_token {
            FeedEngine::new(demo_posts())
        } else {
            FeedEngine::new(demo_posts())
        };

        Self {
            store,
            feed,
            tab: Tab::Feed,
            search_query: String::new(),
            follows_query: String::new(),
            status: if has_token {
                "Token configured. Press Refresh to load live posts.".to_string()
            } else {
                "Demo mode — add a Graph API token in Settings for live posts.".to_string()
            },
            is_loading: false,
            new_follow_id: String::new(),
            new_follow_name: String::new(),
            token_input,
            show_token: false,
            import_report: None,
            selected_author: None,
            import_path: String::new(),
        }
    }

    fn refresh_feed(&mut self) {
        let token = self.store.settings.access_token.clone();
        if token.trim().is_empty() {
            self.feed.set_posts(demo_posts());
            self.status = "Demo mode — no token configured. Showing sample posts.".to_string();
            return;
        }
        self.is_loading = true;
        let client = GraphApiClient::new(token);
        let limit = self.store.settings.feed_limit;
        match client.fetch_me_feed(limit) {
            Ok(posts) => {
                self.feed.set_posts(posts);
                self.status = format!("Feed updated — {} posts loaded.", self.feed.posts.len());
            }
            Err(e) => {
                self.status = format!("Refresh failed: {e}");
            }
        }
        self.is_loading = false;
    }

    fn save_token(&mut self) {
        self.store.settings.access_token = self.token_input.trim().to_string();
        let _ = self.store.save_settings();
        self.status = if self.store.settings.access_token.is_empty() {
            "Token cleared. Demo mode.".to_string()
        } else {
            "Token saved locally. Press Refresh to load live posts.".to_string()
        };
    }

    fn import_backup(&mut self) {
        let path = PathBuf::from(self.import_path.trim());
        if self.import_path.trim().is_empty() {
            self.import_report =
                Some("Enter the path to your Facebook backup .zip file first.".to_string());
            return;
        }
        match ghostbook_core::import_backup_zip(&path) {
            Ok((follows, report)) => {
                let added = self.store.follows.add_many(follows);
                let _ = self.store.save_follows();
                self.import_report = Some(format!(
                    "Import complete: {added} new follows added ({} found in {} files scanned).",
                    report.follows_found, report.files_scanned
                ));
                self.status = self.import_report.clone().unwrap();
            }
            Err(e) => {
                self.import_report = Some(format!("Import failed: {e}"));
            }
        }
    }

    fn add_manual_follow(&mut self) {
        let id = self.new_follow_id.trim().to_string();
        let name = self.new_follow_name.trim().to_string();
        if id.is_empty() || name.is_empty() {
            self.status = "Enter both ID and name to add a follow.".to_string();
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
            self.status = "Follow added.".to_string();
        } else {
            self.status = "That ID is already in your follows.".to_string();
        }
    }
}

impl eframe::App for GhostbookApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("👻 Ghostbook");
                ui.label(egui::RichText::new("read-only feed").small().weak());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⟳ Refresh").clicked() && !self.is_loading {
                        self.refresh_feed();
                    }
                    ui.separator();
                    let feed_sel = self.tab == Tab::Feed;
                    let follows_sel = self.tab == Tab::Follows;
                    let settings_sel = self.tab == Tab::Settings;
                    if ui.selectable_label(feed_sel, "Feed").clicked() {
                        self.tab = Tab::Feed;
                    }
                    if ui.selectable_label(follows_sel, "Follows").clicked() {
                        self.tab = Tab::Follows;
                    }
                    if ui.selectable_label(settings_sel, "Settings").clicked() {
                        self.tab = Tab::Settings;
                    }
                });
            });
        });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&self.status).small().weak());
                if self.is_loading {
                    ui.spinner();
                }
            });
        });

        egui::CentralPanel::show(ctx, |ui| match self.tab {
            Tab::Feed => self.show_feed(ui),
            Tab::Follows => self.show_follows(ui),
            Tab::Settings => self.show_settings(ui),
        });
    }
}

impl GhostbookApp {
    fn show_feed(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("🔍");
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("Search posts, authors…")
                    .desired_width(f32::INFINITY),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.search_query.clear();
            }
            if !self.search_query.is_empty() {
                if ui.small_button("✕").clicked() {
                    self.search_query.clear();
                }
            }
        });

        if let Some(author) = &self.selected_author {
            ui.horizontal(|ui| {
                ui.label(format!("Filtering by author: {author}"));
                if ui.small_button("Clear filter").clicked() {
                    self.selected_author = None;
                }
            });
        }

        ui.separator();

        let posts: Vec<Post> = if !self.search_query.trim().is_empty() {
            search_posts(&self.feed.posts, &self.search_query)
        } else if let Some(author_id) = &self.selected_author {
            self.feed.filter_by_author(author_id)
        } else {
            self.feed.posts.clone()
        };

        if posts.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                ui.heading("No posts found");
                ui.label("Try a different search, or press Refresh to load the latest feed.");
            });
            return;
        }

        // Group by day for time-based feed
        let mut grouped: Vec<(String, Vec<Post>)> = Vec::new();
        {
            use std::collections::BTreeMap;
            let mut map: BTreeMap<String, Vec<Post>> = BTreeMap::new();
            for p in &posts {
                map.entry(p.day_group()).or_default().push(p.clone());
            }
            let mut g: Vec<(String, Vec<Post>)> = map.into_iter().collect();
            g.sort_by(|a, b| {
                let max_a = a.1.iter().map(|p| p.created_time).max();
                let max_b = b.1.iter().map(|p| p.created_time).max();
                max_b.cmp(&max_a)
            });
            grouped = g;
        }

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for (day, day_posts) in &grouped {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(day)
                            .strong()
                            .size(16.0)
                            .color(egui::Color32::from_rgb(120, 180, 255)),
                    );
                    ui.separator();
                    for post in day_posts {
                        self.post_card(ui, post);
                        ui.add_space(4.0);
                    }
                }
            });
    }

    fn post_card(&mut self, ui: &mut egui::Ui, post: &Post) {
        egui::Frame::none()
            .fill(egui::Color32::from_rgb(30, 30, 36))
            .rounding(egui::Rounding::same(10))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Avatar placeholder with initials
                    let initials: String = post
                        .author
                        .name
                        .chars()
                        .take(2)
                        .collect::<String>()
                        .to_uppercase();
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        rect.center(),
                        18.0,
                        egui::Color32::from_rgb(70, 110, 180),
                    );
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        initials,
                        egui::FontId::proportional(14.0),
                        egui::Color32::WHITE,
                    );
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .link(egui::RichText::new(&post.author.name).strong())
                                .clicked()
                            {
                                self.selected_author = Some(post.author.id.clone());
                            }
                            ui.label(egui::RichText::new(post.time_ago()).small().weak());
                        });
                        ui.label(
                            egui::RichText::new(
                                post.created_time.format("%b %d, %H:%M").to_string(),
                            )
                            .small()
                            .weak(),
                        );
                    });
                });
                ui.add_space(6.0);
                ui.label(&post.message);
                if !post.attachments.is_empty() {
                    ui.add_space(4.0);
                    for att in &post.attachments {
                        if let Some(title) = &att.title {
                            ui.label(egui::RichText::new(format!("📎 {title}")).small().weak());
                        }
                        if let Some(url) = &att.url {
                            ui.hyperlink(url);
                        }
                    }
                }
                if let Some(permalink) = &post.permalink {
                    ui.add_space(4.0);
                    ui.hyperlink("View on Facebook ↗");
                    let _ = permalink;
                }
            });
    }

    fn show_follows(&mut self, ui: &mut egui::Ui) {
        ui.heading("Follows");
        ui.label(
            "Import from a Facebook backup zip or add manually. Follows are stored locally only.",
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.import_path)
                    .hint_text("/path/to/facebook-backup.zip")
                    .desired_width(320.0),
            );
            if ui.button("📦 Import backup zip").clicked() {
                self.import_backup();
            }
            ui.label(format!("{} follows", self.store.follows.follows.len()));
        });

        if let Some(report) = &self.import_report {
            ui.label(egui::RichText::new(report).small().weak());
        }

        ui.separator();
        ui.heading("Add manually");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_follow_id).hint_text("Page / profile ID"),
            );
            ui.add(egui::TextEdit::singleline(&mut self.new_follow_name).hint_text("Display name"));
            if ui.button("Add").clicked() {
                self.add_manual_follow();
            }
        });

        ui.separator();
        ui.horizontal(|ui| {
            ui.label("🔍");
            ui.add(
                egui::TextEdit::singleline(&mut self.follows_query)
                    .hint_text("Search follows…")
                    .desired_width(f32::INFINITY),
            );
        });

        let all = self.store.follows.sorted();
        let filtered = search_follows(&all, &self.follows_query);

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for follow in filtered {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&follow.name).strong());
                        ui.label(egui::RichText::new(&follow.id).small().weak());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Remove").clicked() {
                                self.store.follows.remove(&follow.id);
                                let _ = self.store.save_follows();
                            }
                            if ui.small_button("View posts").clicked() {
                                self.selected_author = Some(follow.id.clone());
                                self.tab = Tab::Feed;
                            }
                        });
                    });
                    ui.separator();
                }
            });
    }

    fn show_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.add_space(8.0);

        ui.label("Facebook Graph API access token");
        ui.label(egui::RichText::new("Ghostbook uses the official Graph API (no scraping). Get a token at developers.facebook.com/tools/explorer. It is stored only on this device.").small().weak());
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            let field = if self.show_token {
                egui::TextEdit::singleline(&mut self.token_input).desired_width(420.0)
            } else {
                egui::TextEdit::singleline(&mut self.token_input)
                    .password(true)
                    .desired_width(420.0)
            };
            ui.add(field);
            if ui
                .small_button(if self.show_token { "Hide" } else { "Show" })
                .clicked()
            {
                self.show_token = !self.show_token;
            }
        });

        ui.horizontal(|ui| {
            if ui.button("Save token").clicked() {
                self.save_token();
            }
            if ui.button("Validate").clicked() {
                let client = GraphApiClient::new(self.token_input.clone());
                match client.validate_token() {
                    Ok(me) => self.status = format!("Token valid — signed in as {}", me.name),
                    Err(e) => self.status = format!("Token invalid: {e}"),
                }
            }
            if ui.button("Clear").clicked() {
                self.token_input.clear();
                self.save_token();
            }
        });

        ui.add_space(12.0);
        ui.separator();
        ui.label(egui::RichText::new("About").strong());
        ui.label("Ghostbook 0.1.2 — MIT licensed, read-only, time-based feed. Linux / BSD / Android (Android-only release for now). Data stays on your device.");
        ui.label(
            egui::RichText::new(format!("Data folder: {}", self.store.data_dir.display()))
                .small()
                .weak(),
        );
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
