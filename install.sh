#!/usr/bin/env sh
# Install rosetta from a GitHub release.
#
#   curl -fsSL https://raw.githubusercontent.com/angusbezzina/rosetta/main/install.sh | sh
#
# Environment:
#   ROSETTA_VERSION      a release tag (default: the latest release)
#   ROSETTA_INSTALL_DIR  where to put the binary (default: ~/.local/bin)
#   ROSETTA_REPO         owner/repo to download from (default: angusbezzina/rosetta)
#
# The archive's SHA-256 is checked against the release's .sha256 file
# before anything is installed.
set -eu

repo="${ROSETTA_REPO:-angusbezzina/rosetta}"
dest="${ROSETTA_INSTALL_DIR:-$HOME/.local/bin}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  *)
    echo "rosetta: no prebuilt binary for $(uname -s) $(uname -m)." >&2
    echo "Build it instead: cargo install --git https://github.com/$repo rosetta-cli" >&2
    exit 1
    ;;
esac

if [ -n "${ROSETTA_VERSION:-}" ]; then
  tag="$ROSETTA_VERSION"
else
  tag=$(curl -fsSL "https://api.github.com/repos/$repo/releases/latest" \
    | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -n 1)
fi
if [ -z "$tag" ]; then
  echo "rosetta: could not find a release of $repo" >&2
  exit 1
fi

name="rosetta-$tag-$target"
url="https://github.com/$repo/releases/download/$tag/$name.tar.gz"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

echo "Downloading rosetta $tag for $target"
curl -fsSL "$url" -o "$tmp/$name.tar.gz"
curl -fsSL "$url.sha256" -o "$tmp/$name.tar.gz.sha256"

expected=$(cut -d ' ' -f 1 < "$tmp/$name.tar.gz.sha256")
if command -v sha256sum > /dev/null 2>&1; then
  actual=$(sha256sum "$tmp/$name.tar.gz" | cut -d ' ' -f 1)
else
  actual=$(shasum -a 256 "$tmp/$name.tar.gz" | cut -d ' ' -f 1)
fi
if [ "$expected" != "$actual" ]; then
  echo "rosetta: checksum mismatch for $name.tar.gz; nothing installed" >&2
  exit 1
fi

tar xzf "$tmp/$name.tar.gz" -C "$tmp"
mkdir -p "$dest"
install -m 0755 "$tmp/$name/rosetta" "$dest/rosetta"
echo "Installed $dest/rosetta"
case ":$PATH:" in
  *":$dest:"*) ;;
  *) echo "Add $dest to your PATH to run it." ;;
esac
"$dest/rosetta" --version
