# phase-0002 — Harden OpenSSH askpass, binary probe env_clear, and SOCKS ready grace (F-20, F-24, F-18, F-30)

- Status: done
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
1. [done] In `crates/conduit-openssh/src/askpass.rs`, update `run_askpass_client(prompt: Option<&str>)` to return `Err(AskpassError::NotPasswordPrompt)` when `prompt` is `None`, tighten `is_password_prompt(prompt: &str)` so it returns `false` when the lowercased prompt contains `"passphrase"`, `"new "`, `"retype"`, `"pin for"`, or `"enter pin"` (while still returning `true` for standard OpenSSH/PAM `"password"` prompts), and add unit tests covering `run_askpass_client(None)` and every newly-rejected prompt shape — done when: `cargo test -p conduit-openssh --locked askpass` exits 0.
2. [done] In `crates/conduit-openssh/src/askpass.rs` and `crates/conduit-openssh/src/env.rs`, zeroize askpass tokens on drop by implementing `Drop` for `Slot` (zeroizing `self.token`), calling `for t in &mut self.tokens { t.zeroize(); }` in `AskpassServer::drop`, and implementing `Drop` for `AskpassEnv` (zeroizing every `String` in `self.tokens`, plus zeroizing the comma-joined buffer in `build_child_env` or keeping `AskpassEnv` drop clean), and make `pub(crate) fn is_allowed(name: &OsStr) -> bool` visible to `crate::binary` — done when: `cargo test -p conduit-openssh --locked -- askpass env` exits 0.
3. [done] In `crates/conduit-openssh/src/binary.rs`, update `version_output(path: &Path)` to call `.env_clear()` and copy only environment variables where `crate::env::is_allowed(&name)` is true, and add a unit test (on Unix using `/bin/sh`) confirming an injected secret env var (e.g. `CONDUIT_PROBE_SECRET=canary`) is NOT visible to the probed binary while `PATH` still works — done when: `cargo test -p conduit-openssh --locked binary` exits 0.
4. [done] In `crates/conduit-openssh/src/supervisor.rs`, add `const SOCKS_READY_GRACE: Duration = Duration::from_millis(150);` and right after `probe_socks(socks_addr).await` returns `true` in `OpenSshSupervisor::start`, wait `SOCKS_READY_GRACE` and re-check `child.try_wait()?` (returning the classified error / `ProcessExited` if `ssh` exited during the grace window) before breaking out to publish `TunnelState::Ready(socks_addr)` — done when: `cargo test -p conduit-openssh --locked` (including `tests/openssh_loopback.rs`) exits 0.

## Verify
```sh
cargo test -p conduit-openssh --locked && cargo clippy -p conduit-openssh --all-targets --locked -- -D warnings
```

## Escalate when
- Changing `AskpassEnv` to implement `Drop` conflicts with any move/destructure of `AskpassEnv` fields outside `env.rs`/`askpass.rs` → stop, set Status: needs-human — reason: name the file and line.
- `tests/openssh_loopback.rs` fails due to `SOCKS_READY_GRACE` or missing `/usr/bin/ssh` → stop, set Status: needs-human — reason: report exact test output.

## Log
- (append-only, one line per event)
- sub-task 1: `run_askpass_client(None)` is refused and `is_password_prompt` rejects passphrase, password-change, retype and PIN prompts, with tests
- sub-task 2: `Slot`, `AskpassServer` and `AskpassEnv` zeroize their tokens on drop; `env::is_allowed` is `pub(crate)`; a test-only allocator probe checks the bytes are zero when freed
- sub-task 3: `version_output` starts `ssh -V` from an empty environment plus the allowlist in `env.rs`, with a test that runs a `/bin/sh` script as the binary
- sub-task 4: after the SOCKS probe answers, `OpenSshSupervisor::start` waits `SOCKS_READY_GRACE` and re-checks `child.try_wait()` through the loop's existing exit handling before publishing `Ready`; the test uses a fake `ssh` that exits while a foreign listener answers the probe

## Evidence
- (append-only: command → observed result)
- `cargo test -p conduit-openssh --locked askpass` → exit 0; 11 unit + 1 loopback (`single_hop_password_auth_via_askpass`) passed, 0 failed
- `cargo test -p conduit-openssh --locked -- askpass env` → exit 0; 16 unit + 1 loopback passed, 0 failed, including `askpass_tokens_are_wiped_on_drop` and `env_tokens_are_wiped_on_drop` (which also checks the probe reports an unwiped string)
- `cargo test -p conduit-openssh --locked binary` → exit 0; 10 passed, 0 failed, including `version_probe_hides_the_ambient_environment`; with `.env_clear()` temporarily removed that test fails, then restored
- `cargo test -p conduit-openssh --locked` → exit 0; 66 unit passed, 1 ignored (pre-existing helper); 7 loopback passed; with the grace temporarily removed `supervisor_is_not_ready_when_ssh_exits_during_the_grace_period` fails, then restored; 25 repeated unit-suite runs, 0 failures
- full `## Verify` block → exit 0: 66 unit + 7 loopback passed, clippy clean with -D warnings
- extra: `cargo test -p conduit-runtime --locked --test openssh_tunnels` → exit 0, 9 passed; `cargo check -p conduit-openssh --all-targets --locked --target x86_64-pc-windows-gnu` → exit 0
