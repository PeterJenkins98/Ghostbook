//! Meta's tokenless Facebook video oEmbed endpoint.
//! The returned HTML is untrusted web content, not a video byte stream. A
//! sandboxed WebView capable of running Facebook's player is required to render it.
use crate::{CoreError, Result};
use serde::Deserialize;
use std::{io::Read, time::Duration};
use url::Url;

#[derive(Debug, Clone, Deserialize)]
pub struct VideoEmbed {
    pub html: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

/// Only an actual public Facebook video/reel/watch permalink is suitable. A
/// page URL, preview image, or arbitrary third-party address is not one.
pub fn validate_video_url(input: &str) -> Result<Url> {
    let url =
        Url::parse(input).map_err(|_| CoreError::Other("Invalid Facebook video URL".into()))?;
    let host = url.host_str().unwrap_or("");
    if url.scheme() != "https"
        || !matches!(
            host,
            "facebook.com" | "www.facebook.com" | "m.facebook.com" | "web.facebook.com"
        )
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(CoreError::Other(
            "Use a public HTTPS Facebook video URL".into(),
        ));
    }
    let path = url.path();
    let is_video = path.contains("/videos/")
        || path.starts_with("/reel/")
        || (path.trim_end_matches('/') == "/watch"
            && url.query_pairs().any(|(k, v)| k == "v" && !v.is_empty()));
    if !is_video {
        return Err(CoreError::Other(
            "Facebook video permalink required, not a page or image URL".into(),
        ));
    }
    Ok(url)
}

pub fn fetch_video_embed(permalink: &str) -> Result<VideoEmbed> {
    let video = validate_video_url(permalink)?;
    let mut endpoint =
        Url::parse("https://graph.facebook.com/v26.0/oembed_video").expect("constant URL");
    endpoint
        .query_pairs_mut()
        .append_pair("url", video.as_str())
        .append_pair("useiframe", "true")
        .append_pair("omitscript", "true");
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .redirects(0)
        .build();
    let response = agent.get(endpoint.as_str()).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => {
            CoreError::Other(format!("Facebook oEmbed returned HTTP {code}"))
        }
        other => CoreError::Other(format!("Facebook oEmbed request failed: {other}")),
    })?;
    let mut data = Vec::new();
    response
        .into_reader()
        .take(256 * 1024 + 1)
        .read_to_end(&mut data)?;
    if data.len() > 256 * 1024 {
        return Err(CoreError::Other(
            "Facebook oEmbed response was too large".into(),
        ));
    }
    let embed: VideoEmbed = serde_json::from_slice(&data)
        .map_err(|_| CoreError::Other("Invalid Facebook oEmbed response".into()))?;
    if embed.html.trim().is_empty() {
        return Err(CoreError::Other(
            "Facebook returned an empty video embed".into(),
        ));
    }
    Ok(embed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn video_permalink_validation() {
        for good in [
            "https://www.facebook.com/nasa/videos/123/",
            "https://facebook.com/reel/123/",
            "https://www.facebook.com/watch/?v=123",
        ] {
            assert!(validate_video_url(good).is_ok(), "{good}");
        }
        for bad in [
            "https://www.facebook.com/nasa/",
            "https://evil.facebook.com/nasa/videos/123",
            "https://example.com/video",
            "https://www.facebook.com/watch/",
            "http://facebook.com/reel/123",
            "https://cdn.fbcdn.net/photo.jpg",
        ] {
            assert!(validate_video_url(bad).is_err(), "{bad}");
        }
    }
}
