# RustyConduit

**A small, fast proxy app that blocks ads and trackers.** Pick your [blocklists](#blocklists), then point your browser or any other app at it.

It is one system tray app and **Manage Window** for the whole RustyConduit proxy family. Build local **Proxies** whose traffic goes direct, through **SSH Tunnels**, through other upstream proxies, or wherever **Auto Switch** rules send it. Save, run, autostart, and auto-reconnect them all at once, without touching `~/.ssh`.

Website: [rustyconduit.lazyway.io](https://rustyconduit.lazyway.io/), with guides and use cases for the whole family.

> [!IMPORTANT]
> **For development, testing, labs, and homelabs.** These tools are well tested and built
> with care, but nothing here is promised to be production-ready, and the proxies have **no
> inbound authentication**. Keep them on loopback or a private network you control.

Built with Tauri v2, Svelte 5, and TypeScript over a UI-agnostic Rust workspace that embeds the shared [`rusty-conduit-engine`](https://github.com/RustyConduit/rusty-conduit-engine) (pinned to its `v0.9.0` tag). It replaces the earlier **Rusty Conduit (SSH)** app (`rusty-conduit-ssh-gui` `v0.1.0`); see [Upgrading from v0.1.0](docs/RELEASING.md#8-upgrading-from-v010-rusty-conduit-ssh-gui).

## Features

- **Overview & live network topology.** A home dashboard showing aggregate throughput sparklines, active services, blocked-domain count, and an interactive **Live Traffic Topology** diagram linking local apps, Proxies, upstream servers, SSH Tunnels, Direct, and Blocked paths.
- **Blocklists.** Block ads, trackers, and malware sites in every app that uses the Proxy, with 17 lists from HaGeZi, Steven Black, and AdGuard. Pick a cumulative **HaGeZi Multi** tier and targeted lists with a live shield breakdown bar; the app updates them daily, shows what was blocked with frequency bars, and adds an exception in one click. See [Blocklists](#blocklists).
- **Proxies, Auto Switch pipeline, and Tunnels.** A Proxy is a local HTTP/HTTPS and SOCKS4/4a/5 listener with live throughput sparklines, profile traffic breakdowns, and copyable listener chips. A Tunnel is a saved SSH connection that Proxies can route through. Each Proxy runs in **Direct**, **Forward**, **Auto Switch** (visual Routing Pipeline, inline per-rule live hit bars, failover chains, and Route Tester), or **External TOML** mode.
- **Rules from real traffic & structured logs.** The Routing tab lists recently routed sites with profile swatches and one-click **Add rule**. The bottom log drawer parses proxy access entries into aligned visual columns with protocol/status badges and latency bars.
- **Live updates.** Blocklist updates and edits to a linked TOML file apply to a running Proxy without dropping open connections. Saving changes in the editor restarts the Proxy.
- **Import and export.** Import AirSwitch / ZeroOmega `.bak` files, and import or export `config.toml` for all three CLIs (`rusty-conduit`, `rusty-conduit-ssh`, `rusty-conduit-switch`). Secrets move into the vault and are never written out in plaintext. App backups use format v2, and v1 backups from v0.1.0 still import.
- **Two SSH engines.** The default is pure-Rust [`russh`](https://crates.io/crates/russh), with no external `ssh` binary. An opt-in OpenSSH engine runs in an isolated worker process for cases `russh` cannot cover (raw `extra_args`, custom `ProxyCommand`, GSSAPI, hardware keys).
- **Visual multi-hop jump chains & port forwards.** Build `Local → Jump 1 → … → Target` with per-hop host-key pin shields and **Test Chain** latency waterfalls, plus `-L` / `-R` / upstream-only port forwards shown as 3-node schematics.
- **Encrypted vault.** Secrets live in `vault.bin`, encrypted per record with XChaCha20-Poly1305 (with MITM CA expiry countdown bars). The vault key is wrapped by the OS keyring and/or a master password (Argon2id). It never falls back to plaintext.
- **Embedded scoped agent.** An in-app key store and per-session `ssh-agent`. Your own `SSH_AUTH_SOCK` is never read or leaked.
- **Zero `~/.ssh` dependence.** The app never reads or writes `~/.ssh/config`, `~/.ssh/id_*`, or `~/.ssh/known_hosts`. Host keys are pinned in an app-owned store. You can import a key from an OpenSSH `known_hosts` file once, by hand.
- **Cross-platform tray.** **PROXIES** and **TUNNELS** menu sections. Tauri's tray on Windows and macOS. On Linux, a pure-Rust [`ksni`](https://crates.io/crates/ksni) (D-Bus StatusNotifierItem) tray that works on XFCE (X11 and Wayland), KDE, GNOME with AppIndicator, and Waybar.
- **Autostart and reconnect.** Per-user login autostart (`--tray`), single instance, and reconnect on wake from sleep.
- **Smooth upgrade from v0.1.0.** The first launch moves the old app's vault, sessions, and settings to the new name. Linux packages and the Windows installer replace the old app.

## Blocklists

A Proxy can block the hosts on public blocklists. Pick lists on its **Filter** tab. The tab also shows which sites were blocked recently, and **Allow** adds an exception for one. Blocklists are off by default, and no list ships with the app.

| Source on GitHub | Lists | Licence |
| --- | --- | --- |
| [HaGeZi DNS Blocklists](https://github.com/hagezi/dns-blocklists) | 5 general lists, from Light to Ultimate, and 10 for single topics | [GPL-3.0](https://github.com/hagezi/dns-blocklists/blob/main/LICENSE) |
| [Steven Black hosts](https://github.com/StevenBlack/hosts) | Ads and malware | [MIT](https://github.com/StevenBlack/hosts/blob/master/license.txt) |
| [AdGuard DNS filter](https://github.com/AdguardTeam/AdGuardSDNSFilter) | Ads and trackers | [GPL-3.0](https://github.com/AdguardTeam/AdGuardSDNSFilter/blob/master/LICENSE) |

**What the app contacts.** It downloads the lists over HTTPS straight from `raw.githubusercontent.com`, not through your Proxies. It downloads a list once a saved Proxy uses it, checks it for a new version every day while the app runs, and also when you press **Update now**. Lists that no saved Proxy uses are not downloaded. Sites are checked against the lists on your computer.

**What is covered.**

- Only apps that use the Proxy are covered. Other traffic on your computer is not filtered.
- The lists hold host names. An app that resolves names itself and sends the Proxy an IP address is not covered. For SOCKS, use `socks5h://` where the app offers it, so that the Proxy gets the name.

- The lists block whole hosts, so ads that come from the site you are visiting still show. In a browser, the app works well next to a content blocker such as uBlock Origin.

To choose per site what your browser sends through a Proxy, use [AirSwitch](https://airswitch.lazyway.io/). The [blocklists guide](https://github.com/RustyConduit/rusty-conduit-series/blob/main/docs/BLOCKLISTS.md) describes each list and how to use them on a server.

> [!WARNING]
> **Going back to v1.3.0 or older:** if a Proxy has blocklists and exceptions but no rules of its own to block, those versions treat the exceptions as an allowlist and refuse every other site. Set the Proxy's **Global filter** to **Disabled** before you go back.

Backups keep your choice of lists, not the downloaded files. CLI `config.toml` files need list files of their own: an export names the lists and their URLs in its setup notes, and an import asks you to pick lists in the app.

## Workspace layout

| Path | Purpose |
| --- | --- |
| `crates/conduit-core` | Data model for Proxies and Tunnels, validation, engine config mapping, import/export, and atomic persistence |
| `crates/conduit-blocklists` | Downloads the subscribed blocklists from GitHub and keeps them on disk |
| `crates/conduit-vault` | Envelope-encrypted secret vault (`vault.bin`) |
| `crates/conduit-ssh` | `russh` multi-hop chain, host-key pinning, and scoped agent |
| `crates/conduit-openssh` | Isolated, opt-in OpenSSH engine and the `conduit-worker` binary |
| `crates/conduit-runtime` | Proxy and Tunnel managers over `rusty-conduit-engine`, state machine, hot reload, External TOML watcher, backoff, logs, events, and wake listener |
| `crates/conduit-tray` | UI-agnostic tray model and backends |
| `src-tauri` | Tauri v2 desktop shell (`rusty-conduit-gui` binary) |
| `src-tauri/ui` | Svelte 5 + TypeScript frontend |
| `scripts` | Build, release, and policy check scripts |
| `docs` | Master plan and release runbook |

## Prerequisites

- Rust stable, Node 26, and Python 3
- On Debian or Ubuntu:

  ```sh
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev \
    librsvg2-dev patchelf libdbus-1-dev libgtk-3-dev
  ```

`Cargo.toml` pulls `rusty-conduit-engine` by tag (`tag = "v0.9.0"`), so no sibling checkout is needed. Cargo fetches it on the first build. If Cargo's built-in Git client fails (for example behind a proxy), set `CARGO_NET_GIT_FETCH_WITH_CLI=true`.

## Development

Build the frontend, then run the app from the repository root:

```sh
(cd src-tauri/ui && npm ci && npm run build)
cargo run -p rusty-conduit-gui
```

Run the same checks as CI:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
(cd src-tauri/ui && npm run check && npm test && npm run build)
python3 scripts/check-pure-rust-crypto.py
python3 scripts/validate-release-config.py
```

## Command-line flags

| Flag | Effect |
| --- | --- |
| `--tray` | Start in the tray with no window. Login autostart uses this. |
| `--show` | Open the window even when `--tray` is given. |
| `--safe-rendering` | Turn off WebKitGTK compositing to work around rendering glitches on Linux. |
| `-h`, `--help` | Print usage and exit. |
| `-V`, `--version` | Print the version and exit. |

Launching the app while it is already running opens the existing window, unless the second launch uses `--tray` alone.

After you close the window, the app keeps running in the tray. To open the window again:

- **macOS:** click the app's Dock icon, open the app again from Finder or Launchpad, or choose **Open Manage Window…** in the menu-bar menu (which opens on any click).
- **Windows:** click or double-click the tray icon. Right-click it for the menu.
- **Linux:** click the tray icon. Right-click it for the menu.

## Documentation

- [`docs/RELEASING.md`](docs/RELEASING.md): cutting releases, building installers, signing, and smoke tests
- [`docs/TODO.md`](docs/TODO.md): open items

## License

BSD-3-Clause. See [`LICENSE`](LICENSE).
