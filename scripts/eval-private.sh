#!/usr/bin/env sh
# Score Rosetta against a private ground truth.
#   scripts/eval-private.sh <truth.toml> <repo dir>
# Example: scripts/eval-private.sh ~/Development/virgil/.rosetta/truth.toml ~/Development/virgil
#
# Validates the truth, then extracts the repo and scores the result.
# Output is scores and part names only: never file contents.
set -eu
truth=$1
repo=$2
cd "$(dirname "$0")/.."
[ -d "$repo" ] || { echo "no repo at $repo" >&2; exit 2; }
cargo build --quiet --release -p rosetta-cli
bin=target/release/rosetta
$bin truth check "$truth"
ROSETTA_PRIVATE_TRUTH=$truth cargo test --quiet -p rosetta-check --test fixtures private_truth_when_available
echo "default layers:"
$bin eval --truth "$truth" --repo "$repo"
echo "all layers:"
$bin eval --truth "$truth" --repo "$repo" --all-layers
