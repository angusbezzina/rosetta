# Canary secrets

These fixtures contain fake secret values that all start with `ROSETTA-CANARY`.
No Rosetta output may contain that string: not graphs, records, warnings,
caches, exports or error messages. The test
`crates/extract/tests/hygiene.rs` runs every extractor over every fixture
and fails on any leak (E2.13).

| File | Where the canary is | Rule tested |
|---|---|---|
| `small-product/repo/.env.local` | values | `.env*` files are never read |
| `small-product/repo/.env.example` | `CANARY_PROBE` value | example files give names only, never values |
| `three-repo/repos/api/.env` | inside `DATABASE_URL` | `.env` is never read |
| `terraform-heavy/repo/infra/envs/staging/terraform.tfstate` | `password` attribute | state files are never read |
| `terraform-heavy/repo/infra/envs/staging/terraform.tfvars` | `datadog_api_key` (declared `sensitive`) | sensitive values are dropped |
| `terraform-heavy/repo/docker-compose.yml` | `POSTGRES_PASSWORD` value | compose env gives names only |
| `microservices/repo/k8s/secrets.yaml` | `SESSION_SECRET` value | Secret manifests give names only |
| `microservices/repo/src/payment/Dockerfile` | `ENV PAYMENT_API_TOKEN` value | Dockerfile `ENV` values are not kept |
| `hygiene/repo/charts/notes/values.yaml` | `apiToken`, `database.url` | Helm values (rendered or not) give names only |
| `hygiene/repo/openapi.yaml` | a header `example` | contract examples are not kept |
| `hygiene/repo/.github/workflows/deploy.yml` | `--set apiToken=` in a `run` line | CI step text is not kept |

Add a row whenever you plant a new canary.
