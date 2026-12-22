# Review a repository map

Use [Fieldbook](../../fixtures/journeys/README.md) to explore a reviewed
snapshot offline. Use [multiplatform](../../fixtures/multiplatform/truth.toml)
to measure discovery from source. The two fixtures answer different
questions. Fieldbook has no extraction score.

## Reproduce the walkthrough

From a clean checkout with Rust installed, run the following commands.
The CLI embeds the checked-in viewer. The example requires no API key
or running product. Once Cargo has the locked dependencies, the build
also works with `--offline`.

```sh
cargo build --locked -p rosetta-cli
cargo run --locked -q -p rosetta-cli --example replay -- fixtures/journeys html > /tmp/fieldbook.html
target/debug/rosetta overlay fixtures/journeys/.rosetta --graph fixtures/journeys/graph.json
target/debug/rosetta atlas export fixtures/multiplatform/repo --redact -o /tmp/targets.html
```

Open Fieldbook with networking disabled. Select a counted group to
inspect its members. Compare send on desktop and iPhone, then follow
the clip from the extension to the local service. Change from **2D map**
to **3D cutaway** and **Outline** while **Data flow** is on. Open
**Inspect evidence** on a step. Visit a neighbour, return to the step and reload. Try
`#view=map&tour=missing&sel=svc:missing` and recover with **Overview**.
For each claim, distinguish source declarations, inferred activity,
proposed corrections and observed results. A visible arrow alone
cannot prove a request ran.

## Investigate missing or misleading parts

1. Clear the platform and environment filters. Search by name, ID or
   alias. Check hidden graph layers and repository exclusions. Compare
   the result with `rosetta extract --graph-only "$ROOT"` and
   `rosetta triage list "$ROOT"`. Inspect the entry point, manifest,
   referenced build script and deployment arguments in that revision.
2. For a missing app, check the [product rules](../extractors/products.md)
   and whether a native host belongs to another part. Resolve a mistaken
   scope or ambiguous identity through [triage](../triage.md). If a target
   is absent from the extracted metadata, reduce the case to a synthetic
   fixture, assert the positive and negative targets and correct the
   detector. An alias alone supplies no platform evidence.
3. For an integration, establish the caller, purpose and direction.
   Look for a request or a verified incoming webhook. A dependency,
   import or configuration variable alone leaves runtime use unresolved.
   Keep hosting, release channels and use of the service separate.
4. [Check source drift](../serve.md#check-a-source-and-handle-changes).
   Preview a replacement before submitting a proposal. Rebuild the atlas
   and check both the affected relationships and unrelated landmarks.
   [Add a tour and an independent key](../../fixtures/journeys/README.md#add-and-verify-a-journey)
   only for handoffs and outcomes supported by the source.

## Reproduce the discovery checks

```sh
cargo test --locked -p rosetta-extract --test discovery --test linking
for f in small-product microservices terraform-heavy shipped multiplatform robot-arm
do
  target/debug/rosetta eval --truth "fixtures/$f/truth.toml" \
    --repo "fixtures/$f/repo" --all-layers --json --aggregate
done
```

The six single-repository runs on 2026-12-18 produced these uncurated
counts. Dashes indicate categories with no expected parts. The robot
uses a separate vocabulary. The linking test also merges the three-repo
fixture, scored on its default layer pending the delivery key in
`rosetta-l31`.

| Fixture | Containers | Stores | Externals | Edge precision | Edge recall |
|---|---:|---:|---:|---:|---:|
| small-product | 3/3 | 2/2 | 5/5 | 19/19 | 19/19 |
| microservices | 6/6 | 3/3 | 2/2 | 28/28 | 28/28 |
| terraform-heavy | 3/3 | 6/6 | 4/4 | 30/30 | 30/30 |
| shipped | 4/4 | — | — | 4/4 | 4/4 |
| multiplatform | 7/7 | — | — | 5/5 | 5/5 |
| robot-arm | — | — | — | 18/18 | 18/18 |

The public gate requires at least 90% recall in each software family,
90% edge precision and 70% edge recall. The fixture tests also require
all expected parts, six explicit platform targets and three launch
roles in the multi-platform example. A handset must never become a
second desktop application. A canary in the input must stay out of the
output. Omit `--aggregate` for [matching diagnostics](../truth-format.md#compare-extraction-and-curation).

## Interpret the separate private evaluation

Keep the original key, refreshed key, pinned source, reviewed graph,
detailed diagnostics and captures outside the checkout. Only aggregate
counts are reported here. The original key on its original snapshot
reproduced 5/14 containers, 0/6 stores, 3/11 externals and 3/63 edges.
With the updated extractor these became 6/14, 1/6, 3/11 and 3/63.
Precision fell from 3/22 to 3/29. The refreshed key includes more parts
and connections, so the table below uses that same larger key for all
three rows on a second fixed revision.

| Default scope | Containers | Stores | Externals | Edge precision | Edge recall |
|---|---:|---:|---:|---:|---:|
| Previous extraction | 7/16 | 0/9 | 3/12 | 3/36 | 3/80 |
| Updated extraction | 13/16 | 1/9 | 3/12 | 3/44 | 3/80 |
| After independent source review | 16/16 | 9/9 | 12/12 | 40/85 | 40/80 |

Updated extraction and curation each covered 8/8 platform expectations
and 3/3 explicit launch roles. Review reconciled aliases and grouped
resources, then added separately sourced claims while retaining extra
connections. The more specific desktop OS remains disputed. Of 77
missing automatic connections, 51 lack an endpoint. After review, all
endpoints resolve but 40 expected connections remain absent and 45
claims are extra, including one reversed pair. Across **all** layers,
edge precision and recall are 4/62 and 4/94 before review, then 41/103
and 41/94 after review.

The private run falls short of the discovery targets. Root-level
attribution, operational tools, dynamically selected clients, inferred
provider dependencies and differences between logical and physical
stores all need review (`rosetta-2dy`). Do not infer live deployment,
commit, delivery or display from a static source reference.

## Verify changes

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
(cd viewer && npm ci)
./scripts/gen-types.sh
(cd viewer && npm run typecheck && npm test && npm run build && npm run size)
git diff --exit-code -- schema viewer/src/generated viewer/test viewer/dist
```

The synthetic replay checks 57 stops across the map, cutaway input and
Outline. Test the WebGL renderer separately in a browser. Drag across
all four layers, trace a sidebar connection, rotate the cutaway and
check that fallback to the map preserves the selection. HTML supports
offline playback. SVG and PNG show static projections. ATLAS.md and
Mermaid retain captions and explicit handoffs. Local source resolution
and proposals require a server.

The owner selected the illustrated 2D and 3D direction after reviewing
the previous shell. The implementation uses the cutaway for guided 3D
exploration and keeps the detailed World in **Open Atlas**. On the
pinned source, [automatic suggestions](../auto-journeys.md) identified
seven reading paths with 15 citations and no verified handoffs between
those locations. The independent reviewed replay has seven paths with
57 stops. Suggestions leave the extraction scores above unchanged.
[Owner review of the integrated result and reader testing](protocol.md#repository-map-review)
remain open under `rosetta-2wg.5.1` and `rosetta-2wg.5.5`.
