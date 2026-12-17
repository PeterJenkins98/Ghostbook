use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

use crate::{CoreError, Result};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct Follow {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub profile_url: Option<String>,
    #[serde(default)]
    pub source: FollowSource,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
pub enum FollowSource {
    #[default]
    Manual,
    BackupImport,
    Api,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FollowsStore {
    pub follows: Vec<Follow>,
}

impl FollowsStore {
    pub fn new() -> Self {
        Self {
            follows: Vec::new(),
        }
    }

    pub fn add(&mut self, follow: Follow) -> bool {
        if self.follows.iter().any(|f| f.id == follow.id) {
            return false;
        }
        self.follows.push(follow);
        true
    }

    pub fn add_many(&mut self, new: Vec<Follow>) -> usize {
        let mut added = 0;
        for f in new {
            if self.add(f) {
                added += 1;
            }
        }
        added
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.follows.len();
        self.follows.retain(|f| f.id != id);
        self.follows.len() != before
    }

    pub fn contains(&self, id: &str) -> bool {
        self.follows.iter().any(|f| f.id == id)
    }

    pub fn dedup(&mut self) {
        let mut seen = HashSet::new();
        self.follows.retain(|f| seen.insert(f.id.clone()));
    }

    pub fn sorted(&self) -> Vec<Follow> {
        let mut v = self.follows.clone();
        v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        v
    }

    pub fn save(&self, path: &PathBuf) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn load(path: &PathBuf) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let data = std::fs::read_to_string(path)?;
        if data.trim().is_empty() {
            return Ok(Self::new());
        }
        let store: FollowsStore = serde_json::from_str(&data)
            .map_err(|e| CoreError::Other(format!("Failed to parse follows file: {e}")))?;
        Ok(store)
    }
}
