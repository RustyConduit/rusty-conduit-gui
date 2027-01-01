# crates/conduit-core

Sub-root: Cargo workspace member crate `conduit-core`.

## Purpose
UI-agnostic data model for Proxies and Tunnels (plus the legacy v1 session model, kept only as migration input): validation, mapping into `rusty-conduit-engine` option types, import/export of external formats, and atomic JSON persistence.

## Ownership
Owns everything under `crates/conduit-core/`. Inherits all root DOX rules and adds the local rules below. Secrets storage is owned by `../conduit-vault`; running Tunnels and Proxies is owned by `../conduit-runtime`.

## Local Contracts
- Pure data and logic: no network, no process spawning, no UI code. Other crates and `src-tauri` depend on this one, so it must not depend on them.
- Profiles reference secrets only by opaque vault UUIDs; never store secret values in models.
- Validation mirrors the `rusty-conduit` CLI family's `FATAL` config rules; keep it aligned with the engine version pinned in the workspace `Cargo.toml`.
- OpenSSH `extra_args` go through one check, `validate.rs::validate_extra_args`, for v1 sessions and Tunnels alike; `../../src-tauri/ui/src/lib/validate.ts` mirrors it, so change both together. It rejects:
  - the flags in `DENIED_SHORT_FLAGS` (`-F -J -i -O -S -A -a -W -I -E`, and the endpoint, forwarding, X11, and tun flags `-p -l -L -R -D -g -X -Y -w`), standalone, with an attached value, or inside a cluster;
  - the `ssh_config` options in `DENIED_OPTIONS`, in any letter case: proxy, command, include, known-hosts, and control-socket options, identity, agent, and certificate options (`IdentitiesOnly`, `CertificateFile`), PKCS#11 and security-key providers (`PKCS11Provider`, `SecurityKeyProvider`), endpoint and host-key options (`HostName`, `User`, `Port`, `HostKeyAlias`, `VerifyHostKeyDNS`), and forwarding options (`LocalForward`, `RemoteForward`, `DynamicForward`, `GatewayPorts`, `ClearAllForwardings`, `ForwardX11`, `ForwardX11Trusted`, `Tunnel`, `TunnelDevice`);
  - `--`, and any bare positional token that is not the value of the flag before it, because `ssh` would read it as the host.
- `Proxy.inbound_auth` names a vault `password` record. Its limits come from the engine's `InboundAuth`, checked in `v2_validate.rs`. `Proxy.block_private_networks` adds the engine's `private_network_rules` in `v2_mapping.rs::proxy_filter`; as in the CLIs, the `allow` rules of any filter mode are then exceptions, so an allowlist no longer denies public destinations.
- `validate_tunnel` refuses an `openssh.ssh_socks_bind` that is not loopback: that listener has no filters, sign-in, or logs.
- `known_hosts_import.rs` only parses text it is handed; it never opens `~/.ssh/known_hosts`.
- `toml_io.rs` mirrors each CLI's `FileConfig` shape and rejects unknown keys, as the CLIs do. Per-rule `RoutingRule::bypass_mitm` round-trips as `bypass_mitm = true` in `rusty-conduit-switch`'s `[[routing.rules]]`. `error_page` is accepted on import with a warning (the app serves its built-in page) and never exported.
- `import_cli_toml` never takes a program, `ssh` argument, file path, or environment variable from a file: it drops `[ssh] bin`, `[ssh] extra_args`, `http_access_log`, `socks_log`, `password_file`, and `password_env`, and lists each with its value in the warnings. `import_rusty_conduit_switch_toml` keeps them, only for External TOML link mode, which asks the user first (`../conduit-runtime`).
- A CLI's `block_lists` names list files, which the app cannot use: import accepts the key with a warning, and export never writes it but names each list with its URL in a setup note. As in the CLIs, `allow` next to a non-empty `block_lists` and without `block` holds exceptions (`BlockExcept` with an empty `block`), never an allowlist. Export writes no `allow` for such a filter and lists the exceptions in a note.
- A CLI's `[auth]` table (client sign-in) is only reported on import, with `SwitchTomlImport::requires_client_auth` set; its password is never read into memory. Export writes the user name and `password_env = "CONDUIT_CLIENT_PASSWORD"`, so the CLI refuses to start until it is set. `block_private` maps to `block_private_networks`; under `[reverse]` it becomes the plain CIDR rules.
- `rusty-conduit-ssh` password files (`[ssh] password_file`, `[ssh.jump_password_files]`) are never read: import lists each as a setup note, and export names the matching option in the note for a hop with a vault password.
- Export never writes a synthetic `@tunnel:` / `@forward:` target, which no CLI accepts. `rusty-conduit-ssh` export takes a default of exactly one `@tunnel:<id>` (or a legacy `tunnel` profile). `rusty-conduit-switch` export renames each synthetic target to profile `tunnel-<tunnel id>` / `forward-<forward id>` in routing and composite slots, and writes it as a commented placeholder (`socks5 127.0.0.1:1080` for a tunnel; the forward's `http`/`socks5` listener for a forward) plus a setup note.
- MITM upstream TLS verification (`MitmUpstreamTlsMode`: `strict` / `allowlist` / `insecure_all`) maps to the engine's `UpstreamTlsVerification` in `mapping.rs::mitm_upstream_tls`; an empty allowlist verifies strictly. `MitmConfig::bypass_hosts` (hosts never intercepted) maps to `MitmOptions::bypass_hosts` via `mapping.rs::mitm_bypass_hosts` for v1 sessions, Tunnels, and Proxies. `insecure_hosts` and `bypass_hosts` entries must parse as `FilterRule`s whenever MITM is active. `[mitm] insecure` / `insecure_hosts` / `bypass_hosts` are written on export for every CLI; on import MITM stays off (its CA is in the Vault), so they are only reported as warnings.
- A `PortForward` with `port: 0` opens no listener. Only a `Local` forward with a proxy protocol may use it (Proxies dial it through the tunnel in-process); every consumer of a listen port checks `PortForward::listens()` first, and exports never write port 0.
- Every write in `storage.rs` is atomic (temp file, `sync_all`, rename).

## Verification
- `cargo test -p conduit-core`
- `cargo clippy -p conduit-core --all-targets -- -D warnings`

## Feature Map
- **v1 session model** — legacy `SessionProfile` (migration input only; `AppConfig.sessions` is read, never written), host, filter, and log models; validation; mapping into `EngineConfig` (Tunnels reuse it). Start: `src/model.rs`. Files: `src/validate.rs`, `src/mapping.rs`, `src/lib.rs`.
- **v2 Tunnel / Proxy model** — `Tunnel` (with optional forward proxy, filters, MITM, and `-L` proxy-tagged forwards), `Proxy`, `UpstreamProfile` (including `tunnel-forward` targets), and routing (the engine's routing config types under the GUI's names, written in full by `serialize_routing_full`); validation; mapping into engine `RoutingInput` / `EngineConfig`. Start: `src/v2_model.rs`. Files: `src/v2_validate.rs`, `src/v2_mapping.rs`, `src/model.rs`.
- **Blocklist catalogue** — ids, titles, groups, GitHub paths, and homepages of the lists a Proxy can subscribe to. A Proxy stores ids, never URLs. Start: `src/block_lists.rs`. Files: `src/v2_validate.rs` (`check_block_lists`), `src/v2_mapping.rs` (`proxy_blocklist_policy`).
- **v1 → v2 data migration** — one-way split of each v1 session into a Tunnel and a Proxy, at any schema version (v0.1.0 files and sessions a v0.2 beta saved into schema-2 files), on load and on backup import. Start: `src/migrate_v2.rs`.
- **Atomic persistence** — `config.json` and app-owned `known_hosts.json`. Start: `src/storage.rs`.
- **CLI `config.toml` import/export** — for `rusty-conduit`, `rusty-conduit-ssh`, and `rusty-conduit-switch`. Start: `src/toml_io.rs`.
- **AirSwitch / ZeroOmega / SwitchyOmega `.bak` import** — browser-extension backups into a v2 Proxy through the engine's importer (`rusty_conduit_engine::import`: nested SwitchProfile / VirtualProfile / rule-list flattening), keeping AirSwitch colors, extracting inline passwords for the Vault, and warning about every profile it does not import on its own. Start: `src/airswitch_import.rs`.
- **Manual known_hosts import** — parse an OpenSSH `known_hosts` file the user picked. Start: `src/known_hosts_import.rs`.

## Child DOX Index
- (none)
