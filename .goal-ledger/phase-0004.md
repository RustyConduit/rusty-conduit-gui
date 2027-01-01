# phase-0004 — Harden vault and SSH zeroization, save-before-keyring, temp cleanup, and Windows file ACLs (F-30)

- Status: done
- Owner: executor
- Depends on: phase-0003
- Goal: Close residual secret zeroization gaps in `conduit-vault` and `conduit-ssh`, write `vault.bin` before storing the DEK in the OS keyring, clean up failed `.tmp` files in `atomic_write_bytes`, and create `vault.bin` and private exports with owner-only protected NTFS DACLs on Windows.
- Done when: `conduit-vault`, `conduit-ssh`, and `rusty-conduit-gui` tests, clippy, and `check-pure-rust-crypto.py` exit 0 with `Cargo.lock` unchanged or adding only the existing workspace `windows-sys` edge on `conduit-vault`.
- Pattern to follow: `crates/conduit-openssh/src/win_acl.rs:1-145` (owner-only SDDL via `windows-sys 0.101`) and `crates/conduit-vault/src/keys.rs:133-155` (`Zeroizing` Ed25519 seed).

## Context
- Do NOT run `cargo fmt`. Match surrounding style by hand.
- `windows-sys = { version = "0.101", features = ["Win32_Foundation", "Win32_Security", "Win32_Security_Authorization", "Win32_Storage_FileSystem", "Win32_System_Threading"] }` is ALREADY in root `Cargo.toml` `[workspace.dependencies]` and `Cargo.lock` (`0.101.0`). Adding `[target.'cfg(windows)'.dependencies] windows-sys = { workspace = true }` to `crates/conduit-vault/Cargo.toml` uses the already-locked crate offline with zero new crates fetched.
- On Windows (`windows-sys 0.101`), `CreateFileW` is in `windows_sys::Win32::Storage::FileSystem::{CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL}`, `GENERIC_WRITE` and `INVALID_HANDLE_VALUE` are in `windows_sys::Win32::Foundation`, and `std::os::windows::io::FromRawHandle` wraps the returned `HANDLE` into `fs::File`. Use SDDL `D:P(A;;FA;;;<sid>)` (protected DACL, full file access for current user's SID only).
- Export `pub fn create_private_file(path: &Path) -> std::io::Result<std::fs::File>` from `conduit-vault` (`src/lib.rs`) so both `conduit-vault/src/store.rs` and `src-tauri/src/controller/keys.rs::write_private_file` use the exact same cross-platform private-file primitive.
- Check `conduit-vault/src/keys.rs::import_putty`: `PrivateKey::from_ppk(text, Some(pw.to_owned()))` moves the owned `String` into `russh::keys::ssh_key`, so focus zeroization on the controllable buffers: `EcdsaP256` scalar (`Zeroizing::new([0u8; 32])`), `export_backup`'s serialized `json` (`Zeroizing::new(...)`), and `impl Drop for BackupKey` (calling `self.private_key_openssh.zeroize()`).

## Scope
- In: `crates/conduit-vault/Cargo.toml`, `crates/conduit-vault/src/lib.rs`, `crates/conduit-vault/src/store.rs`, `crates/conduit-vault/src/keys.rs`, `crates/conduit-vault/src/win_acl.rs` (new file, `#[cfg(windows)]`), `crates/conduit-ssh/src/chain.rs`, `src-tauri/src/controller/keys.rs`, `Cargo.lock`
- Out: `crates/conduit-core/**`, `crates/conduit-openssh/**`, `crates/conduit-runtime/**`, `src-tauri/ui/**`, `DOX.md`

## Sub-tasks
1. [done] In `crates/conduit-vault/src/keys.rs`, wrap the `EcdsaP256` 32-byte scalar in `Zeroizing::new([0u8; 32])`, wrap `export_backup`'s serialized `json` vector in `Zeroizing::new(json)`, and implement `Drop for BackupKey` calling `self.private_key_openssh.zeroize()` — done when: `cargo test -p conduit-vault --locked keys` exits 0.
2. [done] In `crates/conduit-vault/src/store.rs`, update `Vault::create_with_keyring` to call `vault.save()?` BEFORE `keyring.set_dek(&id, &dek)?` (removing `&vault.path` if `set_dek` returns an error so no orphan vault file is left behind), update `atomic_write_bytes` to remove `&tmp_path` on any write/sync/rename error, and add unit tests for both (a failing save leaves the keyring untouched; a failing `set_dek` removes the newly written vault file; a failed `atomic_write_bytes` leaves no `.tmp` file) — done when: `cargo test -p conduit-vault --locked store::tests` exits 0.
3. [done] Add `[target.'cfg(windows)'.dependencies] windows-sys = { workspace = true }` to `crates/conduit-vault/Cargo.toml`, add `#[cfg(windows)] mod win_acl;` in `crates/conduit-vault/src/win_acl.rs` implementing `create_owner_only_file(path: &Path) -> io::Result<fs::File>` with `CreateFileW` (`GENERIC_WRITE`, share `0`, `SECURITY_ATTRIBUTES` with `D:P(A;;FA;;;<sid>)`, `CREATE_NEW`, `FILE_ATTRIBUTE_NORMAL`), expose `pub fn create_private_file(path: &Path) -> io::Result<fs::File>` from `crates/conduit-vault/src/lib.rs` (using `0o600` + `create_new(true)` on Unix and `win_acl::create_owner_only_file` on Windows), wire it into `conduit-vault/src/store.rs::atomic_write_bytes` and `src-tauri/src/controller/keys.rs::write_private_file`, and refresh `Cargo.lock` offline with `cargo metadata --offline` — done when: `cargo test -p conduit-vault -p rusty-conduit-gui --locked`, `cargo test -p rusty-conduit-gui --test secret_leak_scan --locked`, and `python3 scripts/check-pure-rust-crypto.py` exit 0.
4. [done] In `crates/conduit-ssh/src/chain.rs::auth_keyboard`, wrap the `responses` vector in `Zeroizing::new(Vec::with_capacity(prompts.len()))` while building answers and call `std::mem::take(&mut *responses)` right when handing it to `authenticate_keyboard_interactive_respond`, so any early rejection or error wipes every accumulated answer string before drop — done when: `cargo test -p conduit-ssh --locked` exits 0.

## Verify
```sh
cargo test -p conduit-vault -p conduit-ssh -p rusty-conduit-gui --locked && cargo test -p rusty-conduit-gui --test secret_leak_scan --locked && cargo clippy -p conduit-vault -p conduit-ssh -p rusty-conduit-gui --all-targets --locked -- -D warnings && python3 scripts/check-pure-rust-crypto.py
```

## Escalate when
- `Cargo.lock` change requires network access or modifies more than adding the `windows-sys 0.101.0` dependency entry to `conduit-vault` → stop, set Status: needs-human — reason: show `git diff Cargo.lock`.
- `BackupKey` deriving `Clone` or `Serialize`/`Deserialize` interacts unexpectedly with `impl Drop for BackupKey` (e.g. moving fields out of `BackupKey`) → stop, set Status: needs-human — reason: cite the compiler error.

## Log
- (append-only, one line per event)
- sub-task 1: keys.rs: P-256 scalar and `export_backup` JSON wrapped in `Zeroizing`; `Drop for BackupKey` zeroizes `private_key_openssh` (no compile conflict with Clone/Serialize/Deserialize)
- sub-task 2: store.rs: `create_with_keyring` saves `vault.bin` before the keyring write and removes the new file if the keyring refuses it; `atomic_write_bytes` closes and removes the temp file on write/sync/rename errors; 3 tests added
- sub-task 3: added `win_acl.rs` (`CreateFileW`, protected owner-only DACL, `CREATE_NEW`, share 0; `\\?\` form for paths near MAX_PATH, which `std::fs` handled before) and `conduit_vault::create_private_file`; used by `atomic_write_bytes` and the GUI `write_private_file` (now closes the temp file before the rename); Cargo.lock refreshed offline; 3 Windows-only tests added
- sub-task 4: chain.rs `auth_keyboard`: `responses` held in `Zeroizing<Vec<String>>` and handed to russh with `std::mem::take`
- Verify passed; phase done. The parts of the Verify block were run concurrently, each with its own exit code

## Evidence
- (append-only: command → observed result)
- `cargo test -p conduit-vault --locked keys` → exit 0; 13 unit + 3 rsa_import passed, 0 failed
- `cargo test -p conduit-vault --locked store::tests` → exit 0; 25 passed, 0 failed (new: a_failed_save_leaves_the_keyring_untouched, a_refused_keyring_write_removes_the_new_vault_file, a_failed_atomic_write_leaves_no_temp_file)
- `cargo metadata --offline` → exit 0; `git diff Cargo.lock` → one added line, ` "windows-sys 0.101.0",` under conduit-vault
- `cargo test -p conduit-vault -p rusty-conduit-gui --locked` → exit 0; conduit-vault 56+4+4+7, rusty-conduit-gui 187+6 passed, 0 failed, 2 ignored
- `cargo test -p rusty-conduit-gui --test secret_leak_scan --locked` → exit 0; 6 passed
- `python3 scripts/check-pure-rust-crypto.py` → exit 0; PURE_RUST_CRYPTO_OK
- `cargo clippy -p conduit-vault --all-targets --locked --offline --target x86_64-pc-windows-gnu -- -D warnings` → exit 0; `cargo test -p conduit-vault --lib --no-run` for the same target → exit 0 (linked only; the Windows tests have NOT been executed, no Windows host here)
- `cargo test -p conduit-ssh --locked` → exit 0; 61+14+2+6 passed, 0 failed
- Verify: `cargo test` for conduit-vault (71 passed, 2 ignored), conduit-ssh (83 passed), rusty-conduit-gui (193 passed) → exit 0 each; secret_leak_scan → exit 0, 6 passed; clippy `--all-targets -D warnings` on the three crates → exit 0; `check-pure-rust-crypto.py` → exit 0, PURE_RUST_CRYPTO_OK
