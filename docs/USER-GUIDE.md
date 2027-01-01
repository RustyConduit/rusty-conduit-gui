# User Guide

Detailed reference for using the **RustyConduit** desktop app: blocklists, access control, tray behavior, command-line flags, import/export, and upgrades.

- Back to [README](../README.md) · [Development Guide](DEVELOPMENT.md) · [Family Docs & Recipes](https://github.com/RustyConduit/rusty-conduit-series/tree/main/docs)

> [!IMPORTANT]
> **For development, testing, labs, and homelabs.** **Inbound authentication is off by default** ([Access control](#access-control) turns it on). Keep listeners on `127.0.0.1` (the default) or a private network you control.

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

## Access control

- **Require sign-in** (Proxy, **Listeners** tab): apps must send a user name and password. It works for HTTP and SOCKS5 clients; SOCKS4 has no passwords, so SOCKS4 clients are refused. The password is kept in the encrypted vault, so a Proxy that needs it waits while the vault is locked and does not start when the password is gone. It travels unencrypted between the app and the Proxy, so it is no protection on a network you do not trust.
- **Block private/local networks** (Proxy, **Filter** tab): refuses loopback, private, link-local, and other local ranges. Allow rules then become exceptions to this block. With an **Allowlist** that means every public destination is allowed as well, so do not combine the two to restrict a Proxy to your list.
- A backup without secrets, and a CLI `config.toml`, do not carry the sign-in password. After restoring such a backup, set the password again. An imported `config.toml` with an `[auth]` table needs **Require sign-in** turned on by hand.

> [!WARNING]
> **Downgrading to v1.6.1 or older:** those versions do not know these two settings. Proxies then accept every client and reach private networks again.

### OpenSSH engine

- The ssh program must be `ssh`, or the full path of a program named `ssh` (`ssh.exe` on Windows). A wrapper script must start the real `ssh` with `exec`.
- The internal SOCKS bind must be a loopback address, such as `127.0.0.1`.
- **Extra arguments** cannot change the server or open forwards: `-p`, `-l`, `-L`, `-R`, `-D`, `-g`, `-X`, `-Y`, `-w`, and options such as `User`, `Port`, and `LocalForward` are refused. Set the port and user on the hop, and forwards on the **Ports** tab. If a Tunnel from an older version still has `-L` or `-R` there, that tab offers **Move here**; until you move or remove them, the Tunnel cannot be saved or started. Flags such as `-v` and options such as `Compression`, `ServerAliveInterval`, and `ConnectTimeout` still work.
- A server that takes a password only through a PAM (keyboard-interactive) prompt needs **Answer PAM prompts with the saved password** on that hop.

---

## Live updates, restarts, and backups

- **Live updates:** Daily blocklist refreshes and edits to a linked External TOML file apply to a running Proxy without dropping open connections. Saving edits inside the Manage Window restarts the edited Proxy.
- **Approving a linked file:** A linked file may name a log file, a `password_file`, or a `password_env` that the Proxy does not use yet, or send one to another server. The app then applies nothing from the file and keeps the last settings. The **Import / Export** tab shows each path or variable and where the password would go. **Approve** reads the file again and applies it; if it asks for something else by then, you are asked again. **Dismiss** keeps the current settings until the file changes or is read again, for example when the Proxy restarts.
- **Settings an import leaves out:** An app backup (encrypted or not) or a CLI `config.toml` may come from someone else, so it cannot choose programs, files, or environment variables on your computer. Custom ssh programs, extra ssh arguments, log files, password files, and password variables are left out, and so are External TOML links in backups. The import lists each one with its value, so you can set the ones you trust again. Restoring a backup over the same items keeps the values they already have.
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
