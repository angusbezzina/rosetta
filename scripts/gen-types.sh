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
for f in environments small-product; do
  cargo run --quiet -p rosetta-cli -- atlas bundle "fixtures/$f/repo" \
    | python3 -m json.tool --indent 1 > "viewer/test/$f.bundle.json"
done
