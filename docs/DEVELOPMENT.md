# Development Guide

Building, running, and verifying **RustyConduit** from source.

- Back to [README](../README.md) · [User Guide](USER-GUIDE.md) · [Release Runbook](RELEASING.md)

---

## Workspace layout

| Path | Purpose |
| :--- | :--- |
| `crates/conduit-core` | Data model for Proxies and Tunnels, validation, engine config mapping, import/export, and atomic persistence |
| `crates/conduit-blocklists` | Downloads subscribed blocklists from GitHub and keeps them on disk |
| `crates/conduit-vault` | Envelope-encrypted secret vault (`vault.bin`) |
| `crates/conduit-ssh` | Pure-Rust `russh` multi-hop chain, host-key pinning, and scoped agent |
| `crates/conduit-openssh` | Isolated, opt-in OpenSSH engine and the `conduit-worker` binary |
| `crates/conduit-runtime` | Proxy and Tunnel managers over `rusty-conduit-engine`, state machine, hot reload, External TOML watcher, backoff, logs, events, and wake listener |
| `crates/conduit-tray` | UI-agnostic tray model and backends (`ksni` on Linux) |
| `src-tauri` | Tauri v2 desktop shell (`rusty-conduit-gui` binary) |
| `src-tauri/ui` | Svelte 5 + TypeScript frontend |
| `scripts` | Build, release, and policy check scripts |
| `docs` | User guide, development guide, release runbook, and open items |

---

## Prerequisites

- Rust stable, Node 26, and Python 3 (with PyYAML for `scripts/validate-release-config.py`)
- On Debian or Ubuntu:

  ```sh
  sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev \
    librsvg2-dev patchelf libdbus-1-dev libgtk-3-dev
  ```

`Cargo.toml` pulls `rusty-conduit-engine` by tag (`tag = "v1.0.0-rc.1"`), so no sibling checkout is required. Cargo fetches it on the first build. If Cargo's built-in Git client fails (for example behind a corporate proxy), set `CARGO_NET_GIT_FETCH_WITH_CLI=true`.

---

## Running from source

Build the frontend bundle, then launch the desktop app from the repository root:

```sh
(cd src-tauri/ui && npm ci && npm run build)
cargo run -p rusty-conduit-gui
```

To iterate on the Svelte UI in a browser using demo data (`src-tauri/ui/src/lib/mock.ts`) without touching any real vault or config:

```sh
cd src-tauri/ui && npm run dev
```

---

## Verification (CI gates)

Run the same checks as `.github/workflows/ci.yml` from the repository root:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
(cd src-tauri/ui && npm run check && npm test && npm run build)
python3 scripts/check-pure-rust-crypto.py
python3 scripts/validate-release-config.py
```

IPC contract check (verifies Rust command shapes against TypeScript fixtures):

```sh
CONDUIT_IPC_FIXTURES_DIR="$PWD/src-tauri/ui/src/lib" \
  cargo test -p rusty-conduit-gui --lib commands::tests::every_ \
  && (cd src-tauri/ui && npm run check)
```

> Do not run `cargo fmt` in this repository; CI does not enforce it and formatting differs from `rustfmt` defaults. Match the style of surrounding code by hand.
