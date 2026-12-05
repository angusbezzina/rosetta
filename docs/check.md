# `rosetta check`: the gate that fails when the atlas lies (E4.2)

<!-- Generated from crates/check/src/rules.rs; edit the module docs there. -->

| Rule | Default | Fails when |
|---|---|---|
| `schema` | error | an overlay file, the graph or `atlas.lock` is invalid, or there is no atlas |
| `dangling` | error | the overlay names a part, domain or boundary anchor that does not exist |
| `generated` | error | `atlas.lock` is missing, or a generated output (`[outputs]`) differs from regeneration |
| `unmapped` | error | IaC, compose, Kubernetes or a platform config deploys a runtime or store the atlas lacks |
| `new-external` | error | an external service joins the map without a why (D2) |
| `hosting-moved` | error | a part moved to other environments without a hosting reason naming the new one (D2) |
| `shape` | warn | anything else about the map changed and `atlas.lock` was not rebuilt |
| `boundary` | error | an edge crosses a `[[boundary]]` |
| `limit` | error | a measured attribute is outside a `[[limit]]` (`docs/limits.md`) |
| `missing-why` | error | a part in a `check.why_required` family has no why |
| `stale` | warn | a reason is older than `check.stale_after_days`, or its part changed materially since review (E4.8) |
| `proposed` | warn | agent-written content still awaits review (D7) |
| `agent-approved` | error | agent-written content is `accepted` without a human `approved_by` (D7) |
| `glossary` | error | a part's name or curated copy (whys, decisions, hosting reasons, tours, definitions, agent output included) uses a word the glossary says to `avoid` (E10.5) |
| `unanchored` | warn | an accepted term names no part (`refs`), so GLOSSARY.md leaves it out (E10.3) |
| `empty` | warn | the map has no parts of the product on it: nothing hosted, released or with an entry point (E14.4) |

Severities are set per rule in `atlas.toml` (`[check.severity]`, each
`error`, `warn` or `off`). `new-external` and `hosting-moved` compare
against a reference shape: the base branch's lock in a PR (`--base`),
else the committed lock. That is D2: a code PR that adds a vendor or
moves hosting is blocked until it says why; other shape changes warn.

## Running it

`rosetta check [ROOT] [--base REV] [--format text|json|markdown] [--strict]`

It extracts ROOT afresh, loads `.rosetta/`, and exits 1 when an
error-severity finding remains (with `--strict`, any finding: the
nightly drift audit), 2 when it cannot run. Text findings read
`file:line:column: error[rule]: message`, pointing at the code or
overlay line to fix; Markdown is what the PR comment shows.

## Freshness (E4.8)

A why, decision or hosting reason is `stale` when:

- its `reviewed` date (else its `date`) is more than
  `check.stale_after_days` (default 365) days old; or
- its part changed materially since that review: another kind, other
  environments, or code whose fingerprint drifted more than
  `MATERIAL_BITS` (8) SimHash bits.

`rosetta atlas build` records what each part looked like at its latest
review under `[reviewed]` in `parts.lock.toml`. `rosetta atlas reviewed
PART` sets `reviewed` to today on every reason about the part.
