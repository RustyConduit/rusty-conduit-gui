# phase-0001 — Lock the vault and backup file formats

- Status: done
- Owner: planner
- Depends on: none
- Goal: A test that fails if a library update makes files from v1.1.3 unreadable.
- Done when: the Verify block exits 0 on the baseline's dependencies
- Pattern to follow: crates/conduit-vault/tests/vault_security.rs

## Context
Users' passwords and SSH keys live in vault.bin. Existing tests only read what the same build wrote.

## Scope
- In: crates/conduit-vault/tests/
- Out: crates/conduit-vault/src/

## Sub-tasks
1. [done] Write a vault with the production Argon2id cost and a key backup using the baseline's libraries, with made-up secrets — done when: the files are in crates/conduit-vault/tests/fixtures/
2. [done] Test that they unlock, read, accept changes, and reject a wrong password — done when: `cargo test -p conduit-vault --test format_compat` passes

## Verify
```sh
cargo test -p conduit-vault --test format_compat --locked
```

## Escalate when
- the baseline cannot read its own files → stop, set Status: needs-human — reason: the error

## Log
- planner: wrote the fixtures with argon2 0.5 and chacha20poly1305 0.10 from the baseline's Cargo.lock

## Evidence
- `cargo test -p conduit-vault --test format_compat --locked` → 4 passed, 1 ignored (the fixture writer)
