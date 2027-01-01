# phase-0001 — Harden OpenSSH extra_args denylist, Host * fallback, -- separator, and Windows ProxyCommand checks (F-16, F-27)

- Status: done
- Owner: executor
- Depends on: none
- Goal: Close OpenSSH `extra_args` RCE/file-write/positional-escape gaps in Rust and TypeScript validators, add a defensive `Host *` stanza and `--` target separator in `conduit-openssh`, and reject unsafe Windows `ProxyCommand` path characters.
- Done when: `conduit-core`, `conduit-openssh`, and frontend unit/type/build checks pass with regression tests covering all new rejections and `src-tauri/ui/dist` is rebuilt.
- Pattern to follow: `crates/conduit-core/src/validate.rs:248-295` (`DENIED_SHORT_FLAGS`, `DENIED_OPTIONS`, `denylisted_flag`), `src-tauri/ui/src/lib/validate.ts:119-175`, and `crates/conduit-openssh/src/config.rs:107-191`.

## Context
- Do NOT run `cargo fmt`: per root `DOX.md`, the repo is not rustfmt-formatted and CI does not run it. Match surrounding style by hand.
- Keep `-p`, `-l`, `-L`, `-R` allowed in `extra_args` so existing tests (`validate.rs:647-649`, `validate.test.ts:227,249`) and `PortForwardsTab.svelte`'s forward-flag migration UX remain unaffected.
- In `conduit-openssh/src/config.rs`, put the defensive `Host *` stanza at the END of `render_config_for` so OpenSSH's first-match-wins applies per-hop `Host rc-...` blocks first and `conduit-worker.rs::hop_alias_from_config`'s `.nth(hop)` still indexes `Host rc-...` blocks identically.
- On Unix (`windows == false`), `config_quotes_shell_and_token_characters_in_paths` expects `100%` in a Unix path to keep working via `%%` escaping; apply the trailing-backslash and Windows shell metacharacter rejections only when `windows == true`.

## Scope
- In: `crates/conduit-core/src/validate.rs`, `crates/conduit-core/src/v2_validate.rs`, `crates/conduit-openssh/src/config.rs`, `crates/conduit-openssh/src/supervisor.rs`, `crates/conduit-openssh/src/bin/conduit-worker.rs`, `src-tauri/ui/src/lib/validate.ts`, `src-tauri/ui/src/lib/validate.test.ts`, `src-tauri/ui/dist/**`
- Out: `PortForwardsTab.svelte`, `LoggingAdvancedTab.svelte`, `export.rs`, `import_export.rs`, `toml_io.rs`, `Cargo.toml`, `DOX.md`

## Sub-tasks
1. [done] In `crates/conduit-core/src/validate.rs`, add `"I"` and `"E"` to `DENIED_SHORT_FLAGS`, add `"PKCS11Provider"`, `"SecurityKeyProvider"`, `"IdentitiesOnly"`, `"CertificateFile"`, `"HostName"`, `"HostKeyAlias"`, and `"VerifyHostKeyDNS"` to `DENIED_OPTIONS`, reject `"--"` in `denylisted_flag` returning `Some("--")`, and add `pub(crate) fn validate_extra_args(args: &[String]) -> Result<(), ValidateError>` that checks each token with `denylisted_flag` and rejects bare positional tokens not starting with `'-'` unless preceded by a flag whose final character is in `VALUE_FLAGS` with no attached value (returning `ValidateError::IsolationDenylist { flag: "positional", arg }`), then call `validate_extra_args` from both `validate` (`validate.rs`) and `validate_tunnel` (`v2_validate.rs`) — done when: unit tests in `validate.rs` and `v2_validate.rs` verify `-I`, `-E`, all 7 new options, `"--"`, and bare positional tokens (e.g. `evil.example.com`, `["-v", "evil.example.com"]`) are rejected while `-o Compression=yes`, `-p 2222`, `-p2222`, `-lFoo`, `-c aes256-gcm@openssh.com`, and `-vvv` still pass.
2. [done] In `src-tauri/ui/src/lib/validate.ts`, mirror the exact additions to `DENIED_SHORT_FLAGS` (`"I"`, `"E"`), `DENIED_OPTIONS` (`"PKCS11Provider"`, `"SecurityKeyProvider"`, `"IdentitiesOnly"`, `"CertificateFile"`, `"HostName"`, `"HostKeyAlias"`, `"VerifyHostKeyDNS"`), and `"--"` in `denylistedFlag`, add matching bare-positional rejection in `opensshErrors` (skipping tokens immediately following a standalone `-<VALUE_FLAG>` or cluster ending in a `VALUE_FLAG`), add unit tests in `src-tauri/ui/src/lib/validate.test.ts`, and rebuild `src-tauri/ui/dist` with `npm run build` — done when: `(cd src-tauri/ui && npm run check && npm test && npm run build)` exits 0.
3. [done] In `crates/conduit-openssh/src/config.rs`, append a defensive `Host *` stanza at the end of `render_config_for` setting `UserKnownHostsFile <known_hosts>`, `GlobalKnownHostsFile none`, `StrictHostKeyChecking yes`, `IdentitiesOnly yes`, `IdentityAgent none`, `IdentityFile none`, `ControlMaster no`, `ControlPath none`, `UpdateHostKeys no`, and `ForwardAgent no`; also introduce `check_path_for(path: &str, windows: bool)` used by `proxy_command` and `quote_path_for` so when `windows == true` paths ending in `\` or containing any of `&`, `|`, `^`, `>`, `<`, `%`, `;`, or `` ` `` return `Err(ConfigError::InvalidPath(...))` — done when: unit tests in `config.rs` verify the `Host *` fallback (including via real `/usr/bin/ssh -G` on Unix for an unknown host alias) and Windows path rejection of trailing `\` and each metacharacter while existing Unix `%` quoting test still passes.
4. [done] In `crates/conduit-openssh/src/supervisor.rs` and `crates/conduit-openssh/src/bin/conduit-worker.rs`, pass `.arg("--")` immediately before `.arg(&target_alias)` in `OpenSshSupervisor::start` and before `.arg(alias)` in `hop_proxy` — done when: `cargo test -p conduit-openssh --locked` (including `tests/openssh_loopback.rs`) passes cleanly.

## Verify
```sh
cargo test -p conduit-core -p conduit-openssh --locked && cargo clippy -p conduit-core -p conduit-openssh --all-targets --locked -- -D warnings && (cd src-tauri/ui && npm run check && npm test && npm run build)
```

## Escalate when
- `src-tauri/ui/node_modules` is missing and `npm ci` cannot run offline → stop, set Status: needs-human — reason: frontend dependencies unavailable for `npm run build`.
- Any existing test in `conduit-core`, `conduit-openssh`, or `src-tauri/ui` conflicts with rejecting bare positional tokens in `extra_args` → stop, set Status: needs-human — reason: name the conflicting test and ask for planner direction.

## Log
- (append-only, one line per event)
- sub-task 1: extended the Rust denylists, denied `--`, added `validate_extra_args` (tracks consumed values like getopt; a lone `-` is positional too), used by `validate` and `validate_tunnel`
- sub-task 2: mirrored the denylists, `--` and positional rejection in `validate.ts` (`positionalArgs`), added tests, rebuilt `src-tauri/ui/dist`
- sub-task 3: added the closing `Host *` stanza and `check_path_for` / `quote_path_for` in `config.rs`, with tests
- sub-task 4: `--` now precedes the target alias in `OpenSshSupervisor::start` and `hop_proxy`

## Evidence
- (append-only: command → observed result)
- `cargo test -p conduit-core --locked` → 189 passed; 0 failed (baseline 185)
- `(cd src-tauri/ui && npm run check && npm test && npm run build)` → exit 0; svelte-check 0 errors, 0 warnings; 149 tests pass, 0 fail
- `cargo test -p conduit-openssh --locked` → 60 unit passed, 1 ignored (pre-existing helper); 7 loopback passed; includes `real_ssh_applies_the_fallback_only_to_unknown_hosts` (/usr/bin/ssh -G), `config_rejects_unsafe_windows_paths` and the unchanged Unix `100%` test
- `cargo test -p conduit-openssh --locked` → 60 unit + 7 loopback passed, 0 failed (two-hop chain through `hop-proxy` included)
- full `## Verify` block → exit 0: conduit-core 189 passed, conduit-openssh 60 + 7 passed, clippy clean with -D warnings, svelte-check 0 errors, 149 frontend tests pass, dist built
