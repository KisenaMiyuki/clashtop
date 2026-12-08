#!/usr/bin/env bash
# Builds one release archive: clashtop, the pinned mihomo beside it, and both licenses.
#
# usage: tools/package.sh TARGET BINARY VERSION OUTDIR
#   TARGET   x86_64-linux or aarch64-linux (the key in packaging/mihomo.toml)
#   BINARY   the built clashtop executable
#   VERSION  v26.12.0 for a release, or any label for a test build
#   OUTDIR   where clashtop-VERSION-TARGET.tar.gz is written
#
# The archive holds one folder of the same name; clashtop's self-update
# (src/update.rs) relies on that layout.
set -euo pipefail

target=$1 binary=$2 version=$3 outdir=$4
root=$(cd "$(dirname "$0")/.." && pwd)
name="clashtop-$version-$target"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dir="$work/$name"
mkdir -p "$dir" "$outdir"

read -r asset sha256 url < <(python3 "$root/tools/mihomo_pin.py" get "$target")
mihomo_version=$(python3 "$root/tools/mihomo_pin.py" version)

echo "fetching $asset"
curl -fsSL --retry 3 -o "$work/$asset" "$url"
echo "$sha256  $work/$asset" | sha256sum -c -
gunzip -c "$work/$asset" > "$dir/mihomo"
chmod 755 "$dir/mihomo"
curl -fsSL --retry 3 -o "$dir/mihomo-LICENSE" \
  "https://raw.githubusercontent.com/MetaCubeX/mihomo/$mihomo_version/LICENSE"

install -m 755 "$binary" "$dir/clashtop"
install -m 644 "$root/README.md" "$dir/README.md"
install -m 644 "$root/LICENSE" "$dir/LICENSE"

cat > "$dir/mihomo-SOURCE.md" <<EOF
# mihomo

The \`mihomo\` file in this folder is mihomo $mihomo_version, unchanged from
upstream's release file \`$asset\`
(SHA-256 \`$sha256\` before unpacking), downloaded from
<https://github.com/MetaCubeX/mihomo/releases/tag/$mihomo_version>.

mihomo is licensed under the GNU General Public License, version 3; the full
text is in \`mihomo-LICENSE\`. clashtop is a separate program under the MIT
license (\`LICENSE\`) that starts mihomo and talks to it over its HTTP API.

The corresponding source for this mihomo is attached to the same clashtop
release as \`mihomo-$mihomo_version-source.tar.gz\` (upstream's source at that
tag) and \`mihomo-$mihomo_version-vendor.tar.gz\` (its Go dependencies), and
is also at <https://github.com/MetaCubeX/mihomo/tree/$mihomo_version>.
EOF

# both must run on the machine that built them before they ship
"$dir/clashtop" --version
"$dir/mihomo" -v

tar -C "$work" --owner=0 --group=0 --numeric-owner -czf "$outdir/$name.tar.gz" "$name"
echo "wrote $outdir/$name.tar.gz"
