# phase-0006 — Update affected DOX docs and run full workspace verification

- Status: done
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
1. [done] Update `crates/conduit-openssh/DOX.md` and `crates/conduit-core/DOX.md` Local Contracts to document the expanded `extra_args` denylist (`-I`, `-E`, PKCS#11/SecurityKey/endpoint/cert options, `--`, and bare positional tokens), the defensive `Host *` fallback and `--` target separator, Windows `ProxyCommand` metacharacter/trailing-backslash rejection, askpass `None`/tightened prompt checks and token zeroization, `env_clear()` on binary version probing, and the 150 ms SOCKS readiness settle check — done when: both `DOX.md` files match the implemented code from phases 1–2.
2. [done] Update `crates/conduit-runtime/DOX.md`, `crates/conduit-vault/DOX.md`, and `src-tauri/DOX.md` Local Contracts to document External TOML endpoint-tuple `(kind, host, port, username)` matching for vaulted password preservation, bounded regular-file reads (4 MiB TOML/known_hosts, 16 MiB import text, 64 MiB `vault.bin`), save-before-keyring creation order, `.tmp` cleanup, and `conduit_vault::create_private_file` owner-only ACLs on Windows — done when: all three `DOX.md` files match the implemented code from phases 3–4.
3. [done] Update root `DOX.md` `CI gates` / `Release packaging` bullets to note SHA-pinned GitHub Actions, uncached release builds, and HTTPS Windows timestamping, then run the full workspace verification command — done when: `## Verify` exits 0 and `git status --porcelain` shows only intended DOX/ledger files.

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && cargo test --workspace --locked && cargo test -p rusty-conduit-gui --test secret_leak_scan --locked && python3 scripts/check-pure-rust-crypto.py && (cd src-tauri/ui && npm run check && npm test && npm run build) && CONDUIT_IPC_FIXTURES_DIR="$PWD/src-tauri/ui/src/lib" cargo test -p rusty-conduit-gui --lib --locked commands::tests::every_ && (cd src-tauri/ui && npm run check)
```

## Escalate when
- Any workspace test, clippy check, rustdoc check, secret-leak scan, or frontend check fails → stop, set Status: needs-human — reason: report exact failing command and error output (do not edit Rust/TS code in phase-0006).

## Log
- (append-only, one line per event)
- sub-task 1: documented the `extra_args` check in `crates/conduit-core/DOX.md`; config, `--`, askpass, version-probe, and SOCKS-readiness contracts in `crates/conduit-openssh/DOX.md`
- sub-task 2: documented endpoint-tuple matching, bounded reads, save-before-keyring, `.tmp` cleanup, and `create_private_file` in the runtime, vault, and src-tauri `DOX.md` files
- sub-task 3: updated the root `DOX.md` CI gates and Release packaging bullets; started the full verification
- sub-task 3: full verification passed; phase done

## Evidence
- (append-only: command → observed result)
- sub-task 1: read `git diff a2a65dc..HEAD -- crates/conduit-core crates/conduit-openssh` against both docs → they match (`validate.rs` DENIED_SHORT_FLAGS, DENIED_OPTIONS, validate_extra_args; `config.rs` fallback_stanza, check_path_for; `supervisor.rs` SOCKS_READY_GRACE = 150 ms; `binary.rs` version_output; `askpass.rs` NOT_LOGIN_PROMPTS)
- sub-task 2: read `git diff a2a65dc..HEAD -- crates/conduit-runtime crates/conduit-vault src-tauri/src` against the three docs → they match (MAX_TOML_BYTES 4 MiB, MAX_KNOWN_HOSTS_BYTES 4 MiB, MAX_TEXT_BYTES 16 MiB, MAX_VAULT_BYTES 64 MiB, MAX_IMPORT_BYTES 64 MiB)
- sub-task 3: `grep -nE "cache|uses:|timestamp" .github/workflows/*.yml` → every external action has a 40-char SHA, no cache step in `release.yml`, timestampUrl is `https://timestamp.sectigo.com`
- Verify block (full workspace command) → `VERIFY_EXIT=0`: clippy and rustdoc clean, every Rust test result ok with 0 failed, secret_leak_scan 6 passed, `every_` IPC tests 3 passed, svelte-check 0 errors and 0 warnings (both runs)
- `git status --porcelain` after Verify → only `DOX.md`, the five child `DOX.md` files, and `.goal-ledger/`; `ui/dist` unchanged by the rebuild, generated IPC fixtures are git-ignored
