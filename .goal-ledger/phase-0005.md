# phase-0005 — Move CI to Node.js 26 LTS and current actions

- Status: needs-human — reason: actionlint reports errors that already exist on the baseline commit 38953b1: ".github/workflows/release.yml:136:9: shellcheck reported issue in this script: SC2086:info:3:19: Double quote to prevent globbing and word splitting" and ".github/workflows/release.yml:157:9: shellcheck reported issue in this script: SC2086:info:1:32: Double quote to prevent globbing and word splitting". Both unquoted variables look intended ($RUST_TARGETS and $STAGE_ARGS hold several words), and `run:` scripts are outside Scope. Add `-ignore SC2086` to the actionlint command in Verify, or allow a `# shellcheck disable=SC2086` comment in those two scripts?
- Owner: executor
- Depends on: phase-0004
- Goal: No workflow uses Node.js 22 or an action major that targets Node.js 20.
- Done when: the Verify block exits 0
- Pattern to follow: none

## Context
Current majors on 2026-12-24: actions/checkout v7, actions/setup-node v7, actions/setup-python v7, actions/upload-artifact v7, actions/download-artifact v8.
Swatinem/rust-cache v2 is current. Python has no LTS; use 3.14. The ubuntu-22.04 runner labels are phase-0006's job.

## Scope
- In: .github/workflows/ci.yml, .github/workflows/release.yml, README.md, DOX.md, scripts/validate-release-config.py (only if it checks a version that changed)
- Out: `runs-on` and `os:` values, `run:` scripts, everything else

## Sub-tasks
1. [done] Move the actions to the majors above, node-version to 26, and python-version to 3.14 in both workflows — done when: `git diff` shows only `uses:`, `node-version`, and `python-version` lines in them
2. [done] Update README.md and DOX.md where they name Node 22 or Python as a requirement — done when: `git grep -n 'Node 22\|Node.js 22' -- README.md DOX.md` finds nothing
3. [done] Record in Evidence any breaking change in those majors that touches an input used here, artifact names and paths above all — done when: Evidence has one line per action

## Verify
```sh
! grep -nE 'actions/(checkout|setup-node|setup-python|upload-artifact|download-artifact)@v[1-6]([^0-9]|$)|node-version: 22' .github/workflows/*.yml && docker run --rm -v "$PWD:/repo" --workdir /repo rhysd/actionlint:latest -ignore 'label "[a-z0-9.-]+" is unknown' && python3 scripts/validate-release-config.py
```

## Escalate when
- a change would alter a published file name → stop, set Status: needs-human — reason: the name before and after
- actionlint reports an error that already exists on the baseline commit → stop, set Status: needs-human — reason: the exact message

## Log
- (append-only, one line per event)
- sub-task 1: both workflows moved to the listed majors, Node 26, and Python 3.14
- sub-task 2: README.md and DOX.md name Node 26; "Python 3" stays, as it is still correct
- sub-task 3: compared action.yml and the major release notes of every action
- escalated at Verify: actionlint findings that already exist on the baseline

## Evidence
- (append-only: command → observed result)
- sub-task 1: `git diff -U0 -- .github` → only `uses:`, `node-version`, and `python-version` lines
- sub-task 2: `git grep -n 'Node 22\|Node.js 22' -- README.md DOX.md` → no match
- sub-task 3, checkout v4 → v7: inputs unchanged (path, persist-credentials). v6 keeps credentials in a separate file, not used here (persist-credentials: false); v7 blocks fork pull request checkouts under pull_request_target and workflow_run, which we do not use
- sub-task 3, setup-node v4 → v7: always-auth input removed, not used here. v5 and v6 add automatic npm caching from package.json's packageManager field; we set `cache: npm` ourselves. node-version, cache, cache-dependency-path unchanged
- sub-task 3, setup-python v5 → v7: python-version unchanged; no input we use changed. actions/python-versions has 3.14.11 for ubuntu 22.04 x64 and arm64, macOS arm64, and Windows x64
- sub-task 3, upload-artifact v4 → v7: name, path, and if-no-files-found unchanged. The new `archive` input defaults to true, so artifacts are still zipped and keep the names bundle-<name> and checksums; only `archive: false` would ignore `name`
- sub-task 3, download-artifact v4 → v8: pattern, path, and merge-multiple unchanged. The v5 path change affects only single downloads by ID, not pattern with merge-multiple. v8 fails on a digest mismatch, where it used to warn
- sub-task 3, all five run on Node.js 24 (`runs.using: node24`) and need runner 2.327.1 or later; Swatinem/rust-cache v2 is node24 too. No published file name changes
- Verify → exit 1 at actionlint 1.7.12: the two SC2086 findings in the Status line. The same command on a checkout of baseline 38953b1 → the same two findings
- actionlint with `-ignore SC2086` added → exit 0; `python3 scripts/validate-release-config.py` → exit 0, with PyYAML from a scratch virtual environment, since /usr/bin/python3 has none
- on python:3.14-slim: every scripts/*.py compiles with warnings as errors, and validate-release-config.py and release-version.py run
