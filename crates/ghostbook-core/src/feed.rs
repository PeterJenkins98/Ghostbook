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
