# Explore Fieldbook

Fieldbook is a fictional team notebook. Its [contract](spec.md) defines the
example. The [graph](graph.json) is a hand-authored Rosetta IR snapshot.
Use it to test the viewer independently of extraction accuracy. The replay
uses the standard overlay, layout, bundle and HTML renderer. It requires
neither a running product nor an account.

From the repository root, build a local file and open it in a browser.

```sh
cargo run --quiet -p rosetta-cli --example replay -- fixtures/journeys html > /tmp/fieldbook.html
cargo run --quiet -p rosetta-cli -- overlay fixtures/journeys/.rosetta --graph fixtures/journeys/graph.json
```

Start on the **2D map**. Select desktop and iPhone in **Filters → Platforms**.
Open **Journeys** and choose **Send from desktop**. Slide to **Data flow** and enable **Records &
storage** in **Filters → More layers**. Use **Next step** and **Inspect evidence**.
Switch to **3D cutaway** during the journey, slide to **Infrastructure**
and compare the same part in **Outline**. Select a neighbouring service and
use **Return to step**. Choose **Overview** to try **Send from iPhone**.

| Tour | Follow | Check the alternative |
|---|---|---|
| Send from desktop | Editor → local daemon → group authority | Pending offline, refused, fast publication failed, worker retry |
| Send from iPhone | Shared editor → native bridge → mobile sync | A Mac can be offline. Peer display needs its own evidence |
| Clip a page | Paired extension → saved note A → later indexing | No pairing or no daemon blocks the save |
| Find a saved note | CLI or MCP → scoped lookup → note A, version 2 | Index behind or note outside the authorized scope |
| Open a guest invitation | Valid seat → limited reading and updates | Expired invitation, wrong channel or placeholder composer |
| Receive a phone notification | Delivery worker → eligible installation → APNs | Opted out or revoked. Provider acceptance leaves receipt unknown |
| Connect a calendar | Portal → scheduling → provider fetch → projection | Revoked grant or stale meetings after an outage |

The routes describe alternate scenarios. For example, the send tour shows
both refusal and acceptance. Its arrows identify sourced graph relations.
A step without an arrow can visit a different actor to explain another
branch. The final notification step intentionally lacks delivery proof.

## Add and verify a journey

1. Identify the evidence in the reviewed revision. Record expected stops,
   conditions, outcomes, sources and unresolved results separately in
   [answers.json](answers.json). The public revision is the SHA-256 of
   `spec.md`. Never generate this key from the viewer or graph.
2. Add or correct nodes and directed edges with source references in the
   graph. For a source repository, obtain the graph with
   `rosetta extract --graph-only` and fix disputed identities in triage.
3. Write a [tour](../../docs/overlay-schema.md#toursidtoml) and run the
   overlay check above. Use a separate step for each branch and repeat the
   target as needed. Give each directed handoff an explicit `via`.
4. Run `scripts/gen-types.sh` and then `(cd viewer && npm test)`.
   The generator writes the public bundle and Markdown into `viewer/test`.
   Keep all private snapshots outside this repository.

Each key row holds a node ID or a directed `from kind to` triple,
condition, outcome, `file:line` reference, and optional gap. Empty strings
mean no condition or outcome. The test checks the expected rows against
the graph, the rendered map and Outline, and the cutaway input. It exercises repeated visits,
missing targets, reversed or duplicate edges, unsupported shortcuts,
missing evidence, a stale key and an invented successful result. Human
review still establishes whether the source supports the wording.

For a private rehearsal choose a local directory containing `graph.json`,
`.rosetta/` and a separately reviewed `answers.json`. Use the pinned
source commit as its revision. Keep the generated bundle, screenshots
and test logs private. With `SNAPSHOT` set to that directory and `SOURCE`
to the pinned checkout, run the following after the viewer tests.

```sh
cargo run --quiet -p rosetta-cli --example replay -- "$SNAPSHOT" json > "$SNAPSHOT/bundle.json"
export ROSETTA_JOURNEY_DIR="$(cd "$SNAPSHOT" && pwd)"
export ROSETTA_JOURNEY_REV="$(git -C "$SOURCE" rev-parse HEAD)"
(cd viewer && node --import ./test/setup.mjs --test dist-test/journeys.test.mjs)
```

The optional `markdown` format replaces `html` or `json` for a document
with Mermaid diagrams. Regenerate when the references change. The test
checks the pinned key and displayed citations. Recheck each cited location
against the source whenever the revision changes.
