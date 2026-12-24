# GOAL — Refresh dependencies, actions, and the Linux build base

## Goal
- Goal ID: 20261224-dependency-refresh
- Outcome: The app builds on current stable dependencies and engine v0.8.1, CI uses Node.js 26 LTS and current actions, Linux packages are built in an Ubuntu 22.04 container instead of the retiring ubuntu-22.04 runners, and vaults, key backups, and keyring entries from v1.1.3 keep working.
- Done when: the Full verification command exits 0, pull request CI is green on Linux, macOS, and Windows without Node.js 20 warnings, and crates/conduit-vault/tests/format_compat.rs passes with its v1.1.3 fixtures unchanged.
- Goal status: executing
- Goal status meaning: drafting | approved | executing | blocked-on-human | in-review | awaiting-acceptance | completed | abandoned
- Last completed phase: phase-0001

## Execution
- Execution mode: delegated
- Planner tier: Claude Opus 5.6 (plans, runs phases 0001, 0004, and 0006, reviews, accepts for the user)
- Executor tier: claude --model opus --effort medium via the herdr-subagent skill
- Full verification: cargo clippy --workspace --all-targets --locked -- -D warnings && cargo test --workspace --locked && cargo test -p rusty-conduit-gui --test secret_leak_scan --locked && python3 scripts/check-pure-rust-crypto.py && python3 scripts/validate-release-config.py && (cd src-tauri/ui && npm ci && npm run check && npm test && npm run build && npm audit) && CONDUIT_IPC_FIXTURES_DIR="$PWD/src-tauri/ui/src/lib" cargo test -p rusty-conduit-gui --lib --locked commands::tests::every_ && (cd src-tauri/ui && npm run check)

## Git
- Repository: yes
- Strategy: isolated-branch
- Starting branch: main
- Work branch: goal/20261224-dependency-refresh
- Baseline commit: 38953b1ac41a6372f7fa897f2cf77808f520f895
- Starting upstream at start: origin/main@38953b1ac41a6372f7fa897f2cf77808f520f895
- Work upstream at start: none

## Phases
- [done] phase-0001 — Lock the vault and backup file formats
- [needs-human — reason: `npm run check` fails with 105 Svelte deprecation warnings since svelte 5.62.0, and clippy fails on Tauri 2.13's deprecated `icon_as_template` (src-tauri/src/tray_tauri.rs:148); both fixes need source files outside Scope. Decide: (a) hold svelte at ~5.61.1 or migrate 24 .svelte files; (b) add tray_tauri.rs to Scope, and say switch to `icon_templated` or allow(deprecated); (c) add src-tauri/ui/dist to Scope, since Verify rebuilds it; (d) accept typescript 6.0.3 instead of 7.1.2] phase-0002 — Move to engine v0.8.1, current Tauri, and current UI packages
- [todo] phase-0003 — Update the SSH, file watching, Windows, and keyring libraries
- [todo] phase-0004 — Update the vault's encryption libraries
- [todo] phase-0005 — Move CI to Node.js 26 LTS and current actions
- [todo] phase-0006 — Build Linux packages in an Ubuntu 22.04 container

## Handoff
- Current position: phase-0002 blocked on sub-task 3
- Next role: planner
- Next action: resolve phase-0002 blocker
- Last verified evidence: format_compat passes on the baseline, 4 of 4
- Blockers: `npm run check` fails with 105 Svelte deprecation warnings since svelte 5.62.0, and clippy fails on Tauri 2.13's deprecated `icon_as_template` (src-tauri/src/tray_tauri.rs:148); both fixes need source files outside Scope. Decide: (a) hold svelte at ~5.61.1 or migrate 24 .svelte files; (b) add tray_tauri.rs to Scope, and say switch to `icon_templated` or allow(deprecated); (c) add src-tauri/ui/dist to Scope, since Verify rebuilds it; (d) accept typescript 6.0.3 instead of 7.1.2

## Review
- Reviewed by: none
- Verification result: none
- Diff reviewed: none
- Findings: none

## Log
- created ledger with 6 phases; replaces the completed ledger 20261201-sidebar-ux (kept in Git history)
- user approved Gates A to C on 2026-12-24: everything upgraded to current versions (LTS where one exists), goal branch, pull request, merge by the planner once CI and Gate D pass. No release tag
- user decision 2026-12-24: Linux builds keep the glibc 2.35 floor
- planner completed phase-0001
- engine v0.8.1 tagged at 9aa1a7d396cfbcc099c7ee041b433ae2ecdf973a
- delegated phase-0002
- phase-0002 escalated: Svelte and Tauri deprecations need out-of-scope source changes
