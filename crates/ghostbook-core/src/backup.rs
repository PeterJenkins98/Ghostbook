use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;

use crate::follows::{Follow, FollowSource};
use crate::{CoreError, Result};

#[derive(Debug, Default)]
pub struct ImportReport {
    pub follows_found: usize,
    pub follows_added: usize,
    pub files_scanned: usize,
    pub notes: Vec<String>,
}

/// Import follows from a Facebook "Download your information" zip.
///
/// Facebook exports vary by version/language. We scan for JSON files that
/// look like friends/followers lists and extract name + id pairs.
/// Supported patterns (case-insensitive substring match on filename):
/// - friends_and_followers / friends / followers / following
/// - pages / subscriptions
///
/// HTML exports are also handled best-effort via regex-free parsing
/// (looks for href="https://www.facebook.com/<id>" patterns).
pub fn import_backup_zip(zip_path: &Path) -> Result<(Vec<Follow>, ImportReport)> {
    let file = File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;

    let mut follows = Vec::new();
    let mut report = ImportReport::default();

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name().to_lowercase();
        report.files_scanned += 1;

        if name.ends_with(".json") && is_follow_file(&name) {
            let mut content = String::new();
            entry.read_to_string(&mut content)?;
            let parsed = parse_follow_json(&content);
            report.follows_found += parsed.len();
            follows.extend(parsed);
        } else if name.ends_with(".html") && is_follow_file(&name) {
            let mut content = String::new();
            entry.read_to_string(&mut content)?;
            let parsed = parse_follow_html(&content);
            report.follows_found += parsed.len();
            follows.extend(parsed);
        }
    }

    if follows.is_empty() {
        report.notes.push(
            "No follows found. Make sure the zip is a Facebook 'Download your information' export with JSON format, and that it includes friends/followers data.".to_string(),
        );
    } else {
        report.notes.push(format!(
            "Scanned {} files, found {} follow entries.",
            report.files_scanned, report.follows_found
        ));
    }

    // Deduplicate by id
    follows.sort_by(|a, b| a.id.cmp(&b.id));
    follows.dedup_by(|a, b| a.id == b.id);

    Ok((follows, report))
}

fn is_follow_file(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("friend")
        || n.contains("follow")
        || n.contains("following")
        || n.contains("follower")
        || n.contains("subscription")
        || n.contains("pages")
}

#[derive(Debug, Deserialize)]
struct FbJsonRoot {
    #[serde(default)]
    friends: Option<Vec<FbEntry>>,
    #[serde(default)]
    followers: Option<Vec<FbEntry>>,
    #[serde(default)]
    following: Option<Vec<FbEntry>>,
    #[serde(default)]
    pages: Option<Vec<FbEntry>>,
    #[serde(default)]
    subscriptions: Option<Vec<FbEntry>>,
    // Some exports are a bare array
    #[serde(flatten)]
    extra: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct FbEntry {
    name: Option<String>,
    id: Option<serde_json::Value>,
    #[serde(default)]
    href: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    profile: Option<String>,
}

fn parse_follow_json(content: &str) -> Vec<Follow> {
    // Try structured root first
    if let Ok(root) = serde_json::from_str::<FbJsonRoot>(content) {
        let mut out = Vec::new();
        for list in [
            root.friends,
            root.followers,
            root.following,
            root.pages,
            root.subscriptions,
        ]
        .into_iter()
        .flatten()
        .into_iter()
        .flatten()
        {
            if let Some(f) = entry_to_follow(list) {
                out.push(f);
            }
        }
        if !out.is_empty() {
            return out;
        }
    }

    // Try bare array
    if let Ok(arr) = serde_json::from_str::<Vec<FbEntry>>(content) {
        return arr.into_iter().filter_map(entry_to_follow).collect();
    }

    // Fallback: generic walk for objects with name+id
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(content) {
        let mut out = Vec::new();
        walk_value(&val, &mut out);
        return out;
    }

    Vec::new()
}

fn entry_to_follow(e: FbEntry) -> Option<Follow> {
    let name = e.name?;
    let id = match e.id {
        Some(serde_json::Value::String(s)) => s,
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => {
            // Try href/url/profile
            let url = e.href.or(e.url).or(e.profile)?;
            extract_id_from_url(&url)?
        }
    };
    if id.is_empty() || name.is_empty() {
        return None;
    }
    Some(Follow {
        id,
        name,
        profile_url: None,
        source: FollowSource::BackupImport,
    })
}

fn walk_value(v: &serde_json::Value, out: &mut Vec<Follow>) {
    match v {
        serde_json::Value::Object(map) => {
            let name = map
                .get("name")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            let id = map.get("id").and_then(|x| match x {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Number(n) => Some(n.to_string()),
                _ => None,
            });
            if let (Some(name), Some(id)) = (name, id) {
                if !id.is_empty() && !name.is_empty() {
                    out.push(Follow {
                        id,
                        name,
                        profile_url: None,
                        source: FollowSource::BackupImport,
                    });
                }
            }
            for child in map.values() {
                walk_value(child, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for child in arr {
                walk_value(child, out);
            }
        }
        _ => {}
    }
}

fn parse_follow_html(content: &str) -> Vec<Follow> {
    // Best-effort: find facebook.com/<id> links with nearby text.
    // We keep it dependency-free (no regex crate) for Android size.
    let mut out = Vec::new();
    let lower = content.to_lowercase();
    let needle = "facebook.com/";
    let mut start = 0;
    while let Some(pos) = lower[start..].find(needle) {
        let abs = start + pos + needle.len();
        // Extract id: alphanumeric + dots, up to quote/space/slash
        let rest = &content[abs..];
        let mut id_end = 0;
        for (i, c) in rest.char_indices() {
            if c.is_alphanumeric() || c == '.' || c == '_' || c == '-' {
                id_end = i + c.len_utf8();
            } else {
                break;
            }
        }
        if id_end > 0 {
            let id = &rest[..id_end];
            if id.len() >= 3
                && !id.eq_ignore_ascii_case("profile")
                && !id.eq_ignore_ascii_case("pages")
            {
                // Name is unknown from href alone; use id as name placeholder.
                // User can rename manually. Avoid duplicates later.
                out.push(Follow {
                    id: id.to_string(),
                    name: id.to_string(),
                    profile_url: Some(format!("https://www.facebook.com/{id}")),
                    source: FollowSource::BackupImport,
                });
            }
        }
        start = abs + 1;
        if start >= content.len() {
            break;
        }
    }
    out
}

fn extract_id_from_url(url: &str) -> Option<String> {
    let parts: Vec<&str> = url.trim_end_matches('/').split('/').collect();
    parts
        .last()
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_array() {
        let json = r#"[{"name":"Alice","id":"123"},{"name":"Bob","id":456}]"#;
        let out = parse_follow_json(json);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn parses_friends_root() {
        let json = r#"{"friends":[{"name":"Alice","id":"123"}]}"#;
        let out = parse_follow_json(json);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, "Alice");
    }
}
