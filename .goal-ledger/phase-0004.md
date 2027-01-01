# phase-0004 — Harden vault and SSH zeroization, save-before-keyring, temp cleanup, and Windows file ACLs (F-30)

- Status: ongoing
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
1. [todo] In `crates/conduit-vault/src/keys.rs`, wrap the `EcdsaP256` 32-byte scalar in `Zeroizing::new([0u8; 32])`, wrap `export_backup`'s serialized `json` vector in `Zeroizing::new(json)`, and implement `Drop for BackupKey` calling `self.private_key_openssh.zeroize()` — done when: `cargo test -p conduit-vault --locked keys` exits 0.
2. [todo] In `crates/conduit-vault/src/store.rs`, update `Vault::create_with_keyring` to call `vault.save()?` BEFORE `keyring.set_dek(&id, &dek)?` (removing `&vault.path` if `set_dek` returns an error so no orphan vault file is left behind), update `atomic_write_bytes` to remove `&tmp_path` on any write/sync/rename error, and add unit tests for both (a failing save leaves the keyring untouched; a failing `set_dek` removes the newly written vault file; a failed `atomic_write_bytes` leaves no `.tmp` file) — done when: `cargo test -p conduit-vault --locked store::tests` exits 0.
3. [todo] Add `[target.'cfg(windows)'.dependencies] windows-sys = { workspace = true }` to `crates/conduit-vault/Cargo.toml`, add `#[cfg(windows)] mod win_acl;` in `crates/conduit-vault/src/win_acl.rs` implementing `create_owner_only_file(path: &Path) -> io::Result<fs::File>` with `CreateFileW` (`GENERIC_WRITE`, share `0`, `SECURITY_ATTRIBUTES` with `D:P(A;;FA;;;<sid>)`, `CREATE_NEW`, `FILE_ATTRIBUTE_NORMAL`), expose `pub fn create_private_file(path: &Path) -> io::Result<fs::File>` from `crates/conduit-vault/src/lib.rs` (using `0o600` + `create_new(true)` on Unix and `win_acl::create_owner_only_file` on Windows), wire it into `conduit-vault/src/store.rs::atomic_write_bytes` and `src-tauri/src/controller/keys.rs::write_private_file`, and refresh `Cargo.lock` offline with `cargo metadata --offline` — done when: `cargo test -p conduit-vault -p rusty-conduit-gui --locked`, `cargo test -p rusty-conduit-gui --test secret_leak_scan --locked`, and `python3 scripts/check-pure-rust-crypto.py` exit 0.
4. [todo] In `crates/conduit-ssh/src/chain.rs::auth_keyboard`, wrap the `responses` vector in `Zeroizing::new(Vec::with_capacity(prompts.len()))` while building answers and call `std::mem::take(&mut *responses)` right when handing it to `authenticate_keyboard_interactive_respond`, so any early rejection or error wipes every accumulated answer string before drop — done when: `cargo test -p conduit-ssh --locked` exits 0.

## Verify
```sh
cargo test -p conduit-vault -p conduit-ssh -p rusty-conduit-gui --locked && cargo test -p rusty-conduit-gui --test secret_leak_scan --locked && cargo clippy -p conduit-vault -p conduit-ssh -p rusty-conduit-gui --all-targets --locked -- -D warnings && python3 scripts/check-pure-rust-crypto.py
```

## Escalate when
- `Cargo.lock` change requires network access or modifies more than adding the `windows-sys 0.101.0` dependency entry to `conduit-vault` → stop, set Status: needs-human — reason: show `git diff Cargo.lock`.
- `BackupKey` deriving `Clone` or `Serialize`/`Deserialize` interacts unexpectedly with `impl Drop for BackupKey` (e.g. moving fields out of `BackupKey`) → stop, set Status: needs-human — reason: cite the compiler error.

## Log
- (append-only, one line per event)

## Evidence
- (append-only: command → observed result)
