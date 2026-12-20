use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Author {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub profile_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Post {
    pub id: String,
    pub author: Author,
    pub message: String,
    pub created_time: DateTime<Utc>,
    #[serde(default)]
    pub permalink: Option<String>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub like_count: Option<u64>,
    #[serde(default)]
    pub comment_count: Option<u64>,
    #[serde(default)]
    pub reaction_count: Option<u64>,
    #[serde(default)]
    pub share_count: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub media_type: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

impl Post {
    pub fn time_ago(&self) -> String {
        let now = Utc::now();
        let diff = now.signed_duration_since(self.created_time);
        let mins = diff.num_minutes();
        if mins < 1 {
            "just now".to_string()
        } else if mins < 60 {
            format!("{}m ago", mins)
        } else if mins < 60 * 24 {
            format!("{}h ago", mins / 60)
        } else if mins < 60 * 24 * 7 {
            format!("{}d ago", mins / (60 * 24))
        } else {
            self.created_time
                .with_timezone(&chrono::Local)
                .format("%b %d, %Y")
                .to_string()
        }
    }

    pub fn day_group(&self) -> String {
        let now = chrono::Local::now();
        let today = now.date_naive();
        let d = self.created_time.with_timezone(&chrono::Local).date_naive();
        if d == today {
            "Today".to_string()
        } else if d == today - chrono::Duration::days(1) {
            "Yesterday".to_string()
        } else if (today - d).num_days() < 7 {
            d.format("%A").to_string()
        } else {
            d.format("%B %d, %Y").to_string()
        }
    }
}
