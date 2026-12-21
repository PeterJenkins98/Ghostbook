//! Experimental, best-effort reader for publicly returned Facebook page HTML.
//! It does not authenticate or attempt to bypass login prompts or rate limits.
use crate::{
    follows::Follow,
    models::{Attachment, Author, Post},
    CoreError, Result,
};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::{collections::HashSet, io::Read, time::Duration};
use url::Url;

/// Accept a page username or a simple Facebook page URL, not arbitrary hosts or paths.
pub fn page_url(input: &str) -> Result<String> {
    let input = input.trim();
    let slug = if input.starts_with("https://") || input.starts_with("http://") {
        let url = Url::parse(input).map_err(|_| CoreError::Other("Invalid page URL".into()))?;
        if url.scheme() != "https"
            || !matches!(
                url.host_str(),
                Some("facebook.com" | "www.facebook.com" | "m.facebook.com")
            )
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(CoreError::Other(
                "Use a simple https://www.facebook.com/page URL".into(),
            ));
        }
        let path = url.path().trim_matches('/');
        if path.contains('/') {
            return Err(CoreError::Other(
                "Use a page URL, not a post or profile.php URL".into(),
            ));
        }
        path.to_owned()
    } else {
        input.to_owned()
    };
    if slug.is_empty()
        || slug.len() > 100
        || !slug
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'_' || c == b'-')
        || matches!(slug.as_str(), "." | "..")
    {
        return Err(CoreError::Other(
            "Enter a Facebook page username or simple page URL".into(),
        ));
    }
    Ok(format!("https://www.facebook.com/{slug}/"))
}

pub fn fetch_page(follow: &Follow) -> Result<Vec<Post>> {
    let initial = page_url(follow.profile_url.as_deref().unwrap_or(&follow.id))?;
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(15))
        .build();
    // T-Post's Page Plugin strategy: up to five public posts, on demand.
    // No recurring polling and no account or API token are used.
    if let Ok(posts) = fetch_plugin(&agent, &initial, follow) {
        if !posts.is_empty() {
            return Ok(posts);
        }
    }
    let mut current = initial;
    let mut response = None;
    for _ in 0..=3 {
        let result = agent
            .get(&current)
            // Request the browser-facing document rather than the crawler-only preview.
            // This is unauthenticated and does not bypass Facebook access controls.
            .set("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .set("Accept", "text/html,application/xhtml+xml")
            .call();
        let resp = match result {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) if (300..400).contains(&code) => r,
            Err(ureq::Error::Status(code, _)) => {
                return Err(CoreError::Other(format!("Facebook returned HTTP {code}")))
            }
            Err(e) => return Err(CoreError::Other(format!("Page request failed: {e}"))),
        };
        if (300..400).contains(&resp.status()) {
            let target = resp
                .header("Location")
                .ok_or_else(|| CoreError::Other("Redirect without a location".into()))?;
            let base =
                Url::parse(&current).map_err(|_| CoreError::Other("Invalid redirect".into()))?;
            let next = base
                .join(target)
                .map_err(|_| CoreError::Other("Invalid redirect".into()))?;
            // Restrict redirects to simple page paths on Facebook, not login pages or other origins.
            current = page_url(next.as_str()).map_err(|_| {
                CoreError::Other("Facebook redirected to a login or unsupported page".into())
            })?;
            let slug = Url::parse(&current)
                .unwrap()
                .path()
                .trim_matches('/')
                .to_ascii_lowercase();
            if matches!(slug.as_str(), "login" | "checkpoint" | "recover" | "help") {
                return Err(CoreError::Other(
                    "Facebook requires login or blocked access".into(),
                ));
            }
            continue;
        }
        response = Some(resp);
        break;
    }
    let resp = response.ok_or_else(|| CoreError::Other("Too many redirects".into()))?;
    let mut html = String::new();
    resp.into_reader()
        .take(4 * 1024 * 1024)
        .read_to_string(&mut html)
        .map_err(|e| CoreError::Other(format!("Could not read page: {e}")))?;
    if html.contains("<title>Log into Facebook</title>")
        || html.contains("<title>Log in to Facebook</title>")
    {
        return Err(CoreError::Other(
            "Facebook returned a login page; no public posts were available".into(),
        ));
    }
    let posts = parse_page(&html, follow);
    if posts.is_empty() {
        return Err(CoreError::Other("No readable posts found in public HTML; Facebook may require login or load posts dynamically".into()));
    }
    Ok(posts)
}

/// Read Facebook's Page Plugin, the primary strategy used by T-Post's bridge.
fn fetch_plugin(agent: &ureq::Agent, canonical: &str, follow: &Follow) -> Result<Vec<Post>> {
    let mut endpoint =
        Url::parse("https://www.facebook.com/plugins/page.php").expect("constant URL");
    endpoint
        .query_pairs_mut()
        .append_pair("href", canonical)
        .append_pair("tabs", "timeline")
        .append_pair("width", "500")
        .append_pair("height", "700")
        .append_pair("small_header", "false")
        .append_pair("adapt_container_width", "true")
        .append_pair("hide_cover", "false")
        .append_pair("show_facepile", "false");
    let response = agent.get(endpoint.as_str())
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36")
        .set("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .set("Accept-Language", "en-US,en;q=0.9")
        .call().map_err(|e| CoreError::Other(format!("Facebook page plugin request failed: {e}")))?;
    let mut html = String::new();
    response
        .into_reader()
        .take(4 * 1024 * 1024)
        .read_to_string(&mut html)
        .map_err(|e| CoreError::Other(format!("Could not read page plugin: {e}")))?;
    let posts = parse_plugin(&html, canonical, follow);
    if posts.is_empty() {
        return Err(CoreError::Other(
            "No public posts in Facebook's page plugin".into(),
        ));
    }
    Ok(posts)
}

/// Accept only direct HTTPS Facebook/CDN media addresses, not still images.
pub fn is_facebook_video_stream(input: &str) -> bool {
    let Ok(url) = Url::parse(input) else {
        return false;
    };
    let host = url.host_str().unwrap_or("");
    let path = url.path().to_ascii_lowercase();
    url.scheme() == "https"
        && (host == "fbcdn.net"
            || host.ends_with(".fbcdn.net")
            || host == "facebook.com"
            || host.ends_with(".facebook.com"))
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && ![".jpg", ".jpeg", ".png", ".webp", ".gif"]
            .iter()
            .any(|e| path.ends_with(e))
}

/// Extract the JSON props following the plugin component marker, even when
/// embedded inside a JavaScript wrapper rather than an application/json script.
pub fn parse_plugin(html: &str, canonical: &str, follow: &Follow) -> Vec<Post> {
    let Some(marker) = html.find("\"PagePluginV2.react\"") else {
        return vec![];
    };
    let after = &html[marker..];
    let Some(props) = after.find("\"props\":") else {
        return vec![];
    };
    if props > 4096 {
        return vec![];
    }
    let rest = after[props + "\"props\":".len()..].trim_start();
    let Some(Ok(root)) = serde_json::Deserializer::from_str(rest)
        .into_iter::<Value>()
        .next()
    else {
        return vec![];
    };
    let Some(entries) = root.get("timelinePosts").and_then(Value::as_array) else {
        return vec![];
    };
    let name = root
        .get("pageName")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&follow.name);
    let mut posts = Vec::new();
    let mut seen = HashSet::new();
    for entry in entries {
        let Some(time) = entry
            .get("createdTime")
            .and_then(Value::as_i64)
            .and_then(|n| DateTime::from_timestamp(n, 0))
        else {
            continue;
        };
        let message = entry
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let shared = entry.get("attachedStory");
        let shared_text = shared
            .and_then(|x| x.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let shared_author = shared
            .and_then(|x| x.get("actorName"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let text = match (
            message.is_empty(),
            shared_text.is_empty(),
            shared_author.is_empty(),
        ) {
            (false, false, false) => {
                format!("{message}\n\nShared from {shared_author}: {shared_text}")
            }
            (false, false, true) => format!("{message}\n\n{shared_text}"),
            (true, false, false) => format!("Shared from {shared_author}: {shared_text}"),
            (true, false, true) => shared_text.to_owned(),
            _ => message.to_owned(),
        };
        let mut photos = Vec::new();
        if let Some(album) = entry.get("albumPhotoURLs").and_then(Value::as_array) {
            for url in album.iter().filter_map(Value::as_str) {
                photos.push(url);
            }
        }
        if photos.is_empty() {
            if let Some(url) = entry.get("photoURL").and_then(Value::as_str).or_else(|| {
                shared
                    .and_then(|s| s.get("photoURL"))
                    .and_then(Value::as_str)
            }) {
                photos.push(url);
            }
        }
        let is_video = entry.get("attachmentType").and_then(Value::as_str) == Some("video");
        // PagePlugin often omits these fields; never substitute the photo URL.
        let video_permalink = [
            "permalinkUrl",
            "permalink_url",
            "postUrl",
            "videoUrl",
            "url",
        ]
        .iter()
        .filter_map(|key| entry.get(*key).and_then(Value::as_str))
        .find(|url| is_video && crate::oembed::validate_video_url(url).is_ok());
        // T-Post treats these keys as possible direct video streams, never as
        // thumbnails. Keep only HTTPS Facebook/CDN addresses.
        let direct_video = [
            "browser_native_hd_url",
            "browser_native_sd_url",
            "playable_url_quality_hd",
            "playable_url",
            "video_url",
            "videoUrl",
        ]
        .iter()
        .filter_map(|key| entry.get(*key).and_then(Value::as_str))
        .find(|url| is_video && is_facebook_video_stream(url));
        let mut attachments: Vec<Attachment> = photos
            .iter()
            .filter(|u| {
                Url::parse(u)
                    .map(|x| x.scheme() == "https")
                    .unwrap_or(false)
            })
            .map(|u| Attachment {
                url: Some((*u).to_owned()),
                media_type: Some(
                    if entry.get("attachmentType").and_then(Value::as_str) == Some("video") {
                        "video_thumbnail"
                    } else {
                        "photo"
                    }
                    .into(),
                ),
                title: Some(
                    if entry.get("attachmentType").and_then(Value::as_str) == Some("video") {
                        "Video preview"
                    } else {
                        "Photo"
                    }
                    .into(),
                ),
            })
            .collect();
        if let Some(url) = direct_video {
            attachments.push(Attachment {
                url: Some(url.to_owned()),
                media_type: Some("video_stream".into()),
                title: Some("Facebook video stream".into()),
            });
        }
        if let Some(url) = video_permalink {
            attachments.push(Attachment {
                url: Some(url.to_owned()),
                media_type: Some("video".into()),
                title: Some("Facebook video".into()),
            });
        }
        // Preserve videos even if the plugin gives no thumbnail, text, or URL.
        if text.is_empty() && attachments.is_empty() && !is_video {
            continue;
        }
        // The plugin supplies no individual post ID/permalink. A deterministic
        // fingerprint avoids inventing one and keeps distinct posts separate.
        let mut hash: u64 = 14695981039346656037;
        for b in canonical
            .bytes()
            .chain(time.timestamp().to_le_bytes())
            .chain(text.bytes())
        {
            hash = (hash ^ u64::from(b)).wrapping_mul(1099511628211);
        }
        let id = format!("plugin:{hash:016x}");
        if !seen.insert(id.clone()) {
            continue;
        }
        posts.push(Post {
            id,
            author: Author {
                id: follow.id.clone(),
                name: name.to_owned(),
                profile_url: Some(canonical.to_owned()),
            },
            message: text,
            created_time: time,
            permalink: video_permalink.map(str::to_owned),
            attachments,
            like_count: None,
            comment_count: entry.get("commentCount").and_then(Value::as_u64),
            reaction_count: entry.get("reactionCount").and_then(Value::as_u64),
            share_count: entry.get("shareCount").and_then(Value::as_u64),
        });
    }
    posts.sort_by(|a, b| b.created_time.cmp(&a.created_time));
    posts
}

/// Parse structured JSON embedded in scripts. Unknown or incomplete stories are ignored,
/// not represented as posts with invented dates. Facebook's format can change at any time.
pub fn parse_page(html: &str, follow: &Follow) -> Vec<Post> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for part in html.split("<script").skip(1) {
        let Some((_, body)) = part.split_once('>') else {
            continue;
        };
        let Some((body, _)) = body.split_once("</script>") else {
            continue;
        };
        if let Ok(value) = serde_json::from_str::<Value>(body.trim()) {
            collect(&value, follow, &mut out, &mut seen);
        }
    }
    out.sort_by(|a, b| b.created_time.cmp(&a.created_time));
    out
}

fn collect(v: &Value, follow: &Follow, out: &mut Vec<Post>, seen: &mut HashSet<String>) {
    match v {
        Value::Array(a) => {
            for item in a {
                collect(item, follow, out, seen);
            }
        }
        Value::Object(map) => {
            // Facebook's public Relay payload nests body, timestamp and permalink in
            // different sections of a single story, rather than side by side.
            if let (Some(text), Some(timestamp), Some(link)) = (
                v.pointer("/comet_sections/content/story/comet_sections/message/story/message/text").and_then(Value::as_str),
                v.pointer("/comet_sections/context_layout/story/comet_sections/metadata/0/story/creation_time").and_then(Value::as_i64),
                v.pointer("/comet_sections/content/story/wwwURL").or_else(|| v.pointer("/comet_sections/content/story/url")).and_then(Value::as_str),
            ) {
                if let Some(time) = DateTime::from_timestamp(timestamp, 0) {
                    push_post(text, time, link, follow, out, seen, v);
                }
            }
            let text = map
                .get("message")
                .and_then(|m| m.as_str().or_else(|| m.get("text").and_then(Value::as_str)))
                .or_else(|| map.get("articleBody").and_then(Value::as_str));
            let stamp = map
                .get("creation_time")
                .or_else(|| map.get("datePublished"));
            let time = stamp.and_then(|v| {
                v.as_i64()
                    .and_then(|n| DateTime::from_timestamp(n, 0))
                    .or_else(|| {
                        v.as_str().and_then(|s| {
                            DateTime::parse_from_rfc3339(s)
                                .ok()
                                .map(|t| t.with_timezone(&Utc))
                        })
                    })
            });
            let link = map
                .get("url")
                .or_else(|| map.get("wwwURL"))
                .and_then(Value::as_str);
            if let (Some(text), Some(time), Some(link)) = (text, time, link) {
                push_post(text, time, link, follow, out, seen, v);
            }
            for value in map.values() {
                collect(value, follow, out, seen);
            }
        }
        _ => {}
    }
}

fn push_post(
    text: &str,
    time: DateTime<Utc>,
    link: &str,
    follow: &Follow,
    out: &mut Vec<Post>,
    seen: &mut HashSet<String>,
    story: &Value,
) {
    if text.trim().is_empty() {
        return;
    }
    let Ok(url) = Url::parse(link) else {
        return;
    };
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some("facebook.com" | "www.facebook.com" | "m.facebook.com")
        )
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return;
    }
    if !seen.insert(link.to_owned()) {
        return;
    }
    let mut direct_video = None;
    let mut declared_video = false;
    fn find_video(value: &Value, depth: usize, direct: &mut Option<String>, declared: &mut bool) {
        if depth > 32 {
            return;
        }
        match value {
            Value::Array(items) => {
                for item in items {
                    find_video(item, depth + 1, direct, declared);
                }
            }
            Value::Object(map) => {
                if map.get("__typename").and_then(Value::as_str) == Some("Comment") {
                    return;
                }
                if map.get("__typename").and_then(Value::as_str) == Some("Video") {
                    *declared = true;
                }
                if direct.is_none() {
                    for key in [
                        "browser_native_hd_url",
                        "browser_native_sd_url",
                        "playable_url_quality_hd",
                        "playable_url",
                        "video_url",
                        "videoUrl",
                    ] {
                        if let Some(url) = map
                            .get(key)
                            .and_then(Value::as_str)
                            .filter(|url| is_facebook_video_stream(url))
                        {
                            *direct = Some(url.to_owned());
                            break;
                        }
                    }
                }
                for child in map.values() {
                    find_video(child, depth + 1, direct, declared);
                }
            }
            _ => {}
        }
    }
    find_video(story, 0, &mut direct_video, &mut declared_video);
    let mut attachments = Vec::new();
    if declared_video || direct_video.is_some() {
        attachments.push(Attachment {
            url: Some(link.to_owned()),
            media_type: Some("video".into()),
            title: Some("Facebook video".into()),
        });
    }
    if let Some(url) = direct_video {
        attachments.push(Attachment {
            url: Some(url),
            media_type: Some("video_stream".into()),
            title: Some("Facebook video stream".into()),
        });
    }
    out.push(Post {
        id: link.to_owned(),
        author: Author {
            id: follow.id.clone(),
            name: follow.name.clone(),
            profile_url: page_url(follow.profile_url.as_deref().unwrap_or(&follow.id)).ok(),
        },
        message: text.to_owned(),
        created_time: time,
        permalink: Some(link.to_owned()),
        attachments,
        like_count: None,
        comment_count: None,
        reaction_count: None,
        share_count: None,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::follows::FollowSource;
    fn follow() -> Follow {
        Follow {
            id: "example".into(),
            name: "Example".into(),
            profile_url: None,
            source: FollowSource::Manual,
        }
    }
    #[test]
    fn parses_structured_posts_and_deduplicates() {
        let html = r#"<script type="application/json">[{"message":{"text":"Hello"},"creation_time":1700000000,"url":"https://www.facebook.com/example/posts/1"},{"message":{"text":"Hello"},"creation_time":1700000000,"url":"https://www.facebook.com/example/posts/1"}]</script>"#;
        let posts = parse_page(html, &follow());
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].message, "Hello");
    }
    #[test]
    fn parses_page_plugin_wrapped_in_javascript() {
        let html = r#"<script>ServerJS.handle({"require":[["PagePluginV2.react"],[{"constructor":{"__m":"PagePluginV2.react"},"props":{"pageName":"Example Page","timelinePosts":[{"message":"Hello racing","createdTime":1700000000,"attachmentType":"video","photoURL":"https://cdn.example.org/photo.jpg","reactionCount":44,"commentCount":0,"shareCount":2},{"message":"","createdTime":1699999999,"attachedStory":{"actorName":"Other","message":"Shared news"}}]}}]]});</script>"#;
        let posts = parse_plugin(html, "https://www.facebook.com/example/", &follow());
        assert_eq!(posts.len(), 2);
        assert_eq!(posts[0].author.name, "Example Page");
        assert_eq!(posts[0].message, "Hello racing");
        assert_eq!(posts[0].attachments.len(), 1);
        assert_eq!(
            posts[0].attachments[0].media_type.as_deref(),
            Some("video_thumbnail")
        );
        assert_eq!(posts[0].reaction_count, Some(44));
        assert_eq!(posts[0].comment_count, Some(0));
        assert_eq!(posts[0].share_count, Some(2));
        assert_eq!(posts[1].reaction_count, None);
        assert!(posts[0].permalink.is_none());
        assert_eq!(posts[1].message, "Shared from Other: Shared news");
    }
    #[test]
    fn desktop_story_preserves_direct_video_without_comment_media() {
        let html = r#"<script>{"message":"Video","creation_time":1700000000,"url":"https://www.facebook.com/example/posts/123","attachments":[{"__typename":"Video","playable_url":"https://video.xx.fbcdn.net/clip.mp4"}],"comments":[{"__typename":"Comment","video_url":"https://video.xx.fbcdn.net/comment.mp4"}]}</script>"#;
        let posts = parse_page(html, &follow());
        assert_eq!(posts.len(), 1);
        assert!(posts[0]
            .attachments
            .iter()
            .any(|a| a.media_type.as_deref() == Some("video_stream")
                && a.url.as_deref() == Some("https://video.xx.fbcdn.net/clip.mp4")));
    }
    #[test]
    fn extracts_real_video_keys_but_never_uses_a_still_as_video() {
        let html = r#"<script>"PagePluginV2.react" "props":{"pageName":"Example","timelinePosts":[{"message":"Video","createdTime":1700000000,"attachmentType":"video","photoURL":"https://scontent.fbcdn.net/cover.jpg","playable_url":"https://video.xx.fbcdn.net/clip.mp4?sig=123"}]}</script>"#;
        let posts = parse_plugin(html, "https://www.facebook.com/example/", &follow());
        assert!(posts[0]
            .attachments
            .iter()
            .any(|a| a.media_type.as_deref() == Some("video_stream")
                && a.url.as_deref() == Some("https://video.xx.fbcdn.net/clip.mp4?sig=123")));
        assert!(!is_facebook_video_stream(
            "https://video.xx.fbcdn.net/cover.jpg"
        ));
        assert!(!is_facebook_video_stream(
            "https://fbcdn.net.evil.test/clip.mp4"
        ));
    }
    #[test]
    fn uses_public_video_permalink_not_the_thumbnail() {
        let html = r#"<script>"PagePluginV2.react" "props":{"pageName":"Example","timelinePosts":[{"message":"Video","createdTime":1700000000,"attachmentType":"video","photoURL":"https://scontent.fbcdn.net/cover.jpg","permalinkUrl":"https://www.facebook.com/example/videos/123/"}]}</script>"#;
        let posts = parse_plugin(html, "https://www.facebook.com/example/", &follow());
        assert_eq!(posts.len(), 1);
        assert_eq!(
            posts[0].permalink.as_deref(),
            Some("https://www.facebook.com/example/videos/123/")
        );
        assert!(posts[0]
            .attachments
            .iter()
            .any(|a| a.media_type.as_deref() == Some("video")
                && a.url.as_deref() == posts[0].permalink.as_deref()));
    }
    #[test]
    fn handles_missing_or_invalid_plugin_props() {
        assert!(parse_plugin(
            "<html>not a plugin</html>",
            "https://www.facebook.com/example/",
            &follow()
        )
        .is_empty());
        assert!(parse_plugin(
            r#""PagePluginV2.react" "props":not-json"#,
            "https://www.facebook.com/example/",
            &follow()
        )
        .is_empty());
    }
    #[test]
    fn parses_nested_relay_story_without_mixing_posts() {
        // Representative structure, not captured user content.
        let html = r#"<script type="application/json">{"data":{"edges":[{"node":{"comet_sections":{"content":{"story":{"wwwURL":"https://www.facebook.com/example/posts/123","comet_sections":{"message":{"story":{"message":{"text":"A real-shaped example"}}}}}},"context_layout":{"story":{"comet_sections":{"metadata":[{"story":{"creation_time":1700000000}}]}}}}}}]}}</script>"#;
        let posts = parse_page(html, &follow());
        assert_eq!(posts.len(), 1);
        assert_eq!(posts[0].message, "A real-shaped example");
        assert_eq!(posts[0].created_time.timestamp(), 1700000000);
        assert_eq!(
            posts[0].permalink.as_deref(),
            Some("https://www.facebook.com/example/posts/123")
        );
    }
    #[test]
    fn ignores_missing_dates_and_foreign_links() {
        let html = r#"<script>{"message":"x","url":"https://example.com/x","creation_time":1700000000,"nested":{"message":"bad","url":"https://www.facebook.com/x"}}</script>"#;
        assert!(parse_page(html, &follow()).is_empty());
    }
    #[test]
    fn accepts_only_simple_facebook_pages() {
        assert!(page_url("NASA").is_ok());
        assert!(page_url("https://www.facebook.com/NASA/").is_ok());
        for s in [
            "https://facebook.com.evil.com/NASA",
            "https://www.facebook.com/login.php?next=abc",
            "../etc",
            "https://www.facebook.com:444/NASA",
            "https://www.facebook.com/NASA/posts/1",
        ] {
            assert!(page_url(s).is_err(), "{s}");
        }
    }
}
