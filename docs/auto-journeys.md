# Suggested journeys

When a software bundle has no authored tours, Rosetta looks for a few common
actions in the source of visible products. The same suggestions appear in
local and unredacted offline bundles. They add no nodes or edges and write
nothing to the repository.

A tour with `suggested = true` gives a reading order. Each stop cites a
repo-relative file and line in `step.evidence`. The local server also resolves
the line for the source inspector. A suggestion has no recorded outcome.
For example, a send call leaves open whether the request reached a server,
was saved or reached another device.

| Capability | Source landmarks |
| --- | --- |
| Send from desktop or mobile | A client message action, or a mounted component and its send call in a locally exported workspace module |
| Clip a page | An extension clip call and, when present, its capture action |
| Run a scoped search | A CLI search request with a scope field and an optional query client |
| Open a guest invitation | Web invitation redemption and a possible guest handler |
| Send a push notification | Dispatch, with possible device registration and provider request sites |
| Sync a calendar | A calendar sync call and a possible connection action |

Separate source locations can be useful to inspect together even when their
relationship is unknown. A cross-part step can reference a `via` only if the
graph already has one supported call in that direction citing the previous
action's file and line. Otherwise the step carries a gap. If several parts
match a supporting role, Rosetta omits that extra stop.

## Scope and limits

- A single authored tour takes precedence over all suggestions. Redacted
  bundles omit suggested tours entirely. Hidden and restricted parts,
  disabled layers, build inputs, tests and examples are excluded.
- Discovery uses the repository file list and secret exclusions, ignores
  symlinks and limits each scan to 4,096 reads and 32 MiB across all products.
  Files over 512 KiB are skipped. Workspace imports search at most 384
  package manifests. Source files are read as text. No project code runs.
- Matching uses static syntax, local ownership and explicit platform or role
  metadata. Dynamic imports, custom wrappers and generated clients may yield
  no suggestion. A match can occur in code that never runs.
- Run `cargo test --locked -p rosetta-serve --test suggested` for the
  synthetic cases covering all seven routes, source citations, overlays,
  visibility, redaction and unsupported connections.
