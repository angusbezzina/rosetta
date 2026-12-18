# Env and config variable names, never values (E2.8)

<!-- Generated from crates/extract/src/extractors/env.rs; edit the module docs there. -->

Each name becomes a `config` record on the part that reads it, with the
registry service its prefix reveals (`STRIPE_` -> `stripe`) as detail:
- env templates (`.env.example`, `.env.sample`, `.env.template`...):
  `NAME=` lines, attached to the unit the file sits in. Commented-out
  names are skipped: they are not read. `.env` itself is refused by
  `crate::RepoFiles` and never opened.
- docker-compose `environment:` keys, attached to the compose service.
- Code that reads the environment: `process.env.NAME`,
  `import.meta.env.NAME`, `os.environ["NAME"]`, `os.getenv("NAME")`,
  `os.Getenv("NAME")`, `env::var("NAME")`, attached to the unit the file
  belongs to. Test and mock files are skipped.

Code that reads a vendor's variables (`POSTMARK_SERVER_TOKEN`) also gets
an inferred `calls` edge to that vendor, unless the file is dead code
(see the manifest scanner): HTTP clients need no SDK to show up.

Kubernetes `env:` names are recorded by the Kubernetes extractor, which
knows the workload. Records never hold a value; the regexes capture
names only.

The inferred vendor edge has `basis = configuration` and the registry
category as `purpose`. An optional setting can exist with no request.

Source: [`crates/extract/src/extractors/env.rs`](../../crates/extract/src/extractors/env.rs)
