# Releasing (E12.4, G6)

## Checklist

| Item | Status |
|---|---|
| Licence chosen (D10): Apache-2.0, registry as open data files | done (`LICENSE`, `registry/`) |
| Release workflow: tag `v*` builds macOS arm64 and Linux x86_64, packages `rosetta-<tag>-<target>.tar.gz` with a `.sha256` | done (`.github/workflows/release.yml`) |
| Install script: latest or pinned release, checksum verified | done (`install.sh`) |
| GitHub Action downloads the same archives | done (`action.yml`) |
| Docs: README, getting started, every command and file format | done (`README.md`, `docs/`) |
| Security review: secret hygiene, localhost bind, redacted export, agent proposals | done (`docs/security.md`) |
| Quality gates green on main: fmt, clippy, tests, schema and viewer, perf budgets | CI |
| G2 extraction quality, G3 trust loop, G5 evaluation gate | owner gates |
| CHANGELOG entry | done (`CHANGELOG.md`) |

## Steps

1. Merge to `main` with every gate green.
2. Update `CHANGELOG.md` and the version in `Cargo.toml` (`workspace.package.version`).
3. Tag and push: `git tag v0.2.0 && git push origin v0.2.0` (the tag
   matches the version).
4. The release workflow builds and attaches the archives and checksums.
5. Smoke test: `curl -fsSL https://raw.githubusercontent.com/angusbezzina/rosetta/main/install.sh | sh`,
   then `rosetta init` and `rosetta atlas serve --open` on a real repo.
