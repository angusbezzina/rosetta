# Platform configs (E2.5): where parts are hosted when a PaaS runs them

<!-- Generated from crates/extract/src/extractors/platform.rs; edit the module docs there. -->

Each platform file yields the parts it deploys and a `runs_on` edge to
`env:<provider>` (or `env:<provider>-<stage>` when the file names a
stage), with `provider` set on the environment:

- `vercel.json`: the app in its directory (a frontend), `crons` as an
  `svc:vercel-cron` entry part that calls the app, plus entry-point
  records on the app. A Next.js app with only `next.config.*` and no
  other hosting config is inferred to run on Vercel.
- `fly.toml` / `fly.<stage>.toml`: the `app`, its `primary_region` and
  `[processes]`; an app with processes but no HTTP service is a worker.
- `netlify.toml`: the site and the functions in its functions directory.
- `wrangler.toml` / `wrangler.json(c)`: the Worker, its KV, R2, D1,
  Queues and Durable Object bindings as stores with reads/writes (or
  publishes/consumes) edges, service bindings as calls.
- `render.yaml`: services and databases, with `fromDatabase` /
  `fromService` env references as edges.
- `serverless.yml`: functions, with `sqs`/`sns`/`s3` events as edges and
  `http`/`schedule` events as entry-point records.
- `firebase.json`: hosting sites, functions codebases, Firestore,
  Storage and the Realtime Database.
- `supabase/config.toml`: the project's Postgres, Storage (buckets as
  members), Auth (an external part; its SMTP host is a `calls` edge to
  the mail vendor when the registry knows it) and every function under
  `supabase/functions/`. Local CLI ports are ignored.
- `Procfile`: process types on the app; Heroku hosting is inferred.

Parts in a directory with a manifest or Dockerfile take that unit's ID
(see `crate::unit`); others take the name the platform file declares.
Env values are never read.

Platform `runs_on` edges distinguish `status = configured` for a declared
target from `status = proposed` for inferred hosting such as a standalone
Next.js config. Named Wrangler environments add separate stage targets.
Neither status confirms a live deployment.

Source: [`crates/extract/src/extractors/platform.rs`](../../crates/extract/src/extractors/platform.rs)
