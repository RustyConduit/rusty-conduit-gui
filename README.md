# RustyConduit

**One desktop proxy app to map routes, block ads, and tunnel over SSH.**

[![Release](https://img.shields.io/github/v/release/RustyConduit/rusty-conduit-gui)](https://github.com/RustyConduit/rusty-conduit-gui/releases)
[![License](https://img.shields.io/badge/license-BSD--3--Clause-blue.svg)](LICENSE)
[![Website](https://img.shields.io/badge/website-rustyconduit.lazyway.io-2563eb)](https://rustyconduit.lazyway.io/)

[Download Releases](https://github.com/RustyConduit/rusty-conduit-gui/releases) · [Website](https://rustyconduit.lazyway.io/) · [User Guide](docs/USER-GUIDE.md) · [Blocklists Guide](https://github.com/RustyConduit/rusty-conduit-series/blob/main/docs/BLOCKLISTS.md) · [Development](docs/DEVELOPMENT.md) · [CLI Daemons](https://github.com/RustyConduit/rusty-conduit-series)

> [!IMPORTANT]
> **For development, testing, labs, and homelabs.** These tools are well tested and built
> with care, but nothing here is promised to be production-ready, and **inbound authentication is
> off by default**. Keep them on loopback or a private network you control.

---

## Live network topology & telemetry

<picture>
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-topology-light.webp">
  <img src="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-topology-dark.webp" alt="RustyConduit Network Overview showing aggregate throughput, active services, 1.2 million blocked domains, and an interactive Live Traffic Topology">
</picture>

One native system tray app and **Manage Window** for macOS, Windows, and Linux. Build local HTTP/HTTPS and SOCKS4/4a/5 **Proxies** whose traffic goes direct, through **SSH Tunnels**, through upstream proxies, or wherever **Auto Switch** rules send it—with live throughput sparklines, profile traffic breakdowns, and structured visual access logs.

## Auto Switch pipeline & Route Tester

<picture>
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-routing-light.webp">
  <img src="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-routing-dark.webp" alt="Auto Switch view with Routing Pipeline diagram, drag-ordered routing rules with inline live hit bars, and copyable listener chips">
</picture>

- **Visual Routing Pipeline:** Trace how connections flow from listeners through your global filter and ordered rules to upstreams, tunnels, `DIRECT`, or `BLOCKED`—synced live with the **Route Tester**.
- **Rules from real traffic:** Watch inline per-rule live hit bars, inspect recently routed sites, and add a host or subdomain rule in one click.
- **Failover chains & import/export:** Chain fallback upstreams, import AirSwitch / ZeroOmega `.bak` backups, and import or export clean `config.toml` files for the headless CLIs.

## Block ads, trackers, and malware for every app

<picture>
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-blocklists-light.webp">
  <img src="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-blocklists-dark.webp" alt="Filter tab showing 1.2 million blocked domains, cumulative HaGeZi Multi cards, and targeted lists">
</picture>

- **17 public GitHub blocklists:** Pick a cumulative **HaGeZi Multi** tier (Light to Ultimate) and layer targeted lists from HaGeZi, Steven Black, and AdGuard DNS—downloaded straight from GitHub and updated daily.
- **One-click exceptions:** **Recently blocked** shows which list blocked each site with frequency bars; click **Allow** to unblock it immediately without dropping open connections.
- **Big lists, tiny footprint:** Twelve lists merge into one deduplicated table (~2M names in ~25 MB of RAM) shared across every running Proxy. See [User Guide: Blocklists](docs/USER-GUIDE.md#blocklists).

## Visual SSH jump chains & port forwards

<picture>
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-tunnel-light.webp">
  <img src="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-tunnel-dark.webp" alt="SSH Tunnel Connection tab showing Local to Jump host to Staging bastion with host-key pin shields">
</picture>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-ports-light.webp">
  <img src="https://raw.githubusercontent.com/RustyConduit/rusty-conduit-series/main/site/img/gui/gui-ports-dark.webp" alt="SSH Tunnel Ports tab showing a Local -L forward with a 3-node schematic through SSH Conduit">
</picture>

- **Pure-Rust SSH, zero `~/.ssh`:** Built-in [`russh`](https://crates.io/crates/russh) engine needs no external `ssh` binary and never reads or writes `~/.ssh/config`, `~/.ssh/id_*`, `~/.ssh/known_hosts`, or `SSH_AUTH_SOCK`. An isolated OpenSSH worker is also available when you need `ProxyCommand`, GSSAPI, or hardware keys.
- **Jump chains & diagnostics:** Build `Local → Jump → Target` chains with per-hop host-key pin shields, **Test Chain** latency waterfalls, and 3-node schematics for `-L`, `-R`, and upstream-only proxy forwards.
- **Encrypted secret vault:** SSH keys, MITM CAs (with expiry countdown bars), and passwords live in `vault.bin` encrypted per record with XChaCha20-Poly1305, wrapped by your OS keyring and/or master password (Argon2id).
- **Opt-in access control:** Require a username and password from HTTP and SOCKS5 clients on a Proxy's **Listeners** tab, and block private and local networks on its **Filter** tab. See [User Guide: Access control](docs/USER-GUIDE.md#access-control).
- **Tray-first workflow:** Autostart on login (`--tray`), reconnect on wake from sleep, and native trays on macOS, Windows, and Linux (`ksni` StatusNotifierItem for XFCE, KDE, GNOME, and Waybar).

## Get it

Download installers and packages from **[Releases](https://github.com/RustyConduit/rusty-conduit-gui/releases)**:

- **macOS:** `.dmg` (Apple Silicon & Intel)
- **Windows:** `.msi` / `.exe` (`amd64` & `arm64`)
- **Linux:** `.deb`, `.rpm`, `.AppImage` (`amd64` & `arm64`)

Pair it in your browser with **[AirSwitch](https://airswitch.lazyway.io/)** to route chosen sites through RustyConduit in one click. Prefer headless binaries or Docker containers? See the **[RustyConduit CLI family](https://github.com/RustyConduit/rusty-conduit-series)**.

Built with Tauri v2, Svelte 5, and TypeScript over a UI-agnostic Rust workspace embedding [`rusty-conduit-engine`](https://github.com/RustyConduit/rusty-conduit-engine) (`v1.0.0-rc.1`). Replaces the earlier **Rusty Conduit (SSH)** app (`rusty-conduit-ssh-gui` `v0.1.0`; first launch migrates your vault and sessions automatically).

## Documentation

| Guide | What's inside |
| :--- | :--- |
| **[User Guide](docs/USER-GUIDE.md)** | Blocklists catalogue & coverage, client sign-in and private-network blocking, CLI flags (`--tray`, `--show`, `--safe-rendering`), tray behavior, import/export, backups, and upgrading from v0.1.0 |
| **[Development Guide](docs/DEVELOPMENT.md)** | Workspace layout, Linux/macOS/Windows prerequisites, running from source, and CI checks |
| **[Release Runbook](docs/RELEASING.md)** | Cutting releases, building installers, signing, bundle smoke tests, and upgrading from v0.1.0 |
| **[Blocklists & Server Recipes](https://github.com/RustyConduit/rusty-conduit-series/blob/main/docs/BLOCKLISTS.md)** | Detailed list breakdown, cron/Docker updaters, and cross-family use cases |
| **[TODO](docs/TODO.md)** | Open items and roadmap notes |

## License

BSD-3-Clause — see [LICENSE](LICENSE).
