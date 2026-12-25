//! `conduit-runtime` — the hosts a Proxy's blocklists refused recently.
//!
//! This is browsing data: it stays in memory and is never logged or written to disk.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

/// Most hosts remembered per Proxy.
const CAPACITY: usize = 100;

/// One host that a Proxy's blocklists refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockedHost {
    pub host: String,
    /// Ids of the lists that blocked it last time.
    pub lists: Vec<String>,
    /// How often it was refused since it entered this list.
    pub count: u64,
    /// Unix time in milliseconds.
    pub last_seen: u64,
}

/// The 100 most recently blocked hosts of one Proxy, newest first. Clones share the same hosts.
#[derive(Clone, Default)]
pub struct BlockedHosts {
    hosts: Arc<Mutex<VecDeque<BlockedHost>>>,
}

impl BlockedHosts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Count one refused request. Runs on the request path, so it only touches memory.
    pub fn record(&self, host: &str, lists: &[&str]) {
        // One entry per name, however the client wrote it.
        let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
        let last_seen = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX));
        let mut hosts = self.hosts();
        let known = hosts.iter().position(|entry| entry.host == host);
        let count = known.and_then(|index| hosts.remove(index)).map_or(0, |entry| entry.count);
        hosts.push_front(BlockedHost {
            host,
            lists: lists.iter().map(|list| list.to_string()).collect(),
            count: count + 1,
            last_seen,
        });
        hosts.truncate(CAPACITY);
    }

    /// Newest first.
    pub fn list(&self) -> Vec<BlockedHost> {
        self.hosts().iter().cloned().collect()
    }

    pub fn clear(&self) {
        self.hosts().clear();
    }

    fn hosts(&self) -> MutexGuard<'_, VecDeque<BlockedHost>> {
        self.hosts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(hosts: &BlockedHosts) -> Vec<String> {
        hosts.list().into_iter().map(|entry| entry.host).collect()
    }

    #[test]
    fn a_repeat_counts_and_moves_to_the_front() {
        let hosts = BlockedHosts::new();
        hosts.record("ads.example", &["a"]);
        hosts.record("tracker.example", &["a"]);
        assert_eq!(names(&hosts), ["tracker.example", "ads.example"]);

        hosts.record("ADS.example.", &["a", "b"]);
        assert_eq!(names(&hosts), ["ads.example", "tracker.example"]);
        let entry = &hosts.list()[0];
        assert_eq!((entry.count, entry.lists.join(",")), (2, "a,b".to_string()));
        assert!(entry.last_seen > 0);
        assert_eq!(hosts.list()[1].count, 1);
    }

    #[test]
    fn the_oldest_host_is_dropped_when_full() {
        let hosts = BlockedHosts::new();
        for i in 0..=CAPACITY {
            hosts.record(&format!("host{i}.example"), &["a"]);
        }
        let names = names(&hosts);
        assert_eq!(names.len(), 100);
        assert_eq!(names[0], "host100.example");
        assert_eq!(names[99], "host1.example");
    }

    #[test]
    fn clear_empties_every_clone() {
        let hosts = BlockedHosts::new();
        let clone = hosts.clone();
        hosts.record("ads.example", &["a"]);
        assert_eq!(clone.list().len(), 1);
        clone.clear();
        assert!(hosts.list().is_empty());
    }
}
