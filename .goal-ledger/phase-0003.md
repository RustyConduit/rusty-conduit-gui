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

Planner decisions after the escalation (2026-12-24). The rule behind them: nothing gets looser, and no server, key, or Tunnel that works today stops working.
1. russh features: `ring`, `cipher-aes-cbc`, `cipher-aes-ctr`, `cipher-aes-gcm`, `kex-dh`, `kex-ecdh`, `kex-mlkem`, `key-ecdsa`, `key-encryption`, `hash-sha1`. No `key-rsa`: RSA is off today.
   Compare the algorithm lists russh offers before and after (kex, host key, cipher, MAC) and record them: nothing offered today may be missing.
2. Add diffie-hellman-group15 to group18-sha512 back through `Preferred`, after every other method.
3. `check_server_key_rekey` must both run our pin check and refuse a key that differs from the first one. Correct the comment on check_server_key.
4. russh 0.67.1 limits channels to 1024 per connection by default, and every proxied connection is one channel. Set the limit in client_config so that it is what 0.65.4 allowed (no practical limit), with a comment.
5. Keyring store 2: use the feature that keeps its own runtime (calls work from any thread, inside Tokio or not) and pure-Rust crypto, as the comment in conduit-vault/Cargo.toml requires. If no feature gives both, escalate.
6. The Linux type check is dropped from Verify: this Mac has no cross compiler, and pull request CI runs clippy and all tests on Ubuntu.

## Scope
- In: crates/conduit-ssh/tests/, crates/conduit-runtime/tests/, Cargo.toml, Cargo.lock, crates/*/Cargo.toml, src-tauri/Cargo.toml, crates/conduit-runtime/src/, crates/conduit-openssh/src/, crates/conduit-ssh/src/, crates/conduit-vault/src/keys.rs, crates/conduit-vault/src/keyring.rs, src-tauri/src/ (only call changes an update forces)
- Out: crates/conduit-vault/src/crypto.rs, crates/conduit-vault/src/store.rs, crates/conduit-vault/tests/, versions of argon2, chacha20poly1305, rand, the UI

## Sub-tasks
1. [done] Update notify to 9 and keep the events toml_watcher.rs reacts to the same — done when: `cargo test -p conduit-runtime` passes
2. [ongoing] Update russh to 0.67 and list in Evidence every changelog entry from 0.65 to 0.67 about algorithms, host keys, key parsing, or keepalives — done when: `cargo test -p conduit-ssh -p conduit-vault -p conduit-runtime` passes
3. [todo] Update windows-sys to 0.101 in the root and in crates/conduit-runtime/Cargo.toml — done when: the Windows type check in Verify passes
4. [todo] Update zbus to 6 and zbus-secret-service-keyring-store to 2, and compare the attributes both store versions write and search for in their source — done when: Evidence quotes both
5. [todo] Add tests in crates/conduit-ssh or crates/conduit-runtime, in the style of the existing loopback tests: (a) a re-key with the same host key keeps the Tunnel up, (b) a changed host key on re-key is refused, if the test server can do that, otherwise a unit test that calls check_server_key_rekey directly, (c) through a two-hop chain, a channel whose reader is stalled does not stop another channel from transferring 8 MiB — done when: they pass, and (b) fails when check_server_key_rekey is made to accept everything

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && rustup target add x86_64-pc-windows-gnu && cargo check --locked --target x86_64-pc-windows-gnu -p conduit-openssh -p conduit-runtime -p conduit-vault && python3 scripts/check-pure-rust-crypto.py
```

## Escalate when
- a default algorithm was removed or host-key checking changed in russh → stop, set Status: needs-human — reason: the changelog entry
- the keyring store's attributes differ between versions 1 and 2 → stop, set Status: needs-human — reason: both sets of attributes
- a cross type check cannot run on this Mac for a reason other than a code error → stop, set Status: needs-human — reason: the exact message

## Log
- (append-only, one line per event)
- sub-task 1: notify 6 to 9.0.1 in Cargo.toml and Cargo.lock; no source change needed
- sub-task 2: read the russh 0.65.4 to 0.67.1 release notes and sources before changing the version; two entries match "Escalate when", so russh was not updated
- tried both cross type checks early on the current tree; Linux cannot run on this Mac; escalated. Sub-tasks 3 and 4 not started; the keyring store sources were compared read-only
- planner: answered the escalation, added sub-task 5 (tests), and returned the phase to todo for sub-tasks 2 to 5

## Evidence
- (append-only: command → observed result)
- sub-task 1: `cargo test -p conduit-runtime --locked` → exit 0 (87 unit tests, and 9 + 9 + 8 integration tests); the toml_watcher tests repeated 3 times → 7 passed each time
- sub-task 1, events: toml_watcher.rs skips only `Access` events and otherwise matches file names, so the kinds notify 9 renames for polling (Create/Remove as File/Folder, content change as Data) still count; 9.0 keeps event paths in the form of the watched path, and only file names are compared
- sub-task 2, algorithms: 0.66.0 (#849) optional algorithms are crate features: cipher-aes-cbc/ctr/gcm, kex-dh, kex-ecdh, kex-mlkem, kex-mlkem-nistp, key-ecdsa, key-mldsa, key-rsa, key-encryption, hash-sha1; "With `default-features = false` plus `ring` or `aws-lc-rs`, you now get a minimal Ed25519 + Curve25519 + ChaCha20-Poly1305 build"
- sub-task 2, algorithms: 0.66.0 (#827) cipher negotiated per direction; (#800) sntrup761x25519 opt-in; (#843) mlkem768nistp256 and mlkem1024nistp384, not in the default order; ssh-mldsa44-ed25519 and ssh-mldsa87-p384 keys
- sub-task 2, algorithms: 0.67.1 (a17b29b) DH groups 15 to 18 leave the default list, DH private exponents capped at 512 bits; DH group exchange sha256 and group14-sha256 stay (russh-0.67.1/src/negotiation.rs, SAFE_KEX_ORDER)
- sub-task 2, host keys: 0.66.0 GHSA-x27v-4rm5-89m6, a client could accept a user certificate as the server's host key, fixed; 0.67.1 (a1eeffd, GHSA-2g9f-8rqf-xc75) check_server_key only on the first key exchange, new check_server_key_rekey rejects a changed key by default
- sub-task 2, key parsing: 0.66.0 passphrase-encrypted and PPK keys need the key-encryption feature; (#848) ssh-dss listed only with the dsa feature; ssh-key 0.7.0-rc.12 → 0.7.0 (0.66.2)
- sub-task 2, keepalives: no entry. Related: 0.67.1 (e009f43) the receive window refills as the app reads a channel; (d780b2a) max_channels 1024 per connection by default; (bf87211) server-opened channels rejected by default
- sub-task 2, our code: crates/conduit-ssh/src/chain.rs:142 takes `client::Config::default()`, so default algorithm changes reach users; crates/conduit-ssh/src/handler.rs:110 enforces the pin "again on every re-key", which 0.67.1 no longer calls
- sub-task 2, today's build: russh 0.65.4 is built without its `rsa` feature (`cargo tree -e features -i russh`), and its sign_with_hash_alg refuses RSA keys without it (src/helpers.rs:214)
- sub-task 4, compared only: store 1.0.1 (src/cred.rs:102) and 2.0.0 (src/cred.rs:138) both write and search `service`, `username`, and `target` only when set → the same. 2.0.0 adds a content type; `set_secret`, which keyring.rs:171 uses, keeps `application/octet-stream`. The feature `rt-async-io-crypto-rust` is gone: 2.0.0 has `rt-default` (on by default) and `rt-tokio`
- `cargo check --locked --target x86_64-pc-windows-gnu -p conduit-openssh -p conduit-runtime -p conduit-vault` → exit 0, with notify 9 and today's russh, windows-sys and zbus
- same with `--target x86_64-unknown-linux-gnu` → exit 101, ring v0.17.14 build script: `failed to find tool "x86_64-linux-gnu-gcc": No such file or directory`
