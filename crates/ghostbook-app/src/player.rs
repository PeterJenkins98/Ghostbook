//! Desktop in-app playback of Facebook video links using external yt-dlp and
//! FFmpeg tools. Only frames are embedded; ffplay provides audio. No shell is
//! involved, and a stopped player kills its child processes.
use eframe::egui;
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};

const WIDTH: usize = 640;
const HEIGHT: usize = 360;
const FRAME_BYTES: usize = WIDTH * HEIGHT * 3;

enum Message {
    Frame(Vec<u8>),
    Notice(String),
    Finished,
}
struct Worker {
    cancel: Arc<AtomicBool>,
    children: Arc<Mutex<Vec<Child>>>,
}
impl Worker {
    fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Ok(mut children) = self.children.lock() {
            for child in children.iter_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            children.clear();
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Default)]
pub struct Player {
    input: String,
    open: bool,
    inline_post: Option<String>,
    worker: Option<Worker>,
    receiver: Option<mpsc::Receiver<Message>>,
    texture: Option<egui::TextureHandle>,
    message: String,
}
fn facebook_url(s: &str) -> bool {
    let Ok(url) = url::Url::parse(s) else {
        return false;
    };
    url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some("www.facebook.com" | "facebook.com" | "m.facebook.com" | "web.facebook.com")
        )
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (url.path().contains("/videos/")
            || url.path().contains("/reel/")
            || url.path().contains("/posts/")
            || (url.path().trim_end_matches('/') == "/watch"
                && url.query_pairs().any(|(k, v)| k == "v" && !v.is_empty())))
}
fn trusted_stream(s: &str) -> bool {
    let Ok(url) = url::Url::parse(s) else {
        return false;
    };
    let host = url.host_str().unwrap_or("");
    let host_ok = host == "fbcdn.net"
        || host.ends_with(".fbcdn.net")
        || host == "facebook.com"
        || host.ends_with(".facebook.com");
    let path = url.path().to_ascii_lowercase();
    url.scheme() == "https"
        && host_ok
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && ![".jpg", ".jpeg", ".png", ".webp", ".gif"]
            .iter()
            .any(|ext| path.ends_with(ext))
}
fn send(tx: &mpsc::SyncSender<Message>, msg: Message) {
    let _ = tx.try_send(msg);
}
fn run(
    url: String,
    tx: mpsc::SyncSender<Message>,
    cancel: Arc<AtomicBool>,
    children: Arc<Mutex<Vec<Child>>>,
) {
    let stream = if trusted_stream(&url) {
        url
    } else {
        let resolver = Command::new("yt-dlp")
            .args([
                "--ignore-config",
                "--get-url",
                "--no-playlist",
                "--no-warnings",
                "-f",
                "best[ext=mp4][vcodec!=none][acodec!=none]/best",
                "--",
                &url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut resolver = match resolver {
            Ok(c) => c,
            Err(_) => {
                send(
                    &tx,
                    Message::Notice("Install yt-dlp, ffmpeg and ffplay to play videos.".into()),
                );
                return;
            }
        };
        let start = Instant::now();
        let status = loop {
            if cancel.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(45) {
                let _ = resolver.kill();
                let _ = resolver.wait();
                send(
                    &tx,
                    Message::Notice("Video lookup stopped or timed out.".into()),
                );
                return;
            }
            match resolver.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => {
                    let _ = resolver.kill();
                    let _ = resolver.wait();
                    send(&tx, Message::Notice("Could not look up video.".into()));
                    return;
                }
            }
        };
        if !status.success() {
            send(
                &tx,
                Message::Notice("Facebook did not provide a playable stream for this link.".into()),
            );
            return;
        }
        let mut output = String::new();
        if let Some(out) = resolver.stdout.take() {
            let _ = out.take(16384).read_to_string(&mut output);
        }
        let stream = output.lines().next().unwrap_or("").trim().to_owned();
        if !trusted_stream(&stream) {
            send(
                &tx,
                Message::Notice("The resolved video address is missing or unsupported.".into()),
            );
            return;
        }
        stream
    };
    if cancel.load(Ordering::Relaxed) {
        return;
    }
    let mut decoder=match Command::new("ffmpeg").args(["-nostdin","-hide_banner","-loglevel","error","-re","-i",&stream,"-an","-vf","fps=15,scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2:black","-pix_fmt","rgb24","-f","rawvideo","pipe:1"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
        Ok(c)=>c, Err(_)=>{send(&tx,Message::Notice("Could not start ffmpeg. Install ffmpeg and ffplay.".into()));return;}
    };
    let Some(mut pipe) = decoder.stdout.take() else {
        let _ = decoder.kill();
        let _ = decoder.wait();
        send(&tx, Message::Notice("Could not open video frames.".into()));
        return;
    };
    // Silence the ffplay window: only audio is rendered outside egui.
    let audio = Command::new("ffplay")
        .args([
            "-nodisp",
            "-autoexit",
            "-nostats",
            "-loglevel",
            "error",
            "-i",
            &stream,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut active) = children.lock() {
        if cancel.load(Ordering::Relaxed) {
            let _ = decoder.kill();
            let _ = decoder.wait();
            if let Ok(mut a) = audio {
                let _ = a.kill();
                let _ = a.wait();
            }
            return;
        }
        active.push(decoder);
        match audio {
            Ok(a) => active.push(a),
            Err(_) => send(
                &tx,
                Message::Notice("Playing without sound: ffplay is unavailable.".into()),
            ),
        }
    } else {
        let _ = decoder.kill();
        let _ = decoder.wait();
        return;
    }
    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let mut frame = vec![0u8; FRAME_BYTES];
        if pipe.read_exact(&mut frame).is_err() {
            break;
        }
        send(&tx, Message::Frame(frame));
    }
    if let Ok(mut active) = children.lock() {
        for child in active.iter_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        active.clear();
    }
    if !cancel.load(Ordering::Relaxed) {
        send(&tx, Message::Finished);
    }
}
impl Player {
    pub fn open_inline(&mut self, post_id: &str, link: Option<&str>) {
        self.stop();
        self.inline_post = Some(post_id.to_owned());
        self.input = link.unwrap_or("").to_owned();
        self.open = true;
        if link.is_some() {
            self.play();
        } else {
            self.message = "Paste a public video permalink to play.".into();
        }
    }
    pub fn show_inline(&mut self, ui: &mut egui::Ui, post_id: &str) -> bool {
        if !self.open || self.inline_post.as_deref() != Some(post_id) {
            return false;
        }
        if self.worker.is_none() {
            ui.label("Enter a public Facebook video or post link:");
            ui.text_edit_singleline(&mut self.input);
            if ui.button("Play").clicked() {
                self.play();
            }
        }
        ui.label(&self.message);
        if let Some(tex) = &self.texture {
            let w = ui.available_width().clamp(1.0, 640.0);
            ui.image((tex.id(), egui::vec2(w, w * 360.0 / 640.0)));
        }
        if self.message == "Video ended." && ui.button("Play again").clicked() {
            self.play();
        }
        if ui.button("Stop video").clicked() {
            self.stop();
            self.inline_post = None;
            self.open = false;
        }
        true
    }
    pub fn open(&mut self, link: Option<&str>) {
        self.inline_post = None;
        self.stop();
        self.input = link.unwrap_or("").to_owned();
        self.open = true;
        self.message = "Enter a public Facebook video link, then press Play.".into();
    }
    fn stop(&mut self) {
        self.worker = None;
        self.receiver = None;
        self.texture = None;
    }
    fn play(&mut self) {
        self.stop();
        if !facebook_url(self.input.trim()) && !trusted_stream(self.input.trim()) {
            self.message =
                "Enter a public Facebook video permalink or direct Facebook video stream.".into();
            return;
        }
        let input = self.input.trim().to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let children = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = mpsc::sync_channel(3);
        self.receiver = Some(rx);
        self.worker = Some(Worker {
            cancel: cancel.clone(),
            children: children.clone(),
        });
        self.message = "Looking up video…".into();
        std::thread::spawn(move || run(input, tx, cancel, children));
    }
    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        if let Some(rx) = &self.receiver {
            for msg in rx.try_iter() {
                match msg {
                    Message::Frame(rgb) => {
                        let image = egui::ColorImage::from_rgb([WIDTH, HEIGHT], &rgb);
                        if let Some(texture) = &mut self.texture {
                            texture.set(image, egui::TextureOptions::LINEAR);
                        } else {
                            self.texture = Some(ctx.load_texture(
                                "video-player",
                                image,
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                        self.message = "Playing".into();
                    }
                    Message::Notice(text) => self.message = text,
                    Message::Finished => self.message = "Video ended.".into(),
                }
            }
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        if self.inline_post.is_some() {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Video player").open(&mut open).resizable(true).default_width(640.0).show(ctx,|ui| {
            ui.label("Public Facebook video or post link:"); ui.text_edit_singleline(&mut self.input);
            ui.horizontal(|ui| { if ui.button("Play").clicked() { self.play(); } if ui.button("Stop").clicked() {self.stop();self.message="Stopped.".into();} });
            ui.label(&self.message);
            if let Some(tex)=&self.texture { let w=ui.available_width().clamp(1.0,640.0); ui.image((tex.id(),egui::vec2(w,w*360.0/640.0))); }
            ui.small("Requires yt-dlp, ffmpeg and ffplay. Playback is limited to publicly accessible videos.");
        });
        if !open {
            self.stop();
        }
        self.open = open;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_checks() {
        assert!(facebook_url("https://www.facebook.com/nasa/videos/123/"));
        assert!(facebook_url("https://www.facebook.com/watch/?v=123"));
        assert!(!facebook_url(
            "https://facebook.com.evil.test/nasa/videos/123"
        ));
        assert!(!facebook_url("https://www.facebook.com/nasa/"));
        assert!(trusted_stream(
            "https://video.xx.fbcdn.net/video.mp4?token=1"
        ));
        assert!(!trusted_stream("https://video.xx.fbcdn.net/still.jpg"));
        assert!(!trusted_stream("https://fbcdn.net.evil.test/video.mp4"));
    }
}
