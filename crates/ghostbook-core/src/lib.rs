//! Ghostbook core library.
//!
//! Read-only, time-based feed client core.
//! - Graph API with a token, or an experimental public-page reader.
//! - Follows can be imported from a Facebook "Download your information" zip
//!   or added manually.
//! - Search is local + fuzzy over cached posts and follows.

pub mod api;
pub mod backup;
pub mod feed;
pub mod follows;
pub mod models;
pub mod oembed;
pub mod public_pages;
pub mod search;
pub mod store;

pub use api::GraphApiClient;
pub use backup::{import_backup_zip, ImportReport};
pub use feed::{FeedEngine, FeedPage};
pub use follows::{Follow, FollowsStore};
pub use models::{Author, Post};
pub use search::{search_follows, search_posts};
pub use store::AppStore;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("API error: {0}")]
    Api(String),
    #[error("No access token configured. Add one in Settings to fetch live posts.")]
    NoToken,
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, CoreError>;
