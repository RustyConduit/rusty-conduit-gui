# phase-0002 — Download and store lists

- Status: done
- Owner: executor
- Depends on: phase-0001
- Goal: Add the crate `crates/conduit-blocklists`: it downloads catalogue lists from GitHub, keeps the last good copy on disk, and fills one shared `Blocklists`.
- Done when: every command in `## Verify` exits 0.
- Pattern to follow: crates/conduit-core/src/storage.rs:146 (atomic writes) and crates/conduit-core/DOX.md (child doc shape)

## Context
A list is untrusted data and only ever parsed by the engine's `Blocklists::parse`. Downloads go only to `https://raw.githubusercontent.com/` plus a catalogue path, verify TLS with the OS trust store, follow no redirect, and send no cookie and no identifying header (`User-Agent: rusty-conduit-gui`). They connect directly, never through one of the app's own Proxies.
Files live in the folder the caller passes: `<id>.txt` (the downloaded text, uncompressed) and `state.json` (`{ "<id>": { "etag": string|null, "checked_at": unix seconds, "updated_at": unix seconds } }`). They hold no secrets. Every write is atomic: temp file in the same folder, `sync_all`, rename.
Parsing and table building are CPU-bound: run them with `tokio::task::spawn_blocking`.

```rust
pub const REFRESH_AFTER: Duration = 24 h;      // since the last successful check
pub const RETRY_AFTER: Duration = 1 h;         // since a failed check
pub const MAX_LIST_SIZE: usize = 64 MiB;       // after decompression

pub struct Download { pub not_modified: bool, pub etag: Option<String>, pub text: String }
/// Object-safe so tests can replace the network.
pub trait Fetch: Send + Sync {
    fn fetch<'a>(&'a self, path: &'a str, etag: Option<&'a str>)
        -> Pin<Box<dyn Future<Output = Result<Download, String>> + Send + 'a>>;
}
pub struct GithubFetch;                        // the real one

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct BlockListStatus {
    pub id: String,
    pub in_use: bool,
    pub downloading: bool,
    pub names: usize,                          // blocked names loaded now
    pub updated_at: Option<u64>,
    pub checked_at: Option<u64>,
    pub error: Option<String>,                 // last problem, cleared by a success
}

pub struct BlocklistStore { .. }
impl BlocklistStore {
    pub fn open(dir: PathBuf, fetch: Arc<dyn Fetch>) -> Arc<Self>;   // no I/O beyond creating the folder and reading state.json
    pub fn lists(&self) -> &Arc<Blocklists>;
    pub fn status(&self) -> Vec<BlockListStatus>;                    // all 17, catalogue order
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64>;    // bumped on every status change
    /// Make exactly `wanted` available: load cached copies, download missing ones and those due,
    /// empty the table entries and delete the files of lists no longer wanted.
    /// `force` checks every wanted list now and accepts any size change.
    pub async fn sync(&self, wanted: BTreeSet<String>, force: bool);
}
```

`sync` calls never overlap (a `tokio::sync::Mutex`). At most 3 downloads run at once. Load cached copies first with one `Blocklists::update`, so a restart blocks at once and offline; then download; then apply all new texts with one `update`. A text with no usable name is refused always. Without `force`, a text whose name count is under half or over three times the current count is refused when the current count is at least 1000. A refused or failed list keeps its old copy and gets an `error` a user understands, for example `Could not reach GitHub. Keeping the copy from 24 Dec.` without the date part when there is no copy.

HTTP: `hyper` client HTTP/1.1 over `tokio-rustls` with `rustls-platform-verifier` and the `ring` provider, `Accept-Encoding: gzip` decoded with `flate2`, `If-None-Match` when an etag is known, 15 s to connect, 5 min per list.

## Scope
- In: `crates/conduit-blocklists/` (new: `Cargo.toml`, `DOX.md`, `src/lib.rs`, `src/fetch.rs`, `src/store.rs`), `Cargo.toml` (member and workspace dependencies), `Cargo.lock`, root `DOX.md` (one Child DOX Index line)
- Out: every other crate, `src-tauri/`

## Sub-tasks
1. [done] Create the crate with dependencies `conduit-core`, `rusty-conduit-engine`, `serde`, `serde_json`, `tokio`, `hyper`, `hyper-util`, `http-body-util`, `tokio-rustls`, `rustls`, `rustls-platform-verifier`, `flate2` (default, pure-Rust backend), each at the version already in `Cargo.lock` — done when: `cargo check --workspace` exits 0 and `git diff Cargo.lock` adds only the package `conduit-blocklists`.
2. [done] Write `fetch.rs`; split the request over a generic stream from the TLS connect, so tests can serve plain bytes; tests: 200 with gzip, 200 without, 304, 404, a 301 is an error, a body over the limit is an error, a gzip bomb over the limit is an error, the etag header is sent — done when: `cargo test --locked -p conduit-blocklists fetch` exits 0.
3. [done] Write `store.rs` with tests on a fake `Fetch` and temp folders: first download; restart loads the cache without a fetch when not due; 304 updates only `checked_at`; failure keeps the old copy and sets `error`; the size guard with and without `force`; an empty text is refused; an unwanted list is emptied and its file deleted; two concurrent `sync` calls do not overlap; a corrupt `state.json` counts as empty — done when: `cargo test --locked -p conduit-blocklists store` exits 0.
4. [done] Add an `#[ignore]` test that really downloads `hagezi-nosafesearch` and `adguard-dns` with `GithubFetch`; write the crate's `DOX.md` in the shape of the pattern doc and add its line to the root Child DOX Index — done when: `cargo test --locked -p conduit-blocklists -- --ignored` exits 0.

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p conduit-blocklists
cargo test --locked -p conduit-blocklists -- --ignored
python3 scripts/check-pure-rust-crypto.py
```

## Escalate when
- A dependency would bring `aws-lc-sys`, `openssl-sys` or another new package into `Cargo.lock` → stop, set Status: needs-human — reason: `cargo tree -i` output.
- GitHub answers something other than 200 for a catalogue path → stop, set Status: needs-human — reason: the path and status.

## Log
- (append-only, one line per event)
- created the crate and its workspace dependencies
- wrote `fetch.rs`; `ring`'s provider is deprecated in rustls 0.23.48+, so it has `#[allow(deprecated)]`, as in the engine
- wrote `store.rs`; the first test run hung because one test held a watch borrow while the store sent a change; fixed in the test
- added the ignored live test, the crate's `DOX.md` and its line in the root index; phase verified and closed

## Evidence
- (append-only: command → observed result)
- `cargo check --workspace` → exit 0; `git diff Cargo.lock` adds only the package `conduit-blocklists`
- `cargo test --locked -p conduit-blocklists fetch` → 7 passed; 0 failed
- `cargo test --locked -p conduit-blocklists store` → 13 passed; 0 failed; 1 ignored
- `cargo test --locked -p conduit-blocklists -- --ignored` → 1 passed; hagezi-nosafesearch 100 names, adguard-dns 208341 names
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → exit 0
- `cargo test --locked -p conduit-blocklists` → 20 passed; 0 failed; 1 ignored
- `python3 scripts/check-pure-rust-crypto.py` → PURE_RUST_CRYPTO_OK
