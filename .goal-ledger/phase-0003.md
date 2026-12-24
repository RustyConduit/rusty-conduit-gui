# phase-0003 — Update the SSH, file watching, Windows, and keyring libraries

- Status: ongoing
- Owner: executor
- Depends on: phase-0002
- Goal: russh, notify, windows-sys, zbus, and the keyring stores are at their latest stable versions with unchanged behaviour.
- Done when: the Verify block exits 0
- Pattern to follow: none

## Context
Versions on 2026-12-24: russh 0.67.1, notify 9.0.1, windows-sys 0.101.0, zbus 6.8.0, zbus-secret-service-keyring-store 2.0.0.
russh carries users' SSH tunnels: host-key checking, accepted algorithms, and key parsing must not get looser, and existing servers must stay reachable.
The Linux keyring store finds an entry by its Secret Service attributes. If version 2 uses other attributes, users would have to type their master password again.
Windows and Linux code does not compile on this Mac by default. Type-check it with the cross targets, as in Verify; pull request CI runs the tests there.

## Scope
- In: Cargo.toml, Cargo.lock, crates/*/Cargo.toml, src-tauri/Cargo.toml, crates/conduit-runtime/src/, crates/conduit-openssh/src/, crates/conduit-ssh/src/, crates/conduit-vault/src/keys.rs, crates/conduit-vault/src/keyring.rs, src-tauri/src/ (only call changes an update forces)
- Out: crates/conduit-vault/src/crypto.rs, crates/conduit-vault/src/store.rs, crates/conduit-vault/tests/, versions of argon2, chacha20poly1305, rand, the UI

## Sub-tasks
1. [ongoing] Update notify to 9 and keep the events toml_watcher.rs reacts to the same — done when: `cargo test -p conduit-runtime` passes
2. [todo] Update russh to 0.67 and list in Evidence every changelog entry from 0.65 to 0.67 about algorithms, host keys, key parsing, or keepalives — done when: `cargo test -p conduit-ssh -p conduit-vault -p conduit-runtime` passes
3. [todo] Update windows-sys to 0.101 in the root and in crates/conduit-runtime/Cargo.toml — done when: the Windows type check in Verify passes
4. [todo] Update zbus to 6 and zbus-secret-service-keyring-store to 2, and compare the attributes both store versions write and search for in their source — done when: Evidence quotes both, and the Linux type check in Verify passes

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && rustup target add x86_64-pc-windows-gnu x86_64-unknown-linux-gnu && cargo check --locked --target x86_64-pc-windows-gnu -p conduit-openssh -p conduit-runtime -p conduit-vault && cargo check --locked --target x86_64-unknown-linux-gnu -p conduit-openssh -p conduit-runtime -p conduit-vault && python3 scripts/check-pure-rust-crypto.py
```

## Escalate when
- a default algorithm was removed or host-key checking changed in russh → stop, set Status: needs-human — reason: the changelog entry
- the keyring store's attributes differ between versions 1 and 2 → stop, set Status: needs-human — reason: both sets of attributes
- a cross type check cannot run on this Mac for a reason other than a code error → stop, set Status: needs-human — reason: the exact message

## Log
- (append-only, one line per event)

## Evidence
- (append-only: command → observed result)
