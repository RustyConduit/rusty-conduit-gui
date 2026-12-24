# phase-0006 — Build Linux packages in an Ubuntu 22.04 container

- Status: done
- Owner: planner
- Depends on: phase-0005
- Goal: The Linux .deb, .rpm, and AppImage keep running on Ubuntu 22.04 and Debian 12 without the retiring runners.
- Done when: the Verify block exits 0 and a dry run of release.yml on the goal branch is green
- Pattern to follow: the container build in rusty-conduit-engine's .github/workflows/cli-release.yml

## Context
GitHub stops supporting the Ubuntu 22.04 runners on 2027-04-17. The release workflow normally runs only on a tag.
AppImage tools need FUSE, which containers lack; APPIMAGE_EXTRACT_AND_RUN=1 avoids it.
Proven locally on 2026-12-24 (arm64, v1.1.3 sources, Node.js 26.15.1): ubuntu:22.04 needs these packages beyond the workflow's list, because the runner image
had them: ca-certificates curl wget file git gcc g++ make pkg-config xz-utils python3 xdg-utils dpkg-dev, plus zstd for the caches. Without dpkg-dev the AppImage step fails with only
"failed to run linuxdeploy". The result: smoke test OK, .deb file list identical to v1.1.3, both binaries need GLIBC_2.34.
release.yml has a workflow_dispatch dry run that publishes nothing: use it on the goal branch to prove the real workflow on both architectures.

## Scope
- In: .github/workflows/ci.yml, .github/workflows/release.yml, scripts/validate-release-config.py, DOX.md, docs/RELEASING.md
- Out: source code, package metadata, published file names

## Sub-tasks
1. [done] Move every ubuntu-22.04 job to ubuntu-26.04, in an ubuntu:22.04 container where it builds a shipped package — done when: no `runs-on` or `os:` names ubuntu-22.04
2. [done] Check the newest glibc symbol of both packaged binaries against 2.35 in release.yml — done when: actionlint passes
3. [done] Run release.yml as a dry run on the goal branch and compare names and dependencies of the Linux packages with the v1.1.3 release — done when: the run is green and Evidence lists them

## Verify
```sh
! grep -nE '(runs-on|os): *\[?ubuntu-22' .github/workflows/*.yml && docker run --rm -v "$PWD:/repo" --workdir /repo rhysd/actionlint:latest -ignore 'label "[a-z0-9.-]+" is unknown' && python3 scripts/validate-release-config.py
```

## Escalate when
- a package built in the container needs glibc newer than 2.35 → stop, set Status: needs-human — reason: the symbol and the file

## Log
- (append-only, one line per event)
- planner: tried the container build locally ahead of the phase
- planner: the first dry run failed because GitHub mounts the runner's Python, built for a newer glibc, into the container; the tool cache now points at an empty folder there
- planner: the second failed in the orphan guard's test, because GitHub's first process in a container never reaps orphans (reproduced locally: state Z without --init, gone with it); the test container now runs with --init

## Evidence
- (append-only: command → observed result)
- `cargo clippy` and `cargo test --workspace --locked` in ubuntu:22.04 (arm64, local) → 689 passed, 0 failed
- validate-release-config.py → RELEASE_CONFIG_OK; four deliberate mistakes in the container settings → each reported
- release.yml dry run 51499529628 at d667127 → success: tests on three systems and packages for all five targets. The first linux-x64 attempt failed because Docker Hub refused the image (403)
- arm64 .deb and .rpm against v1.1.3: same dependencies and upgrade rules; one new file, Tauri 2.13's libgsttauriasset.so (needs GLIBC_2.17); both programs need GLIBC_2.34
- pull request CI 51499536756 at d667127 → success on Linux, macOS, and Windows
