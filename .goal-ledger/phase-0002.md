# phase-0002 — Move to engine v0.8.1, current Tauri, and current UI packages

- Status: ongoing
- Owner: executor
- Depends on: phase-0001
- Goal: Everything that updates without a new major is current, on engine v0.8.1.
- Done when: the Verify block exits 0
- Pattern to follow: the previous engine bump: `git log --oneline -S'tag = "v0.8.0"' -- Cargo.toml`

## Context
docs/RELEASING.md and the workspace check require every line that names the engine version to match the pin.
Tauri 2.13 moves a set of Linux libraries (gtk, webkit2gtk, wry, tao) together; that is expected in Cargo.lock.
The @tauri-apps npm packages must match the Tauri crates' minor versions.

## Scope
- In: Cargo.toml, Cargo.lock, crates/*/Cargo.toml, src-tauri/Cargo.toml, src-tauri/ui/package.json, src-tauri/ui/package-lock.json, README.md, DOX.md, docs/RELEASING.md, .github/workflows/ci.yml and release.yml (only the comment naming v0.8.0), and source files a base64 0.23 change forces
- Out: versions of russh, notify, windows-sys, zbus, keyring stores, argon2, chacha20poly1305, rand; the app version; crates/conduit-vault/tests/fixtures/

## Sub-tasks
1. [ongoing] Pin rusty-conduit-engine to v0.8.1 and update every line that names v0.8.0 as the pin — done when: `git grep -n 'v0\.8\.0' -- ':!.goal-ledger' ':!*lock*'` finds nothing that means the engine
2. [todo] Set base64 to 0.23 and run `cargo update` — done when: `cargo update --dry-run --verbose` lists only the crates this phase leaves out, and what they hold back
3. [todo] In src-tauri/ui run `npm update`, move dev dependencies to their latest stable major where peers allow it, and keep the lock file in step — done when: `npm outdated` lists only packages Evidence explains
4. [todo] Handle deprecation warnings: rustls marks `rustls::crypto::ring::default_provider` as deprecated since 0.23.48. If this repo calls it, use `#[allow(deprecated)]` on the smallest item with the comment "`ring` is kept on purpose (pure-Rust crypto, no aws-lc)" — done when: clippy passes with -D warnings

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo test -p rusty-conduit-gui --test secret_leak_scan --locked && python3 scripts/check-pure-rust-crypto.py && (cd src-tauri/ui && npm ci && npm run check && npm test && npm run build) && git diff --exit-code HEAD -- crates/conduit-vault/tests/fixtures
```

## Escalate when
- a test needs its expected value changed → stop, set Status: needs-human — reason: the test, old and new value
- check-pure-rust-crypto.py reports a banned crate → stop, set Status: needs-human — reason: the crate and what pulls it in

## Log
- (append-only, one line per event)

## Evidence
- (append-only: command → observed result)
