use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::follows::FollowsStore;
use crate::Result;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub feed_limit: u32,
    #[serde(default)]
    pub page_size: usize,
    #[serde(default)]
    pub public_page_mode: bool,
    /// Group by page rather than by day; defaults to chronological.
    #[serde(default)]
    pub group_by_page: bool,
    /// Seconds between automatic feed refreshes; zero disables periodic refresh.
    #[serde(default = "default_refresh_seconds")]
    pub refresh_seconds: u64,
    /// Previously selected People-feed IDs (retained for settings compatibility).
    #[serde(default)]
    pub people_feed_pages: Vec<String>,
    #[serde(default = "default_clock_hours")]
    pub clock_hours: u8,
    /// Number of posts revealed in each scroll batch.
    #[serde(default = "default_posts_per_load")]
    pub posts_per_load: u8,
    /// Per-follow Unix expiry; i64::MAX means muted until manually unmuted.
    #[serde(default)]
    pub muted_pages: std::collections::HashMap<String, i64>,
}

fn default_posts_per_load() -> u8 {
    5
}
fn default_clock_hours() -> u8 {
    1
}
fn default_refresh_seconds() -> u64 {
    60
}

impl AppSettings {
    pub fn default_with_defaults() -> Self {
        Self {
            access_token: String::new(),
            feed_limit: 50,
            page_size: 20,
            public_page_mode: true,
            group_by_page: false,
            refresh_seconds: 60,
            people_feed_pages: Vec::new(),
            clock_hours: 1,
            posts_per_load: 5,
            muted_pages: Default::default(),
        }
    }
}

pub struct AppStore {
    pub settings: AppSettings,
    pub follows: FollowsStore,
    pub data_dir: PathBuf,
}

impl AppStore {
    pub fn new() -> Result<Self> {
        let data_dir = Self::data_dir();
        std::fs::create_dir_all(&data_dir)?;
        let settings = Self::load_settings(&data_dir)?;
        let follows = FollowsStore::load(&data_dir.join("follows.json"))?;
        Ok(Self {
            settings,
            follows,
            data_dir,
        })
    }

    pub fn data_dir() -> PathBuf {
        if let Some(mut p) = dirs::data_dir() {
            p.push("ghostbook");
            p
        } else {
            PathBuf::from(".ghostbook")
        }
    }

    fn load_settings(dir: &PathBuf) -> Result<AppSettings> {
        let path = dir.join("settings.json");
        if !path.exists() {
            return Ok(AppSettings::default_with_defaults());
        }
        let data = std::fs::read_to_string(&path)?;
        if data.trim().is_empty() {
            return Ok(AppSettings::default_with_defaults());
        }
        let raw: serde_json::Value = serde_json::from_str(&data)?;
        let mut s: AppSettings = serde_json::from_value(raw.clone())?;
        // Migrate existing tokenless installs to the new on-demand public mode,
        // while preserving Graph API behavior for users who configured a token.
        if raw.get("public_page_mode").is_none() {
            s.public_page_mode = s.access_token.trim().is_empty();
        }
        Ok(s)
    }

    pub fn save_settings(&self) -> Result<()> {
        let path = self.data_dir.join("settings.json");
        let json = serde_json::to_string_pretty(&self.settings)?;
        std::fs::write(&path, json)?;
        Ok(())
    }

    pub fn save_follows(&self) -> Result<()> {
        self.follows.save(&self.data_dir.join("follows.json"))
    }

    pub fn save_all(&self) -> Result<()> {
        self.save_settings()?;
        self.save_follows()?;
        Ok(())
    }
}

#[cfg(test)]
mod refresh_tests {
    use super::*;
    #[test]
    fn old_settings_default_to_one_minute() {
        let s: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.refresh_seconds, 60);
        assert_eq!(s.posts_per_load, 5);
        let s: AppSettings = serde_json::from_str(r#"{"refresh_seconds":0}"#).unwrap();
        assert_eq!(s.refresh_seconds, 0);
    }
}
