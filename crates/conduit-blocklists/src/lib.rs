//! `conduit-blocklists` — downloads the blocklists of the `conduit-core` catalogue from GitHub,
//! keeps the last good copy of each on disk, and fills one shared
//! [`Blocklists`](rusty_conduit_engine::blocklist::Blocklists) for all Proxies.

mod fetch;
mod store;

pub use fetch::{Download, Fetch, GithubFetch, MAX_LIST_SIZE};
pub use store::{BlockListStatus, BlocklistStore, REFRESH_AFTER, RETRY_AFTER};
