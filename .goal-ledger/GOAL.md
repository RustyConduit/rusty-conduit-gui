# GOAL — Subscribed blocklists: GUI

## Goal
- Goal ID: 20261225-blocklists
- Outcome: On a Proxy's Filter tab the user picks HaGeZi, Steven Black and AdGuard DNS blocklists; the app downloads them from GitHub, refreshes them daily, shares one table between all Proxies, and shows which list blocked a host with an Allow button.
- Done when: Full verification exits 0; in the real app with an isolated HOME, ticking a list on a running Proxy downloads it and blocks a listed host with 403 while an exception and an unlisted host still work; and the Filter tab works in light and dark at the smallest window size.
- Goal status: completed
- Goal status meaning: drafting | approved | executing | blocked-on-human | in-review | awaiting-acceptance | completed | abandoned
- Last completed phase: phase-0007

## Execution
- Execution mode: delegated
- Planner tier: Claude Opus 5.6 (Claude Code, primary session)
- Executor tier: claude --model opus --effort medium via the herdr-subagent skill
- Full verification: cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo test --locked -p rusty-conduit-gui --test secret_leak_scan && python3 scripts/check-pure-rust-crypto.py && (cd src-tauri/ui && npm ci && npm run check && npm test && npm run build) && git diff --exit-code -- src-tauri/ui/dist

## Git
- Repository: yes
- Strategy: isolated-branch
- Starting branch: main
- Work branch: goal/20261225-blocklists
- Baseline commit: d3afe4303fcd1ef86e89bf3a3c519b7c541d701b
- Starting upstream at start: origin/main@d3afe4303fcd1ef86e89bf3a3c519b7c541d701b
- Work upstream at start: none

## Phases
- [done] phase-0001 — Engine pin, list catalogue and Proxy setting
- [done] phase-0002 — Download and store lists
- [done] phase-0003 — Proxies enforce their lists
- [done] phase-0004 — Controller, commands and daily refresh
- [done] phase-0005 — Filter tab: list picker
- [done] phase-0006 — Filter tab: blocked sites and Allow
- [done] phase-0007 — Import, export and docs

## Handoff
- Current position: completed
- Next role: planner
- Next action: none
- Last verified evidence: Full verification exit 0 (743 Rust and 132 UI tests); real-app check passed
- Blockers: none

## Review
- Reviewed by: planner (Claude Opus 5.6)
- Verification result: every Full verification command exits 0; in the real app (test identifier, isolated HOME, `--tray`) a Proxy with `hagezi-bypass` downloaded the list from GitHub and answered 403 for a listed host and its subdomain, over CONNECT and plain HTTP, while an exception, an unlisted host and a second Proxy without lists got 200; after a restart the first request was blocked from the stored copy, without a new download
- Diff reviewed: d3afe4303fcd1ef86e89bf3a3c519b7c541d701b..15b8a87, read phase by phase in full, except the mock data and generated `dist` (rebuilt byte for byte)
- Findings: none that need work. Known limits: until a newly picked list is downloaded it blocks nothing; the Filter tab was checked in Chromium with sample data, light and dark, down to 640 wide, not in the app's own WebKit window

## Log
- created ledger with 7 phases
- sibling of the engine ledger with the same Goal ID; the CLIs and the series repo follow
- user decisions (2026-12-25): lists only from GitHub; offer HaGeZi's 5 Multi and 10 Targeted lists, Steven Black and AdGuard DNS; first version on a Proxy's Filter tab, not on a Tunnel's own listener; off by default, nothing bundled; no custom URLs, no regex exceptions
- planner decisions: a list is downloaded only after a saved Proxy uses it; a refresh that shrinks a list below half or grows it above three times its size is refused unless the user pressed Update now; an unused list's file is deleted; blocked sites are kept in memory only
- planner finding: today a "Blocklist + Exceptions" filter whose block rules are all removed is saved as an allowlist, which then denies every other site; phase-0001 fixes this for Proxies because removing the last list would cause it too
- user approved the goal, the isolated branch and execution (Gates A to C) on 2026-12-25: "yes to all!"
- engine tag v0.9.0 is published
- delegated phase-0001
- phase-0001 blocked: the version check of sub-task 1 matches the out-of-scope frontend bundle
- planner answered phase-0001's escalation (the generated `dist` is excluded from its check) and delegated it again; planner reran clippy, 687 workspace tests and the crypto check on the pin change, all pass
- phase-0001 done: engine v0.9.0 pinned, list catalogue and `Proxy.block_lists` added, exceptions-only filters no longer deny other hosts
- planner accepted phase-0001: read the full diff, reran its Verify (701 tests passed, 0 failed, 3 ignored); amended phase-0004 (todo) so that the rule tester treats exceptions without block rules like a Proxy does
- delegated phase-0002
- phase-0002 done: new crate `conduit-blocklists` downloads the lists, stores them and fills the shared table
- planner accepted phase-0002: read the crate in full, reran its Verify plus all workspace tests (721 passed, 0 failed) and the network test; amended phase-0004 (todo): every sync runs in its own task, and autostart waits only until the stored copies are loaded
- delegated phase-0003
- phase-0003 done: running Proxies enforce their blocklists, overrides included, and remember recently blocked hosts in memory
- planner accepted phase-0003: read the full diff, reran clippy and all workspace tests (729 passed, 0 failed, 4 ignored), out-of-scope files unchanged; the only other router outside tests is a Tunnel's own listener, which gets no lists in this version
- delegated phase-0004
- phase-0004 blocked: the secret-leak scan test, outside the scope, needs the new `ControllerOptions` field
- planner answered phase-0004's escalation: `secret_leak_scan.rs` gets a fake that always fails; `BlocklistStore::open` creates no folder any more, so a fresh data folder stays empty and the v0.1.0 migration is not affected; phase-0004 delegated again
- phase-0004 done: the app downloads and refreshes the lists saved Proxies use, and serves their state, Update now and blocked hosts over IPC
- planner accepted phase-0004: read the full diff, reran its Verify and all workspace tests (738 passed, 0 failed, 4 ignored; IPC fixtures and svelte-check clean); the start-up wiring in `lib.rs` is only compiled so far, so Gate D checks it in the real app; accepted wording: HaGeZi lists are named with the prefix, such as "HaGeZi Normal", outside the picker
- delegated phase-0005
- phase-0005 done: blocklist picker on the Proxy Filter tab, stored filter mode, live list state, Update now
- planner accepted phase-0005: read the full diff, reran its Verify (187 Rust and 126 UI tests passed, `dist` rebuilds byte for byte), and looked at the Filter tab in the browser preview: light and dark at 900, dark at 640, no sideways scrolling; accepted the wrapping tab bar of the Proxy editor
- delegated phase-0006
- phase-0006 done: recently blocked sites with Allow on the Proxy Filter tab, and Include subdomains for exceptions
- planner accepted phase-0006: read the full diff, reran its Verify (187 Rust and 132 UI tests passed, `dist` rebuilds byte for byte), and tried Allow in the browser preview: exception added, mode switched, list kept
- delegated phase-0007
- phase-0007 blocked: the meaning of `allow` next to `block_lists` on import is not decided
- planner answered phase-0007's escalation: imported `allow` rules next to `block_lists` without `block` become exceptions, as in the CLIs; delegated again
- phase-0007 done: CLI import and export handle blocklists honestly, backups keep the list ids, README and DOX describe the feature
- planner accepted phase-0007: read the full diff and reran its Verify (743 passed, 0 failed, 4 ignored)
- Gate D passed; goal is awaiting the user's acceptance
- user accepted the goal on 2026-12-25 and chose one squashed commit; goal completed
