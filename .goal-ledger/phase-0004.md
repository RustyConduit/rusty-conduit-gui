# phase-0004 — Controller, commands and daily refresh

- Status: done
- Owner: executor
- Depends on: phase-0002, phase-0003
- Goal: Connect the store to the app: download what saved Proxies use, refresh daily, and expose status, Update now and blocked hosts over IPC.
- Done when: every command in `## Verify` exits 0.
- Pattern to follow: src-tauri/src/controller/presets.rs (a small controller module), src-tauri/src/window.rs:39 (`forward_proxy_events`), src-tauri/src/commands.rs:277 (`test_filter_rules`)

## Context
The list folder is `<app data>/blocklists`. It is not part of a backup and holds no secrets.
A background task, started beside `start_autostart_v2` in `src-tauri/src/lib.rs`, computes the wanted ids (every `block_lists` of every saved Proxy, enabled or not) and calls `BlocklistStore::sync(wanted, false)` at start, whenever `subscribe_changes` reports a config change that changes the wanted set, and every 15 minutes (the store itself decides what is due). Autostart must not wait for downloads, but stored copies should load before Proxies start: take a `subscribe()` receiver, start the first `sync` in its own task, and let autostart wait for the receiver's first change (it comes when the stored copies are loaded, before any download) for at most 3 seconds.
Never drop a running `sync` future: its file work would go on in the background and could collide with the next `sync`. Every `sync` therefore runs to its end in a spawned task; a caller with a time limit, or an IPC call, only awaits that task's `JoinHandle`. Never hold a borrow from `subscribe()` across an `await`.
Tests never use the network: `ControllerOptions` gets `pub blocklist_fetch: Arc<dyn Fetch>`, `GithubFetch` by default and a fake in `controller/test_support.rs`.

Commands (all `async`, thin wrappers):
- `list_block_lists() -> Vec<BlockListView>`; `BlockListView` = the catalogue fields plus `BlockListStatus` fields, flattened, without `path`, with `url` (the full raw.githubusercontent.com address)
- `refresh_block_lists() -> Vec<BlockListView>`: `sync(wanted, true)`, returns when done
- `get_blocked_hosts(proxy_id) -> Vec<BlockedHost>` and `clear_blocked_hosts(proxy_id)`
- `test_filter_rules` must answer like a Proxy does: for `BlockExcept` it builds the filter with `HostFilter::from_lists_with_blocklists` (today `parity.rs` uses `from_lists`, so exceptions without block rules wrongly act as an allowlist); add a test for that case
- `test_filter_rules` gains `block_lists: Option<Vec<String>>`: after the user's own rules allow the host and no exception matches, the lists are checked; the reason names list titles, for example `destination x is blocked by HaGeZi Normal`; when a chosen list is not downloaded yet, the reason ends with ` (not checked: <titles>, not downloaded yet)`

The window event `block-lists-changed` (payload: the `BlockListView` list) is sent when the store's `subscribe` channel changes, at most twice per second.
Planner answers to the escalation:
- `src-tauri/tests/secret_leak_scan.rs` may change: set `blocklist_fetch` in `options()` to a small fake `Fetch` that always returns an error. Do not use `..ControllerOptions::default()`.
- `BlocklistStore::open` no longer creates its folder (the planner changed `crates/conduit-blocklists`); the first write does. So opening the app leaves the data folder empty again, which `src-tauri/src/migration.rs` relies on: restore the assertion in `fresh_directory_has_no_vault_and_writes_nothing` in `src-tauri/src/controller.rs` exactly as it was before this phase.
- In `controller/test_support.rs`, sort the new `std::future` import before `std::net`. The committed partial work is otherwise accepted; go on from it.

## Scope
- In: `src-tauri/Cargo.toml`, `Cargo.lock`, `src-tauri/src/controller.rs`, `src-tauri/src/controller/block_lists.rs` (new), `src-tauri/src/controller/parity.rs`, `src-tauri/src/controller/test_support.rs`, `src-tauri/tests/secret_leak_scan.rs` (only its `options()` and the fake it needs), `src-tauri/src/commands.rs`, `src-tauri/src/window.rs`, `src-tauri/src/lib.rs`, `src-tauri/ui/src/lib/commands.ts`, `src-tauri/ui/src/lib/types.ts`, `src-tauri/DOX.md`
- Out: `crates/`, UI components, `src-tauri/ui/dist`

## Sub-tasks
1. [done] Add the store to `AppController` (open it in `open`, pass `lists()` to `ProxyManager::with_blocklists`), the new option, and the controller module with tests: saving a Proxy with a list triggers a download through the fake; removing its last user deletes the file; a duplicate, import, or delete of a Proxy updates the wanted set — done when: `cargo test --locked -p rusty-conduit-gui block_lists` exits 0.
2. [done] Start the background task and the event forwarding in `lib.rs` and `window.rs` — done when: `cargo test --locked -p rusty-conduit-gui window` exits 0.
3. [done] Add the commands to `ipc_handler!`, `ALL_COMMANDS`, their IPC tests, `commands.ts` and `types.ts` (`Proxy.block_lists: string[]` is optional in TypeScript, because Rust omits it when empty), and extend `test_filter_rules` with tests for each wording above — done when: `cargo test --locked -p rusty-conduit-gui commands::` exits 0.
4. [done] Update `src-tauri/DOX.md` (owner of the `blocklists` folder, the new module in the Feature Map) — done when: `rg -c locklist src-tauri/DOX.md` prints a count.

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p rusty-conduit-gui
CONDUIT_IPC_FIXTURES_DIR="$PWD/src-tauri/ui/src/lib" cargo test --locked -p rusty-conduit-gui --lib commands::tests::every_
(cd src-tauri/ui && npm run check)
git diff --exit-code HEAD -- crates src-tauri/ui/dist
```

## Escalate when
- The 3-second wait before autostart would block the window or the tray → stop, set Status: needs-human — reason: where it runs.
- The secret-leak scan flags the new folder → stop, set Status: needs-human — reason: its output.

## Log
- (append-only, one line per event)
- sub-task 1: added the store, the option, the fake download and `controller/block_lists.rs`, with the background task and the autostart wait as methods that `lib.rs` does not call yet
- `BlocklistStore::open` creates its folder, so the test `fresh_directory_has_no_vault_and_writes_nothing` now expects one empty `blocklists` folder and nothing else
- escalated on sub-task 1: an integration test outside the scope needs the new option field; sub-tasks 2 to 4 not started
- planner answered the escalation (see Context), widened the scope to `secret_leak_scan.rs`, and changed `BlocklistStore::open` so that it creates no folder; phase returned to todo
- sub-task 1 finished as the planner answered: fake in secret_leak_scan.rs, the fresh-folder assertion restored, import sorted
- started the background task and event forwarding in lib.rs; autostart waits for the stored lists inside its own task, so neither the window nor the tray waits
- added the four commands, their IPC test and TypeScript types; test_filter_rules checks chosen lists through the same policy a Proxy gets
- updated src-tauri/DOX.md
- phase verified and closed

## Evidence
- (append-only: command → observed result)
- `cargo test --locked -p rusty-conduit-gui --lib block_lists` → 5 passed; 0 failed
- `cargo test --locked -p rusty-conduit-gui block_lists` → error[E0063]: missing field `blocklist_fetch` at src-tauri/tests/secret_leak_scan.rs:66
- `cargo test --locked -p rusty-conduit-gui block_lists` → exit 0; 5 passed; 0 failed
- `cargo test --locked -p rusty-conduit-gui window` → exit 0; 13 passed; 0 failed
- `cargo test --locked -p rusty-conduit-gui --lib -- commands:: parity_` → 19 passed; 0 failed
- `rg -c locklist src-tauri/DOX.md` → 3
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → exit 0
- `cargo test --locked -p rusty-conduit-gui` → exit 0; 187 passed; 0 failed (secret-leak scan included)
- IPC fixtures: `cargo test ... commands::tests::every_` → 3 passed; `npm run check` → 0 errors, 0 warnings
- `git diff --exit-code HEAD -- crates src-tauri/ui/dist` → exit 0
