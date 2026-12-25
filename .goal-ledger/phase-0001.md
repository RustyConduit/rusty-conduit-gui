# phase-0001 — Engine pin, list catalogue and Proxy setting

- Status: done
- Owner: executor
- Depends on: none
- Goal: Pin engine v0.9.0, add the catalogue of offered lists and `Proxy.block_lists` to `conduit-core`, and make the filter mapping safe when only exceptions are left.
- Done when: every command in `## Verify` exits 0.
- Pattern to follow: crates/conduit-core/src/v2_mapping.rs:273 (`global_filter`) and crates/conduit-core/src/v2_validate.rs:244 (filter validation)

## Context
A Proxy stores catalogue ids, never URLs. `GlobalFilterConfig::BlockExcept` with an empty `block` list means "nothing of my own is blocked": it must never become an allowlist. Today `HostFilter::from_lists(allow, [])` makes it one, which denies every other site. The engine's `HostFilter::from_lists_with_blocklists(allow, block)` returns no filter in that case. `GlobalFilterConfig::Allow` keeps its meaning (deny everything else) and cannot be combined with lists.
Old configs have no `block_lists` key, so it defaults to empty and is not written when empty.
The engine API is in the pinned crate's `src/blocklist.rs` (`Blocklists`, `BlocklistPolicy`, `BlocklistError`).

New module `crates/conduit-core/src/block_lists.rs`, exported from `lib.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockListGroup { HageziMulti, HageziTargeted, Other }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BlockListInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub group: BlockListGroup,
    /// Path under https://raw.githubusercontent.com/
    pub path: &'static str,
    pub homepage: &'static str,
}
pub const BLOCK_LISTS: &[BlockListInfo];
pub fn block_list(id: &str) -> Option<&'static BlockListInfo>;
/// Every catalogue id, in order: the names for `Blocklists::new`.
pub fn block_list_ids() -> Vec<String>;
```

Entries, in this order. HaGeZi paths are `hagezi/dns-blocklists/main/wildcard/<file>-onlydomains.txt`, homepage `https://github.com/hagezi/dns-blocklists`:

| id | title | file | description |
|---|---|---|---|
| `hagezi-light` | Light | `light` | Relaxed blocking of ads and trackers |
| `hagezi-normal` | Normal | `multi` | Relaxed to balanced blocking |
| `hagezi-pro` | Pro | `pro` | Balanced blocking |
| `hagezi-pro-plus` | Pro++ | `pro.plus` | Balanced to aggressive blocking |
| `hagezi-ultimate` | Ultimate | `ultimate` | Aggressive blocking; may break sites |
| `hagezi-tif` | Threat Intelligence Feeds | `tif` | Malware, phishing and scam sites; a large list |
| `hagezi-fake` | Fake | `fake` | Fake shops, scams and rip-offs |
| `hagezi-popupads` | Pop-Up Ads | `popupads` | Annoying and malicious pop-ups |
| `hagezi-bypass` | DoH/VPN/Tor/Proxy Bypass | `doh-vpn-proxy-bypass` | Encrypted DNS, VPN, Tor and proxy services, Tailscale included |
| `hagezi-nosafesearch` | Safesearch not supported | `nosafesearch` | Search engines without Safesearch |
| `hagezi-dyndns` | Dynamic DNS | `dyndns` | Dynamic DNS services, such as duckdns.org |
| `hagezi-hoster` | Badware Hoster | `hoster` | Free hosting often used for malware |
| `hagezi-piracy` | Anti Piracy | `anti.piracy` | Piracy sites |
| `hagezi-gambling` | Gambling | `gambling` | Gambling sites; a large list |
| `hagezi-social` | Social Networks | `social` | Facebook, Reddit, X and others |

The first five are `HageziMulti`, the other ten `HageziTargeted`. Then two `Other` entries: `stevenblack`, "Steven Black", path `StevenBlack/hosts/master/hosts`, homepage `https://github.com/StevenBlack/hosts`, "Ads and malware; blocks exact names only"; and `adguard-dns`, "AdGuard DNS filter", path `AdguardTeam/AdGuardSDNSFilter/gh-pages/Filters/filter.txt`, homepage `https://github.com/AdguardTeam/AdGuardSDNSFilter`, "Ads and trackers; draws on EasyList and EasyPrivacy".
Planner answer: `src-tauri/ui/dist` is generated and stays Out here; its About page keeps saying v0.8.2 until phase-0005 rebuilds it. The pin changes already committed are accepted; finish sub-task 1 by running its check, then go on.

## Scope
- In: `Cargo.toml`, `Cargo.lock`, `crates/conduit-core/src/block_lists.rs` (new), `crates/conduit-core/src/lib.rs`, `crates/conduit-core/src/v2_model.rs`, `crates/conduit-core/src/v2_validate.rs`, `crates/conduit-core/src/v2_mapping.rs`, and the lines naming the engine version `v0.8.2` in `DOX.md`, `README.md`, `docs/RELEASING.md`, `.github/workflows/ci.yml`, `.github/workflows/release.yml`; other files only where a `Proxy { .. }` literal needs the new field
- Out: `crates/conduit-core/src/toml_io.rs` behaviour, `crates/conduit-core/src/mapping.rs`, `src-tauri/ui/`, app version files

## Sub-tasks
1. [done] Change the engine tag to `v0.9.0` in `Cargo.toml` and in every line `rg -n 'v0\.8\.2' --hidden -g '!target' -g '!Cargo.lock' -g '!.goal-ledger' -g '!.git' -g '!src-tauri/ui/dist'` prints, then run `cargo update -p rusty-conduit-engine`; if the lockfile diff also changes other packages, restore those lines — done when: `cargo check --workspace --locked` exits 0 and that `rg` prints nothing.
2. [done] Add `block_lists.rs` with tests: 17 entries, unique ids, unique paths, every path free of `..` and spaces, 5 in `HageziMulti`, and `Blocklists::new(block_list_ids())` succeeds — done when: `cargo test --locked -p conduit-core block_lists` exits 0.
3. [done] Add `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub block_lists: Vec<String>` to `Proxy` after `filter`, with a doc comment, and to `Default`; test that a config without the key loads and that an empty one is not written — done when: `cargo test --locked -p conduit-core v2_model` exits 0.
4. [done] In `validate_proxy_with_tunnels`, reject an unknown id (`unknown blocklist "x"`), a repeated id, more than one `HageziMulti` list (`pick only one HaGeZi Multi list`), and `GlobalFilterConfig::Allow` with rules together with any list (`Allowlist mode already blocks everything else; blocklists cannot be combined with it`), each a new `ProxyValidateError` variant with a test — done when: `cargo test --locked -p conduit-core v2_validate` exits 0.
5. [done] In `global_filter`, map `BlockExcept` through `from_lists_with_blocklists`; add `pub fn proxy_blocklist_policy(proxy: &Proxy, lists: &Arc<Blocklists>) -> Result<Option<BlocklistPolicy>, MappingError>`: `None` without lists, otherwise the Proxy's known ids selected, with the `BlockExcept` allow rules as exceptions; ids missing from `lists.names()` are left out. Tests: exceptions only never deny an unrelated host; an exception wins over a list; two Proxies with different lists on one `Blocklists` differ — done when: `cargo test --locked -p conduit-core v2_mapping` exits 0.

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 scripts/check-pure-rust-crypto.py
```

## Escalate when
- The engine tag `v0.9.0` does not exist or lacks an API named above → stop, set Status: needs-human — reason: what is missing.
- An existing test expects `BlockExcept` with an empty `block` to deny other hosts → stop, set Status: needs-human — reason: the test.

## Log
- (append-only, one line per event)
- started; engine tag changed to v0.9.0 in the 6 in-scope files and Cargo.lock; restored an unrelated getrandom line `cargo update` had changed in the lockfile
- escalated on sub-task 1: its `rg` check also matches the tracked frontend bundle, which is out of scope; sub-tasks 2 to 5 not started
- planner answered the escalation: the `rg` check of sub-task 1 now excludes `src-tauri/ui/dist`, which phase-0005 rebuilds; phase returned to todo
- sub-task 1 finished: its check passes with the planner's exclusion
- sub-task 2 finished
- sub-task 3 finished (the Proxy literal in migrate_v2.rs needed the new field)
- sub-task 4 finished
- sub-task 5 finished
- phase verified and closed; `crates/conduit-core/DOX.md` is outside this scope and is updated in phase-0007

## Evidence
- (append-only: command → observed result)
- `cargo check --workspace --locked` → exit 0; Cargo.lock diff is only the rusty-conduit-engine version and source lines
- sub-task 1 `rg` for v0.8.2 → one remaining match: src-tauri/ui/dist/assets/index-CFxEIAdw.js:5
- `cargo check --workspace --locked` → exit 0; the sub-task 1 `rg` → no output
- `cargo test --locked -p conduit-core block_lists` → test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 166 filtered out
- `cargo test --locked -p conduit-core v2_model` → test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 157 filtered out
- `cargo test --locked -p conduit-core v2_validate` → test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 149 filtered out
- `cargo test --locked -p conduit-core v2_mapping` → test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 161 filtered out
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → exit 0
- `cargo test --workspace --locked` → exit 0; 701 passed, 0 failed, 3 ignored
- `python3 scripts/check-pure-rust-crypto.py` → PURE_RUST_CRYPTO_OK
