#!/usr/bin/env bash
# Packs the MilkDrop preset sets for a GitHub release, one archive each, from local clones
# of projectM's repositories: presets-milkdrop-original and presets-cream-of-the-crop.
# Presets that show a brand are left out (milkviz example branded_presets). Each archive
# keeps the set's own README and LICENSE files and gets SOURCE.md: the repository, its
# commit and what was left out. The same clones give the same archives, byte for byte.
#
#   utils/milkviz-presets.sh <original clone> <cream clone> <out folder>
#     → <out>/milkdrop-presets-original.tar.gz, <out>/milkdrop-presets-cream.tar.gz
#
# A development tool, as utils/milkviz-textures.sh.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
original=$(cd "${1:?"использование: utils/milkviz-presets.sh <original> <cream> <папка>"}" && pwd)
cream=$(cd "${2:?}" && pwd)
out=${3:?}
mkdir -p "$out"
out=$(cd "$out" && pwd)
work="$root/build/milkviz-presets"

# pack <id> <clone> [<folder>]: the presets of <folder> in the clone (by default all of it)
# at the archive's root, as the starter list names them (original/<file>, cream/<category>/…)
pack() {
  local id=$1 src=$2 sub=${3:-}
  local dir="$work/$id"
  rm -rf "$dir"
  mkdir -p "$dir"
  local skip
  skip=$(cd "$root" && cargo run --release -q -p milkviz --example branded_presets -- "$src" 2>/dev/null)
  (cd "$src" && find . -type f \( -iname '*.milk' -o -iname 'README*' -o -iname 'LICENSE*' \) \
    -not -path './.git/*' -print0) | while IFS= read -r -d '' f; do
    if [[ -n "$skip" ]] && grep -qxF "$src/${f#./}" <<< "$skip"; then
      continue
    fi
    local to=${f#./}
    [[ -n "$sub" ]] && to=${to#"$sub"/}
    mkdir -p "$dir/$(dirname "$to")"
    cp -p "$src/$f" "$dir/$to"
  done
  {
    echo "# Source"
    echo
    echo "Repository: $(git -C "$src" remote get-url origin)"
    echo "Commit: $(git -C "$src" log -1 --format='%H (%cs)')"
    echo
    echo "Left out (they show a brand):"
    echo
    if [[ -n "$skip" ]]; then
      sed "s|^$src/|- |" <<< "$skip"
    else
      echo "- none"
    fi
  } > "$dir/SOURCE.md"
  # modes as well as times and owners: a clone's files are 644 or 600 by the umask it was
  # made with, and the archive would differ (the release workflow's clone against a local one)
  tar -C "$dir" --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    --mode=u+rw,go+r,go-w,a+X -cf - . |
    gzip -9 -n > "$out/milkdrop-presets-$id.tar.gz"
  echo "$id: пресетов $(find "$dir" -iname '*.milk' | wc -l), без брендов: $(grep -c . <<< "$skip" || true)"
  ls -l "$out/milkdrop-presets-$id.tar.gz"
  sha256sum "$out/milkdrop-presets-$id.tar.gz"
}

pack original "$original" Milkdrop-Original
pack cream "$cream"
