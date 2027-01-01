# GOAL — GUI Zero-UX-Impact Security Hardening

## Goal
- Goal ID: 20270101-gui-zero-ux-security
- Outcome: Patch all verified zero-UX-impact security vulnerabilities and hardening gaps in `rusty-conduit-gui` (F-16, F-17, F-18, F-20, F-24, F-27, F-28, F-30, F-08) with regression tests and updated DOX contracts.
- Done when: All 6 phases pass their checks, affected `DOX.md` docs and `src-tauri/ui/dist` are up to date, and the full workspace verification suite exits 0 without touching formatting outside changed hunks.
- Goal status: executing
- Goal status meaning: drafting | approved | executing | blocked-on-human | in-review | awaiting-acceptance | completed | abandoned
- Last completed phase: phase-0005

## Execution
- Execution mode: delegated
- Planner tier: Antigravity (Gemini Neon High)
- Executor tier: herdr-subagent claude (opus, effort=high)
- Full verification: cargo clippy --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked && cargo test --workspace --locked && cargo test -p rusty-conduit-gui --test secret_leak_scan --locked && python3 scripts/check-pure-rust-crypto.py && (cd src-tauri/ui && npm run check && npm test && npm run build) && CONDUIT_IPC_FIXTURES_DIR="$PWD/src-tauri/ui/src/lib" cargo test -p rusty-conduit-gui --lib --locked commands::tests::every_ && (cd src-tauri/ui && npm run check)

## Git
- Repository: yes
- Strategy: isolated-branch
- Starting branch: main
- Work branch: goal/20270101-gui-zero-ux-security
- Baseline commit: a2a65dcb429408c81ebdba9f714e7d90d4fc551b
- Starting upstream at start: origin/main@a2a65dcb429408c81ebdba9f714e7d90d4fc551b
- Work upstream at start: none

## Phases
- [done] phase-0001 — Harden OpenSSH extra_args denylist, Host * fallback, -- separator, and Windows ProxyCommand checks (F-16, F-27)
- [done] phase-0002 — Harden OpenSSH askpass, binary probe env_clear, and SOCKS ready grace (F-20, F-24, F-18, F-30)
- [done] phase-0003 — Bind vaulted secrets to endpoint tuple in External TOML merge and bound file reads (F-17, F-28)
- [done] phase-0004 — Harden vault and SSH zeroization, save-before-keyring, temp cleanup, and Windows file ACLs (F-30)
- [done] phase-0005 — Pin GitHub Actions by SHA, drop release cache, and use HTTPS timestampUrl (F-08)
- [ongoing] phase-0006 — Update affected DOX docs and run full workspace verification

## Handoff
- Current position: phase-0006 executing
- Next role: executor
- Next action: finish phase-0006
- Last verified evidence: planner verified phase-0005 Verify block exit 0 (GUI_WORKFLOWS_OK, all external uses pinned by 40-char SHA, no rust-cache/npm-cache in release.yml, timestampUrl=https://timestamp.sectigo.com)
- Blockers: none

## Review
- Reviewed by: none
- Verification result: none
- Diff reviewed: none
- Findings: none

## Log
- created ledger with 6 phases
- user approved Gates A-C; created isolated branch goal/20270101-gui-zero-ux-security from main@a2a65dcb429408c81ebdba9f714e7d90d4fc551b
- began execution; delegated phase-0001 to herdr-subagent claude (opus, effort=high)
- phase-0001 done; its Verify block exits 0
- planner accepted phase-0001 and delegated phase-0002 to herdr-subagent claude (opus, effort=high)
- phase-0002 done; its Verify block exits 0
- planner accepted phase-0002 and delegated phase-0003 to herdr-subagent claude (opus, effort=high)
- phase-0003 done; its Verify block exits 0
- planner accepted phase-0003 and delegated phase-0004 to herdr-subagent claude (opus, effort=high)
- phase-0004 done; its Verify block exits 0
- planner accepted phase-0004 and delegated phase-0005 to herdr-subagent claude (opus, effort=high)
- phase-0005 escalated: https://timestamp.digicert.com does not accept connections; pins and cache removal are done
- planner resolved phase-0005 escalation: use verified https://timestamp.sectigo.com and remove `cache: npm` from release.yml `package`; re-delegated phase-0005 to open sub-gui-p5
- phase-0005 done; its Verify block exits 0
- planner accepted phase-0005 and delegated phase-0006 to herdr-subagent claude (opus, effort=high)
