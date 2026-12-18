# Project Instructions for AI Agents

This file provides instructions and context for AI coding agents working on this project.

<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:1105d646 -->
## Beads Issue Tracker

This project uses **bd (beads)** for issue tracking. Run `bd prime` to see full workflow context and commands.

### Quick Reference

```bash
bd ready              # Find available work
bd show <id>          # View issue details
bd update <id> --claim  # Claim work
bd close <id>         # Complete work
```

### Rules

- Use `bd` for ALL task tracking — do NOT use TodoWrite, TaskCreate, or markdown TODO lists
- Run `bd prime` for detailed command reference and session close protocol
- Use `bd remember` for persistent knowledge — do NOT use MEMORY.md files

**Architecture in one line:** issues live in a local Dolt DB; sync uses `refs/dolt/data` on your git remote; `.beads/issues.jsonl` is a passive export. See https://github.com/gastownhall/beads/blob/main/docs/core-concepts/sync-concepts.md for details and anti-patterns.

## Agent Context Profiles

The managed Beads block is task-tracking guidance, not permission to override repository, user, or orchestrator instructions.

- **Conservative (default)**: Use `bd` for task tracking. Do not run git commits, git pushes, or Dolt remote sync unless explicitly asked. At handoff, report changed files, validation, and suggested next commands.
- **Minimal**: Keep tool instruction files as pointers to `bd prime`; use the same conservative git policy unless active instructions say otherwise.
- **Team-maintainer**: Only when the repository explicitly opts in, agents may close beads, run quality gates, commit, and push as part of session close. A current "do not commit" or "do not push" instruction still wins.

## Session Completion

This protocol applies when ending a Beads implementation workflow. It is subordinate to explicit user, repository, and orchestrator instructions.

1. **File issues for remaining work** - Create beads for anything that needs follow-up
2. **Run quality gates** (if code changed) - Tests, linters, builds
3. **Update issue status** - Close finished work, update in-progress items
4. **Handle git/sync by active profile**:
   ```bash
   # Conservative/minimal/default: report status and proposed commands; wait for approval.
   git status

   # Team-maintainer opt-in only, unless current instructions forbid it:
   git pull --rebase
   git push
   git status
   ```
5. **Hand off** - Summarize changes, validation, issue status, and any blocked sync/commit/push step

**Critical rules:**
- Explicit user or orchestrator instructions override this Beads block.
- Do not commit or push without clear authority from the active profile or the current user request.
- If a required sync or push is blocked, stop and report the exact command and error.
<!-- END BEADS INTEGRATION -->


## Build & Test

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/gen-types.sh && git diff --exit-code -- schema viewer/src/generated   # schema + TS types in sync
(cd viewer && npm ci && npm run typecheck && npm test && npm run build && git diff --exit-code -- dist)  # viewer; dist/ is committed
./scripts/real-robot.sh   # a real robot (UR5), downloaded at a pinned commit; needs the network
./scripts/eval-private.sh ~/Development/virgil/.rosetta/truth.toml ~/Development/virgil  # private fixture, local only
```

## Architecture Overview

One Rust binary (`crates/cli`, `rosetta`) over library crates: `profile` (built-in vocabularies) ← `ir` (graph IR v3, IDs, diagnostics) ←
`extract`, `link` (workspace merge), `overlay` (`.rosetta/` files), `check` (truth files, eval),
`layout`, `render`, `serve`. TypeScript viewer in `viewer/`, typed from `schema/ir.schema.json`.
Specs: `docs/ir.md`, `docs/overlay-schema.md`, `docs/truth-format.md`. Fixtures with ground truths in `fixtures/`.

## Conventions & Patterns

- Every config-file error is a `rosetta_ir::Diagnostic` (`file:line:column: message`).
- IDs come from declared names, never paths; never print secret values, only variable names.
- The private Virgil truth never enters this repo.
- The viewer's controls are ui-sdk web components (`viewer/src/ui.ts`). Before using ui-sdk, follow the ui-sdk skill if it is installed, and read `viewer/node_modules/@ui-sdk/web/docs/llms.txt`.
