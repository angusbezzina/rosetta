# Fixture: three-repo

**Inkwell**, a synthetic newsletter product split across three repositories
that must merge into one graph by global ID (`<family>:<id>`).

| Repo | What | Hosting |
|---|---|---|
| `repos/web` | Next.js author dashboard; calls the API | Vercel |
| `repos/api` | FastAPI service; owns the Postgres schema and the `inkwell-send` SQS queue (Terraform), publishes send jobs | Fly.io |
| `repos/jobs` | SQS worker; reads/writes the same Postgres, sends email via Postmark | Fly.io |

Each repo is deployed by its own GitHub Actions workflow (`delivery` layer).

## What it tests

- **Stubs.** `web` references `api` and `jobs` references `postgres` and
  `send-queue`; those appear as `stub = true` nodes in `truths/web.toml` and
  `truths/jobs.toml`, with the same `id` and `kind` as the defining node in
  `truths/api.toml`. Merging must replace each stub with its definition.
- **Shared parts.** `github-actions` is declared (identically, not as a stub)
  in all three repos and must merge into one node.
- `truth.toml` is the expected merged graph: union of the three, no stubs,
  every edge once. `crates/link/tests/three_repo.rs` checks that merging the
  per-repo truths by global ID gives exactly this graph.

## Traps

- `repos/web/src/mocks/`: an MSW fake of the API for local dev.
- `repos/api/docker-compose.yml`: LocalStack and a local Postgres for dev.
- `repos/api/scripts/seed.py`: dev seeding script.
- `repos/jobs/legacy/`: an unused SMTP sender.
