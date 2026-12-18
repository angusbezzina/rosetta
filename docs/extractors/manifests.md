# Package manifests matched against the known-services registry (E2.7)

<!-- Generated from crates/extract/src/extractors/manifests.rs; edit the module docs there. -->

Reads runtime dependencies (never dev ones) from `package.json`,
`pyproject.toml`, `requirements*.txt`, `Cargo.toml` and `go.mod`. A
dependency the registry maps to a **vendor** becomes an `ext:` part with
its category, and an inferred `calls` edge from the code unit that
declares it (see `crate::unit`). A **technology** (Postgres, Redis) is
listed on the unit's `technologies` attr instead.

A dependency is not proof of use, so the unit's source is checked for
imports of the package:
- imported by live code: drawn, with evidence at the import;
- imported only by dead code (a file under `legacy/`, `deprecated/` and
  the like, or a JS/TS file that nothing imports and that is not a
  framework entry): an `inactive` warning, no part;
- not imported at all: drawn (SDKs such as `ddtrace` work through a
  wrapper command), marked `evidence = manifest`.

Unknown packages whose names look like vendor SDKs (`*-sdk`, `*-client`)
are `first_seen` warnings; other unknown packages are ordinary libraries.

Vendor edges record the category in `purpose` and carry `basis = import`
or `basis = dependency`. Either can help locate integration code. A
request or callback needs separate source evidence.

Source: [`crates/extract/src/extractors/manifests.rs`](../../crates/extract/src/extractors/manifests.rs)
