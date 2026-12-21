# Suggested journeys

Data flow shows actions found in the visible products of a software repository.
A fresh scan can offer several ways to start, even when nobody has written a
tour. The same catalog appears in local and unredacted offline bundles. No
project code runs and discovery writes nothing to the repository.

## Curated and automatic routes

Authored tours appear first, in ID order. Suggestions follow in action order
and then by product ID. An authored desktop send can coexist with a suggested
mobile send, a page clip and other actions. The stable suggestion ID combines
an action key, including the platform for sends, with the originating product
slug. Duplicate titles include the product name.

To replace a suggestion with a curated tour and preserve its link, use the
suggestion's ID as the authored tour ID. Otherwise Rosetta compares words in
the authored ID and title with known actions and checks that a step names
the originating product or an alias. Platform words such as `desktop` and
`iOS` disambiguate send routes. Merely mentioning a product in another
walkthrough leaves its other actions visible.

| Action | Source landmarks |
| --- | --- |
| Send from desktop or mobile | A client message action, or a mounted workspace component and its send call. A client constructing an exported message repository may also expose its local outbox and transmission attempt. |
| Clip a page | An extension clip call, optional capture operation and matching client request |
| Run a scoped search | A CLI search request with a scope field and an optional query client |
| Open a guest invitation | Web invitation redemption, a possible POST request and guest handler |
| Send a push notification | Dispatch, with possible device registration and provider request sites |
| Sync a calendar | A calendar sync call and a possible connection action |

## Reading the evidence

A tour with `suggested = true` gives a reading order. Each stop cites a
repo-relative file and line in `step.evidence`. The local server resolves
the line for the source inspector. For example, an outbox entry marks a
local staging operation. Persistence on a server and delivery to a recipient
remain open questions.

A `via` requires a unique supported graph relationship **from** the current
part at the exact file and line of its action. This includes calls, reads,
writes and event traffic. Competing destinations or verbs, reverse edges,
imports, configuration, agent proposals and mere adjacency cannot establish
a transfer. A gap on a step with a supported incoming edge indicates an
unresolved outcome. If no action can be suggested, ordinary graph
connections are still available.

The access extractor can infer HTTP POST connections when a client request
matches exactly one static handler for the same method and path. It handles
literal fetch requests, a TypeScript wrapper forwarding a constant path and
a loopback URL built from a literal prefix and suffix. The server must
export a matching Next.js route or mount a matching Rust Axum router.
The link cites the request, handler and any separate mount. This is a
conditional inference. The running client may use a different endpoint.
The extractor discards literal request strings after matching. The
suggestion layer only references existing graph edges.

## Scope and limits

- Redacted bundles omit suggestions. Hidden and restricted parts, disabled
  layers, build inputs, tests and examples are excluded from discovery.
- Discovery uses the repository file list and secret exclusions, ignores
  symlinks and limits each scan to 4,096 reads and 32 MiB across all products.
  Ordinary source scans skip files over 512 KiB. An explicitly imported
  repository implementation can use the repository reader's 1 MiB limit.
  Workspace imports search at most 384 package manifests.
- Matching uses static syntax, local ownership and explicit platform or role
  metadata. Dynamic imports, custom wrappers and generated clients may yield
  no suggestion. A match can occur in code that never runs.
- Run `cargo test --locked -p rosetta-serve --test suggested` for synthetic
  coverage of all seven actions, mixed catalogs, cited handoffs, ambiguous
  and missing routes, redaction and sparse repositories.
