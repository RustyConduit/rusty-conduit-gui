# phase-0006 — Filter tab: blocked sites and Allow

- Status: done
- Owner: executor
- Depends on: phase-0005
- Goal: Show the sites a Proxy's lists blocked recently and let the user allow one with a click.
- Done when: every command in `## Verify` exits 0.
- Pattern to follow: src-tauri/ui/src/lib/components/LogDrawer.svelte (polling only while visible, per-row actions)

## Context
Lists do block legitimate sites, so finding and allowing one must take one click. The card "Recently blocked" sits below the lists, only for a saved Proxy that uses lists. While the Filter tab is visible and the Proxy runs, it polls `get_blocked_hosts` every 2 seconds. Each row: host, list titles, `×12` when more than once, time of the last block, and **Allow**.
**Allow** opens a small choice: `This site` (`<host>`) or `This site and its subdomains` (`<host>` and `*.<host>`). It adds the exception to the draft, switches Blocklist to Blocklist + Exceptions, keeps the lists, and does not save by itself; the note says `Added. Save to apply.` Rules already present are not added twice. When a list blocks a parent (host `a.ads.example.com`, rule on `ads.example.com`), the exception is for the host the user clicked, never the parent.
Adding an exception by hand gets the same help: a checkbox **Include subdomains** next to the exception field, on by default for a plain domain, hidden for IPs, CIDRs and `*.` rules.
Empty text: `Nothing blocked since the app started.`

## Scope
- In: `src-tauri/ui/src/lib/components/BlockedSites.svelte` (new), `src-tauri/ui/src/lib/components/FilterEditor.svelte`, `src-tauri/ui/src/lib/components/ProxyEditor.svelte`, and in `src-tauri/ui/src/lib/`: `blockLists.ts`, `blockLists.test.ts`, `api.ts`, `mock.ts`, `types.ts`; `src-tauri/ui/src/app.css`, `src-tauri/ui/dist`, `src-tauri/ui/DOX.md`
- Out: `src-tauri/src/`, `crates/`, Tunnel components (the checkbox appears only where `lists` is passed)

## Sub-tasks
1. [done] Add `exceptionsFor(host, includeSubdomains, existing)` to `blockLists.ts` with tests: a plain host, with subdomains, already present, upper case, an IP address — done when: `(cd src-tauri/ui && npm test)` exits 0.
2. [done] Build `BlockedSites.svelte` with the API calls and mock data (five hosts, one repeated), a Clear button, and polling that stops when the tab or window is hidden — done when: `(cd src-tauri/ui && npm run check)` exits 0.
3. [done] Add the checkbox to the exception form — done when: `(cd src-tauri/ui && npm run check && npm test)` exits 0.
4. [done] Check in a browser as in phase-0005 sub-task 4: Allow with both choices, the mode switch, the save note, no duplicate, keyboard only, light and dark, both widths; note each result in Evidence; update `src-tauri/ui/DOX.md` and rebuild `dist` — done when: every item is noted as passed.

## Verify
```sh
(cd src-tauri/ui && npm ci && npm run check && npm test && npm run build)
cargo test --locked -p rusty-conduit-gui
git diff --exit-code HEAD -- crates src-tauri/src
```

## Escalate when
- The card needs data the backend does not return → stop, set Status: needs-human — reason: what is missing.

## Log
- (append-only, one line per event)
- sub-task 1: `exceptionsFor` in `blockLists.ts`, plus `withException` (mode switch), `hasSubdomains` and `listName`, all tested
- sub-task 2: `BlockedSites.svelte` below the lists, the two API calls, five preview hosts, Clear; polls every 2 s only while the tab and window are visible and the Proxy runs, and loads once for a stopped Proxy
- sub-task 3: **Include subdomains** next to the exception field, on by default, only with `lists`, hidden for IPs, CIDRs and `*.` rules
- sub-task 4: checked in Chromium against `npm run dev`; replaced a class name that drew a global style's empty bar in the card header; updated `src-tauri/ui/DOX.md` and rebuilt `dist`
- phase verified and closed

## Evidence
- (append-only: command → observed result)
- `(cd src-tauri/ui && npm test)` → 132 pass, 0 fail
- `(cd src-tauri/ui && npm run check)` → svelte-check 0 errors 0 warnings
- `(cd src-tauri/ui && npm run check && npm test)` → 0 errors 0 warnings; 132 pass, 0 fail
- Playwright script outside the repo, final run 0 failures and no page errors. Allow with both choices: passed. Mode switch, lists and own rules kept: passed. Save note, gone after saving: passed. No duplicate: passed. Keyboard only (Enter, Tab, Space, Escape): passed. Light and dark: passed. 900 and 640 wide without sideways scrolling: passed. Polling stops for a hidden tab, a hidden window and a stopped Proxy: passed. Include subdomains: passed. Tunnel without the card and the checkbox: passed
- Verify: `npm ci && npm run check && npm test && npm run build` → 0 errors 0 warnings, 132 pass, built; `cargo test --locked -p rusty-conduit-gui` → 187 passed, 0 failed; `git diff --exit-code HEAD -- crates src-tauri/src` → exit 0
