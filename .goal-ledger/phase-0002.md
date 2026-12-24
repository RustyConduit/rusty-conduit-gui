# phase-0002 — Move to engine v0.8.1, current Tauri, and current UI packages

- Status: done
- Owner: executor
- Depends on: phase-0001
- Goal: Everything that updates without a new major is current, on engine v0.8.1.
- Done when: the Verify block exits 0
- Pattern to follow: the previous engine bump: `git log --oneline -S'tag = "v0.8.0"' -- Cargo.toml`

## Context
docs/RELEASING.md and the workspace check require every line that names the engine version to match the pin.
Tauri 2.13 moves a set of Linux libraries (gtk, webkit2gtk, wry, tao) together; that is expected in Cargo.lock.
The @tauri-apps npm packages must match the Tauri crates' minor versions.

Planner decisions after the escalation (2026-12-24):
1. svelte is held at "~5.61.1". 5.62 deprecates syntax that 24 components use, and moving them is a separate UI change.
2. src-tauri/src/tray_tauri.rs keeps `icon_as_template` with `#[allow(deprecated)]` on the smallest item, and a comment: the replacement changes how the icon is set, which needs a visual check.
3. src-tauri/ui/dist is in Scope: rebuild it last and commit it.
4. typescript stays on ~6.0: svelte-check supports 7 only through an experimental mapper.
target-lexicon staying at 0.13.5 is accepted.

## Scope
- In: src-tauri/ui/dist/ (rebuilt and committed, as src-tauri/DOX.md asks), src-tauri/src/tray_tauri.rs (one attribute and its comment), crates/conduit-runtime/tests/e2e_tunnels.rs (one attribute and its comment), Cargo.toml, Cargo.lock, crates/*/Cargo.toml, src-tauri/Cargo.toml, src-tauri/ui/package.json, src-tauri/ui/package-lock.json, README.md, DOX.md, docs/RELEASING.md, .github/workflows/ci.yml and release.yml (only the comment naming v0.8.0), and source files a base64 0.23 change forces
- Out: versions of russh, notify, windows-sys, zbus, keyring stores, argon2, chacha20poly1305, rand; the app version; crates/conduit-vault/tests/fixtures/

## Sub-tasks
1. [done] Pin rusty-conduit-engine to v0.8.1 and update every line that names v0.8.0 as the pin — done when: `git grep -n 'v0\.8\.0' -- ':!.goal-ledger' ':!*lock*'` finds nothing that means the engine
2. [done] Set base64 to 0.23 and run `cargo update` — done when: `cargo update --dry-run --verbose` lists only the crates this phase leaves out, and what they hold back
3. [done] In src-tauri/ui run `npm update`, move dev dependencies to their latest stable major where peers allow it, and keep the lock file in step — done when: `npm outdated` lists only packages Evidence explains
4. [done] Handle deprecation warnings: rustls marks `rustls::crypto::ring::default_provider` as deprecated since 0.23.48. If this repo calls it, use `#[allow(deprecated)]` on the smallest item with the comment "`ring` is kept on purpose (pure-Rust crypto, no aws-lc)" — done when: clippy passes with -D warnings

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo test -p rusty-conduit-gui --test secret_leak_scan --locked && python3 scripts/check-pure-rust-crypto.py && (cd src-tauri/ui && npm ci && npm run check && npm test && npm run build) && git diff --exit-code HEAD -- crates/conduit-vault/tests/fixtures
```

## Escalate when
- a test needs its expected value changed → stop, set Status: needs-human — reason: the test, old and new value
- check-pure-rust-crypto.py reports a banned crate → stop, set Status: needs-human — reason: the crate and what pulls it in

## Log
- (append-only, one line per event)
- sub-task 1: engine pinned to v0.8.1; updated Cargo.toml, DOX.md, README.md, docs/RELEASING.md, ci.yml, release.yml; ui/dist rebuilt because the About view embeds the tag
- sub-task 2: base64 0.23 and `cargo update`; no source change made for base64
- sub-task 3: `npm update`, @tauri-apps/cli 2.13.1 (exact), typescript ~6.0; `npm run check` failed with TypeScript 7.1.2 (attempt 1) and with 6.0.3 (attempt 2, Svelte deprecation warnings); stopped
- Verify's Rust commands run early as a diagnostic; sub-task 4 not started, no source file changed
- escalated on sub-task 3; ui/dist is rebuilt in the worktree but not committed, because it is outside Scope
- planner: answered the four questions and returned the phase to todo for sub-tasks 3 and 4
- sub-task 3: resumed; svelte held at ~5.61.1 per planner decision 1
- sub-task 4: `#[allow(deprecated)]` with its comment on `tls_provider` in e2e_tunnels.rs and on the `builder` statement in tray_tauri.rs
- Verify passed on the first run; ui/dist rebuilt by its last build step

## Evidence
- (append-only: command → observed result)
- sub-task 1: `git grep -n 'v0\.8\.0' -- ':!.goal-ledger' ':!*lock*'` → no match; Cargo.lock has the engine at 9aa1a7d396cfbcc099c7ee041b433ae2ecdf973a, the commit GOAL.md records
- sub-task 2: `cargo update --dry-run --verbose` → 0 to update; behind latest: argon2, chacha20poly1305, notify, rand, russh, windows-sys, zbus, zbus-secret-service-keyring-store (left out by Scope); ssh-key (russh 0.65.4 pins =0.7.0-rc.12); generic-array (crypto-common 0.1.7 pins =0.14.7, from the old aead/block-buffer/inout); target-lexicon 0.13.5 (NOT held by a left-out crate: cfg-expr 0.20.11 pins =0.13.5, from system-deps under Tauri's Linux libraries; `--precise 0.13.6` is refused)
- sub-task 3: `npm outdated` → only typescript 6.0.3 (latest 7.1.2). TypeScript 7 makes svelte-check 4.8.2 stop unless tsconfig.json gains "contentMappers" and @sveltejs/ts-content-mapper is added; tsconfig.json is not in Scope and svelte-check calls this support experimental
- sub-task 3: `npm run check` → exit 1, 0 errors, 105 warnings in 24 files (63 const_tag_deprecated, 34 class_directive_deprecated, 8 action_deprecated); `npm test` → 104 of 104 pass; `npm run build` → exit 0
- sub-task 3 probe in a scratch copy, same lock except svelte: 5.59.1, 5.60.2, 5.61.1 → check exit 0, 0 warnings; 5.62.0, 5.63.0 → exit 1, 105 warnings
- diagnostic: `cargo clippy --workspace --all-targets --locked --keep-going -- -D warnings` → exit 101, two errors: rustls ring::default_provider at crates/conduit-runtime/tests/e2e_tunnels.rs:766 (expected, sub-task 4) and tauri icon_as_template at src-tauri/src/tray_tauri.rs:148; the same command with `-A deprecated` → exit 0
- diagnostic: `cargo test --workspace --locked --no-fail-fast` → exit 0, no failures; `cargo test -p rusty-conduit-gui --test secret_leak_scan --locked` → 6 passed; `python3 scripts/check-pure-rust-crypto.py` → PURE_RUST_CRYPTO_OK; vault fixtures unchanged
- `python3 scripts/validate-release-config.py` (not in this phase's Verify) → exit 1, PyYAML is not installed for /usr/bin/python3; it is in the goal's Full verification
- sub-task 3: `npm outdated` → svelte 5.61.1 (latest 5.63.0, planner decision 1) and typescript 6.0.3 (latest 7.1.2, planner decision 4); `npm run check` → 0 errors, 0 warnings
- sub-task 4: `cargo clippy --workspace --all-targets --locked -- -D warnings` → exit 0, as the first link of Verify
- Verify, whole chain in one run on macOS → exit 0: no Rust test failures, secret_leak_scan 6 passed, PURE_RUST_CRYPTO_OK, svelte-check 0 warnings, npm test 104 of 104, build ok, vault fixtures unchanged
