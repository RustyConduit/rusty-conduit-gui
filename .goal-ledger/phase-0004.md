# phase-0004 — Update the vault's encryption libraries

- Status: ongoing
- Owner: planner
- Depends on: phase-0003
- Goal: argon2, chacha20poly1305, and rand are current, and v1.1.3 files still open.
- Done when: the Verify block exits 0
- Pattern to follow: none

## Context
argon2 0.5 to 0.6, chacha20poly1305 0.10 to 0.11, rand 0.8 to 0.10. The file format must not change, in either direction:
a v1.1.3 install must also be able to open a vault this version writes, because users share or downgrade.

## Scope
- In: Cargo.toml, Cargo.lock, crates/conduit-vault/Cargo.toml, crates/conduit-vault/src/
- Out: crates/conduit-vault/tests/fixtures/ (existing files), every other crate

## Sub-tasks
1. [ongoing] Update the three crates and adapt crypto.rs, keys.rs, and store.rs, keeping the operating system as the only source of randomness — done when: `cargo test -p conduit-vault` passes with the fixtures unchanged
2. [todo] Write a vault and backup with the new code and open them with the baseline commit's code — done when: the baseline's format_compat test passes on them
3. [todo] Confirm Argon2's working memory is still mapped and released the way crypto.rs intends — done when: the existing memory test passes and the diff shows no change to that code path beyond types

## Verify
```sh
cargo clippy -p conduit-vault --all-targets --locked -- -D warnings && cargo test -p conduit-vault --locked && cargo test --workspace --locked && git diff --exit-code HEAD -- crates/conduit-vault/tests/fixtures && python3 scripts/check-pure-rust-crypto.py
```

## Escalate when
- a fixture no longer opens → stop, set Status: needs-human — reason: the library and the error

## Log
- (append-only, one line per event)

## Evidence
- (append-only: command → observed result)
