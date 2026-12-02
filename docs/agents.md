# Derived outputs and agent access (E11)

Everything text-based comes from the same bundle the viewer draws, so
people and agents read the same map.

## ATLAS.md (E11.1, E11.2)

```sh
rosetta atlas doc [ROOT]        # print it
```

With `[outputs] atlas = "ATLAS.md"` in `atlas.toml`, `rosetta atlas
build` writes the map as a document. `atlas build --check` and `rosetta
check` fail when it is stale, like any generated output. It has five
parts:

1. **Context**: who uses the product and the external services it relies
   on (by category, with why), with a Mermaid context diagram: people, the
   product, external services.
2. **Containers and hosting**: per domain, each part's kind, where it runs
   and why, the domain's owners, and the reasons for hosting choices, with
   a Mermaid container diagram. Domains are boundaries, datastores are
   cylinders, functions hexagons and queues parallelograms. Inferred
   connections are dotted.
3. **Tours**: numbered steps and a sequence diagram per tour.
4. **Decisions**: active and superseded, with what they are about.
5. **Glossary**: the published terms (accepted, defined, anchored).

Only accepted content appears. Proposed reasons and terms wait for
review (D7). Parts on hidden layers and hidden parts are left out. The
diagrams are Mermaid flowcharts and sequence diagrams, which GitHub
renders. Every fixture's ATLAS.md is regenerated into
`viewer/test/atlas/` (`scripts/gen-types.sh`), and a test parses every
diagram with Mermaid itself.

## `rosetta atlas query` (E11.3)

```sh
rosetta atlas query hosting mealplot          # where is X hosted, and why
rosetta atlas query flow checkout             # what happens at checkout
rosetta atlas query blast redis               # what breaks if the cache fails
rosetta atlas query externals --data          # which externals receive data
rosetta atlas query owns @shop/payments       # what does team Y own
rosetta atlas query part X | callers X | calls X | owner X | search TEXT | tours
```

Answers are JSON. A part is named by ID, alias or name, and an
ambiguous name lists the choices instead of guessing.

| Question | Answer |
|---|---|
| `hosting X` | environments (provider, account, region, stage), hosting reasons and whys, evidence with infrastructure-as-code first, and a one-line summary |
| `flow X` | the tour whose ID or title matches, step by step with the connection between steps; else the requests and data a part sets off, by hop |
| `blast X [--down] [--hops N]` | upstream (what breaks if X fails, the default) or downstream, by hop, with the edge each was reached by |
| `externals [--data]` | external services and what sends to them. `--data` keeps those whose senders read or write a datastore, cache, bucket or queue: the ones that may receive the data held there |
| `owns TEAM` | domains whose code owners include the team, and their parts, plus `owned_by` edges |
| `owner X` | `owned_by` edges, else the domain's code owners |
| `part X` | everything at once: kind, domain, owners, hosting, reasons, connections, vocabulary, evidence |

These are the five questions of the evaluation protocol (E12.1); a test
answers each one on the fixtures.

## MCP (E11.4)

```sh
rosetta mcp [ROOT]
```

This serves the map to agents over the Model Context Protocol on stdio
(JSON-RPC, one message per line). Add it to an agent's MCP
configuration, for example:

```json
{ "mcpServers": { "rosetta": { "command": "rosetta", "args": ["mcp", "/path/to/repo"] } } }
```

| Tool | Does |
|---|---|
| `atlas_search`, `atlas_part`, `atlas_hosting`, `atlas_callers`, `atlas_calls`, `atlas_blast`, `atlas_owner`, `atlas_owns`, `atlas_flow`, `atlas_externals`, `atlas_tours` | answer like `rosetta atlas query` (structured content and text) |
| `propose_why` | write a why for a part as `status = "proposed"`, `author = "agent"` |
| `propose_term` | write a glossary term the same way |

Writes only ever create proposals. No tool accepts anything. A person
reviews proposals in a pull request (`rosetta atlas propose`) and
accepts them (D7). Until then `rosetta check` lists them as `proposed`,
and ATLAS.md and GLOSSARY.md leave them out. A test drives a full MCP
session and answers the five questions with MCP alone.
