use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::models::{Attachment, Author, Post};
use crate::{CoreError, Result};

/// Official Facebook Graph API client.
///
/// Facebook does NOT offer an unauthenticated public API for posts.
/// This client uses the official Graph API with a user-supplied access token
/// (stored locally, never sent anywhere except graph.facebook.com).
/// No scraping, no credential stuffing, no ToS violation.
///
/// Get a token via: https://developers.facebook.com/tools/explorer
/// Required permissions (read-only): pages_read_engagement / user_posts
/// depending on your app review status.
#[derive(Debug, Clone)]
pub struct GraphApiClient {
    pub access_token: String,
    pub api_version: String,
}

#[derive(Debug, Deserialize)]
struct GraphPost {
    id: String,
    message: Option<String>,
    created_time: String,
    permalink_url: Option<String>,
    from: Option<GraphFrom>,
    attachments: Option<GraphAttachments>,
}

#[derive(Debug, Deserialize)]
struct GraphFrom {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct GraphAttachments {
    data: Option<Vec<GraphAttachment>>,
}

#[derive(Debug, Deserialize)]
struct GraphAttachment {
    url: Option<String>,
    media_type: Option<String>,
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GraphFeedResponse {
    data: Option<Vec<GraphPost>>,
    paging: Option<GraphPaging>,
    error: Option<GraphError>,
}

#[derive(Debug, Deserialize)]
struct GraphPaging {
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GraphError {
    message: String,
    #[serde(rename = "type")]
    error_type: Option<String>,
}

impl GraphApiClient {
    pub fn new(access_token: String) -> Self {
        Self {
            access_token,
            api_version: "v21.0".to_string(),
        }
    }

    fn base_url(&self) -> String {
        format!("https://graph.facebook.com/{}/", self.api_version)
    }

    /// Fetch feed for /me (requires user token with appropriate perms).
    pub fn fetch_me_feed(&self, limit: u32) -> Result<Vec<Post>> {
        if self.access_token.trim().is_empty() {
            return Err(CoreError::NoToken);
        }
        let url = format!(
            "{}me/feed?fields=id,message,created_time,permalink_url,from,attachments&limit={}&access_token={}",
            self.base_url(),
            limit,
            self.access_token
        );
        self.fetch_feed_url(&url)
    }

    /// Fetch posts for a specific page / profile ID.
    pub fn fetch_page_posts(&self, page_id: &str, limit: u32) -> Result<Vec<Post>> {
        if self.access_token.trim().is_empty() {
            return Err(CoreError::NoToken);
        }
        let url = format!(
            "{}{}/posts?fields=id,message,created_time,permalink_url,from,attachments&limit={}&access_token={}",
            self.base_url(),
            page_id,
            limit,
            self.access_token
        );
        self.fetch_feed_url(&url)
    }

    fn fetch_feed_url(&self, url: &str) -> Result<Vec<Post>> {
        let resp: GraphFeedResponse = ureq::get(url)
            .call()
            .map_err(|e| CoreError::Api(format!("Network error: {e}")))?
            .into_json()
            .map_err(|e| CoreError::Api(format!("Invalid API response: {e}")))?;

        if let Some(err) = resp.error {
            return Err(CoreError::Api(format!(
                "Facebook API error{}: {}",
                err.error_type
                    .map(|t| format!(" ({t})"))
                    .unwrap_or_default(),
                err.message
            )));
        }

        let posts = resp.data.unwrap_or_default();
        Ok(posts.into_iter().map(map_graph_post).collect())
    }

    /// Validate token by calling /me.
    pub fn validate_token(&self) -> Result<Author> {
        if self.access_token.trim().is_empty() {
            return Err(CoreError::NoToken);
        }
        let url = format!(
            "{}me?fields=id,name&access_token={}",
            self.base_url(),
            self.access_token
        );
        #[derive(Deserialize)]
        struct MeResp {
            id: String,
            name: String,
        }
        let me: MeResp = ureq::get(&url)
            .call()
            .map_err(|e| CoreError::Api(format!("Network error: {e}")))?
            .into_json()
            .map_err(|e| CoreError::Api(format!("Invalid API response: {e}")))?;
        Ok(Author {
            id: me.id,
            name: me.name,
            profile_url: None,
        })
    }
}

fn map_graph_post(g: GraphPost) -> Post {
    let created_time: DateTime<Utc> = DateTime::parse_from_rfc3339(&g.created_time)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now());

    let author = g
        .from
        .map(|f| Author {
            id: f.id,
            name: f.name,
            profile_url: None,
        })
        .unwrap_or(Author {
            id: "unknown".to_string(),
            name: "Unknown".to_string(),
            profile_url: None,
        });

    let attachments = g
        .attachments
        .and_then(|a| a.data)
        .unwrap_or_default()
        .into_iter()
        .map(|a| Attachment {
            url: a.url,
            media_type: a.media_type,
            title: a.title,
        })
        .collect();

    Post {
        id: g.id,
        author,
        message: g.message.unwrap_or_default(),
        created_time,
        permalink: g.permalink_url,
        attachments,
        like_count: None,
        comment_count: None,
        reaction_count: None,
        share_count: None,
    }
}

/// Demo posts shown when no token is configured, so the UI is usable offline.
pub fn demo_posts() -> Vec<Post> {
    use chrono::Duration;
    let now = Utc::now();
    vec![
        Post {
            id: "demo-1".into(),
            author: Author { id: "demo-a".into(), name: "Ghostbook Team".into(), profile_url: None },
            message: "Welcome to Ghostbook — a read-only, time-based Facebook feed client. Add your Graph API token in Settings to load live posts.".into(),
            created_time: now - Duration::minutes(5),
            permalink: None,
            attachments: vec![],
            like_count: None,
            comment_count: None,
        reaction_count: None,
        share_count: None,
        },
        Post {
            id: "demo-2".into(),
            author: Author { id: "demo-b".into(), name: "Example Page".into(), profile_url: None },
            message: "This is demo data. Import your follows from a Facebook backup zip (Settings → Import) or add them manually, then search the feed above.".into(),
            created_time: now - Duration::hours(2),
            permalink: None,
            attachments: vec![],
            like_count: None,
            comment_count: None,
        reaction_count: None,
        share_count: None,
        },
        Post {
            id: "demo-3".into(),
            author: Author { id: "demo-c".into(), name: "Open Source".into(), profile_url: None },
            message: "Ghostbook is MIT-licensed and multiplatform: Linux, BSD, and Android. Only Android is released for now — see README for build instructions.".into(),
            created_time: now - Duration::days(1),
            permalink: None,
            attachments: vec![],
            like_count: None,
            comment_count: None,
        reaction_count: None,
        share_count: None,
        },
    ]
}
