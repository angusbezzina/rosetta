# Code, lightly: modules and entry points (E2.12)

<!-- Generated from crates/extract/src/extractors/code.rs; edit the module docs there. -->

Each source file belongs to the nearest code unit at or above it (see
`crate::unit`): a directory with a manifest or a Dockerfile. This
extractor emits records only, never parts; the linker (E3.1) joins the
records to the part the unit's ID names.

- **Modules**: a unit's top-level source directories (`app`, `worker`,
  `src/lib`). Test, mock and fixture directories are skipped.
- **Entry points**, found with line-level regexes, no symbol graph:
  - Next.js app router (`app/**/page.tsx` → `GET /path`,
    `app/**/route.ts` → one record per exported method), with route
    groups, parallel slots, private folders and dynamic segments handled;
    pages router API routes (`pages/api/**` → `ANY /api/...`).
  - Express, Koa, Fastify and Hono (`app.get('/x'`, `router.post(`), in
    files that import one of them.
  - FastAPI and Flask decorators (`@app.get("/x")`, `@router.post`,
    `@bp.route(..., methods=[...])`), with `APIRouter(prefix=)`,
    `Blueprint(url_prefix=)` and `include_router(mod.router, prefix=)`.
  - Go `net/http` (`HandleFunc("/x"`, Go 1.22 `"GET /x"` patterns), chi,
    gin, echo and fiber.
  - gRPC service registrations (Go, Python, Node).
  - Electron `create*Window` functions in a file constructing a
    `BrowserWindow`. These are entry points of one app.
  - Queue consumers: NATS subscriptions, SQS receive loops, Celery tasks.
  - Code-level schedulers: NestJS `@Cron`, `node-cron`, robfig `cron`,
    Python `schedule.every`, APScheduler. (Platform crons such as
    `vercel.json` are E2.5's.)

Records are `inferred`: they are read from code, not from config.

Source: [`crates/extract/src/extractors/code.rs`](../../crates/extract/src/extractors/code.rs)
