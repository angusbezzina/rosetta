# The triage queue (E3.5): what Rosetta could not decide, for a person

<!-- Generated from crates/link/src/triage.rs; edit the module docs there. -->

`questions` gathers every open question; `apply` records an answer
in the overlay. Each question has a stable key; once answered (in
`.rosetta/triage.toml`) it never comes back, and the answer feeds the
next run.

| Topic | Key | Asked when | `accept` | `alias VALUE` | `ignore` |
|---|---|---|---|---|---|
| `link` | `link:A:B` | the linker joined two parts with confidence under 80% | keep the join (confidence 100) | | undo it on later runs |
| `link` | `catalog:`, `code:`, `stand-in:` + ID | a join had several candidates | `accept ID`: join that one | | leave them apart |
| `edge` | `reads:...`, `calls:...` | code uses a store or service and several fit | `accept ID`: draw the edge to it | | draw nothing |
| `part` | `undeployed:ID` | a built unit nothing deploys was dropped | keep it | | confirm it is not a part |
| `part` | `scope:ID` | the part appears to be a lab, test or build input | set `scope = product` | | keep its inferred scope |
| `external` | `external:ECO:PKG` | a dependency looks like a vendor SDK the registry lacks | draw `calls` to it (`accept NAME` to name it) | | not a service |
| `domain` | `domain:ID` | a part's domain was guessed | add it to the suggested domain | `alias DOMAIN`: add it there instead | keep guessing |
| `glossary` | `term:WORD` | a word looks project-specific | `accept "DEFINITION"`: add the term | `alias TERM`: add as another spelling | not a term |
| `orphan` | `orphan:ID` | the overlay names a part the graph lacks | `accept ID`: rename it everywhere | | stop asking |

Every answer is also written to `triage.toml` with who gave it and when.
