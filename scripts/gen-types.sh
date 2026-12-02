#!/usr/bin/env sh
# Regenerate the IR JSON Schema and the viewer's TypeScript types from it.
# CI runs this and fails if anything changed.
set -eu
cd "$(dirname "$0")/.."
cargo run --quiet -p rosetta-cli -- schema ir > schema/ir.schema.json
for s in truth atlas domain tour glossary triage; do
  cargo run --quiet -p rosetta-cli -- schema "$s" > "schema/$s.schema.json"
done
(cd viewer && npm run --silent gen:types)
