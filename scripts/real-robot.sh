#!/usr/bin/env sh
# Run Rosetta on a real robot description without keeping a copy of it.
#   scripts/real-robot.sh
#
# Downloads one URDF file at a pinned commit into target/real/ (ignored by
# git), verifies its checksum, and scores Rosetta against
# fixtures/ur5-real/truth.toml. See fixtures/ur5-real/README.md.
set -eu
cd "$(dirname "$0")/.."

commit=058b923dc2e7fdde1049e00f2e2aa9b95a659a64
file=robots/ur_description/urdf/ur5_robot.urdf
sha=cede880fc2a987ef9dd23bbcda3e0ad1e7b1df8b58d638d100cfbff8ebc806cb
url=https://raw.githubusercontent.com/Gepetto/example-robot-data/$commit/$file

dir=target/real/ur5
rm -rf "$dir"
mkdir -p "$dir/urdf" "$dir/.rosetta"
curl -fsSL --retry 3 -o "$dir/urdf/ur5_robot.urdf" "$url"
if command -v sha256sum >/dev/null 2>&1; then
  got=$(sha256sum "$dir/urdf/ur5_robot.urdf" | cut -d' ' -f1)
else
  got=$(shasum -a 256 "$dir/urdf/ur5_robot.urdf" | cut -d' ' -f1)
fi
[ "$got" = "$sha" ] || { echo "checksum mismatch: got $got, want $sha" >&2; exit 1; }
cp fixtures/ur5-real/atlas.toml "$dir/.rosetta/atlas.toml"

# Score the extraction and the body against the truth.
ROSETTA_REAL_UR5=$PWD/$dir cargo test --quiet --locked -p rosetta-cli --test real_robot

# The commands a user would run.
cargo build --quiet --locked -p rosetta-cli
bin=$PWD/target/debug/rosetta
git -C "$dir" init -q
(cd "$dir" && "$bin" init --no-github >/dev/null && "$bin" check && "$bin" atlas export --format svg --projection body -o body.svg)
echo "real robot (UR5): ok"
