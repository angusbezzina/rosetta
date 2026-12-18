# Ground-truth format (`truth.toml`, v1)

A ground truth is a hand-written expected graph for one repository (or one
multi-repo product). Extractors are scored against it; it is never an input
to extraction.

It records **system-level parts only**:

- Plumbing (IAM members, service accounts, load-balancer pieces,
  certificates, individual secrets) folds into the part it serves.
- Similar resources become one part per group, with the members listed.
- Secrets fold into whichever part reads them.
- Packages and crates are not parts unless they are published artifacts
  other teams consume.

## `[meta]`

| Key | Type | Meaning |
|---|---|---|
| `repo` | string | Repository or product name. Required. |
| `commit` | string | Commit the truth was written against. |
| `scored_env` | string | Environment whose hosting is scored when several are declared. |
| `ignore` | string[] | Paths that must never be read as input. |
| `grouping` | string | One-line statement of the grouping rule used. |
| `layers` | table | `name = "description"` for each off-by-default layer, such as `delivery`. |
| `workspace` | string | For a per-repo truth in a multi-repo product: the product name. |

## `[[node]]`

| Key | Type | Meaning |
|---|---|---|
| `id` | string | Slug: lowercase letters, digits and `-`. Required, unique. |
| `kind` | string | An IR kind (below). Required. |
| `layer` | string | A layer from `meta.layers`; absent means the default layer. |
| `host` | string | Where it runs, for example `gcp:cloud-run`, `vercel`, `device`. |
| `path` | string | Main source directory, if it has one. |
| `platforms` | string[] | Expected explicit targets of this part, such as `["chrome", "firefox", "safari"]`. |
| `runtime_role` | string | Expected launch role for this part. Use separate IDs for roles sharing a binary. |
| `members` | string[] | Grouped resources folded into this part. |
| `aliases` | string[] | Other names an extractor may reasonably use for it. |
| `stub` | bool | Referenced here but defined in another repo of the workspace. |
| `conf` | `"seen"` \| `"guess"` | `seen` means evidence was read in the repo. |
| `note` | string | Free text. |
| `why`, `why_by`, `why_date` | string | Owner rationale. Recorded, never scored. |

The node's **global ID** is `<family>:<id>`, where the family comes from the kind:

| Kinds | Family |
|---|---|
| `actor` | `actor` |
| `entry`, `frontend`, `service`, `worker`, `function` | `svc` |
| `datastore`, `cache`, `queue`, `object_storage` | `store` |
| `external` | `ext` |
| `package` | `pkg` |

## `[[edge]]`

| Key | Type | Meaning |
|---|---|---|
| `from`, `to` | string | Node `id`s (slugs). Required. |
| `kind` | string | An IR edge kind (below). Required. |
| `layer` | string | As for nodes. |
| `conf`, `note` | | As for nodes. |

Edge kinds are `calls`, `publishes`, `consumes`, `reads`, `writes`,
`runs_on`, `deploys_to` and `owned_by`. Write each edge in the direction of
the action: `door writes cell-db`, `stripe calls portal` for a webhook,
`github-actions deploys_to door`.

## `[[trap]]`

These are things an extractor should flag rather than draw: dead config,
declared-but-never-applied environments, lab code.

| Key | Type | Meaning |
|---|---|---|
| `what` | string | A path or glob. |
| `expect` | string | What a correct extractor does with it. |
| `conf` | string | As above. |

## Multi-repo products

Each repo has its own `truth.toml`, with `meta.workspace` set to the product
name. Parts that a repo only references (for example an API it calls) appear
as `stub = true` nodes. The product directory holds a `truth.toml` with the
expected merged graph, which contains no stubs.

Kind spellings with `-` (such as `object-storage`) are accepted as aliases for
the `_` form.

## Compare extraction and curation

Pin the repository and key independently. Keep the original key when
adding new expectations. A new revision, grouping or alias can change the
score even with identical code. Run each version on the same inputs.

```sh
rosetta eval --repo fixtures/multiplatform/repo --truth fixtures/multiplatform/truth.toml --json
rosetta eval --repo "$ROOT" --truth "$KEY" --curated "$REVIEWED_IR" --aggregate --json
```

`--repo` honours the key's ignore list. To replay saved IR, replace
`--repo "$ROOT"` with `--graph "$RAW_IR"`. Keep ignore rules identical
when building that file. Repeat with `--all-layers` for delivery and other
optional layers. The default excludes those layers. Both scores use the
same expected parts and connections. Record the two edge precision
denominators separately because a correction can add a claim.

Matching stays within a family and prefers the exact slug, then a key
alias, then the path. A unique explicit role can resolve a shared path.
The detailed report lists matches, unmatched IDs, disputes, missing
nodes, absent endpoints, reversed edges and extras. Each expected target
and role needs one unambiguous part. Unexpected values count as disputes
when that field has expectations. An omitted field is unscored.

Edge recall counts distinct expected directed triples. Precision counts
every scored graph edge, including ones with unknown endpoints. Variant
membership and ownership are excluded. A reversed edge counts as both
missing in the expected direction and extra in the observed direction.
An absent category has no denominator. Report it as unavailable.

Keep detailed reports with the private snapshot. `--aggregate --json`
emits fixed categories and counts. Inspect any logs separately before
sharing. See [the fixture checks](evaluation/repository-map.md).
