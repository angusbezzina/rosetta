# inkwell-api

The Inkwell HTTP API (FastAPI), deployed to Fly.io as `inkwell-api`.

- Owns the Inkwell Postgres database (hosted on Neon); schema in `migrations/`.
- Sending an issue enqueues one message per subscriber batch on the
  `inkwell-send` SQS queue (`infra/main.tf`). The jobs repo does the sending.

Local development: `docker compose up` starts Postgres and LocalStack (fake SQS).
