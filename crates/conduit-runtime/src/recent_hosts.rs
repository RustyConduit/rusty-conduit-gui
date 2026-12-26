//! `conduit-runtime` — the hosts a Proxy handled recently: refused by its blocklists, or routed.
//!
//! This is browsing data: it stays in memory and is never logged or written to disk.

use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use rusty_conduit_engine::filter::AccessDenied;
use rusty_conduit_engine::router::{ResolvedTarget, RouteDecision, RouteRequest};
use rusty_conduit_engine::routing::{PinnedRouting, RouteResolver, RoutingState};
use serde::Serialize;

/// Most hosts remembered per Proxy and kind.
const CAPACITY: usize = 100;

/// One host, with what happened to it last time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecentHost<D> {
    pub host: String,
    #[serde(flatten)]
    pub detail: D,
    /// How often it was seen since it entered this list.
    pub count: u64,
    /// Unix time in milliseconds.
    pub last_seen: u64,
}

/// Why a host was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockedBy {
    /// Ids of the lists that block the host.
    pub lists: Vec<String>,
}

/// Where a host was sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoutedTo {
    /// The label of the rule that matched. `None` = the default.
    pub rule: Option<String>,
    /// The chosen targets in failover order.
    pub targets: Vec<String>,
}

pub type BlockedHost = RecentHost<BlockedBy>;
pub type RoutedHost = RecentHost<RoutedTo>;

/// The 100 most recent hosts of one Proxy, newest first. Clones share the same hosts.
#[derive(Debug)]
pub struct RecentHosts<D> {
    hosts: Arc<Mutex<VecDeque<RecentHost<D>>>>,
}

pub type BlockedHosts = RecentHosts<BlockedBy>;
pub type RoutedHosts = RecentHosts<RoutedTo>;

impl<D> Clone for RecentHosts<D> {
    fn clone(&self) -> Self {
        Self { hosts: Arc::clone(&self.hosts) }
    }
}

impl<D> Default for RecentHosts<D> {
    fn default() -> Self {
        Self { hosts: Arc::default() }
    }
}

impl<D: Clone> RecentHosts<D> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Count one request. Runs on the request path, so it only touches memory.
    pub fn record(&self, host: &str, detail: D) {
        // One entry per name, however the client wrote it.
        let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
        let last_seen = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX));
        let mut hosts = self.hosts();
        let known = hosts.iter().position(|entry| entry.host == host);
        let count = known.and_then(|index| hosts.remove(index)).map_or(0, |entry| entry.count);
        hosts.push_front(RecentHost { host, detail, count: count + 1, last_seen });
        hosts.truncate(CAPACITY);
    }

    /// Newest first.
    pub fn list(&self) -> Vec<RecentHost<D>> {
        self.hosts().iter().cloned().collect()
    }

    pub fn clear(&self) {
        self.hosts().clear();
    }

    fn hosts(&self) -> MutexGuard<'_, VecDeque<RecentHost<D>>> {
        self.hosts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Routes exactly like `inner` and remembers where each host went, as soon as it is decided.
/// Refused hosts are not routed, so they are left out.
#[derive(Debug)]
pub struct ObservedRouting<R> {
    inner: R,
    hosts: RoutedHosts,
}

impl<R: RouteResolver> ObservedRouting<R> {
    pub fn new(inner: R, hosts: RoutedHosts) -> Self {
        Self { inner, hosts }
    }

    fn note(&self, req: &RouteRequest<'_>, decision: &Result<RouteDecision, AccessDenied>) {
        if let Ok(decision) = decision {
            // A target whose bypass list holds the host goes out directly.
            let sent_to = |target: &ResolvedTarget| match target.bypassed {
                true => target.profile.clone(),
                false => target.name.clone(),
            };
            let targets = decision.targets.iter().map(sent_to).collect();
            self.hosts.record(req.host, RoutedTo { rule: decision.rule.clone(), targets });
        }
    }
}

impl<R: RouteResolver> RouteResolver for ObservedRouting<R> {
    fn resolve(&self, req: &RouteRequest<'_>) -> Result<RouteDecision, AccessDenied> {
        let decision = self.inner.resolve(req);
        self.note(req, &decision);
        decision
    }

    fn state(&self) -> Arc<RoutingState> {
        self.inner.state()
    }

    fn pin(&self) -> PinnedRouting {
        let pinned = ObservedRouting::new(self.inner.pin(), self.hosts.clone());
        PinnedRouting::Custom(Arc::new(pinned))
    }

    fn resolve_with_ips(
        &self,
        req: &RouteRequest<'_>,
        ips: &[IpAddr],
    ) -> Option<Result<RouteDecision, AccessDenied>> {
        let decision = self.inner.resolve_with_ips(req, ips)?;
        self.note(req, &decision);
        Some(decision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by(lists: &[&str]) -> BlockedBy {
        BlockedBy { lists: lists.iter().map(|list| list.to_string()).collect() }
    }

    fn names(hosts: &BlockedHosts) -> Vec<String> {
        hosts.list().into_iter().map(|entry| entry.host).collect()
    }

    #[test]
    fn a_repeat_counts_and_moves_to_the_front() {
        let hosts = BlockedHosts::new();
        hosts.record("ads.example", by(&["a"]));
        hosts.record("tracker.example", by(&["a"]));
        assert_eq!(names(&hosts), ["tracker.example", "ads.example"]);

        hosts.record("ADS.example.", by(&["a", "b"]));
        assert_eq!(names(&hosts), ["ads.example", "tracker.example"]);
        let entry = &hosts.list()[0];
        assert_eq!((entry.count, entry.detail.lists.join(",")), (2, "a,b".to_string()));
        assert!(entry.last_seen > 0);
        assert_eq!(hosts.list()[1].count, 1);
    }

    #[test]
    fn the_oldest_host_is_dropped_when_full() {
        let hosts = BlockedHosts::new();
        for i in 0..=CAPACITY {
            hosts.record(&format!("host{i}.example"), by(&["a"]));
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
        hosts.record("ads.example", by(&["a"]));
        assert_eq!(clone.list().len(), 1);
        clone.clear();
        assert!(hosts.list().is_empty());
    }
}
