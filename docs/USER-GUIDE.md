# User Guide

Detailed reference for using the **RustyConduit** desktop app: blocklists, tray behavior, command-line flags, import/export, and upgrades.

- Back to [README](../README.md) · [Development Guide](DEVELOPMENT.md) · [Family Docs & Recipes](https://github.com/RustyConduit/rusty-conduit-series/tree/main/docs)

> [!IMPORTANT]
> **For development, testing, labs, and homelabs.** The proxies have **no inbound authentication**. Keep listeners on `127.0.0.1` (the default) or a private network you control.

---

## Blocklists

A Proxy can block hosts on public blocklists. Pick lists on its **Filter** tab. The tab also shows which sites were blocked recently with proportional frequency bars, and **Allow** adds an exception in one click. Blocklists are off by default, and no list ships bundled with the app.

| Source on GitHub | Lists | Licence |
| :--- | :--- | :--- |
| [HaGeZi DNS Blocklists](https://github.com/hagezi/dns-blocklists) | 5 cumulative general lists (Light to Ultimate) and 10 targeted topic lists | [GPL-3.0](https://github.com/hagezi/dns-blocklists/blob/main/LICENSE) |
| [Steven Black hosts](https://github.com/StevenBlack/hosts) | Ads and malware | [MIT](https://github.com/StevenBlack/hosts/blob/master/license.txt) |
| [AdGuard DNS filter](https://github.com/AdguardTeam/AdGuardSDNSFilter) | Ads and trackers | [GPL-3.0](https://github.com/AdguardTeam/AdGuardSDNSFilter/blob/master/LICENSE) |

### What the app contacts

The app downloads subscribed lists over HTTPS straight from `raw.githubusercontent.com`, not through your Proxies. It downloads a list once a saved Proxy uses it, checks for a new version every day while the app runs, and refreshes on demand when you press **Update now**. Lists that no saved Proxy uses are never downloaded. Host matching runs locally on your computer.

### What is covered

- Only apps configured to use the Proxy are filtered; other traffic on your computer is untouched.
- Blocklists match host names. An app that resolves DNS itself and sends the Proxy a raw IP address is not matched. For SOCKS, use `socks5h://` (or `--socks5-hostname`) so the Proxy receives the host name.
- Blocklists refuse whole hosts, so first-party ads served from the site you are visiting still load. In a browser, RustyConduit pairs well with a content blocker such as uBlock Origin.
- To choose per site what your browser routes through a Proxy, use [AirSwitch](https://airswitch.lazyway.io/).

For the full list descriptions and server/Docker setups, see the [Blocklists guide](https://github.com/RustyConduit/rusty-conduit-series/blob/main/docs/BLOCKLISTS.md).

> [!WARNING]
> **Downgrading to v1.3.0 or older:** if a Proxy has blocklists and exceptions but no custom block rules of its own, v1.3.0 and older treat the exceptions as an allowlist and refuse every other site. Set the Proxy's **Global filter** to **Disabled** before downgrading.

---

## Live updates, restarts, and backups

- **Live updates:** Daily blocklist refreshes and edits to a linked External TOML file apply to a running Proxy without dropping open connections. Saving edits inside the Manage Window restarts the edited Proxy.
- **CLI import and export:** Import or export `config.toml` for all three CLIs (`rusty-conduit`, `rusty-conduit-ssh`, `rusty-conduit-switch`), and import AirSwitch / ZeroOmega `.bak` files. Secrets move into the encrypted vault (`vault.bin`) and are never written out in plaintext.
- **Blocklists on export/import:** App backups (format v2; v1 backups from v0.1.0 also import) preserve your list selections without duplicating downloaded list files. CLI `config.toml` files require list files on disk: an export names the lists and URLs in its setup notes, and an import prompts you to pick lists in the app.

---

## Command-line flags

| Flag | Effect |
| :--- | :--- |
| `--tray` | Start in the system tray with no window. Login autostart uses this flag. |
| `--show` | Open the Manage Window even when `--tray` is given. |
| `--safe-rendering` | Turn off WebKitGTK compositing to work around rendering glitches on Linux. |
| `-h`, `--help` | Print usage and exit. |
| `-V`, `--version` | Print the version and exit. |

Launching the app while an instance is already running focuses the existing Manage Window, unless the second launch passes `--tray` alone.

---

## Reopening the Manage Window from the tray

Closing the Manage Window keeps your Proxies and Tunnels running in the system tray. To open the window again:

- **macOS:** Click the app's Dock icon, launch the app from Finder or Launchpad, or choose **Open Manage Window…** in the menu-bar icon menu (opens on any click).
- **Windows:** Click or double-click the tray icon. Right-click it for the menu.
- **Linux:** Click the tray icon. Right-click it for the menu. (Uses pure-Rust `ksni` StatusNotifierItem for XFCE on X11/Wayland, KDE, GNOME with AppIndicator, and Waybar.)

---

## Upgrading from v0.1.0 (`rusty-conduit-ssh-gui`)

RustyConduit replaces the earlier **Rusty Conduit (SSH)** app (`rusty-conduit-ssh-gui` `v0.1.0`). On first launch, it automatically migrates your old vault, sessions, and settings to the new app name, and Linux packages and the Windows installer replace the old package cleanly. See [Upgrading from v0.1.0](RELEASING.md#8-upgrading-from-v010-rusty-conduit-ssh-gui) for full details.
