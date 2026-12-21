//! Bounded, asynchronous image loading; failures never block the feed.
use eframe::egui;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{Cursor, Read},
    sync::mpsc,
    time::Duration,
};

pub struct Images {
    textures: HashMap<String, Option<egui::TextureHandle>>,
    queued: HashSet<String>,
    waiting: VecDeque<String>,
    active: usize,
    tx: mpsc::Sender<(String, Option<egui::ColorImage>)>,
    rx: mpsc::Receiver<(String, Option<egui::ColorImage>)>,
}
impl Default for Images {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            textures: HashMap::new(),
            queued: HashSet::new(),
            waiting: VecDeque::new(),
            active: 0,
            tx,
            rx,
        }
    }
}
impl Images {
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((url, image)) = self.rx.try_recv() {
            self.active = self.active.saturating_sub(1);
            self.queued.remove(&url);
            let tex = image.map(|i| ctx.load_texture(&url, i, egui::TextureOptions::LINEAR));
            self.textures.insert(url, tex);
        }
        while self.active < 4 {
            let Some(url) = self.waiting.pop_front() else {
                break;
            };
            self.active += 1;
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let image = download(&url);
                let _ = tx.send((url, image));
                ctx.request_repaint();
            });
        }
    }
    pub fn show(&mut self, ui: &mut egui::Ui, url: &str) -> Option<egui::Response> {
        if let Some(value) = self.textures.get(url) {
            if let Some(tex) = value {
                let [w, h] = tex.size();
                let max_w = ui.available_width().clamp(1.0, 460.0);
                let scale = (max_w / w as f32).min(320.0 / h as f32).min(1.0);
                return Some(
                    ui.add(
                        egui::Image::new(tex)
                            .sense(egui::Sense::click())
                            .fit_to_exact_size(egui::vec2(w as f32 * scale, h as f32 * scale)),
                    ),
                );
            } else {
                ui.label("Image unavailable");
            }
        } else {
            if self.queued.insert(url.to_owned()) {
                self.waiting.push_back(url.to_owned());
            }
            ui.label("Loading image…");
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
        None
    }
    pub fn texture(&self, url: &str) -> Option<&egui::TextureHandle> {
        self.textures.get(url).and_then(|t| t.as_ref())
    }
}
fn download_bytes(url: &str) -> Option<Vec<u8>> {
    // Image URLs come from public posts. Limit transfer, dimensions and memory.
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    let trusted = ["fbcdn.net", "facebook.com", "fbsbx.com"]
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")));
    if parsed.scheme() != "https"
        || !trusted
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
    {
        return None;
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .redirects(0)
        .build();
    let response = agent
        .get(url)
        .set("User-Agent", "Ghostbook/0.1 (image reader)")
        .call()
        .ok()?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(5 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 5 * 1024 * 1024 {
        return None;
    }
    Some(bytes)
}

fn decode(bytes: Vec<u8>) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}
pub(crate) fn download_png(url: &str) -> Option<Vec<u8>> {
    let img = decode(download_bytes(url)?)?;
    let mut bytes = Cursor::new(Vec::new());
    img.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    Some(bytes.into_inner())
}
pub(crate) fn download(url: &str) -> Option<egui::ColorImage> {
    let rgba = decode(download_bytes(url)?)?
        .thumbnail(1200, 1200)
        .to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        rgba.as_raw(),
    ))
}

/// Save actual MP4 attachment bytes, not a video thumbnail or manifest.
pub(crate) fn download_video(url: &str) -> Option<Vec<u8>> {
    if !ghostbook_core::public_pages::is_facebook_video_stream(url) {
        return None;
    }
    let response = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .redirects(0)
        .build()
        .get(url)
        .call()
        .ok()?;
    let mut data = Vec::new();
    response
        .into_reader()
        .take(100 * 1024 * 1024 + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() > 100 * 1024 * 1024 || data.len() < 12 || &data[4..8] != b"ftyp" {
        return None;
    }
    Some(data)
}
