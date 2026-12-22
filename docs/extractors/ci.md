# CI deploy workflows (E2.10): GitHub Actions

<!-- Generated from crates/extract/src/extractors/ci.rs; edit the module docs there. -->

Each workflow job that deploys gives `ext:github-actions` (delivery layer)
a `deploys_to` edge per target. Jobs and steps with a literal false
condition are skipped. Recognised dry runs, previews and commands printed
with `echo` or `printf` supply no deployment target. A workflow can show
deployment intent even if it has never run.

Targets come from the step, in this order:
- A named part: `aws ecs update-service --service S`, `aws lambda
  update-function-code --function-name F`, `gcloud run deploy S`,
  `gcloud functions deploy F`, `supabase functions deploy F`, `fly deploy
  -a A`, and the same inputs on the matching marketplace actions. Names
  lose `${VAR}` placeholders (`${NAME}-api` is `api`), as platform names do.
- A platform's datastore: `supabase db push` is `store:supabase-db`.
- A whole environment: `skaffold run`, `kubectl apply`, `helm upgrade`,
  `kustomize` (Kubernetes), `fly deploy` without `-a`, `vercel deploy`,
  `wrangler deploy`, `netlify deploy`. The edge targets the environment
  (`env:kubernetes`), and `expand_env_deploys` turns it into one edge per
  part that runs there once all extractors are merged.
- `terraform apply` / `tofu apply`: a `calls` edge to `ext:terraform`,
  which deploys the parts itself (see the Terraform extractor).

A job's `environment:` becomes an environment, `env:<provider>-<name>`
(provider from the job's deploy steps, else `github`).

Source: [`crates/extract/src/extractors/ci.rs`](../../crates/extract/src/extractors/ci.rs)
