# phase-0002 — Harden OpenSSH askpass, binary probe env_clear, and SOCKS ready grace (F-20, F-24, F-18, F-30)

- Status: ongoing
- Owner: executor
- Depends on: phase-0001
- Goal: Reject missing/non-login prompts and zeroize tokens in `conduit-openssh` askpass, clear ambient env when probing `ssh -V`, and add a readiness settle grace check in `OpenSshSupervisor::start`.
- Done when: `conduit-openssh` unit, loopback, and clippy checks exit 0 with tests covering `None` prompt rejection, tightened prompt matching, token zeroization, `version_output` env isolation, and readiness grace behavior.
- Pattern to follow: `crates/conduit-openssh/src/askpass.rs:285-320`, `crates/conduit-openssh/src/env.rs:1-130`, `crates/conduit-openssh/src/binary.rs:160-190`, and `crates/conduit-openssh/src/supervisor.rs:430-465`.

## Context
- Do NOT run `cargo fmt`. Match surrounding style by hand.
- Keep `KbdInteractiveAuthentication` enabled so PAM-only servers continue working (zero UX impact); tighten `is_password_prompt` instead to reject passphrases, password-change prompts, and smartcard PIN prompts.
- Keep `openssh.ssh_socks_bind` warning-only as designed in `LoggingAdvancedTab.svelte` (zero UX impact); only harden readiness detection in `OpenSshSupervisor::start` with a brief settle grace (`SOCKS_READY_GRACE = Duration::from_millis(150)`) checking `child.try_wait()?` before publishing `TunnelState::Ready`.
- Preserve `AskpassServer::tokens(&self) -> &[String]` or update all internal callers (`supervisor.rs`, `askpass.rs` tests) cleanly without breaking `conduit-runtime` or `conduit-worker`. Implementing `Drop` on `Slot`, `AskpassServer`, and `AskpassEnv` to `.zeroize()` every token `String` keeps existing signatures intact while zeroizing on drop.

## Scope
- In: `crates/conduit-openssh/src/askpass.rs`, `crates/conduit-openssh/src/env.rs`, `crates/conduit-openssh/src/binary.rs`, `crates/conduit-openssh/src/supervisor.rs`
- Out: `crates/conduit-core/**`, `crates/conduit-runtime/**`, `src-tauri/**`, `DOX.md`

## Sub-tasks
1. [todo] In `crates/conduit-openssh/src/askpass.rs`, update `run_askpass_client(prompt: Option<&str>)` to return `Err(AskpassError::NotPasswordPrompt)` when `prompt` is `None`, tighten `is_password_prompt(prompt: &str)` so it returns `false` when the lowercased prompt contains `"passphrase"`, `"new "`, `"retype"`, `"pin for"`, or `"enter pin"` (while still returning `true` for standard OpenSSH/PAM `"password"` prompts), and add unit tests covering `run_askpass_client(None)` and every newly-rejected prompt shape — done when: `cargo test -p conduit-openssh --locked askpass` exits 0.
2. [todo] In `crates/conduit-openssh/src/askpass.rs` and `crates/conduit-openssh/src/env.rs`, zeroize askpass tokens on drop by implementing `Drop` for `Slot` (zeroizing `self.token`), calling `for t in &mut self.tokens { t.zeroize(); }` in `AskpassServer::drop`, and implementing `Drop` for `AskpassEnv` (zeroizing every `String` in `self.tokens`, plus zeroizing the comma-joined buffer in `build_child_env` or keeping `AskpassEnv` drop clean), and make `pub(crate) fn is_allowed(name: &OsStr) -> bool` visible to `crate::binary` — done when: `cargo test -p conduit-openssh --locked -- askpass env` exits 0.
3. [todo] In `crates/conduit-openssh/src/binary.rs`, update `version_output(path: &Path)` to call `.env_clear()` and copy only environment variables where `crate::env::is_allowed(&name)` is true, and add a unit test (on Unix using `/bin/sh`) confirming an injected secret env var (e.g. `CONDUIT_PROBE_SECRET=canary`) is NOT visible to the probed binary while `PATH` still works — done when: `cargo test -p conduit-openssh --locked binary` exits 0.
4. [todo] In `crates/conduit-openssh/src/supervisor.rs`, add `const SOCKS_READY_GRACE: Duration = Duration::from_millis(150);` and right after `probe_socks(socks_addr).await` returns `true` in `OpenSshSupervisor::start`, wait `SOCKS_READY_GRACE` and re-check `child.try_wait()?` (returning the classified error / `ProcessExited` if `ssh` exited during the grace window) before breaking out to publish `TunnelState::Ready(socks_addr)` — done when: `cargo test -p conduit-openssh --locked` (including `tests/openssh_loopback.rs`) exits 0.

## Verify
```sh
cargo test -p conduit-openssh --locked && cargo clippy -p conduit-openssh --all-targets --locked -- -D warnings
```

## Escalate when
- Changing `AskpassEnv` to implement `Drop` conflicts with any move/destructure of `AskpassEnv` fields outside `env.rs`/`askpass.rs` → stop, set Status: needs-human — reason: name the file and line.
- `tests/openssh_loopback.rs` fails due to `SOCKS_READY_GRACE` or missing `/usr/bin/ssh` → stop, set Status: needs-human — reason: report exact test output.

## Log
- (append-only, one line per event)

## Evidence
- (append-only: command → observed result)
