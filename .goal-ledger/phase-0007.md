# phase-0007 — Import, export and docs

- Status: done
- Owner: executor
- Depends on: phase-0006
- Goal: Make CLI config import and export honest about lists, keep backups working, and document the feature.
- Done when: every command in `## Verify` exits 0.
- Pattern to follow: crates/conduit-core/src/toml_io.rs:738 (export notes) and crates/conduit-core/src/toml_io.rs:551 (import warnings)

## Context
The CLIs get a top-level `block_lists = ["file", ...]` key (paths to list files) in their next release. The app cannot use those files, so import accepts the key in all three formats and warns: `block_lists: the app downloads its own lists; pick them on the Filter tab`. External TOML mode uses the same parser, so a linked file with the key keeps working with that warning.
Export writes no `block_lists` key, because a CLI needs files the user has to download first. It adds one setup note that names each list, its raw.githubusercontent.com URL, and the key to add. An export never turns exceptions into an allowlist: when the Proxy's filter is `BlockExcept` with an empty `block`, `allow` is not written and a note lists the exceptions to add together with `block_lists`.
Backups already contain the Proxy, so `block_lists` ids travel with it; downloaded files do not.
Planner answer to the escalation: yes. When a file has a non-empty `block_lists` and no `block` rules, its `allow` rules are exceptions, as in the CLIs: import them as `BlockExcept` with an empty `block`, in all three formats and in External TOML mode. The warning then reads `block_lists: the app downloads its own lists; pick them on the Filter tab. Until then nothing is blocked, and the allow rules are kept as exceptions`; in every other case it keeps the text above. Without `block_lists`, or with an empty one, `allow` alone stays an allowlist. Add tests for: `allow` + `block_lists`, `allow` + `block` + `block_lists`, `allow` alone, and `allow` + empty `block_lists`; one of them through the External TOML path. The committed partial work is accepted; go on from it.

## Scope
- In: `crates/conduit-core/src/toml_io.rs`, `src-tauri/src/controller/export.rs` (tests only), `src-tauri/tests/secret_leak_scan.rs` (only if the new folder must be scanned), `README.md`, root `DOX.md` Feature Map, `crates/conduit-core/DOX.md`
- Out: `src-tauri/ui/`, app version files, `docs/RELEASING.md`

## Sub-tasks
1. [done] Import: accept `block_lists` in the three file shapes with the warning, and tests for all three plus External TOML — done when: `cargo test --locked -p conduit-core toml_io` exits 0.
2. [done] Export: the note and the exceptions rule, with tests for all three formats — done when: `cargo test --locked -p conduit-core toml_io` exits 0.
3. [done] Add a backup round-trip test: a Proxy with lists exports and imports with the same ids, and the backup contains no list text — done when: `cargo test --locked -p rusty-conduit-gui export` exits 0.
4. [done] README: a short "Blocklists" part (what it does, GitHub sources with their licences linked, off by default, what the app contacts and when, that it covers only apps using the Proxy, and that clients which resolve names themselves and send IP addresses are not covered); DOX updates — done when: `rg -c -i blocklist README.md DOX.md crates/conduit-core/DOX.md` prints three counts.

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --locked -p rusty-conduit-gui --test secret_leak_scan
python3 scripts/check-pure-rust-crypto.py
```

## Escalate when
- A format's parser cannot accept the key without accepting other unknown keys → stop, set Status: needs-human — reason: which one.

## Log
- (append-only, one line per event)
- sub-task 1, partial: all three file shapes accept `block_lists` with the warning, other unknown keys are still rejected; tests cover the three importers (External TOML uses the switch one)
- escalated on sub-task 1: the meaning of `allow` next to `block_lists` on import is not decided; sub-tasks 2 to 4 not started
- planner answered the escalation: `allow` next to `block_lists` without `block` imports as exceptions (see Context); phase returned to todo
- sub-task 1 finished as the planner answered: `allow` next to `block_lists` without `block` imports as exceptions in all three formats; the External TOML test is in `controller/export.rs`, because `toml_watcher.rs` is outside the scope
- sub-task 2: exports name each list with its URL in one note, and list exceptions without block rules in another instead of writing `allow`
- sub-task 3: backup round trip keeps the list ids, for a plain and an encrypted backup; the plain one holds no list text and neither restores list files
- sub-task 4: README part "Blocklists", root Feature Map entry, and the `conduit-core` contract and Feature Map entry
- phase verified and closed

## Evidence
- (append-only: command → observed result)
- `cargo test --locked -p conduit-core toml_io` → 24 passed; 0 failed
- temporary probe test, removed again: `allow = ["ok.example"]` with `block_lists = ["/l.txt"]` imports as `Allow(["ok.example"])`; `validate_proxy` with `hagezi-pro` added → "Allowlist mode already blocks everything else; blocklists cannot be combined with it"
- `cargo test --locked -p conduit-core toml_io` → 26 passed; 0 failed (sub-tasks 1 and 2)
- `cargo test --locked -p rusty-conduit-gui export` → 39 passed; 0 failed
- `rg -c -i blocklist README.md DOX.md crates/conduit-core/DOX.md` → three counts
- Verify: `cargo clippy --workspace --all-targets --locked -- -D warnings` → exit 0; `cargo test --workspace --locked` → 743 passed, 0 failed, 4 ignored; `cargo test --locked -p rusty-conduit-gui --test secret_leak_scan` → 6 passed; `python3 scripts/check-pure-rust-crypto.py` → PURE_RUST_CRYPTO_OK
