# crates/conduit-runtime

Sub-root: Cargo workspace member crate `conduit-runtime`.

## Purpose
UI-agnostic supervisor over `rusty-conduit-engine`: runs Proxies and Tunnels with a state machine, hot reload, reconnect backoff, redacted logs, events, External TOML watching, and OS wake handling.

## Ownership
Owns everything under `crates/conduit-runtime/`. Inherits all root DOX rules and adds the local rules below. Data models come from `../conduit-core`, secrets from `../conduit-vault`, SSH from `../conduit-ssh` and `../conduit-openssh`. The Tauri shell (`../../src-tauri`) and tray drive this crate; it must not depend on them.

## Local Contracts
- Hot reload swaps a Proxy's `ArcSwap<RoutingState>` without dropping connections; non-reloadable changes (bind, ports, `max_connections`, client sign-in, MITM CA, log sinks) require a restart.
- A Proxy with `inbound_auth` starts only with its password from the vault. A missing, locked, or unusable record is an error, never a Proxy open to everyone.
- Each running Proxy has one `SelfLoopGuard` holding its listeners; every reload compiles its routing with that same guard, so `direct` never dials the Proxy itself.
- Test Upstream gets a draft, so it uses a password (vaulted, file, or environment) only when a saved Proxy or a Profile Library entry already sends that same source to the same `(kind, host, port, username)`. Otherwise it returns `UnsavedCredential` before dialing.
- Running Tunnels register an external dialer that Proxies reference as a `tunnel` upstream; a down Tunnel returns `NotConnected` so failover chains fall through.
- Every router built for a Proxy's traffic, tray overrides included, carries the Proxy's blocklists (`Inner::set_blocklists`) and reads the shared `Blocklists` table live, so a list update needs no reload. Hosts the lists refuse, and hosts a Proxy routes (`ObservedRouting`, noted when the route is chosen, not when the connection ends), stay in memory (`src/recent_hosts.rs`): never log them there or write them to disk. The Route Tester never records any.
- Secrets are resolved in memory only and redacted (`src/logs.rs`) before anything is stored or emitted.
- An External TOML merge keeps a profile's vaulted password only when its name and its endpoint tuple `(kind, host, port, username)` all still match, so an edited file cannot send the password to another upstream. Inline passwords in the file are never kept. The app's client sign-in stays; a file with an `[auth]` table is rejected while the Proxy has none.
- A linked file never makes the app use a new log path, password file, or password variable on its own. `toml_watcher.rs::unapproved_changes` compares it with the current Proxy: a log path must be the same, and a password source must belong to a profile with the same name, kind, host, port, and username. If anything is new, no part of the file is applied, and the changes wait in `ProxySnapshot.pending_external_toml` under an id. That id changes with the changes, so an approval covers only what was shown. Every caller of `merge_external_toml` must check `unapproved` before it uses the merged Proxy.
- The linked TOML file is read only through `toml_watcher.rs::read_bounded`: it must be a regular file (symlinks are followed) of at most 4 MiB. Anything else is reported as unreadable.
- No HTTP response or DNS caching; hostnames routed to a Tunnel or upstream proxy stay unresolved.
- Reconnect backoff resets only after a stable connection (`STABLE_UPTIME`).
- Wake listeners are best-effort, pure Rust or thin OS bindings, per platform in `Cargo.toml`.

## Verification
- `cargo test -p conduit-runtime` — includes loopback E2E suites; `tests/openssh_tunnels.rs` needs a real `ssh` client, and the MITM interception test in `tests/e2e_tunnels.rs` runs only on Linux.

## Feature Map
- **Tunnel manager** — supervises v2 Tunnels (hops, optional forward proxy/MITM, tunnel-level filtered dialers, reverse proxy (the engine's `ReverseProxy`, adapted in `src/reverse.rs`), port forwards, and in-process `-L` proxy forward dialers, which need no local listener) and exposes them as dialers. Start: `src/tunnel_manager.rs`. Files: `src/forward_dialer.rs`, `src/port_forward.rs`, `src/reverse.rs`, `src/backoff.rs`.
- **Proxy manager and hot reload** — runs every saved Proxy, compiles hot-swappable routing (including tunnel and `-L` proxy-forward upstreams), resolves vaulted upstream passwords, the client sign-in, and the MITM CA, applies each Proxy's selection of the shared blocklists, and remembers its recently blocked and routed hosts. Start: `src/proxy_manager.rs`. Files: `src/forward_dialer.rs`, `src/recent_hosts.rs`.
- **External TOML link mode** — follows a linked `rusty-conduit-switch` `config.toml` with `notify` file events on its parent directory (including Kubernetes `..data` symlink swaps; polling fallback where OS events are unavailable) and reloads on change, or holds the file until new log paths and password sources are approved. Start: `src/toml_watcher.rs`. Files: `src/proxy_manager.rs` (`apply_external_toml`).
- **Logs and events** — bounded, redacted per-session logs and the UI event bus. Start: `src/logs.rs`. Files: `src/events.rs`.
- **Wake reconnect** — OS resume-from-sleep listener. Start: `src/wake.rs`.
- **Process hardening** — keeps decrypted secrets out of core dumps. Start: `src/hardening.rs`.
- **Integration tests** — headless E2E of OpenSSH, blocklists, and Tunnels + Proxies on loopback. Start: `tests/u2_tunnels_proxies.rs`. Files: `tests/blocklists.rs`, `tests/e2e_tunnels.rs`, `tests/openssh_tunnels.rs`.

## Child DOX Index
- (none)
