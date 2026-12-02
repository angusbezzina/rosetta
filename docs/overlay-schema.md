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
`accepted`.

## `atlas.toml`

```toml
schema = 1                      # optional, must be 1

[product]
name = "Acme"                   # required
description = "Invoices for small teams."

[view]
default = "map"                 # map | city | outline   (D5: map)
projection = "logical"          # logical | deployment   (D6)
layers = { delivery = false }   # off-by-default layers; unlisted layers are off
hidden = ["svc:legacy-admin"]   # parts hidden from every view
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
```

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

## `parts.lock.toml`

Written by `rosetta relink`; never edited by hand. It keeps the fingerprint
of every part the overlay names, so a renamed part can be followed (see
[relink.md](relink.md)).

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
