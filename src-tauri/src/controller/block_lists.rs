//! Subscribed blocklists: which lists the saved Proxies use, keeping those up to date, and the
//! hosts they blocked.
//!
//! A [`BlocklistStore`] sync is never cancelled, because its file work would go on in the
//! background and could collide with the next one. Each runs in its own task, and callers only
//! wait for that task.

use std::collections::BTreeSet;
use std::future::Future;
use std::time::Duration;

use conduit_blocklists::{BlockListStatus, BlocklistStore};
use conduit_core::{BlockListGroup, ProxyId, BLOCK_LISTS};
use conduit_runtime::{BlockedHost, RoutedHost};
use serde::Serialize;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::{AppController, AppError};

/// How often the store is asked to look for due lists. It decides itself what is due.
const CHECK_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// The longest that autostart waits for the stored lists.
const STORED_LISTS_WAIT: Duration = Duration::from_secs(3);

/// One offered blocklist with its current state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockListView {
    pub title: &'static str,
    pub description: &'static str,
    pub group: BlockListGroup,
    /// Where the list is downloaded from.
    pub url: String,
    pub homepage: &'static str,
    #[serde(flatten)]
    pub status: BlockListStatus,
}

impl AppController {
    pub(crate) fn block_list_store(&self) -> &BlocklistStore {
        &self.inner.block_lists
    }

    /// Every list a saved Proxy uses, whether the Proxy is enabled or not.
    fn wanted_block_lists(&self) -> BTreeSet<String> {
        self.config_snapshot().proxies.into_iter().flat_map(|proxy| proxy.block_lists).collect()
    }

    /// Starts a task that makes exactly the wanted lists available. It runs to its end even if
    /// the handle is dropped. `force` checks every wanted list now.
    fn sync_block_lists(&self, force: bool) -> JoinHandle<()> {
        let controller = self.clone();
        tokio::spawn(async move {
            let _order = controller.inner.block_list_sync.lock().await;
            let wanted = controller.wanted_block_lists();
            controller.inner.block_lists.sync(wanted, force).await;
        })
    }

    /// A task that keeps the lists in line with the saved Proxies: at once, after every config
    /// change that uses or drops a list, and regularly for the daily refresh. It subscribes
    /// immediately, so no change after this call is missed.
    pub fn block_list_updates(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut changes = self.subscribe_changes();
        let controller = self.clone();
        async move {
            let mut checks = tokio::time::interval(CHECK_INTERVAL);
            checks.set_missed_tick_behavior(MissedTickBehavior::Delay);
            let mut synced = BTreeSet::new();
            loop {
                tokio::select! {
                    // The first tick is immediate.
                    _ = checks.tick() => {}
                    changed = changes.changed() => {
                        if changed.is_err() {
                            return;
                        }
                        if controller.wanted_block_lists() == synced {
                            continue;
                        }
                    }
                }
                synced = controller.wanted_block_lists();
                if let Err(error) = controller.sync_block_lists(false).await {
                    eprintln!("blocklist update task failed: {error}");
                }
            }
        }
    }

    /// Resolves when the stored lists are loaded, which comes before any download, or after 3
    /// seconds. Call it before [`Self::block_list_updates`] starts to run.
    pub fn stored_block_lists_loaded(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut changes = self.inner.block_lists.subscribe();
        async move {
            let _ = tokio::time::timeout(STORED_LISTS_WAIT, changes.changed()).await;
        }
    }

    /// Wakes after every change of a list's state.
    pub fn subscribe_block_lists(&self) -> tokio::sync::watch::Receiver<u64> {
        self.inner.block_lists.subscribe()
    }

    /// Every offered list, in display order.
    pub fn list_block_lists(&self) -> Vec<BlockListView> {
        BLOCK_LISTS
            .iter()
            .zip(self.inner.block_lists.status())
            .map(|(list, status)| BlockListView {
                title: list.title,
                description: list.description,
                group: list.group,
                url: format!("https://raw.githubusercontent.com/{}", list.path),
                homepage: list.homepage,
                status,
            })
            .collect()
    }

    /// Update now: checks every list in use and returns when done.
    pub async fn refresh_block_lists(&self) -> Result<Vec<BlockListView>, AppError> {
        self.sync_block_lists(true).await.map_err(|e| AppError::Task(e.to_string()))?;
        Ok(self.list_block_lists())
    }

    /// Hosts a Proxy's lists blocked recently, newest first. They are kept in memory only.
    pub fn get_blocked_hosts(&self, id: ProxyId) -> Result<Vec<BlockedHost>, AppError> {
        Ok(self.proxies().blocked_hosts(id)?)
    }

    pub fn clear_blocked_hosts(&self, id: ProxyId) -> Result<(), AppError> {
        Ok(self.proxies().clear_blocked_hosts(id)?)
    }

    /// Hosts a Proxy routed recently, newest first. They are kept in memory only.
    pub fn get_routed_hosts(&self, id: ProxyId) -> Result<Vec<RoutedHost>, AppError> {
        Ok(self.proxies().routed_hosts(id)?)
    }

    pub fn clear_routed_hosts(&self, id: ProxyId) -> Result<(), AppError> {
        Ok(self.proxies().clear_routed_hosts(id)?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use conduit_core::Proxy;

    use super::super::test_support::*;
    use super::super::ControllerOptions;
    use super::*;

    const PRO: &str = "hagezi-pro";
    const SOCIAL: &str = "hagezi-social";

    fn open(dir: &TempDir) -> (AppController, Arc<FakeFetch>) {
        let fetch = Arc::new(FakeFetch::default());
        let options = ControllerOptions { blocklist_fetch: fetch.clone(), ..test_options() };
        (AppController::open(dir.path(), options).unwrap(), fetch)
    }

    fn proxy(name: &str, lists: &[&str]) -> Proxy {
        let mut proxy = Proxy {
            name: name.into(),
            block_lists: lists.iter().map(|id| id.to_string()).collect(),
            ..Proxy::default()
        };
        proxy.listeners.http_port = 1;
        proxy.listeners.socks_port = 0;
        proxy
    }

    async fn save(c: &AppController, proxy: Proxy) -> Proxy {
        c.upsert_proxy(proxy).await.unwrap().profile
    }

    /// Waits until exactly these lists are in use, loaded, and stored.
    async fn until_stored(c: &AppController, dir: &TempDir, wanted: &[&str]) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let ready = c.list_block_lists().into_iter().all(|list| {
                let wanted = wanted.contains(&list.status.id.as_str());
                let file = dir.path().join("blocklists").join(format!("{}.txt", list.status.id));
                list.status.in_use == wanted
                    && (list.status.names > 0) == wanted
                    && !list.status.downloading
                    && file.exists() == wanted
            });
            if ready {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "wanted {wanted:?}: {:?}",
                c.list_block_lists()
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    #[tokio::test]
    async fn saved_proxies_decide_which_lists_are_stored() {
        let dir = TempDir::new();
        let (c, fetch) = open(&dir);
        tokio::spawn(c.block_list_updates());

        // Saving a Proxy with a list downloads it; one that is off counts too.
        let first = save(&c, Proxy { enabled: false, ..proxy("a", &[PRO]) }).await;
        until_stored(&c, &dir, &[PRO]).await;
        assert_eq!(fetch.paths().len(), 1);

        // A copy uses the same list, so deleting the original keeps it.
        let copy = c.duplicate_proxy(first.id).await.unwrap().profile;
        c.delete_proxy(first.id).await.unwrap();
        let other = save(&c, proxy("b", &[SOCIAL])).await;
        until_stored(&c, &dir, &[PRO, SOCIAL]).await;
        assert_eq!(fetch.paths().len(), 2, "a list in use is not downloaded again");

        // Unticking the list in its last user deletes the file, as does deleting the Proxy.
        save(&c, Proxy { block_lists: Vec::new(), ..copy }).await;
        until_stored(&c, &dir, &[SOCIAL]).await;
        c.delete_proxy(other.id).await.unwrap();
        until_stored(&c, &dir, &[]).await;
    }

    #[tokio::test]
    async fn an_import_downloads_the_lists_it_brings() {
        let (source_dir, dir, files) = (TempDir::new(), TempDir::new(), TempDir::new());
        let backup = files.path().join("backup.json");
        let (source, _) = open(&source_dir);
        save(&source, proxy("a", &[PRO])).await;
        source.export_config(&backup, false, None).unwrap();

        let (c, _) = open(&dir);
        tokio::spawn(c.block_list_updates());
        until_stored(&c, &dir, &[]).await;
        c.import_config(&backup, None, false).unwrap();
        until_stored(&c, &dir, &[PRO]).await;
    }

    #[tokio::test]
    async fn a_restart_loads_the_stored_lists_before_autostart() {
        let dir = TempDir::new();
        let (c, _) = open(&dir);
        save(&c, proxy("a", &[PRO])).await;
        c.refresh_block_lists().await.unwrap();
        drop(c);

        let (c, fetch) = open(&dir);
        let loaded = c.stored_block_lists_loaded();
        assert!(c.list_block_lists().iter().all(|list| list.status.names == 0));
        tokio::spawn(c.block_list_updates());
        let started = tokio::time::Instant::now();
        loaded.await;
        assert!(started.elapsed() < STORED_LISTS_WAIT);
        assert_eq!(c.list_block_lists().iter().filter(|list| list.status.names > 0).count(), 1);
        assert!(fetch.paths().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_for_the_stored_lists_ends_after_three_seconds() {
        let dir = TempDir::new();
        let (c, _) = open(&dir);
        let started = tokio::time::Instant::now();
        // Nothing syncs, so only the time limit can end this.
        c.stored_block_lists_loaded().await;
        assert_eq!(started.elapsed().as_secs(), 3);
    }

    #[tokio::test]
    async fn update_now_checks_every_list_in_use() {
        let dir = TempDir::new();
        let (c, fetch) = open(&dir);
        save(&c, proxy("a", &[PRO])).await;
        for expected in 1..=2 {
            let lists = c.refresh_block_lists().await.unwrap();
            assert_eq!(fetch.paths().len(), expected);
            let pro = lists.iter().find(|list| list.status.id == PRO).unwrap();
            assert_eq!((pro.title, pro.status.names), ("Pro", 1));
            assert_eq!(pro.url, format!("https://raw.githubusercontent.com/{}", fetch.paths()[0]));
        }
    }
}
