# Importers: Backstage catalogs and ADRs (E2.11)

<!-- Generated from crates/extract/src/extractors/importers.rs; edit the module docs there. -->

Everything imported is `declared`: someone wrote it down on purpose.

**Backstage** (`catalog-info.yaml`, multi-document):
- `Component` and `Resource` entities become parts, with `metadata.name`
  as the declared name. Component `spec.type` picks the kind (`service`,
  `website` → frontend, `library` → package, `worker`, `function`, ...);
  Resource types that are stores (`database`, `cache`, `queue`, `bucket`)
  become store parts; other resource types are skipped with a warning.
- `spec.owner` becomes an `owner` record on the part. No `owned_by` edge
  and no actor part is drawn: teams are overlay data, not system parts.
- `System` and `Domain` entities become `domain` records whose targets
  are the parts that name the system (directly, or through a system that
  belongs to the domain).
- `dependsOn` from a component: `component:x` → `calls`, a datastore,
  cache or bucket → `reads`. A queue gives no edge, since the direction
  (publish or consume) is not stated. A target not defined in this repo's
  catalogs becomes a stub part, its kind guessed from its name (a
  resource whose name gives no kind is skipped).
- `Group`, `User`, `API` and `Location` entities are not parts.
- `consumesApis` → `calls` from the consumer to each component in this
  repo that lists the API in `providesApis`.

**ADRs** (`docs/adr`, `doc/adr`, `docs/decisions`, `adr`,
`architecture/decisions`, ...): MADR (front-matter `status`/`date`,
`# Title`, `## Decision Outcome`) and Nygard (`# 1. Title`, `## Status`,
`## Decision`) files become `decision` records named `ADR-0007`, detailed
as `Title (status, date)`. Targets are parts named in the text: catalog
entities and code units, matched by declared name in backticks, or as a
whole word when the name has a hyphen.

Source: [`crates/extract/src/extractors/importers.rs`](../../crates/extract/src/extractors/importers.rs)
