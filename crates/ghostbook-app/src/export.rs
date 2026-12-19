//! Render a self-contained post card as a PNG.
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use ghostbook_core::models::Post;
use image::{ImageEncoder, Rgba, RgbaImage};
use std::io::Cursor;

pub fn render(post: &Post) -> Result<Vec<u8>, String> {
    let primary = FontRef::try_from_slice(include_bytes!("../../../assets/fonts/Ubuntu-Light.ttf"))
        .map_err(|e| e.to_string())?;
    let emoji = FontRef::try_from_slice(include_bytes!(
        "../../../assets/fonts/NotoEmoji-Regular.ttf"
    ))
    .map_err(|e| e.to_string())?;
    let scale = PxScale::from(28.0);
    let regular = primary.as_scaled(scale);
    let fallback = emoji.as_scaled(scale);
    // Measure before allocating: don't silently crop long posts.
    let mut lines = Vec::<String>::new();
    for paragraph in post.message.split('\n') {
        let mut line = String::new();
        let mut width = 0.0;
        for ch in paragraph.chars() {
            let font = if regular.glyph_id(ch).0 != 0 {
                &regular
            } else {
                &fallback
            };
            let advance = font.h_advance(font.glyph_id(ch));
            if width + advance > 812.0 && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                width = 0.0;
            }
            line.push(ch);
            width += advance;
        }
        lines.push(line);
    }
    if lines.len() > 190 {
        return Err("Post text is too long to save safely as one image".into());
    }
    let mut media = Vec::new();
    let mut has_video_preview = false;
    for att in &post.attachments {
        if matches!(att.media_type.as_deref(), Some("photo" | "video_thumbnail")) {
            if media.len() >= 8 {
                return Err("Post has more than eight images; cannot export all safely".into());
            }
            has_video_preview |= att.media_type.as_deref() == Some("video_thumbnail");
            let url = att.url.as_ref().ok_or("Post image has no available URL")?;
            let img =
                crate::images::download(url).ok_or("Could not load a post image for export")?;
            let mut rgba = RgbaImage::new(img.size[0] as u32, img.size[1] as u32);
            for (pixel, color) in rgba.pixels_mut().zip(img.pixels.iter()) {
                *pixel = Rgba(color.to_array());
            }
            media.push(image::imageops::thumbnail(&rgba, 812, 720));
        }
    }
    let height = 220u32
        .saturating_add((lines.len() as u32).saturating_mul(40))
        .saturating_add(media.iter().map(|i| i.height() + 16).sum::<u32>());
    if height > 10000 {
        return Err("Post is too large to save as one image".into());
    }
    let mut canvas = RgbaImage::from_pixel(900, height, Rgba([27, 27, 30, 255]));
    draw(
        &mut canvas,
        &primary,
        &emoji,
        &post.author.name,
        44.0,
        48.0,
        34.0,
        [52, 211, 153],
    );
    draw(
        &mut canvas,
        &primary,
        &emoji,
        &post.created_time.format("%b %d, %Y %H:%M UTC").to_string(),
        44.0,
        94.0,
        22.0,
        [190, 190, 195],
    );
    let mut y = 150.0;
    for line in lines {
        draw(
            &mut canvas,
            &primary,
            &emoji,
            &line,
            44.0,
            y,
            28.0,
            [239, 239, 242],
        );
        y += 40.0;
    }
    for picture in media {
        image::imageops::overlay(&mut canvas, &picture, 44, y as i64);
        y += picture.height() as f32 + 16.0;
    }
    if has_video_preview {
        draw(
            &mut canvas,
            &primary,
            &emoji,
            "Video preview (not the video)",
            44.0,
            y + 20.0,
            22.0,
            [190, 190, 195],
        );
        y += 28.0;
    }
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
    if !metrics.is_empty() {
        draw(
            &mut canvas,
            &primary,
            &emoji,
            &metrics.join(" · "),
            44.0,
            y + 20.0,
            22.0,
            [190, 190, 195],
        );
    }
    let mut data = Cursor::new(Vec::new());
    image::codecs::png::PngEncoder::new(&mut data)
        .write_image(
            canvas.as_raw(),
            canvas.width(),
            canvas.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    Ok(data.into_inner())
}
fn draw(
    canvas: &mut RgbaImage,
    font: &FontRef<'_>,
    emoji: &FontRef<'_>,
    text: &str,
    mut x: f32,
    y: f32,
    size: f32,
    color: [u8; 3],
) {
    let scale = PxScale::from(size);
    let a = font.as_scaled(scale);
    let b = emoji.as_scaled(scale);
    for ch in text.chars() {
        let f = if a.glyph_id(ch).0 != 0 { &a } else { &b };
        let id = f.glyph_id(ch);
        let glyph = id.with_scale_and_position(scale, point(x, y));
        if let Some(outline) = f.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                let px = bounds.min.x as i64 + gx as i64;
                let py = bounds.min.y as i64 + gy as i64;
                if px >= 0
                    && py >= 0
                    && (px as u32) < canvas.width()
                    && (py as u32) < canvas.height()
                {
                    let p = canvas.get_pixel_mut(px as u32, py as u32);
                    for i in 0..3 {
                        p.0[i] = ((p.0[i] as f32) * (1.0 - coverage) + (color[i] as f32) * coverage)
                            as u8;
                    }
                }
            });
        }
        x += f.h_advance(id);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn demo_post_exports_to_a_decodable_png() {
        let post = ghostbook_core::api::demo_posts().remove(0);
        let bytes = super::render(&post).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let image = image::load_from_memory(&bytes).unwrap();
        assert_eq!(image.width(), 900);
        assert!(image.height() > 200);
    }
}
