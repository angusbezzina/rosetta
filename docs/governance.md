# Change control: how the map changes (E4)

The map changes only through reviewed pull requests, and reviewers see the
change to the map, not only TOML. This page ties the pieces together:

| Piece | What it does | Details |
|---|---|---|
| `.rosetta/atlas.lock` | the committed shape of the map, byte-reproducible | [atlas-lock.md](atlas-lock.md) |
| `rosetta atlas build` | rebuilds the lock (and `[outputs]`), follows renames | below |
| `rosetta atlas diff` | what a change does to the map | [atlas-diff.md](atlas-diff.md) |
| `rosetta check` | fails when the atlas lies | [check.md](check.md) |
| `rosetta init` | sets a repo up in one command | below |
| `action.yml` | the GitHub Action: one PR comment, one drift issue | below |

## Setting up: `rosetta init`

```sh
rosetta init [ROOT] [--owner @team] [--product NAME] [--no-github]
```

1. Writes `.rosetta/atlas.toml` (product name: `--product`, else the
   directory's name) unless it exists.
2. Writes one `domains/<id>.toml` per domain the linker assigned, listing
   its runtimes, stores and external services, so each domain can have its
   own owner.
3. Adds a managed block to `.github/CODEOWNERS`: `/.rosetta/` and each
   domain file, owned by `--owner` (default: the GitHub owner of the
   `origin` remote). Owners you edit inside the block are kept on later
   runs; lines outside it are never touched.
4. Writes `.github/workflows/rosetta.yml` (every PR) and
   `rosetta-drift.yml` (nightly) unless they exist.
5. Writes `.rosetta/GOVERNANCE.md`, the guide to making `rosetta check` a
   required status with Code Owner review.
6. Runs `rosetta atlas build`.

Running it again changes nothing. When ROOT is a subdirectory of a git
repo, CODEOWNERS paths and the workflows' `root` input point into it.

## The lock: `rosetta atlas build`

```sh
rosetta atlas build [ROOT] [--check]
```

Extracts ROOT, follows renamed parts in the overlay (`relink`), and writes
`.rosetta/atlas.lock`, `.rosetta/parts.lock.toml`, `.rosetta/layout.lock`
(where everything sits on the map: [layout.md](layout.md)) and any `[outputs]`
(`mermaid = "docs/atlas.mmd"`). It prints the shape's digest. With
`--check` it writes nothing and exits 1 if anything would change: CI
regenerates and compares (E4.1). Every fixture is extracted repeatedly,
and from a relocated copy with a different file order, and must give the
same bytes.

## Pull requests: the action

`.github/workflows/rosetta.yml` runs the action in this repository
(`uses: angusbezzina/rosetta@main`; pin a release tag once you adopt it):

1. installs `rosetta` from the latest release (or uses `inputs.rosetta`);
2. runs `rosetta check --base <PR base> --format markdown`;
3. runs `rosetta atlas diff <PR base>.. --format markdown`;
4. keeps **one** comment on the PR, marked `<!-- rosetta-atlas -->`,
   updated in place on every push; with `images: "true"` it also shows
   before and after map images when the shape changes (pushed to the
   `rosetta-images` branch; the job needs `contents: write`; see
   [viewer.md](viewer.md));
5. fails the job when the check fails, so a required **rosetta check**
   status blocks the merge.

This repository runs the same action on `fixtures/governed` in its own
CI, so its PRs show the comment.

## Proposals and agents (E4.7, D7)

| Command | Who | Effect |
|---|---|---|
| `rosetta atlas why PART "TEXT"` | anyone | adds a `[[why]]` to the part's domain; an agent's is `status = "proposed"`, `author = "agent"` |
| `rosetta atlas propose [--title T] [--dry-run]` | anyone | commits the changes under `.rosetta/` to a new branch `rosetta/proposal-<date>-<sha>`, pushes it and opens a PR with the map diff |
| `rosetta atlas accept PART… \| --all` | people only | marks proposed content `accepted` and records `approved_by` |
| `rosetta atlas reviewed PART…` | people | sets `reviewed` to today on every reason about the parts |

Agents are recognised by their environment (`CLAUDECODE`,
`CODEX_SANDBOX`, `GEMINI_CLI`, `CURSOR_AGENT`, or `ROSETTA_AGENT=1`).
`accept` refuses to run under one. This guard is a convenience, not the
control: the control is that only a merged PR approved by the domain's
Code Owners changes the map, and `rosetta check` fails (`agent-approved`)
on agent-written content marked accepted without a human `approved_by`.
Proposed content shows as `(proposed)` in diffs and as `proposed` warnings
in the check; generated outputs never include it.

## Nightly drift audit (E4.9)

`.github/workflows/rosetta-drift.yml` runs the action with `mode: audit`
on the default branch every night: `rosetta check --strict` (warnings
count as drift). It keeps one open issue labelled `rosetta-drift` with the
report, updates it while drift remains, and closes it when the atlas
matches the code again.

## Sharing the map

`rosetta atlas export --redact` hides hostnames, account IDs and regions
before a map leaves the team (E4.10; see [viewer.md](viewer.md)).
