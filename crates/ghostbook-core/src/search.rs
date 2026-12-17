use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;

use crate::follows::Follow;
use crate::models::Post;

pub fn search_posts(posts: &[Post], query: &str) -> Vec<Post> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return posts.to_vec();
    }
    let matcher = SkimMatcherV2::default();
    let mut scored: Vec<(i64, Post)> = posts
        .iter()
        .filter_map(|p| {
            let hay = format!("{} {}", p.author.name, p.message).to_lowercase();
            matcher.fuzzy_match(&hay, &q).map(|s| (s, p.clone()))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, p)| p).collect()
}

pub fn search_follows(follows: &[Follow], query: &str) -> Vec<Follow> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return follows.to_vec();
    }
    let matcher = SkimMatcherV2::default();
    let mut scored: Vec<(i64, Follow)> = follows
        .iter()
        .filter_map(|f| {
            let hay = format!("{} {}", f.name, f.id).to_lowercase();
            matcher.fuzzy_match(&hay, &q).map(|s| (s, f.clone()))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, f)| f).collect()
}
