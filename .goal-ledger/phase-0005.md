# phase-0005 — Filter tab: list picker

- Status: done
- Owner: executor
- Depends on: phase-0004
- Goal: Let the user pick lists on a Proxy's Filter tab, see their state, and press Update now.
- Done when: every command in `## Verify` exits 0.
- Pattern to follow: src-tauri/ui/src/lib/components/FilterEditor.svelte (chips, forms, errors) and src-tauri/ui/src/lib/components/ForwardPresetsSection.svelte (a list with live state)

## Context
`FilterEditor` is shared with Tunnels, which get no lists: the picker appears only when the new optional prop `lists` is passed, and Tunnels must look and behave exactly as before.
The mode must be stored, not guessed. For a Proxy: Disabled = `"off"` and no lists; Allowlist = `{ allow }` and no lists; Blocklist = `{ block }` plus lists; Blocklist + Exceptions = `{ block_except: { block, allow } }` plus lists, even when `block` is empty. A saved Proxy with `"off"` and lists shows as Blocklist. Switching to Disabled or Allowlist clears the lists in the draft; switching back in the same editor restores them, as the rules' stash already does.
Layout in the Blocklist modes: the card "Blocklists" comes first, then the user's own rules. Inside: **HaGeZi Multi**, "Pick one" (radio group with None), **HaGeZi Targeted** (checkboxes), **Other lists** (checkboxes). Each row: title, description, and a state text: `Not downloaded`, `Downloads when you save`, `Downloading…`, `198,106 names · updated 2 h ago`, or the error in the error color. A footer line says `Lists come from GitHub and update daily.` with an **Update now** button, and a link per group to the project's GitHub page through `openExternal`.
Numbers use `toLocaleString()`; times use the helpers in `format.ts`.

## Scope
- In: `src-tauri/ui/src/lib/components/BlockListPicker.svelte` (new), `src-tauri/ui/src/lib/components/FilterEditor.svelte`, `src-tauri/ui/src/lib/components/ProxyEditor.svelte`, `src-tauri/ui/src/lib/blockLists.ts` and `blockLists.test.ts` (new: pure helpers), `src-tauri/ui/src/lib/api.ts`, `stores.svelte.ts`, `mock.ts`, `validate.ts`, `validate.test.ts`, `format.ts`, `types.ts` (all in `src-tauri/ui/src/lib/`), `src-tauri/ui/src/app.css`, `src-tauri/ui/src/lib/components/ProxyRoutingTab.svelte` (only if the Route Tester needs the list title), `src-tauri/capabilities/default.json` (three GitHub URLs), `src-tauri/ui/dist`, `src-tauri/ui/DOX.md`
- Out: `src-tauri/src/`, `crates/`, Tunnel components

## Sub-tasks
1. [done] Put the mode rules above into pure functions in `blockLists.ts` (`filterMode`, `withMode`, `toggleList`, `stateText`) with tests for every mode, both switches back, and one Multi list at a time; use them in `ProxyEditor.svelte` and mirror the backend's list rules in `validate.ts` — done when: `(cd src-tauri/ui && npm test && npm run check)` exits 0.
2. [done] Add the API calls, the `block-lists-changed` listener and the store state; make `mock.ts` serve all 17 lists with one downloading, one failed and two ready, and simulate Update now — done when: `(cd src-tauri/ui && npm run check)` exits 0.
3. [done] Build `BlockListPicker.svelte` and place it as described; pass the chosen lists to Test host — done when: `(cd src-tauri/ui && npm run check && npm run build)` exits 0.
4. [done] Check it in a browser against `npm run dev` with Playwright (`NODE_PATH=$HOME/.agents/skills/pw-playwright-fieldkit/scripts/node_modules`, script outside the repo): pick, switch modes and back, keyboard only (Tab, arrows, Space), light and dark, window 900 and 640 wide without sideways scrolling, and a Tunnel's Filters tab without the picker; note each result in Evidence — done when: every item is noted as passed.
5. [done] Update `src-tauri/ui/DOX.md` (Proxy editor entry, stored-mode rule) and rebuild `dist` — done when: `(cd src-tauri/ui && npm run build) && git status --short src-tauri/ui/dist` shows only the built files.

## Verify
```sh
(cd src-tauri/ui && npm ci && npm run check && npm test && npm run build)
cargo test --locked -p rusty-conduit-gui
git diff --exit-code HEAD -- crates src-tauri/src
```

## Escalate when
- The stored mode cannot be shown for a Proxy saved by v1.3.0 → stop, set Status: needs-human — reason: the saved value.
- The backend rejects something the UI rules allow, or the reverse → stop, set Status: needs-human — reason: both rules.

## Log
- (append-only, one line per event)
- sub-task 1: `blockLists.ts` holds the mode, list and state rules; `ProxyEditor.svelte` stores the mode with them; `validate.ts` mirrors `check_block_lists`
- sub-task 2: API calls, the `block-lists-changed` listener, the store state, and a preview with 17 lists (Pro and Steven Black ready, Threat Intelligence Feeds downloading, Gambling failed) and a simulated Update now
- sub-task 3: `BlockListPicker.svelte` above the user's own rules in both Blocklist modes; Test host sends the chosen lists; three GitHub pages allowed in `capabilities/default.json`
- sub-task 4: checked in Chromium against `npm run dev`; fixed a state text that broke mid-word, and wrapped the Proxy editor's tab bar (scoped to `ProxyEditor.svelte`), which already scrolled sideways at 640 on every tab
- sub-task 5: updated `src-tauri/ui/DOX.md` (stored-mode contract, Proxy editor, tests) and rebuilt `dist`
- phase verified and closed

## Evidence
- (append-only: command → observed result)
- `(cd src-tauri/ui && npm test && npm run check)` → 126 tests pass, svelte-check 0 errors 0 warnings
- `(cd src-tauri/ui && npm run check)` → svelte-check 0 errors 0 warnings
- `(cd src-tauri/ui && npm run check && npm run build)` → 0 errors 0 warnings, built
- Playwright script outside the repo, 0 failures, no page errors. Pick: passed (one Multi list at a time, None, checkboxes, Test host, Update now, save then download). Switch modes and back: passed (lists and rules return, focus stays on the mode button). Keyboard only, Tab, arrows and Space: passed. Light and dark: passed. 900 and 640 wide without sideways scrolling: passed. Tunnel Filters tab without the picker: passed
- `(cd src-tauri/ui && npm run build) && git status --short src-tauri/ui/dist` → only `index.html` and the hashed assets
- Verify: `npm ci && npm run check && npm test && npm run build` → 0 errors 0 warnings, 126 tests pass, built; `cargo test --locked -p rusty-conduit-gui` → 187 passed, 0 failed; `git diff --exit-code HEAD -- crates src-tauri/src` → exit 0
