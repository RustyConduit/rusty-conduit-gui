# phase-0006 — Build Linux packages in an Ubuntu 22.04 container

- Status: todo
- Owner: planner
- Depends on: phase-0005
- Goal: The Linux .deb, .rpm, and AppImage keep running on Ubuntu 22.04 and Debian 12 without the retiring runners.
- Done when: the Verify block exits 0 and pull request CI builds the Linux packages in the container
- Pattern to follow: the container build in rusty-conduit-engine's .github/workflows/cli-release.yml

## Context
GitHub stops supporting the Ubuntu 22.04 runners on 2027-04-17. The release workflow runs only on a tag, so a pull request must exercise the container build.
AppImage tools need FUSE, which containers lack; APPIMAGE_EXTRACT_AND_RUN=1 avoids it.

## Scope
- In: .github/workflows/ci.yml, .github/workflows/release.yml, scripts/validate-release-config.py, DOX.md, docs/RELEASING.md
- Out: source code, package metadata, published file names

## Sub-tasks
1. [todo] Move every ubuntu-22.04 job to ubuntu-26.04, in an ubuntu:22.04 container where it builds a shipped package — done when: no `runs-on` or `os:` names ubuntu-22.04
2. [todo] Make pull request CI build the Linux packages and check the newest glibc symbol against 2.35 — done when: actionlint passes
3. [todo] Build the packages in the container locally and compare names and dependencies with the v1.1.3 release — done when: Evidence lists them

## Verify
```sh
! grep -nE '(runs-on|os): *\[?ubuntu-22' .github/workflows/*.yml && docker run --rm -v "$PWD:/repo" --workdir /repo rhysd/actionlint:latest -ignore 'label "[a-z0-9.-]+" is unknown' && python3 scripts/validate-release-config.py
```

## Escalate when
- a package built in the container needs glibc newer than 2.35 → stop, set Status: needs-human — reason: the symbol and the file

## Log
- (append-only, one line per event)

## Evidence
- (append-only: command → observed result)
