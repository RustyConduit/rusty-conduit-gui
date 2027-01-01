# phase-0006 — Update affected DOX docs and run full workspace verification

- Status: ongoing
- Owner: executor
- Depends on: phase-0005
- Goal: Update the owning `DOX.md` files for phases 1–5 so every changed contract is accurately documented, and verify the entire GUI workspace passes all locally runnable CI gates.
- Done when: Owning child `DOX.md` files reflect phases 1–5 accurately and the full workspace verification command exits 0.
- Pattern to follow: `crates/conduit-openssh/DOX.md:10-20` and `crates/conduit-vault/DOX.md:10-20`.

## Context
- Do NOT run `cargo fmt`.
- Keep DOX edits concise and operational (stable contracts, not history). Do not duplicate child-crate details into root `DOX.md` unless a root-level contract changed (e.g. `release.yml` SHA pinning / no release cache).
- Run the exact IPC fixture check from root `DOX.md` (`CONDUIT_IPC_FIXTURES_DIR="$PWD/src-tauri/ui/src/lib" cargo test -p rusty-conduit-gui --lib --locked commands::tests::every_ && (cd src-tauri/ui && npm run check)`) and make sure any generated fixture files (if untracked/ignored or tracked) leave `git status` clean!

## Scope
- In: `DOX.md`, `crates/conduit-core/DOX.md`, `crates/conduit-openssh/DOX.md`, `crates/conduit-runtime/DOX.md`, `crates/conduit-vault/DOX.md`, `src-tauri/DOX.md`
- Out: `crates/**/*.rs`, `src-tauri/src/**`, `src-tauri/ui/**`, `.github/**`, `Cargo.toml`, `Cargo.lock`

## Sub-tasks
1. [ongoing] Update `crates/conduit-openssh/DOX.md` and `crates/conduit-core/DOX.md` Local Contracts to document the expanded `extra_args` denylist (`-I`, `-E`, PKCS#11/SecurityKey/endpoint/cert options, `--`, and bare positional tokens), the defensive `Host *` fallback and `--` target separator, Windows `ProxyCommand` metacharacter/trailing-backslash rejection, askpass `None`/tightened prompt checks and token zeroization, `env_clear()` on binary version probing, and the 150 ms SOCKS readiness settle check — done when: both `DOX.md` files match the implemented code from phases 1–2.
2. [todo] Update `crates/conduit-runtime/DOX.md`, `crates/conduit-vault/DOX.md`, and `src-tauri/DOX.md` Local Contracts to document External TOML endpoint-tuple `(kind, host, port, username)` matching for vaulted password preservation, bounded regular-file reads (4 MiB TOML/known_hosts, 16 MiB import text, 64 MiB `vault.bin`), save-before-keyring creation order, `.tmp` cleanup, and `conduit_vault::create_private_file` owner-only ACLs on Windows — done when: all three `DOX.md` files match the implemented code from phases 3–4.
3. [todo] Update root `DOX.md` `CI gates` / `Release packaging` bullets to note SHA-pinned GitHub Actions, uncached release builds, and HTTPS Windows timestamping, then run the full workspace verification command — done when: `## Verify` exits 0 and `git status --porcelain` shows only intended DOX/ledger files.

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && cargo test --workspace --locked && cargo test -p rusty-conduit-gui --test secret_leak_scan --locked && python3 scripts/check-pure-rust-crypto.py && (cd src-tauri/ui && npm run check && npm test && npm run build) && CONDUIT_IPC_FIXTURES_DIR="$PWD/src-tauri/ui/src/lib" cargo test -p rusty-conduit-gui --lib --locked commands::tests::every_ && (cd src-tauri/ui && npm run check)
```

## Escalate when
- Any workspace test, clippy check, rustdoc check, secret-leak scan, or frontend check fails → stop, set Status: needs-human — reason: report exact failing command and error output (do not edit Rust/TS code in phase-0006).

## Log
- (append-only, one line per event)

## Evidence
- (append-only: command → observed result)
