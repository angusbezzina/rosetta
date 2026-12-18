# Overlay schema v1

The overlay is the curated part of the atlas: what people know that code
cannot say. It lives in `.rosetta/`, changes only through reviewed PRs (D2),
and is validated by `rosetta overlay [.rosetta] [--graph graph.json]`. Every
error is reported as `file:line:column: message`, and the command exits 1
when there are any.

```
.rosetta/
  atlas.toml            product and default view       (required)
  domains/<id>.toml     one file per domain            (CODEOWNERS can give each domain an owner)
  tours/<id>.toml       guided walks
  glossary.toml         project-specific terms
  triage.toml           answers to `rosetta triage` questions
  atlas.lock            the shape of the map (written by `rosetta atlas build`)
  parts.lock.toml       fingerprints of the parts named here (written by rosetta)
```

Unknown keys are errors. IDs are global IDs (`svc:portal`, see `docs/ir.md`).
Dates are TOML dates, written unquoted: `date = 2026-12-01`. Each file
also has a JSON Schema in `schema/` (`atlas`, `domain`, `tour`, `glossary`),
for editor completion.

## Status and authorship (D7)

Whys, decisions, hosting reasons and glossary terms each take two fields:

- `status`: `"accepted"` (the default) or `"proposed"`.
- `author`: `"human"` (the default) or `"agent"`.

Agents write `status = "proposed"`. Only a human-approved PR changes it to
`accepted`; agent-written content that is accepted must also name the
person who approved it:

- `approved_by`: who accepted agent-written content (`rosetta atlas accept`
  sets it).

Whys, decisions and hosting reasons also take `reviewed`, a TOML date: when
a person last confirmed the reason still holds (default: `date`). See
[check.md](check.md) for when a reason is stale.

## `atlas.toml`

```toml
schema = 1                      # optional, must be 1

[product]
name = "Acme"                   # required
description = "Invoices for small teams."
profiles = ["software"]         # the vocabularies and extractors that apply (docs/profiles.md); this is the default

[view]
default = "map"                 # map | world | outline  (D5: map)
projection = "logical"          # logical | deployment   (D6)
layers = { delivery = true }    # graph layers shown by default; unlisted layers are off
hidden = ["svc:legacy-admin"]   # parts hidden from every view
depth = 1                       # 1: parts. 2: each part opened into its code modules (nested `mod:` parts)

[check]                         # what `rosetta check` enforces (docs/check.md)
why_required = ["ext"]          # families where every part needs a why
stale_after_days = 365          # reasons older than this are stale
severity = { shape = "error", stale = "off" }   # error | warn | off, per rule

[[boundary]]                    # a connection that must not exist
id = "ledger-private"           # a slug, unique in the file
text = "Only billing touches the ledger."
from = "*"                      # `*` (anything outside `to`), a domain id or a part ID
to = "store:ledger"             # a domain id or a part ID
except = ["svc:billing-api"]    # parts allowed anyway
kinds = ["reads", "writes"]     # default: calls, publishes, consumes, reads, writes

[[limit]]                       # a bound on a measured attribute (docs/limits.md)
id = "api-memory"               # a slug, unique in the file
text = "The node pool has 2 GB per pod."
select = { kind = "service" }   # kind, domain, ids, or connection = "<kind>"; all must hold
attr = "memory"                 # the attribute to compare
max = "2 GB"                    # and/or min; a number or a quantity

[outputs]                       # files `rosetta atlas build` writes and `check` compares
mermaid = "docs/atlas.mmd"
tours = "docs/tours"            # one Markdown file per tour (docs/layers.md)
glossary = "GLOSSARY.md"        # the published glossary (docs/glossary.md)
atlas = "ATLAS.md"              # the map as a document (docs/agents.md)

[layout]                        # where things go on the map (docs/layout.md)
order = ["checkout", "catalog"] # district order when laid out afresh; others follow by id

[[layout.pin]]                  # a part pinned to a lot in its district
part = "svc:checkout-api"
at = [0, 0]                     # [column, row] from the district's north-west corner
```

## `domains/<id>.toml`

```toml
id = "billing"                  # must equal the file name
name = "Billing"
description = "Taking money and keeping the ledger right."
members = ["svc:portal", "ext:stripe", "store:portal-db"]

[[why]]                         # why a member exists or was chosen
target = "ext:stripe"           # must be a member of this domain
text = "The industry standard for online payments."
by = "owner"
date = 2026-12-01
reviewed = 2026-12-01           # optional: last confirmed (default: date)

[[decision]]
id = "webhooks-not-polling"     # unique in this domain
title = "Stripe state arrives by webhook"
text = "The portal never polls Stripe."
date = 2026-11-02
by = "owner"
targets = ["ext:stripe", "svc:portal"]
state = "active"                # active | superseded
supersedes = "older-decision"   # optional, a decision id in this domain

[[hosting]]                     # why a member runs where it runs
target = "svc:portal"
host = "gcp:cloud-run"
reason = "Same VPC as the database; scales to zero."
by = "owner"
date = 2026-12-01
```

Rules:

- A part belongs to at most one domain.
- A member may not be listed twice.
- Why, decision and hosting targets must be members of the domain, so the
  domain's owner reviews every claim about its parts.

## `tours/<id>.toml`

```toml
id = "first-payment"            # must equal the file name
title = "A member's first payment"

[[step]]                        # at least one
target = "svc:portal"
title = "Checkout"              # optional
text = "The portal creates a Stripe Checkout session."

[[step]]
target = "ext:stripe"
via = { from = "svc:portal", kind = "calls" }
condition = "A plan was selected"
text = "Ask the provider to start checkout."
outcome = "Request attempted"
gap = "The request alone cannot establish payment."
```

The four optional fields `via`, `condition`, `outcome` and `gap` describe
a possible branch. The order is suggested. To show alternatives, repeat
a part with different conditions or return to any previous stop. A final
gap can end the path. A caption describes a scenario. Runtime confirmation
needs separate observations.

Only `via` requests an arrow. Its `from` must name an earlier stop. With
the step target and flow kind it identifies one directed graph connection.
A reversed edge, package dependency, deployment, environment reference
or unreviewed proposal cannot supply the handoff. Run
`rosetta overlay .rosetta --graph graph.json` to catch missing references.
Use canonical IDs after `rosetta relink`. When a connection is uncertain,
omit `via` and explain the limit in `gap`. Older tours keep their steps
and are shown in suggested order.

See the [Fieldbook replay](../fixtures/journeys/README.md) for the public
fixture, negative checks and the format of the separate answer key.

## `glossary.toml`

The glossary holds only terms specific to this project, not general
industry vocabulary.

```toml
[[term]]
term = "Cell"
definition = "One customer's isolated slice of the product."
aliases = ["tenant cell"]       # other spellings with the same meaning
avoid = ["shard", "instance"]   # words not to use for this concept
refs = ["svc:door"]             # parts the term names or lives in
```

A term or alias may be defined only once, compared case-insensitively. A
term may not list itself under `avoid`.

## `triage.toml`

Answers to the questions `rosetta triage list` asks (see
[triage.md](triage.md)). `rosetta triage answer` writes them; a question
with an answer is never asked again, and the next run follows it.

```toml
[[decision]]
key = "link:store:db:store:postgres"   # the question, as triage prints it
answer = "ignore"                      # accept | alias | ignore
value = "store:db"                     # optional: a chosen candidate, a name
by = "angus"
date = 2026-12-01
```

A key may be answered once. An `alias` answer needs a `value`.

## `atlas.lock`

Written by `rosetta atlas build`; never edited by hand (a hand edit breaks
its digest and fails the check). The committed shape of the map: see
[atlas-lock.md](atlas-lock.md) and [governance.md](governance.md).

## `layout.lock`

Written by `rosetta atlas build`; never edited by hand. Where every
district and part sits on the map, so the map stays put from build to
build: see [layout.md](layout.md). Delete it to lay the map out afresh.

## `parts.lock.toml`

Written by `rosetta relink` and `rosetta atlas build`; never edited by
hand. It keeps the fingerprint of every part the overlay names, so a
renamed part can be followed (see [relink.md](relink.md)), and under
`[reviewed]` what each part looked like when reasons about it were last
reviewed, so a material change makes them stale.

## Editing

Rosetta edits the overlay with `toml_edit`: comments, key order and array
layout survive, and each change touches only the lines it must (adding a
member changes one line). Every edit is validated by reloading the overlay;
an edit that would leave it invalid is rolled back.

## Checking against the graph

`rosetta overlay --graph graph.json` also reports every member, step, ref
and hidden ID that is not in the graph. The message reads "renamed or
removed?", pointing at the line to fix. `rosetta relink` fixes what it can:
IDs the linker joined into another part, and parts renamed with their
content intact.
