# GOAL — GUI Zero-UX-Impact Security Hardening

## Goal
- Goal ID: 20270101-gui-zero-ux-security
- Outcome: Patch all verified zero-UX-impact security vulnerabilities and hardening gaps in `rusty-conduit-gui` (F-16, F-17, F-18, F-20, F-24, F-27, F-28, F-30, F-08) with regression tests and updated DOX contracts.
- Done when: All 6 phases pass their checks, affected `DOX.md` docs and `src-tauri/ui/dist` are up to date, and the full workspace verification suite exits 0 without touching formatting outside changed hunks.
- Goal status: executing
- Goal status meaning: drafting | approved | executing | blocked-on-human | in-review | awaiting-acceptance | completed | abandoned
- Last completed phase: phase-0004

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
- [needs-human — reason: sub-task 2 requires timestampUrl 'https://timestamp.digicert.com', but that host does not accept connections on port 443 (4 attempts: connect failed/timed out; port 80 open and returns a Granted RFC 3161 reply; HTTPS to www.digicert.com and github.com works). Making the change would likely break signed Windows release builds. Should the plan keep http://timestamp.digicert.com (and fix Done when, sub-task 2 and Verify), or name another timestamp server that supports HTTPS?] phase-0005 — Pin GitHub Actions by SHA, drop release cache, and use HTTPS timestampUrl (F-08)
- [todo] phase-0006 — Update affected DOX docs and run full workspace verification

## Handoff
- Current position: phase-0005 needs-human
- Next role: planner
- Next action: resolve phase-0005 blocker
- Last verified evidence: planner verified phase-0004 Verify block exit 0 (conduit-vault + conduit-ssh + rusty-conduit-gui + secret_leak_scan + clippy + PURE_RUST_CRYPTO_OK + x86_64-pc-windows-gnu check)
- Blockers: sub-task 2 requires timestampUrl 'https://timestamp.digicert.com', but that host does not accept connections on port 443 (4 attempts: connect failed/timed out; port 80 open and returns a Granted RFC 3161 reply; HTTPS to www.digicert.com and github.com works). Making the change would likely break signed Windows release builds. Should the plan keep http://timestamp.digicert.com (and fix Done when, sub-task 2 and Verify), or name another timestamp server that supports HTTPS?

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
