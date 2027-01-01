# phase-0003 — Bind vaulted secrets to endpoint tuple in External TOML merge and bound file reads (F-17, F-28)

- Status: done
- Owner: executor
- Depends on: phase-0002
- Goal: Require `(kind, host, port, username)` to match before preserving vaulted passwords in `merge_external_toml`, and replace unbounded / TOCTOU file reads with pre- and post-open regular-file `File::take(MAX + 1)` reads across runtime, vault, and Tauri controllers.
- Done when: `conduit-runtime`, `conduit-vault`, and `rusty-conduit-gui` tests and clippy exit 0 with regression tests for endpoint mismatch secret dropping, oversized files, directories, and Unix `/dev/zero` or FIFO rejection.
- Pattern to follow: `src-tauri/src/controller/export.rs:403-419` (`strip_upstream` endpoint tuple match) and `crates/conduit-runtime/src/toml_watcher.rs:173-220`.

## Context
- Do NOT run `cargo fmt`. Match surrounding style by hand.
- Every bounded file reader must check `fs::metadata(path)?.is_file()` BEFORE opening (so a FIFO never blocks in `File::open`), open the `File`, check `file.metadata()?.is_file()` AFTER opening (closing the swap TOCTOU), and read via `file.take(max_bytes + 1).read_to_end(&mut buf)` rejecting `buf.len() as u64 > max_bytes`.
- Size caps: External TOML (`toml_watcher.rs`): 4 MiB; `vault.bin` (`conduit-vault/src/store.rs`): 64 MiB; config export import (`export.rs`): existing `MAX_IMPORT_BYTES`; CLI TOML / AirSwitch `.bak` (`import_export.rs::read_text`): 16 MiB; `known_hosts` import (`hosts.rs::import_known_host_from_file`): 4 MiB.
- Notice existing unit test `merge_keeps_app_fields_and_vaulted_passwords` in `crates/conduit-runtime/src/toml_watcher.rs:289` currently constructs `current` with `host: Some("old"), port: Some(1)` while `V1` has `host = "10.0.0.2", port = 3128` — update that test's `current` fixture to match `10.0.0.2:3128` and add dedicated regression tests verifying that changing `host`, `port`, `kind`, or `username` drops the vaulted secret!

## Scope
- In: `crates/conduit-runtime/src/toml_watcher.rs`, `crates/conduit-vault/src/store.rs`, `src-tauri/src/controller/export.rs`, `src-tauri/src/controller/import_export.rs`, `src-tauri/src/controller/hosts.rs`
- Out: `crates/conduit-core/**`, `crates/conduit-openssh/**`, `src-tauri/src/controller/keys.rs`, `Cargo.toml`, `DOX.md`

## Sub-tasks
1. [done] In `crates/conduit-runtime/src/toml_watcher.rs`, update `merge_external_toml` so `current`'s `UpstreamPasswordSource::Vault(secret)` is preserved ONLY when `p.name == profile.name && p.kind == profile.kind && p.host == profile.host && p.port == profile.port && p.username == profile.username`, update `merge_keeps_app_fields_and_vaulted_passwords` to use matching `10.0.0.2:3128`, and add unit tests confirming that changing `host`, `port`, `kind`, or `username` drops the vaulted password — done when: `cargo test -p conduit-runtime --locked toml_watcher::tests::merge` exits 0.
2. [done] In `crates/conduit-runtime/src/toml_watcher.rs`, add a 4 MiB bounded regular-file reader helper (pre-open `is_file()`, open `File`, post-open `is_file()`, `File::take(MAX + 1)`), use it in both `spawn_toml_watcher` (replacing `std::fs::read(&path)`) and `read_external_toml` (replacing `std::fs::read_to_string(path)`), and add unit tests covering oversized files, directories, and (on Unix) `/dev/zero` — done when: `cargo test -p conduit-runtime --locked toml_watcher` exits 0.
3. [done] In `crates/conduit-vault/src/store.rs`, replace `fs::read(&path)` in `Vault::open_locked` with a 64 MiB bounded regular-file reader (pre-open `is_file()`, open `File`, post-open `is_file()`, `File::take(MAX + 1)`), mapping errors cleanly to `VaultError::ReadFile`, and add unit tests for an oversized sparse file, a directory, and (on Unix) `/dev/zero` — done when: `cargo test -p conduit-vault --locked` exits 0.
4. [done] In `src-tauri/src/controller/export.rs`, `src-tauri/src/controller/import_export.rs`, and `src-tauri/src/controller/hosts.rs`, add a `pub(super) fn read_bounded_file(path: &Path, max_bytes: u64, label: &str) -> Result<Vec<u8>, AppError>` helper (in `import_export.rs` or `export.rs`) performing pre-open `is_file()`, `File::open`, post-open `file.metadata()?.is_file()`, and `file.take(max_bytes + 1).read_to_end(...)`, wire it into `export.rs::import_config` (`MAX_IMPORT_BYTES`, preserving the `"this file is too large to be a config export"` message for oversized files), `import_export.rs::read_text` (16 MiB), and `hosts.rs::import_known_host_from_file` (4 MiB), and add unit tests covering oversized files, directories, and (on Unix) `/dev/zero` across all three entry points — done when: `cargo test -p rusty-conduit-gui --locked` exits 0.

## Verify
```sh
cargo test -p conduit-runtime -p conduit-vault -p rusty-conduit-gui --locked && cargo clippy -p conduit-runtime -p conduit-vault -p rusty-conduit-gui --all-targets --locked -- -D warnings
```

## Escalate when
- Any existing test in `src-tauri` asserts a specific error substring for `import_config`, `read_text`, or `import_known_host_from_file` that conflicts with the bounded-reader error text → stop, set Status: needs-human — reason: cite the failing test and assertion.
- `conduit-runtime` integration tests require network or external tools → stop, set Status: needs-human — reason: report which test failed and why.

## Log
- (append-only, one line per event)
- sub-task 1: `merge_external_toml` keeps a vaulted password only when name, kind, host, port, and username all match; fixture moved to 10.0.0.2:3128; 6 merge regression tests added
- sub-task 2: added `read_bounded` (4 MiB) to toml_watcher.rs and used it in `spawn_toml_watcher` and `read_external_toml`; 7 tests added (limit boundary, oversized, directory, /dev/zero, invalid UTF-8, watcher oversized and /dev/zero)
- sub-task 3: added `read_bounded` (64 MiB) to store.rs and used it in `Vault::open_locked`, errors mapped to `VaultError::ReadFile`; 5 tests added (oversized sparse file, directory, /dev/zero, missing file, limit boundary)
- sub-task 4: added `read_bounded_file` and `read_bounded_text` to import_export.rs; used by `import_config` (64 MiB, message kept), `read_text` (16 MiB), and `import_known_host_from_file` (4 MiB); 4 tests added across the three files
- Verify passed; phase done. Test and clippy halves of the Verify block were run concurrently, each with its own exit code

## Evidence
- (append-only: command → observed result)
- `cargo test -p conduit-runtime --locked toml_watcher::tests::merge` → exit 0; 8 passed, 0 failed (host, port, kind, username changed/removed all drop the secret)
- `cargo test -p conduit-runtime --locked toml_watcher` → exit 0; 20 passed, 0 failed
- `cargo test -p conduit-vault --locked` → exit 0; 68 passed, 0 failed, 2 ignored (already ignored before this phase)
- `cargo test -p rusty-conduit-gui --locked` → exit 0; 193 passed, 0 failed (187 unit, 6 secret_leak_scan)
- Verify: `cargo test -p conduit-runtime -p conduit-vault -p rusty-conduit-gui --locked` → exit 0; 396 passed, 0 failed, 2 ignored (pre-existing). `cargo clippy -p conduit-runtime -p conduit-vault -p rusty-conduit-gui --all-targets --locked -- -D warnings` → exit 0
