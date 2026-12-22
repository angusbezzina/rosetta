#!/usr/bin/env sh
# Regenerate the IR, layout and bundle JSON Schemas and the viewer's TypeScript types from it.
# CI runs this and fails if anything changed.
set -eu
cd "$(dirname "$0")/.."
cargo run --quiet -p rosetta-cli -- schema ir > schema/ir.schema.json
cargo run --quiet -p rosetta-cli -- schema layout > schema/layout.schema.json
cargo run --quiet -p rosetta-cli -- schema bundle > schema/bundle.schema.json
for s in truth atlas domain tour glossary triage; do
  cargo run --quiet -p rosetta-cli -- schema "$s" > "schema/$s.schema.json"
done
(cd viewer && npm run --silent gen:types)
# A real bundle for the viewer's tests (a fixture without dated reasons, so
# it never goes stale).
cargo run --quiet -p rosetta-cli -- atlas bundle fixtures/microservices/repo \
  | python3 -m json.tool --indent 1 > viewer/test/fixture.bundle.json
for f in environments small-product nested robot-arm; do
  cargo run --quiet -p rosetta-cli -- atlas bundle "fixtures/$f/repo" \
    | python3 -m json.tool --indent 1 > "viewer/test/$f.bundle.json"
done
# ATLAS.md for every fixture: the viewer's tests parse its Mermaid diagrams
# (E11.2: they must render on GitHub).
mkdir -p viewer/test/atlas
# Keep the test snapshots at one final newline, including when the last
# section is a table or a fenced Mermaid diagram.
write_atlas_snapshot() {
  snapshot_path=$1
  shift
  snapshot=$(cargo run --quiet -p rosetta-cli "$@")
  printf '%s\n' "$snapshot" > "$snapshot_path"
}
for d in fixtures/*/repo fixtures/*/repos/*; do
  # The hygiene fixture's graph depends on whether helm is installed.
  case "$d" in fixtures/hygiene/*) continue ;; esac
  name=$(echo "$d" | sed -e 's#^fixtures/##' -e 's#/repos\{0,1\}/\{0,1\}#-#' -e 's#-$##' -e 's#/#-#g')
  write_atlas_snapshot "viewer/test/atlas/$name.md" -- atlas doc "$d"
done
# A reviewed snapshot exercises paths independently of the discovery benchmark.
cargo run --quiet -p rosetta-cli --example replay -- fixtures/journeys json > viewer/test/journeys.bundle.json
write_atlas_snapshot viewer/test/atlas/journeys.md --example replay -- fixtures/journeys markdown
