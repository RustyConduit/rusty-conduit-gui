# phase-0005 — Pin GitHub Actions by SHA, drop release cache, and use HTTPS timestampUrl (F-08)

- Status: done
- Owner: executor
- Depends on: phase-0004
- Goal: Pin every external GitHub Action in `ci.yml` and `release.yml` to its verified 40-char commit SHA, remove build/npm caching from the `release.yml` `package` job, and switch the Windows Authenticode `timestampUrl` to a verified HTTPS RFC 3161 TSA (`https://timestamp.sectigo.com`).
- Done when: Every external `uses:` line in `.github/workflows/{ci,release}.yml` is pinned to a 40-char SHA, `release.yml` has zero `Swatinem/rust-cache` steps and no `cache: npm` in `package` and uses `https://timestamp.sectigo.com`, YAML parses cleanly, and all `scripts/validate-release-config.py` checks hold.
- Pattern to follow: `../rusty-conduit-engine/.github/workflows/cli-release.yml` (40-char SHA pins with `# vN` comments and no `Swatinem/rust-cache` in release build jobs).

## Context
- Verified 40-char commit SHAs (already resolved via `git ls-remote` and confirmed HTTP 200):
  - `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7`
  - `actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce # v7`
  - `actions/setup-python@6d4fd22b20465ccc0f7354476588e8df7c9ca0e0 # v7`
  - `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2`
  - `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7`
  - `actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8`
- Keep `./.github/workflows/ci.yml` as a local reusable workflow call in `release.yml`'s `verify` job (`scripts/validate-release-config.py` requires `verify.uses == "./.github/workflows/ci.yml"`).
- `scripts/validate-release-config.py` uses `import yaml` (PyYAML), which may not be installed in the local system Python; verify YAML syntax and all workflow assertions using `ruby -ryaml` (standard on macOS) AND run `python3 scripts/validate-release-config.py` if PyYAML is present, recording both outcomes honestly in `## Evidence`.
- Planner decision (escalation resolved): `https://timestamp.digicert.com` does not serve port 443. Use `https://timestamp.sectigo.com` instead (live RFC 3161 SHA-256 query verified `Status: Granted.` from Sectigo Public Time Stamping Signer R37 over TLS). Also remove `cache: npm` and `cache-dependency-path` from `setup-node` in `release.yml`'s `package` job so release builds restore zero cache alongside signing secrets.

## Scope
- In: `.github/workflows/ci.yml`, `.github/workflows/release.yml`
- Out: `scripts/validate-release-config.py`, `src-tauri/**`, `crates/**`, `DOX.md`

## Sub-tasks
1. [done] In `.github/workflows/ci.yml`, replace every external `uses:` action tag with its verified 40-char commit SHA and `# vN` comment (`actions/checkout`, `actions/setup-node`, `actions/setup-python`, `Swatinem/rust-cache`) without altering any job names, triggers, matrix, or commands — done when: zero unpinned external `uses:` lines remain in `.github/workflows/ci.yml`.
2. [done] In `.github/workflows/release.yml`, replace every external `uses:` action tag with its verified 40-char commit SHA and `# vN` comment (`actions/checkout`, `actions/setup-python`, `actions/setup-node`, `actions/upload-artifact`, `actions/download-artifact`), delete the `Cache Rust builds` (`Swatinem/rust-cache`) step and `cache: npm`/`cache-dependency-path` from `setup-node` in the `package` job, and change `timestampUrl = 'http://timestamp.digicert.com'` to `timestampUrl = 'https://timestamp.sectigo.com'` — done when: zero unpinned external `uses:` lines remain, neither `rust-cache` nor `cache: npm` appears in `release.yml`, and `timestampUrl` is `'https://timestamp.sectigo.com'`.
3. [done] Verify both workflow files parse cleanly with `ruby -ryaml`, check that every external `uses:` matches `@[0-9a-f]{40}`, confirm every job/command invariant checked by `scripts/validate-release-config.py` still holds, and run `python3 scripts/validate-release-config.py` if PyYAML is available (otherwise run its non-PyYAML checks directly via python3 and note PyYAML absence in `## Evidence`) — done when: the `## Verify` command exits 0.

## Verify
```sh
ruby -ryaml -e '
%w[.github/workflows/ci.yml .github/workflows/release.yml].each do |f|
  doc = YAML.safe_load(File.read(f), aliases: true)
  raise "no jobs in #{f}" unless doc["jobs"].is_a?(Hash) && !doc["jobs"].empty?
  File.readlines(f).each_with_index do |line, i|
    next unless line =~ /^\s*-?\s*uses:\s*(\S+)/
    ref = $1
    next if ref.start_with?("./")
    raise "unpinned uses in #{f}:#{i+1}: #{ref}" unless ref =~ /@[0-9a-f]{40}$/
  end
end
rel = File.read(".github/workflows/release.yml")
raise "rust-cache still in release.yml" if rel.include?("rust-cache")
raise "npm cache still in release.yml" if rel.include?("cache: npm")
raise "http timestampUrl still in release.yml" if rel.include?("http://timestamp.digicert.com")
raise "missing https timestampUrl" unless rel.include?("https://timestamp.sectigo.com")
puts "GUI_WORKFLOWS_OK"
'
```

## Escalate when
- `scripts/validate-release-config.py` fails on any non-PyYAML check or requires `Swatinem/rust-cache` in `release.yml` → stop, set Status: needs-human — reason: report exact error from `validate-release-config.py`.

## Log
- (append-only, one line per event)
- began phase-0005; re-checked the six planned SHAs and the HTTPS timestamp endpoint before editing
- sub-task 1: pinned all 6 external `uses:` lines in ci.yml to the planned SHAs with `# vN` comments
- sub-task 2 (partial): pinned all 7 remaining external `uses:` lines in release.yml and deleted the `Cache Rust builds` step; left `timestampUrl` on http because the HTTPS endpoint does not accept connections
- escalated: timestampUrl decision needed; sub-task 3 not started as such, but its checks were run on the partial work (see Evidence)
- planner resolved escalation: switch timestampUrl to verified HTTPS RFC 3161 endpoint https://timestamp.sectigo.com and also remove `cache: npm` from `release.yml`'s `package` job; returned phase-0005 and sub-task 2 to todo
- resumed after the planner's decision
- sub-task 2: removed `cache: npm` and `cache-dependency-path` from `setup-node` in release.yml and set `timestampUrl` to `https://timestamp.sectigo.com`; pins and rust-cache removal were already committed in 0a38733
- sub-task 3: ran the Verify block, the grep checks, and validate-release-config.py with and without PyYAML

## Evidence
- (append-only: command → observed result)
- `git ls-remote https://github.com/<action> refs/tags/<vN>` for all six actions → every planned SHA matches the live tag (rust-cache v2 is annotated; the planned SHA is its peeled commit)
- `curl --data-binary @req.tsq http://timestamp.digicert.com` (RFC 3161 query) → 200 application/timestamp-reply, `Status: Granted.`
- same query to `https://timestamp.digicert.com` → curl (7) Failed to connect to port 443; 3 more attempts → curl (28) connect timeout after 8 s
- `nc -z 216.168.244.9 80` / `443` → open / closed; control `https://www.digicert.com` → 301, `https://github.com` → 200 (tested from one network only)
- sub-task 1: grep for external `uses:` without `@<40 hex> # vN` in ci.yml → none
- sub-task 2 (partial): same grep in release.yml → none; `grep rust-cache release.yml` → none; `http://timestamp.digicert.com` still present on purpose
- `ruby -ryaml` parse → both files parse; jobs frontend,rust-and-e2e and verify,version,package,release
- `python3 scripts/validate-release-config.py` (system Python, no PyYAML) → exit 1, only error: `PyYAML is required to validate workflows`
- same script in a throwaway venv outside the repo with PyYAML installed → `RELEASE_CONFIG_OK`, exit 0
- `## Verify` block → exit 1: `http timestampUrl still in release.yml` (expected while the decision is open)
- sub-task 2: grep release.yml → no unpinned external `uses:`, no `rust-cache`, no `cache: npm`, no `digicert`; line 208 is `timestampUrl = 'https://timestamp.sectigo.com'`
- RFC 3161 SHA-256 query to `https://timestamp.sectigo.com` → 200, TLS verified, `Status: Granted.`, Sectigo Public Time Stamping Signer R37
- Tauri CLI 2.13.1 `tauri-bundler/src/bundle/windows/sign.rs:174-180` → without `tsp: true` (not set in this repo) it runs `signtool /t` (legacy Authenticode), not `/tr` (RFC 3161); a legacy Authenticode request to `https://timestamp.sectigo.com` → 200 with a PKCS#7 reply. `signtool` itself was not run (needs Windows)
- setup-node@8fccf15 `src/main.ts:81-90,149-157` → auto-caches npm only if `$GITHUB_WORKSPACE/package.json` names npm; this repo has no such file, so `package` restores no npm cache
- sub-task 3: `python3 scripts/validate-release-config.py` (system Python, no PyYAML) → exit 1, only error: `PyYAML is required to validate workflows`
- same script in a throwaway venv outside the repo with PyYAML → `RELEASE_CONFIG_OK`, exit 0
- `## Verify` block → `GUI_WORKFLOWS_OK`, exit 0
