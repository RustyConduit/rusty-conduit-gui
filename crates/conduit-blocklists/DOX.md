# crates/conduit-blocklists

Sub-root: Cargo workspace member crate `conduit-blocklists`.

## Purpose
Downloads the blocklists of the `conduit-core` catalogue from GitHub, keeps the last good copy of each on disk, and fills the one engine `Blocklists` table that all Proxies share.

## Ownership
Owns everything under `crates/conduit-blocklists/`. Inherits all root DOX rules and adds the local rules below. The catalogue (ids, paths, groups) is owned by `../conduit-core`; parsing and matching belong to `rusty-conduit-engine`; the caller picks the folder and decides when to sync.

## Local Contracts
- A list is untrusted data: only the engine's `Blocklists::parse` reads it.
- Downloads go only to `https://raw.githubusercontent.com/` plus a catalogue path, directly and never through one of the app's own Proxies. TLS is checked against the OS trust store; a redirect is an error; no cookie and no identifying header is sent (`User-Agent: rusty-conduit-gui`).
- A list is at most `MAX_LIST_SIZE`, both as sent and after decompression.
- The folder holds `<id>.txt` and `state.json` (etag and times), no secrets. Every write is atomic (temp file, `sync_all`, rename), and a list's text is written before its state.
- A failed or refused download never removes the current copy. A text without a usable name is always refused; without `force`, so is one that shrinks a list of 1000 or more names below half or grows it above three times its size.
- Parsing, table building, decompression, and file work in `sync` run in `spawn_blocking`.
- Errors are shown to the user: short sentences that say what happened and which copy still blocks.
- TLS uses the `ring` provider; no C crypto library may enter the dependency graph (checked by `../../scripts/check-pure-rust-crypto.py`).

## Verification
- `cargo test -p conduit-blocklists`
- `cargo test -p conduit-blocklists -- --ignored` (downloads two lists from GitHub)
- `cargo clippy -p conduit-blocklists --all-targets -- -D warnings`

## Feature Map
- **List download** — one HTTPS GET with etag, gzip, size limit, and timeouts, behind the `Fetch` trait so tests can replace the network. Start: `src/fetch.rs`.
- **List store** — `BlocklistStore`: loads stored copies, downloads missing and due lists, applies them to the shared table, deletes unused ones, and reports status. Start: `src/store.rs`. Files: `src/lib.rs`.

## Child DOX Index
- (none)
