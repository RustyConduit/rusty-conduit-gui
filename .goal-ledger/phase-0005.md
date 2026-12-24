# phase-0005 — Move CI to Node.js 26 LTS and current actions

- Status: ongoing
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
1. [ongoing] Move the actions to the majors above, node-version to 26, and python-version to 3.14 in both workflows — done when: `git diff` shows only `uses:`, `node-version`, and `python-version` lines in them
2. [todo] Update README.md and DOX.md where they name Node 22 or Python as a requirement — done when: `git grep -n 'Node 22\|Node.js 22' -- README.md DOX.md` finds nothing
3. [todo] Record in Evidence any breaking change in those majors that touches an input used here, artifact names and paths above all — done when: Evidence has one line per action

## Verify
```sh
! grep -nE 'actions/(checkout|setup-node|setup-python|upload-artifact|download-artifact)@v[1-6]([^0-9]|$)|node-version: 22' .github/workflows/*.yml && docker run --rm -v "$PWD:/repo" --workdir /repo rhysd/actionlint:latest -ignore 'label "[a-z0-9.-]+" is unknown' && python3 scripts/validate-release-config.py
```

## Escalate when
- a change would alter a published file name → stop, set Status: needs-human — reason: the name before and after
- actionlint reports an error that already exists on the baseline commit → stop, set Status: needs-human — reason: the exact message

## Log
- (append-only, one line per event)

## Evidence
- (append-only: command → observed result)
