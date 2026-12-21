use crate::models::Post;
use crate::search::search_posts;
use crate::Result;

#[derive(Debug, Clone)]
pub struct FeedPage {
    pub posts: Vec<Post>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
}

pub struct FeedEngine {
    pub posts: Vec<Post>,
}

impl FeedEngine {
    pub fn new(posts: Vec<Post>) -> Self {
        let mut posts = posts;
        posts.sort_by(|a, b| b.created_time.cmp(&a.created_time));
        Self { posts }
    }

    pub fn set_posts(&mut self, posts: Vec<Post>) {
        self.posts = posts;
        self.posts
            .sort_by(|a, b| b.created_time.cmp(&a.created_time));
    }

    pub fn refresh(&mut self) {
        self.posts
            .sort_by(|a, b| b.created_time.cmp(&a.created_time));
    }

    pub fn page(&self, page: usize, page_size: usize) -> FeedPage {
        let total = self.posts.len();
        let start = page * page_size;
        let end = (start + page_size).min(total);
        let posts = if start < total {
            self.posts[start..end].to_vec()
        } else {
            Vec::new()
        };
        FeedPage {
            posts,
            total,
            page,
            page_size,
        }
    }

    pub fn search(&self, query: &str) -> Vec<Post> {
        search_posts(&self.posts, query)
    }

    pub fn filter_by_author(&self, author_id: &str) -> Vec<Post> {
        self.posts
            .iter()
            .filter(|p| p.author.id == author_id)
            .cloned()
            .collect()
    }

    pub fn grouped(&self) -> Vec<(String, Vec<Post>)> {
        use std::collections::BTreeMap;
        let mut map: BTreeMap<String, Vec<Post>> = BTreeMap::new();
        // Preserve chronological order by iterating sorted posts
        for p in &self.posts {
            map.entry(p.day_group()).or_default().push(p.clone());
        }
        // Order groups by most recent first: sort by max created_time in group
        let mut groups: Vec<(String, Vec<Post>)> = map.into_iter().collect();
        groups.sort_by(|a, b| {
            let max_a = a.1.iter().map(|p| p.created_time).max();
            let max_b = b.1.iter().map(|p| p.created_time).max();
            max_b.cmp(&max_a)
        });
        groups
    }
}

pub fn merge_posts(existing: Vec<Post>, incoming: Vec<Post>) -> Result<Vec<Post>> {
    use std::collections::HashMap;
    let mut map: HashMap<String, Post> = HashMap::new();
    for p in existing.into_iter().chain(incoming) {
        map.insert(p.id.clone(), p);
    }
    let mut merged: Vec<Post> = map.into_values().collect();
    merged.sort_by(|a, b| b.created_time.cmp(&a.created_time));
    Ok(merged)
}

/// Monotonic generation for accepting only the most recent feed request.
#[derive(Debug, Default)]
pub struct RequestGate(u64);
impl RequestGate {
    pub fn advance(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(1);
        self.0
    }
    pub fn accepts(&self, request: u64) -> bool {
        request == self.0
    }
}

/// Feed organization only; no network assumptions are made here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedKind {
    Follows,
    Clock,
    Pages,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedPlan {
    pub pages: Vec<crate::follows::Follow>,
    /// Inclusive Unix-second upper bound. None means the live feed.
    pub until: Option<i64>,
}

pub fn plan_feed(
    kind: FeedKind,
    follows: &[crate::follows::Follow],
    people: &[String],
    muted: &std::collections::HashMap<String, i64>,
    now: i64,
    clock_anchor: i64,
) -> FeedPlan {
    let pages = follows
        .iter()
        .filter(|p| kind == FeedKind::Pages || muted.get(&p.id).map_or(true, |until| *until <= now))
        .filter(|p| kind != FeedKind::Pages || people.contains(&p.id))
        .cloned()
        .collect();
    FeedPlan {
        pages,
        until: if kind == FeedKind::Clock {
            Some(clock_anchor.min(now))
        } else {
            None
        },
    }
}

/// Filter to the selected pages and inclusive time window before deduplicating.
pub fn prepare_posts(mut posts: Vec<Post>, plan: &FeedPlan) -> Vec<Post> {
    use std::collections::HashSet;
    let authors: HashSet<_> = plan.pages.iter().map(|p| p.id.as_str()).collect();
    posts.retain(|p| {
        authors.contains(p.author.id.as_str())
            && plan.until.map_or(true, |t| {
                p.created_time
                    <= chrono::DateTime::from_timestamp(t, 0)
                        .unwrap_or(chrono::DateTime::<chrono::Utc>::MIN_UTC)
            })
    });
    posts.sort_by(|a, b| {
        b.created_time
            .cmp(&a.created_time)
            .then_with(|| a.id.cmp(&b.id))
    });
    let mut ids = HashSet::new();
    posts.retain(|p| ids.insert(p.id.clone()));
    posts
}

#[cfg(test)]
mod planning_tests {
    use super::*;
    use crate::follows::{Follow, FollowSource};
    fn page(id: &str) -> Follow {
        Follow {
            id: id.into(),
            name: id.into(),
            profile_url: None,
            source: FollowSource::Manual,
        }
    }
    #[test]
    fn plans_follows_clock_and_pages_and_honors_mutes() {
        let pages = vec![page("a"), page("b"), page("c")];
        let muted = std::collections::HashMap::from([("b".to_owned(), 500)]);
        let people = vec!["b".to_owned(), "c".to_owned()];
        let f = plan_feed(FeedKind::Follows, &pages, &people, &muted, 100, 50);
        assert_eq!(
            f.pages.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["a", "c"]
        );
        assert_eq!(f.until, None);
        let c = plan_feed(FeedKind::Clock, &pages, &people, &muted, 100, 50);
        assert_eq!(c.until, Some(50));
        assert_eq!(c.pages, f.pages);
        let p = plan_feed(FeedKind::Pages, &pages, &people, &muted, 100, 50);
        assert_eq!(p.pages, vec![page("b"), page("c")]);
        assert_eq!(p.until, None);
        assert_eq!(
            plan_feed(FeedKind::Clock, &pages, &[], &muted, 100, 200).until,
            Some(100)
        );
    }
    #[test]
    fn older_feed_responses_are_rejected_even_after_switching_back() {
        let mut gate = RequestGate::default();
        let follows = gate.advance();
        let clock = gate.advance();
        let follows_again = gate.advance();
        assert!(!gate.accepts(follows));
        assert!(!gate.accepts(clock));
        assert!(gate.accepts(follows_again));
    }
    #[test]
    fn trims_at_inclusive_anchor_and_deduplicates_newest_first() {
        let mut p = crate::api::demo_posts()[0].clone();
        p.author.id = "a".into();
        p.id = "older".into();
        p.created_time = chrono::DateTime::from_timestamp(40, 0).unwrap();
        let mut at = p.clone();
        at.id = "at".into();
        at.created_time = chrono::DateTime::from_timestamp(50, 0).unwrap();
        let mut newer = p.clone();
        newer.id = "future".into();
        newer.created_time = chrono::DateTime::from_timestamp(51, 0).unwrap();
        let mut foreign = p.clone();
        foreign.id = "other".into();
        foreign.author.id = "b".into();
        let plan = FeedPlan {
            pages: vec![page("a")],
            until: Some(50),
        };
        let got = prepare_posts(vec![p, at.clone(), newer, at, foreign], &plan);
        assert_eq!(
            got.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["at", "older"]
        );
    }
}

/// Keep refreshed posts out of the visible timeline until the user chooses to
/// jump to them. IDs are remembered for the lifetime of the selected feed.
#[derive(Default)]
pub struct RefreshInbox {
    initialized: bool,
    seen: std::collections::HashSet<String>,
    pending: std::collections::HashMap<String, Post>,
}
impl RefreshInbox {
    pub fn initialized(&self) -> bool {
        self.initialized
    }
    pub fn seed(&mut self, posts: &[Post]) {
        self.initialized = true;
        self.remember(posts);
    }
    pub fn remember(&mut self, posts: &[Post]) {
        for post in posts {
            self.seen.insert(post.id.clone());
            self.pending.remove(&post.id);
        }
    }
    pub fn stage(&mut self, posts: Vec<Post>) {
        for post in posts {
            if self.seen.insert(post.id.clone()) {
                self.pending.insert(post.id.clone(), post);
            } else if let Some(old) = self.pending.get_mut(&post.id) {
                *old = post;
            }
        }
    }
    pub fn count(&self) -> usize {
        self.pending.len()
    }
    pub fn take(&mut self) -> Vec<Post> {
        self.pending.drain().map(|(_, p)| p).collect()
    }
}
#[cfg(test)]
mod refresh_inbox_tests {
    use super::*;
    #[test]
    fn only_unseen_posts_are_queued_once_and_older_loads_are_not_alerted() {
        let p = crate::api::demo_posts()[0].clone();
        let mut n = p.clone();
        n.id = "new".into();
        let mut old = p.clone();
        old.id = "old".into();
        let mut inbox = RefreshInbox::default();
        assert!(!inbox.initialized());
        inbox.seed(std::slice::from_ref(&p));
        inbox.stage(vec![p.clone(), n.clone(), n.clone()]);
        assert_eq!(inbox.count(), 1);
        inbox.remember(std::slice::from_ref(&old));
        inbox.stage(vec![p, n, old]);
        assert_eq!(inbox.count(), 1);
        assert_eq!(inbox.take().len(), 1);
        assert_eq!(inbox.count(), 0);
        let mut more = crate::api::demo_posts()[0].clone();
        more.id = "later".into();
        inbox.stage(vec![more.clone()]);
        assert_eq!(inbox.count(), 1);
        inbox.remember(&[more]);
        assert_eq!(inbox.count(), 0);
    }
}
