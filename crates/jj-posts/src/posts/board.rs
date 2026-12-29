//! The Posts state as the monitor reports it: sites, library and check progress. Every front end keeps
//! one and feeds it the events, so they all read them the same way.

use super::{Post, PostsConfig, PostsEvent, SiteId};
use std::collections::{HashMap, HashSet};

/// Identifies an account: its site and name.
pub type AccountKey = (SiteId, String);

#[derive(Debug, Default)]
pub struct PostsBoard {
    /// The sites and accounts, without switched-off sites.
    pub cfg: PostsConfig,
    /// The library, without the posts of switched-off sites.
    pub posts: Vec<Post>,
    /// Sites switched off and kept out of the lists above.
    hidden: HashSet<SiteId>,
    /// Sites whose check is running.
    pub checking: HashSet<SiteId>,
    pub checking_accounts: HashSet<AccountKey>,
    /// The group that has the website's turn, for each account whose check is waiting for it.
    pub waiting: HashMap<AccountKey, String>,
    /// Unix time of each active site's next check.
    pub next_checks: HashMap<SiteId, u64>,
    pub errors: HashMap<AccountKey, String>,
}

impl PostsBoard {
    /// Takes in what `ev` changes. `Notice` and `SiteAdded` are for the front end itself and are ignored.
    pub fn apply(&mut self, ev: PostsEvent) {
        match ev {
            PostsEvent::Config(mut cfg) => {
                self.hidden = cfg.sites.iter().filter(|s| s.is_disabled()).map(|s| s.id).collect();
                cfg.sites.retain(|s| !s.is_disabled());
                let hidden = &self.hidden;
                self.posts.retain(|p| !hidden.contains(&p.site_id));
                self.cfg = cfg;
            }
            PostsEvent::Library(posts) => self.posts = posts.into_iter().filter(|p| !self.hidden.contains(&p.site_id)).collect(),
            PostsEvent::Changed(changed) => {
                for post in changed.into_iter().filter(|p| !self.hidden.contains(&p.site_id)) {
                    match self.posts.iter_mut().find(|p| p.id == post.id) {
                        Some(slot) => *slot = post,
                        None => self.posts.push(post),
                    }
                }
            }
            PostsEvent::Removed(ids) => self.posts.retain(|p| !ids.contains(&p.id)),
            PostsEvent::Status(st) => {
                self.checking = st.checking.into_iter().collect();
                self.checking_accounts = st.checking_accounts.into_iter().collect();
                self.waiting = st.waiting.into_iter().map(|(sid, name, holder)| ((sid, name), holder)).collect();
                self.next_checks = st.next_checks.into_iter().collect();
                self.errors = st.errors.into_iter().filter(|e| !self.hidden.contains(&e.site_id)).map(|e| ((e.site_id, e.name), e.message)).collect();
            }
            PostsEvent::Notice(_) | PostsEvent::SiteAdded { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_and_removed_posts_update_the_library() {
        let mut board = PostsBoard::default();
        let a = Post { id: "a".into(), ..Default::default() };
        board.apply(PostsEvent::Library(vec![a.clone()]));
        board.apply(PostsEvent::Changed(vec![Post { starred: true, ..a }, Post { id: "b".into(), ..Default::default() }]));
        assert_eq!(board.posts.len(), 2);
        assert!(board.posts[0].starred);
        board.apply(PostsEvent::Removed(vec!["a".into()]));
        assert_eq!(board.posts.len(), 1);
    }
}
