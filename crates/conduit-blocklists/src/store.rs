//! `conduit-blocklists` — the lists on disk and in the shared table.
//!
//! The folder holds `<id>.txt` (a list as downloaded, uncompressed) and `state.json`. A list's
//! text is written before its state, so an etag never describes a text that is not there.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use conduit_core::{block_list_ids, BLOCK_LISTS};
use rusty_conduit_engine::blocklist::{Blocklists, ParsedList};
use serde::{Deserialize, Serialize};
use tokio::sync::{watch, Semaphore};
use tokio::task::{spawn_blocking, JoinSet};

use crate::fetch::{Fetch, MAX_LIST_SIZE};

/// A list is checked again this long after its last successful check.
pub const REFRESH_AFTER: Duration = Duration::from_secs(24 * 60 * 60);
/// A list is checked again this long after a failed check.
pub const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

const MAX_DOWNLOADS: usize = 3;
/// Lists with fewer names than this may change size freely.
const SIZE_GUARD_FROM: usize = 1000;
const STATE_FILE: &str = "state.json";

/// What the UI shows about one list.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct BlockListStatus {
    pub id: String,
    pub in_use: bool,
    pub downloading: bool,
    /// Blocked names loaded now.
    pub names: usize,
    /// When the stored copy was downloaded, in Unix seconds.
    pub updated_at: Option<u64>,
    /// The last successful check, in Unix seconds.
    pub checked_at: Option<u64>,
    /// The last problem, cleared by a success.
    pub error: Option<String>,
}

/// One list's entry in `state.json`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct SavedState {
    etag: Option<String>,
    checked_at: u64,
    updated_at: u64,
}

/// What the store knows about one list.
#[derive(Clone, Default)]
struct Entry {
    in_use: bool,
    downloading: bool,
    /// The table holds the stored copy.
    loaded: bool,
    saved: Option<SavedState>,
    error: Option<String>,
    failed_at: Option<u64>,
}

impl Entry {
    fn is_due(&self, now: u64) -> bool {
        // A time in the future means that the clock was changed, so it proves nothing.
        let within = |since: u64, limit: Duration| since <= now && now - since < limit.as_secs();
        if self.failed_at.is_some_and(|at| within(at, RETRY_AFTER)) {
            return false;
        }
        let checked_at = self.saved.as_ref().map(|saved| saved.checked_at);
        !self.loaded || !checked_at.is_some_and(|at| within(at, REFRESH_AFTER))
    }
}

/// A successful check of one list.
enum Checked {
    NotModified { etag: Option<String> },
    /// The new text is already on disk.
    New { etag: Option<String>, parsed: ParsedList },
}

/// Keeps the subscribed lists on disk, up to date, and in one table shared by all Proxies.
pub struct BlocklistStore {
    dir: PathBuf,
    fetch: Arc<dyn Fetch>,
    lists: Arc<Blocklists>,
    /// One entry per catalogue list, in catalogue order: the same index as in `lists`.
    entries: Mutex<Vec<Entry>>,
    changes: watch::Sender<u64>,
    syncing: tokio::sync::Mutex<()>,
}

impl BlocklistStore {
    /// Open the store in `dir`. Only reads `state.json`; the lists are loaded by [`Self::sync`].
    /// The folder is created by the first write, so an app that uses no list leaves no trace.
    pub fn open(dir: PathBuf, fetch: Arc<dyn Fetch>) -> Arc<Self> {
        let mut state = read_state(&dir);
        let entries = BLOCK_LISTS
            .iter()
            .map(|list| Entry { saved: state.remove(list.id), ..Entry::default() })
            .collect();
        let lists = Blocklists::new(block_list_ids()).expect("the catalogue ids are valid names");
        Arc::new(Self {
            dir,
            fetch,
            lists: Arc::new(lists),
            entries: Mutex::new(entries),
            changes: watch::Sender::new(0),
            syncing: tokio::sync::Mutex::new(()),
        })
    }

    /// The table every Proxy shares.
    pub fn lists(&self) -> &Arc<Blocklists> {
        &self.lists
    }

    /// Every catalogue list, in catalogue order.
    pub fn status(&self) -> Vec<BlockListStatus> {
        let entries = self.entries();
        BLOCK_LISTS
            .iter()
            .zip(entries.iter())
            .enumerate()
            .map(|(index, (list, entry))| BlockListStatus {
                id: list.id.to_string(),
                in_use: entry.in_use,
                downloading: entry.downloading,
                names: self.lists.stats(index).blocked,
                updated_at: entry.saved.as_ref().map(|saved| saved.updated_at),
                checked_at: entry.saved.as_ref().map(|saved| saved.checked_at),
                error: entry.error.clone(),
            })
            .collect()
    }

    /// A counter that goes up on every status change.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    /// Make exactly `wanted` available: load the stored copies, download lists that are missing
    /// or due, and empty and delete the lists that are no longer wanted. Unknown ids are ignored.
    ///
    /// `force` checks every wanted list now and accepts any size change. Calls never overlap.
    pub async fn sync(&self, wanted: BTreeSet<String>, force: bool) {
        let _syncing = self.syncing.lock().await;
        self.load_stored(&wanted).await;
        self.download(force).await;
    }

    fn entries(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changed(&self) {
        self.changes.send_modify(|count| *count += 1);
    }

    /// Bring the table and the folder in line with `wanted`, without the network.
    async fn load_stored(&self, wanted: &BTreeSet<String>) {
        let mut load = Vec::new();
        let mut drop = Vec::new();
        {
            let mut entries = self.entries();
            for (index, (list, entry)) in BLOCK_LISTS.iter().zip(entries.iter_mut()).enumerate() {
                if wanted.contains(list.id) {
                    entry.in_use = true;
                    if !entry.loaded {
                        load.push(index);
                    }
                } else {
                    drop.push((index, entry.loaded));
                    *entry = Entry::default();
                }
            }
        }

        let (dir, lists) = (self.dir.clone(), Arc::clone(&self.lists));
        let state = self.saved_state();
        let loaded = spawn_blocking(move || {
            let mut changes = Vec::new();
            for (index, was_loaded) in drop {
                let _ = fs::remove_file(list_file(&dir, index));
                if was_loaded {
                    changes.push((index, None));
                }
            }
            if read_state(&dir) != state {
                // Worst case, an old entry stays: its text is gone, so it is downloaded again.
                let _ = write_state(&dir, &state);
            }
            let mut loaded = Vec::new();
            for index in load {
                if let Some(parsed) = read_list(&dir, index, &lists) {
                    changes.push((index, Some(parsed)));
                    loaded.push(index);
                }
            }
            if !changes.is_empty() {
                lists.update(changes);
            }
            loaded
        })
        .await
        .unwrap_or_default();

        {
            let mut entries = self.entries();
            for index in loaded {
                entries[index].loaded = true;
            }
            // Without its text, a saved state says nothing about what is in use.
            for entry in entries.iter_mut().filter(|entry| !entry.loaded) {
                entry.saved = None;
            }
        }
        self.changed();
    }

    /// Check the lists that are due, or all in use with `force`, and apply what they returned.
    async fn download(&self, force: bool) {
        let now = unix_now();
        let mut due = Vec::new();
        for (index, entry) in self.entries().iter_mut().enumerate() {
            if entry.in_use && (force || entry.is_due(now)) {
                entry.downloading = true;
                due.push((index, entry.saved.as_ref().and_then(|saved| saved.etag.clone())));
            }
        }
        if due.is_empty() {
            return;
        }
        let _downloading = Downloading(self);
        self.changed();

        let slots = Arc::new(Semaphore::new(MAX_DOWNLOADS));
        let mut checks = JoinSet::new();
        for (index, etag) in due {
            let slots = Arc::clone(&slots);
            let fetch = Arc::clone(&self.fetch);
            let lists = Arc::clone(&self.lists);
            let dir = self.dir.clone();
            checks.spawn(async move {
                let _slot = slots.acquire().await;
                (index, check(&*fetch, lists, dir, index, etag, force).await)
            });
        }
        let mut results = Vec::new();
        while let Some(result) = checks.join_next().await {
            // A check only fails to join if it panicked; its list is then tried again next time.
            results.extend(result.ok());
        }

        let now = unix_now();
        let mut changes = Vec::new();
        {
            let mut entries = self.entries();
            for (index, result) in results {
                let entry = &mut entries[index];
                match result {
                    Ok(checked) => {
                        entry.error = None;
                        entry.failed_at = None;
                        match checked {
                            Checked::NotModified { etag } => {
                                if let Some(saved) = &mut entry.saved {
                                    saved.checked_at = now;
                                    saved.etag = etag.or(saved.etag.take());
                                }
                            }
                            Checked::New { etag, parsed } => {
                                entry.loaded = true;
                                entry.saved =
                                    Some(SavedState { etag, checked_at: now, updated_at: now });
                                changes.push((index, Some(parsed)));
                            }
                        }
                    }
                    Err(problem) => {
                        entry.failed_at = Some(now);
                        entry.error = Some(with_kept_copy(&problem, entry));
                    }
                }
            }
        }
        let (dir, lists) = (self.dir.clone(), Arc::clone(&self.lists));
        let state = self.saved_state();
        let _ = spawn_blocking(move || {
            if !changes.is_empty() {
                lists.update(changes);
            }
            // Worst case, the old state stays and the lists are checked again after a restart.
            let _ = write_state(&dir, &state);
        })
        .await;
    }

    /// The content of `state.json` for what the store knows now.
    fn saved_state(&self) -> BTreeMap<String, SavedState> {
        BLOCK_LISTS
            .iter()
            .zip(self.entries().iter())
            .filter_map(|(list, entry)| Some((list.id.to_string(), entry.saved.clone()?)))
            .collect()
    }
}

/// Clears every `downloading` flag when a download ends, even if its future is dropped.
struct Downloading<'a>(&'a BlocklistStore);

impl Drop for Downloading<'_> {
    fn drop(&mut self) {
        for entry in self.0.entries().iter_mut() {
            entry.downloading = false;
        }
        self.0.changed();
    }
}

/// Download one list, check it, and store its text.
async fn check(
    fetch: &dyn Fetch,
    lists: Arc<Blocklists>,
    dir: PathBuf,
    index: usize,
    etag: Option<String>,
    force: bool,
) -> Result<Checked, String> {
    let download = fetch.fetch(BLOCK_LISTS[index].path, etag.as_deref()).await?;
    if download.not_modified {
        return Ok(Checked::NotModified { etag: download.etag });
    }
    spawn_blocking(move || {
        let parsed = lists.parse(&download.text);
        let (new, current) = (parsed.stats().blocked, lists.stats(index).blocked);
        if new == 0 {
            return Err("The downloaded list has no usable names".to_string());
        }
        if !force && current >= SIZE_GUARD_FROM && (new * 2 < current || new > current * 3) {
            let change = if new < current { "smaller" } else { "larger" };
            return Err(format!(
                "The new list is much {change} than expected ({new} names instead of {current})"
            ));
        }
        atomic_write(&list_file(&dir, index), download.text.as_bytes())
            .map_err(|_| "The list could not be saved to disk".to_string())?;
        Ok(Checked::New { etag: download.etag, parsed })
    })
    .await
    .unwrap_or_else(|_| Err("The downloaded list could not be read".to_string()))
}

/// `problem` as a sentence, followed by what still protects the user.
fn with_kept_copy(problem: &str, entry: &Entry) -> String {
    match &entry.saved {
        _ if !entry.loaded => format!("{problem}."),
        Some(saved) => format!("{problem}. Keeping the copy from {}.", day_month(saved.updated_at)),
        None => format!("{problem}. Keeping the current copy."),
    }
}

/// The UTC day and month of a Unix time, such as `24 Dec`.
fn day_month(unix: u64) -> String {
    const MONTHS: [&str; 12] =
        ["Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec", "Jan", "Feb"];
    // Days since 1 March 2000, in years that start in March so a leap day comes last.
    // 11_017 days lie between 1 January 1970 and that day; 146_097 are one 400-year cycle.
    let days = (unix / 86_400 + 146_097 - 11_017) % 146_097;
    let century = (days / 36_524).min(3);
    let days = days - century * 36_524;
    let days = days % 1_461;
    let year = (days / 365).min(3);
    let day_of_year = days - year * 365;
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    format!("{day} {}", MONTHS[month as usize])
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn list_file(dir: &Path, index: usize) -> PathBuf {
    dir.join(format!("{}.txt", BLOCK_LISTS[index].id))
}

/// The stored copy of a list, or `None` when there is no usable one.
fn read_list(dir: &Path, index: usize, lists: &Blocklists) -> Option<ParsedList> {
    let path = list_file(dir, index);
    if fs::metadata(&path).ok()?.len() > MAX_LIST_SIZE as u64 {
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    let parsed = lists.parse(&String::from_utf8_lossy(&bytes));
    (parsed.stats().blocked > 0).then_some(parsed)
}

/// `state.json`, or nothing when it is missing or damaged.
fn read_state(dir: &Path) -> BTreeMap<String, SavedState> {
    fs::read(dir.join(STATE_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_state(dir: &Path, state: &BTreeMap<String, SavedState>) -> std::io::Result<()> {
    atomic_write(&dir.join(STATE_FILE), &serde_json::to_vec_pretty(state)?)
}

/// Write `bytes` to `path` through a temp file in the same folder. Only one [`BlocklistStore::sync`]
/// runs at a time, so a fixed temp name is safe and a leftover one is simply overwritten.
fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else {
        return Err(ErrorKind::InvalidInput.into());
    };
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".{name}.tmp"));
    let written = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::Download;
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const PRO: &str = "hagezi-pro";
    const SOCIAL: &str = "hagezi-social";

    /// A folder that is deleted at the end of the test.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "conduit-blocklists-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            Self(std::env::temp_dir().join(name))
        }

        fn list(&self, id: &str) -> PathBuf {
            self.0.join(format!("{id}.txt"))
        }

        /// Change the times in `state.json` by `change`.
        fn edit_state(&self, id: &str, change: impl Fn(&mut SavedState)) {
            let mut state = read_state(&self.0);
            change(state.get_mut(id).unwrap());
            write_state(&self.0, &state).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Returns the queued answers in order and records every call.
    #[derive(Default)]
    struct FakeFetch {
        answers: Mutex<VecDeque<Result<Download, String>>>,
        calls: Mutex<Vec<(String, Option<String>)>>,
        running: AtomicUsize,
        most_running: AtomicUsize,
    }

    impl FakeFetch {
        fn answer(&self, answer: Result<Download, String>) {
            self.answers.lock().unwrap().push_back(answer);
        }

        fn calls(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }

    impl Fetch for FakeFetch {
        fn fetch<'a>(
            &'a self,
            path: &'a str,
            etag: Option<&'a str>,
        ) -> Pin<Box<dyn Future<Output = Result<Download, String>> + Send + 'a>> {
            Box::pin(async move {
                let running = self.running.fetch_add(1, Ordering::SeqCst) + 1;
                self.most_running.fetch_max(running, Ordering::SeqCst);
                self.calls.lock().unwrap().push((path.into(), etag.map(str::to_string)));
                tokio::time::sleep(Duration::from_millis(20)).await;
                self.running.fetch_sub(1, Ordering::SeqCst);
                self.answers.lock().unwrap().pop_front().expect("an unexpected download")
            })
        }
    }

    fn text(text: &str) -> Result<Download, String> {
        Ok(Download { not_modified: false, etag: Some("\"v1\"".into()), text: text.into() })
    }

    fn names(count: usize) -> Result<Download, String> {
        text(&(0..count).map(|i| format!("host{i}.example\n")).collect::<String>())
    }

    fn unreachable() -> Result<Download, String> {
        Err("Could not reach GitHub".into())
    }

    fn ids(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    fn open(dir: &TempDir) -> (Arc<BlocklistStore>, Arc<FakeFetch>) {
        let fetch = Arc::new(FakeFetch::default());
        (BlocklistStore::open(dir.0.clone(), fetch.clone()), fetch)
    }

    fn status(store: &BlocklistStore, id: &str) -> BlockListStatus {
        store.status().into_iter().find(|status| status.id == id).unwrap()
    }

    #[tokio::test]
    async fn first_download() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        let changes = store.subscribe();
        assert_eq!(store.status().len(), BLOCK_LISTS.len());
        assert!(store.status().iter().all(|status| !status.in_use && status.names == 0));

        fetch.answer(text("ads.example\ntracker.example\n"));
        store.sync(ids(&[PRO, "not-in-the-catalogue"]), false).await;

        let path = "hagezi/dns-blocklists/main/wildcard/pro-onlydomains.txt";
        assert_eq!(*fetch.calls.lock().unwrap(), [(path.to_string(), None)]);
        let status = status(&store, PRO);
        assert!(status.in_use && !status.downloading);
        assert_eq!((status.names, status.error), (2, None));
        assert!(status.updated_at.is_some() && status.updated_at == status.checked_at);
        assert!(changes.has_changed().unwrap());
        assert_eq!(fs::read_to_string(dir.list(PRO)).unwrap(), "ads.example\ntracker.example\n");
        assert_eq!(read_state(&dir.0)[PRO].etag.as_deref(), Some("\"v1\""));
        // Only the list and the state are left, no temp file.
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 2);
    }

    #[tokio::test]
    async fn without_a_wanted_list_no_folder_is_created() {
        let dir = TempDir::new();
        let (store, _) = open(&dir);
        store.sync(ids(&[]), false).await;
        store.sync(ids(&[]), true).await;
        assert!(!dir.0.exists());
    }

    #[tokio::test]
    async fn a_restart_loads_the_copy_without_a_download() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        fetch.answer(text("ads.example\n"));
        store.sync(ids(&[PRO]), false).await;

        let (store, fetch) = open(&dir);
        assert_eq!(status(&store, PRO).names, 0);
        store.sync(ids(&[PRO]), false).await;
        assert_eq!((status(&store, PRO).names, fetch.calls()), (1, 0));
    }

    #[tokio::test]
    async fn not_modified_updates_only_checked_at() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        fetch.answer(text("ads.example\n"));
        store.sync(ids(&[PRO]), false).await;
        let day = REFRESH_AFTER.as_secs();
        dir.edit_state(PRO, |saved| {
            saved.checked_at -= day;
            saved.updated_at -= day;
        });
        let before = read_state(&dir.0)[PRO].clone();

        let (store, fetch) = open(&dir);
        fetch.answer(Ok(Download { not_modified: true, etag: None, text: String::new() }));
        store.sync(ids(&[PRO]), false).await;
        assert_eq!(fetch.calls.lock().unwrap()[0].1.as_deref(), Some("\"v1\""));
        let after = read_state(&dir.0)[PRO].clone();
        assert!(after.checked_at >= before.checked_at + day);
        assert_eq!(after, SavedState { checked_at: after.checked_at, ..before });
        assert_eq!(status(&store, PRO).names, 1);
    }

    #[tokio::test]
    async fn a_failure_keeps_the_copy_and_waits_before_a_retry() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        fetch.answer(unreachable());
        store.sync(ids(&[PRO]), false).await;
        let failed = status(&store, PRO);
        assert_eq!(failed.error.as_deref(), Some("Could not reach GitHub."));
        assert_eq!((failed.names, failed.checked_at), (0, None));

        // Not again within the hour, unless forced; a success clears the error.
        store.sync(ids(&[PRO]), false).await;
        assert_eq!(fetch.calls(), 1);
        fetch.answer(text("ads.example\n"));
        store.sync(ids(&[PRO]), true).await;
        assert_eq!(status(&store, PRO).error, None);

        dir.edit_state(PRO, |saved| {
            saved.checked_at = 1_766_620_800; // 25 Dec 2025
            saved.updated_at = 1_766_534_400; // 24 Dec 2025
        });
        let (store, fetch) = open(&dir);
        fetch.answer(unreachable());
        store.sync(ids(&[PRO]), false).await;
        let kept = status(&store, PRO);
        let error = "Could not reach GitHub. Keeping the copy from 24 Dec.";
        assert_eq!(kept.error.as_deref(), Some(error));
        assert_eq!((kept.names, kept.checked_at), (1, Some(1_766_620_800)));
        assert!(dir.list(PRO).exists());
    }

    #[tokio::test]
    async fn a_large_size_change_needs_force() {
        for (new, accepted) in [(499, false), (500, true), (3000, true), (3001, false)] {
            let dir = TempDir::new();
            let (store, fetch) = open(&dir);
            fetch.answer(names(1000));
            store.sync(ids(&[PRO]), false).await;
            dir.edit_state(PRO, |saved| saved.checked_at = 0);

            let (store, fetch) = open(&dir);
            fetch.answer(names(new));
            store.sync(ids(&[PRO]), false).await;
            let after = status(&store, PRO);
            assert_eq!(after.names, if accepted { new } else { 1000 }, "{new}");
            assert_eq!(after.error.is_none(), accepted, "{:?}", after.error);
            let stored = fs::read_to_string(dir.list(PRO)).unwrap().lines().count();
            assert_eq!(stored, after.names);

            fetch.answer(names(new));
            store.sync(ids(&[PRO]), true).await;
            let after = status(&store, PRO);
            assert_eq!((after.names, after.error), (new, None));
        }
    }

    #[tokio::test]
    async fn a_small_list_may_change_size_freely() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        fetch.answer(names(999));
        store.sync(ids(&[PRO]), false).await;
        dir.edit_state(PRO, |saved| saved.checked_at = 0);

        let (store, fetch) = open(&dir);
        fetch.answer(names(1));
        store.sync(ids(&[PRO]), false).await;
        let after = status(&store, PRO);
        assert_eq!((after.names, after.error), (1, None));
    }

    #[tokio::test]
    async fn a_text_without_names_is_always_refused() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        fetch.answer(text("ads.example\n"));
        store.sync(ids(&[PRO]), false).await;
        for empty in ["", "# only a comment\n"] {
            fetch.answer(text(empty));
            store.sync(ids(&[PRO]), true).await;
            let kept = status(&store, PRO);
            assert_eq!(kept.names, 1);
            let error = kept.error.unwrap();
            assert!(error.starts_with("The downloaded list has no usable names. Keeping"));
            assert_eq!(fs::read_to_string(dir.list(PRO)).unwrap(), "ads.example\n");
        }
    }

    #[tokio::test]
    async fn an_unwanted_list_is_emptied_and_deleted() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        fetch.answer(text("ads.example\n"));
        fetch.answer(text("ads.example\n"));
        store.sync(ids(&[PRO, SOCIAL]), false).await;
        assert!(dir.list(PRO).exists() && dir.list(SOCIAL).exists());

        store.sync(ids(&[SOCIAL]), false).await;
        let gone = status(&store, PRO);
        assert_eq!((gone.in_use, gone.names, gone.updated_at), (false, 0, None));
        assert_eq!(status(&store, SOCIAL).names, 1);
        assert!(!dir.list(PRO).exists() && dir.list(SOCIAL).exists());
        assert_eq!(read_state(&dir.0).into_keys().collect::<Vec<_>>(), [SOCIAL]);
        assert_eq!(fetch.calls(), 2);

        // After a restart too, when the list was never loaded.
        let (store, _) = open(&dir);
        store.sync(ids(&[]), false).await;
        assert!(!dir.list(SOCIAL).exists() && read_state(&dir.0).is_empty());
    }

    #[tokio::test]
    async fn concurrent_syncs_do_not_overlap() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        fetch.answer(text("ads.example\n"));
        fetch.answer(text("ads.example\n"));
        let sync = || store.sync(ids(&[PRO]), true);
        tokio::join!(sync(), sync());
        assert_eq!((fetch.calls(), fetch.most_running.load(Ordering::SeqCst)), (2, 1));
    }

    #[tokio::test]
    async fn at_most_three_downloads_run_at_once() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        let wanted: BTreeSet<String> = block_list_ids().into_iter().take(7).collect();
        for _ in &wanted {
            fetch.answer(text("ads.example\n"));
        }
        store.sync(wanted, false).await;
        assert_eq!((fetch.calls(), fetch.most_running.load(Ordering::SeqCst)), (7, 3));
    }

    #[tokio::test]
    async fn a_dropped_sync_leaves_nothing_downloading() {
        let dir = TempDir::new();
        let (store, fetch) = open(&dir);
        let mut changes = store.subscribe();
        let wanted = ids(&[PRO]);
        let started = async {
            // The returned borrow would block the store's next change, so it is dropped here.
            drop(changes.wait_for(|_| status(&store, PRO).downloading).await.unwrap());
        };
        tokio::select! {
            _ = store.sync(wanted.clone(), false) => panic!("finished without an answer"),
            _ = started => {}
        }
        assert!(!status(&store, PRO).downloading);
        fetch.answer(text("ads.example\n"));
        store.sync(wanted, false).await;
        assert_eq!(status(&store, PRO).names, 1);
    }

    #[tokio::test]
    async fn a_corrupt_state_counts_as_empty() {
        let dir = TempDir::new();
        fs::create_dir_all(&dir.0).unwrap();
        fs::write(dir.0.join(STATE_FILE), "{ not json").unwrap();
        fs::write(dir.list(PRO), "ads.example\n").unwrap();
        let (store, fetch) = open(&dir);
        fetch.answer(unreachable());
        store.sync(ids(&[PRO]), false).await;
        // The copy still blocks, but its age is unknown, so it was checked without an etag.
        assert_eq!(fetch.calls.lock().unwrap()[0].1, None);
        let kept = status(&store, PRO);
        assert_eq!((kept.names, kept.updated_at), (1, None));
        let error = "Could not reach GitHub. Keeping the current copy.";
        assert_eq!(kept.error.as_deref(), Some(error));

        fetch.answer(text("ads.example\n"));
        store.sync(ids(&[PRO]), true).await;
        assert_eq!(read_state(&dir.0).len(), 1);
    }

    /// Needs the network: `cargo test -p conduit-blocklists -- --ignored`.
    #[tokio::test]
    #[ignore = "downloads from GitHub"]
    async fn downloads_from_github() {
        let dir = TempDir::new();
        let store = BlocklistStore::open(dir.0.clone(), Arc::new(crate::GithubFetch));
        let wanted = ["hagezi-nosafesearch", "adguard-dns"];
        store.sync(ids(&wanted), false).await;
        for id in wanted {
            let first = status(&store, id);
            println!("{id}: {} names, {:?}", first.names, first.error);
            assert_eq!(first.error, None, "{id}");
            assert!(first.names > 0, "{id}");
            assert!(read_state(&dir.0)[id].etag.is_some(), "{id}");
        }
        // With the etags, GitHub answers that nothing changed.
        store.sync(ids(&wanted), true).await;
        for id in wanted {
            assert_eq!(status(&store, id).error, None, "{id}");
        }
    }

    #[test]
    fn dates_are_day_and_month() {
        for (unix, expected) in [
            (0, "1 Jan"),
            (951_782_400, "29 Feb"),
            (951_868_800, "1 Mar"),
            (1_735_603_200, "31 Dec"),
            (1_766_534_400, "24 Dec"),
            (1_767_225_600, "1 Jan"),
            (1_835_395_200, "29 Feb"),
        ] {
            assert_eq!(day_month(unix), expected, "{unix}");
        }
    }
}
