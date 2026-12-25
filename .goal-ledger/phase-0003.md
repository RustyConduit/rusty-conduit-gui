# phase-0003 — Proxies enforce their lists

- Status: done
- Owner: executor
- Depends on: phase-0001
- Goal: `ProxyManager` holds the shared `Blocklists`, applies each Proxy's selection to every routing state it builds, and remembers recently blocked hosts per Proxy.
- Done when: every command in `## Verify` exits 0.
- Pattern to follow: crates/conduit-runtime/src/proxy_manager.rs:680 (`compile_routing`) and crates/conduit-runtime/src/proxy_manager.rs:243 (`AccessRecordBuffer`)

## Context
`proxy_to_routing_input` stays free of the shared table; the manager sets `RoutingInput::blocklists` itself from `conduit_core::proxy_blocklist_policy`. Four places build a router: `compile_routing`, `override_state` (tray override: the lists must stay on), `test_route_live`, and the static `test_route` / `test_route_with_tunnels`, which have no table and therefore no lists. A list update needs no reload: the policy reads the shared table live.
Only real traffic is recorded as blocked: `compile_routing` and `override_state` attach an observer, the route testers never do.
Blocked hosts are browsing data: they stay in memory, are never logged by this code or written to disk, and are gone when the app quits.

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlockedHost { pub host: String, pub lists: Vec<String>, pub count: u64, pub last_seen: u64 /* unix ms */ }
/// The 100 most recently blocked hosts of one Proxy, newest first.
#[derive(Clone)] pub struct BlockedHosts { .. }  // new, record(&str, &[&str]), list() -> Vec<BlockedHost>, clear()

impl ProxyManager {
    pub fn with_blocklists(self, lists: Arc<Blocklists>) -> Self;  // called once, before any Proxy is added
    pub fn blocked_hosts(&self, id: ProxyId) -> Result<Vec<BlockedHost>, ProxyError>;
    pub fn clear_blocked_hosts(&self, id: ProxyId) -> Result<(), ProxyError>;
}
```

## Scope
- In: `crates/conduit-runtime/src/proxy_manager.rs`, `crates/conduit-runtime/src/blocked_hosts.rs` (new), `crates/conduit-runtime/src/lib.rs`, `crates/conduit-runtime/tests/blocklists.rs` (new), `crates/conduit-runtime/DOX.md`
- Out: `crates/conduit-runtime/src/tunnel_manager.rs`, every other crate, `src-tauri/`

## Sub-tasks
1. [done] Add `blocked_hosts.rs` with tests: a repeat raises `count` and moves the host to the front; the 101st host drops the oldest; `clear` empties — done when: `cargo test --locked -p conduit-runtime blocked_hosts` exits 0.
2. [done] Add `with_blocklists` (an `Arc<Blocklists>` in `Inner`; `new` keeps its signature and uses an empty one built from `block_list_ids()`), the per-slot `BlockedHosts`, the two methods, and one helper that sets the policy on a `RoutingInput`; use it in `compile_routing`, `override_state` and `test_route_live` as `## Context` says — done when: `cargo test --locked -p conduit-runtime` exits 0.
3. [done] Add `tests/blocklists.rs` with a running Proxy on loopback, imitating `tests/u2_tunnels_proxies.rs`: a listed host gets 403 and appears in `blocked_hosts` with its list id; an exception is not blocked; a second Proxy without lists reaches the same host; filling the list through `Blocklists::update` while the Proxy runs takes effect on the next request without a new `config_generation`; with a tray override set, the listed host is still blocked; `test_route_live` reports `blocked_by_filter` with the list id and adds nothing to `blocked_hosts` — done when: `cargo test --locked -p conduit-runtime --test blocklists` exits 0.
4. [done] Update `crates/conduit-runtime/DOX.md`: one Local Contract (every router the manager builds carries the Proxy's blocklists; blocked hosts stay in memory) and the Proxy manager Feature Map entry — done when: `rg -c locklist crates/conduit-runtime/DOX.md` prints a count.

## Verify
```sh
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked -p conduit-runtime
git diff --exit-code HEAD -- crates/conduit-core src-tauri
```

## Escalate when
- Another place builds a `Router` or `RoutingState` for a Proxy's traffic → stop, set Status: needs-human — reason: the place.

## Log
- (append-only, one line per event)
- added blocked_hosts.rs; a host is stored in lower case without a trailing dot, so repeats merge
- the manager holds the shared table and sets each Proxy's policy on its routers through one helper, Inner::set_blocklists
- added tests/blocklists.rs
- updated the crate's DOX.md; phase verified and closed

## Evidence
- (append-only: command → observed result)
- `cargo test --locked -p conduit-runtime blocked_hosts` → 3 passed; 0 failed
- `cargo test --locked -p conduit-runtime` → exit 0; 121 passed; 0 failed
- `cargo test --locked -p conduit-runtime --test blocklists` → 5 passed; 0 failed
- `rg -c locklist crates/conduit-runtime/DOX.md` → 3
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → exit 0
- `git diff --exit-code HEAD -- crates/conduit-core src-tauri` → exit 0
