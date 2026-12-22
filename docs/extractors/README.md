# Extractors

`rosetta extract [repo]` runs every built-in extractor over a repo and prints
one JSON document:

- `graph`: the merged IR
- `records`: entry points, modules, owners, domains, decisions, config,
  access and build facts, and the linker's `link` and `triage` records
- `warnings`: first-seen items, unparsed files, inactive config, refused files
- `conflicts`: places where two extractors disagree about a part's kind

## Contract

Each extractor implements `rosetta_extract::Extractor` and returns a
`Fragment`. Every extractor follows these rules:

- **One read path.** Files are read only through `RepoFiles`. It lists the
  repo once, in sorted order, honours `.gitignore`, skips vendored and build
  directories, and refuses `.env*` (except example files), Terraform state,
  private keys and credential stores.
- **Evidence on everything.** `Fragment::node`, `edge`, `environment` and
  `record` take an `At` (`file`, `line`), so nothing can be emitted without
  evidence.
- **Names, never values.** Env and config values, Secret data and sensitive
  Terraform values never reach any output. Canary secrets in `fixtures/`
  enforce this (see `fixtures/CANARIES.md`).
- **Deterministic.** Files are iterated in `RepoFiles` order and output never
  depends on hash-map order. `run()` executes extractors in parallel but
  merges their fragments in a fixed order, so reruns are byte-identical
  (`crates/extract/tests/determinism.rs`).
- **Warn, don't fail.** A file that won't parse produces an `unparsed` warning.
  Dead or disabled config produces an `inactive` warning and is not drawn.

Joining parts that different sources name differently (for example a compose
service and the package in its build context) and inferring edges from code
are the linker's job ([../linker.md](../linker.md)), which `run()` calls
after merging. Extractors record `path`, `attrs` (`image`, `wired`,
`addresses`, `depends_on`) and `access`/`build` records so the linker can do
that.

## Built-in extractors

| Extractor | Reads | Doc |
|---|---|---|
| `terraform` | `*.tf`; `*.tfvars` for the region variable only; plan JSON addresses (never values) | [terraform.md](terraform.md) |
| `pulumi` | `Pulumi.yaml` projects: TypeScript/JavaScript, Python and YAML programs; stack files for region and project only | [pulumi.md](pulumi.md) |
| `kubernetes` | manifests, Kustomize, Helm | [kubernetes.md](kubernetes.md) |
| `compose` | `compose.yaml`, `docker-compose*.yml` | below |
| `platform` | Vercel, Fly, Netlify, Cloudflare, Render, Serverless, Firebase, Supabase, Procfile | [platform.md](platform.md) |
| `dockerfile` | `Dockerfile`, `Containerfile` | below |
| `manifests` | `package.json`, `Cargo.toml`, `pyproject.toml`, `requirements*.txt`, `go.mod` | [manifests.md](manifests.md) |
| `products` | installable tools, client targets, container launch roles, release channels | [products.md](products.md) |
| `contracts` | OpenAPI, protobuf, GraphQL, AsyncAPI | [contracts.md](contracts.md) |
| `env` | `.env.example` and friends, compose env, env reads in code (names only) | [env.md](env.md) |
| `ci` | GitHub Actions deploy steps | [ci.md](ci.md) |
| `importers` | Backstage `catalog-info.yaml`, ADRs | [importers.md](importers.md) |
| `code` | modules and entry points, lightly | [code.md](code.md) |
| `access` | data access, queue and HTTP calls, webhook checks in code | [access.md](access.md) |
| `builds` | skaffold artifacts, `docker build` in CI, compose `build` + `image` | [builds.md](builds.md) |

### compose

- Each service becomes a part that `runs_on` `env:compose`.
- A service with `build:` gets its build context as `path`.
- A service with only `image:` gets its kind from the image: `postgres` is a
  datastore, `redis` a cache, `nats` a queue, `minio` object storage.
- `ports`, `image` and `depends_on` are kept as attrs.
- In files marked local-only (by leading comments, or an `.override`,
  `.dev` or `.local` name), parts get `scope = local` and the file gets an
  `inactive` warning.

### dockerfile

- Each directory with a Dockerfile is one part: the container's code root.
- Its ID follows the shared unit rules (`crates/extract/src/unit.rs`): the
  name declared by a manifest beside it, falling back to a content hash.
  Every extractor that attaches facts to "the part this file belongs to"
  uses the same rules, so their IDs agree.
- The final stage's base image and the `EXPOSE`d ports are kept as attrs.
  `ENV` and `ARG` values are never kept.
