# Registry

The registry is plain data under `registry/` that tells extractors what a
package, env var, hostname or cloud resource means. It is embedded in the
binary at build time and parsed by `crates/extract/src/registry.rs`. Both file
types reject unknown fields, so a typo fails the build's tests rather than
being ignored.

There are two file types:

- `registry/services/<id>.toml`: one vendor or technology, with the signals
  that reveal it.
- `registry/resources/<provider>.toml`: Terraform resource types for one
  provider, and the kind of part each becomes.

## Services

```toml
id = "stripe"
name = "Stripe"
category = "payments"
docs = "https://docs.stripe.com"
npm = ["stripe", "@stripe/*"]
pypi = ["stripe"]
go = ["github.com/stripe/stripe-go"]
env = ["STRIPE_"]
hosts = ["*.stripe.com"]
terraform = ["stripe"]
```

| Field | Meaning |
|---|---|
| `id` | Stable identifier. Must equal the file name without `.toml`. |
| `name` | Human name shown in the graph. |
| `category` | Free-form grouping (`payments`, `email`, `queue`, `observability`). |
| `role` | `vendor` (default): a third party, becomes an `ext:` part. `technology`: annotates parts (Postgres, Redis) and is never a part itself. |
| `kind` | Part kind when the service is a part. Defaults to `external`. |
| `docs` | Link to the vendor's documentation. |
| `npm`, `pypi`, `crates` | Package names that reveal the service. |
| `go` | Go module paths that reveal the service. |
| `env` | Env var names or prefixes (`STRIPE_`). |
| `hosts` | Hostnames; `*.example.com` matches any subdomain and the bare domain. |
| `terraform` | Terraform provider names (`stripe` for `stripe/stripe`) whose resources belong to this service. |

### Matching

- **Packages.** A name may end in `*` (`@aws-sdk/*`). An exact match beats any
  wildcard, and a longer wildcard beats a shorter one, so `@aws-sdk/client-s3`
  can belong to `aws-s3` while the rest of `@aws-sdk/*` belongs to `aws-sdk`.
  PyPI names are compared case-insensitively with `_` and `.` treated as `-`;
  crate names treat `_` as `-`.
- **Go modules.** A module matches a listed path if it equals it or sits under
  it (`github.com/stripe/stripe-go/v76` matches `github.com/stripe/stripe-go`).
- **Env vars.** Entries are name prefixes; the longest matching prefix wins.
- **Hosts.** Exact, or `*.example.com` for any subdomain. Case is ignored.
- **Terraform providers.** A resource whose type is not in a resource file
  belongs to the service that lists its provider in `terraform`. Either the
  short name (`datadog`) or the full source (`DataDog/datadog`) matches.

## Resources

```toml
provider = "aws"

[[resource]]
type = "aws_db_instance"
kind = "datastore"
name = "RDS instance"
```

| Field | Meaning |
|---|---|
| `type` | Exact Terraform resource type. Required. A type may appear in only one file, once. |
| `kind` | A part kind (below) or `plumbing`. Required. |
| `name` | Human name for the type. Optional, but include it. |
| `service` | For a vendor's hosted product only: the `id` of an existing service. Usually omitted. |

Part kinds: `service`, `frontend`, `worker`, `function`, `datastore`, `cache`,
`queue`, `object_storage`, `entry`, `external`, `actor`, `package`.

The graph is a system-level view: one part per runtime, store, queue, entry
point or vendor. Choose the kind accordingly:

- Runtimes (ECS services, Cloud Run, App Service, EC2 instances) are
  `service`; Lambda, Cloud Functions and Workers scripts are `function`;
  batch jobs and state machines are `worker`.
- Databases are `datastore`, caches `cache`, buckets and storage accounts
  `object_storage`, queues, topics, streams and brokers `queue`.
- Things that front traffic (CDNs, API gateways, load balancers, zones) are
  `entry`.
- Everything that only configures or connects another part is `plumbing`:
  IAM, security groups, networking, certificates, DNS records, log groups,
  alarms, keys, secrets, registries, subnet and parameter groups, listeners,
  target groups, routes, stages, policies, subscriptions. Plumbing folds into
  the part it serves and never becomes a part of its own.

When a resource is a sub-piece of a larger part (an Aurora cluster instance, a
Service Bus queue inside its namespace, a Cloud SQL database inside its
instance), make it `plumbing` so the larger thing stays one part. If a type is
ambiguous, leave it out rather than guess.

Group entries in each file under comment headers (`# ── Compute ──`,
`# ── Data ──`, …) and comment only choices that are not obvious.

## Unknowns

A resource type that is in no resource file and whose provider no service
claims is not dropped. The extractor reports it as a `first_seen` warning, so
gaps in the registry show up in `rosetta extract` output. Adding the type here,
even as `plumbing`, silences the warning.

## Testing a change

```bash
cargo test -p rosetta-extract registry
```

This parses the embedded registry and checks for duplicate types, ids that do
not match file names, unknown fields and kinds, and resources that name a
missing service. Run the full `cargo test --workspace` before sending a change,
since fixture ground truths depend on these mappings.
