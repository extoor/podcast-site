#!/usr/bin/env bash
# Builds the texture set of the MilkDrop visualizer (milkviz) as one archive for a GitHub
# release (with textures/index.json, the list of files the player picks from): the
# pictures made by program (milkviz/examples/make_textures.rs) and the
# photographs and maps of milkviz/textures/sources.tsv — downloaded, checked by sha256,
# cropped, resized — with CREDITS.md (author, source, license of each file). The same
# sources give the same archive, byte for byte.
#
#   utils/milkviz-textures.sh <out folder>          → <out>/milkdrop-textures.tar.gz
#   utils/milkviz-textures.sh <out folder> --pin    also writes missing sha256 into the list
#
# Columns are read with a separator that isn't whitespace: `read` would merge empty ones.
# Needs: cargo, curl, sha256sum, unzip, ImageMagick (magick), tar, gzip. A development
# tool: run it in the dev container, not in CI or the images.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
out=${1:?"использование: utils/milkviz-textures.sh <папка> [--pin]"}
pin=${2:-}
list="$root/milkviz/textures/sources.tsv"
cache="$root/build/milkviz-textures/src"
work="$root/build/milkviz-textures/set"
rm -rf "$work"
mkdir -p "$cache" "$work/gen" "$work/textures" "$out"

echo "Картинки программы..."
cargo run --release -q -p milkviz --example make_textures -- "$work/gen" 2>/dev/null
for f in "$work"/gen/*.pam; do
  n=$(basename "$f" .pam)
  magick "$f" -strip -define png:compression-level=9 "$work/textures/$n.png"
done

echo "Фотографии и карты..."
failed=0
while IFS=$'\037' read -r name size crop url sum author title page license license_url; do
  [[ -z "$name" || "$name" == \#* ]] && continue
  file=${url%%#*}
  member=""
  [[ "$url" == *#* ]] && member=${url#*#}
  ext=${file##*.}
  [[ -n "$member" ]] && ext=zip
  src="$cache/$name.$ext"
  if [[ ! -s "$src" ]]; then
    curl -sfL --retry 3 -A "milkviz-textures/1.0" -o "$src.part" "$file"
    mv "$src.part" "$src"
  fi
  got=$(sha256sum "$src" | cut -d' ' -f1)
  if [[ "$sum" == "-" ]]; then
    if [[ "$pin" == "--pin" ]]; then
      awk -F'\t' -v OFS='\t' -v n="$name" -v s="$got" '$1 == n { $5 = s } 1' "$list" > "$list.tmp"
      mv "$list.tmp" "$list"
    else
      echo "  $name: нет sha256 в списке (получено $got; --pin запишет)"
      failed=1
      continue
    fi
  elif [[ "$got" != "$sum" ]]; then
    echo "  $name: sha256 не совпадает: $got вместо $sum"
    failed=1
    continue
  fi
  pic="$src"
  if [[ -n "$member" ]]; then
    pic="$cache/$name.${member##*.}"
    unzip -p "$src" "$member" > "$pic"
  fi
  geo=""
  if [[ -n "$crop" ]]; then
    read -r w h < <(magick identify -format '%w %h\n' "$pic[0]")
    IFS=, read -r x0 y0 x1 y1 <<< "$crop"
    geo=$(awk -v w="$w" -v h="$h" -v a="$x0" -v b="$y0" -v c="$x1" -v d="$y1" \
      'BEGIN { printf "%dx%d+%d+%d", (c - a) * w, (d - b) * h, a * w, b * h }')
  fi
  magick "$pic[0]" ${geo:+-crop "$geo" +repage} -resize "$size^" -gravity center \
    -extent "$size" -strip -quality 90 "$work/textures/$name.jpg"
done < <(tr '\t' '\037' < "$list")
[[ $failed == 0 ]] || { echo "Не собрано: исправьте список"; exit 1; }

echo "CREDITS.md..."
{
  echo "# MilkDrop visualizer textures: credits"
  echo
  echo "Pictures for MilkDrop 2 presets, under the names presets ask for. Not MilkDrop's"
  echo "own files: those are not under a free license."
  echo
  echo "## Made by program"
  echo
  echo "Drawn by milkviz (examples/make_textures.rs, MIT License):"
  echo
  (cd "$work/gen" && ls ./*.pam | sed 's|^\./||; s|\.pam$||' | sort | sed 's/.*/`&.png`/' | paste -sd ' ' | fold -s -w 90)
  echo
  echo "## Photographs and maps"
  echo
  echo "Each resized and cropped to the size given; saved as JPEG."
  echo
  echo "| File | Title | Author | Source | License |"
  echo "|---|---|---|---|---|"
  while IFS=$'\037' read -r name size crop url sum author title page license license_url; do
    [[ -z "$name" || "$name" == \#* ]] && continue
    lic=$license
    [[ -n "$license_url" ]] && lic="[$license]($license_url)"
    echo "| \`$name.jpg\` ($size) | $title | $author | [page]($page) | $lic |"
  done < <(tr '\t' '\037' < "$list")
} > "$work/CREDITS.md"

# the list the player picks from (names for sampler_<name>, random ones for rand00…rand15)
(cd "$work/textures" && ls | sort | sed 's/.*/"&"/' | paste -sd, | sed 's/^/[/; s/$/]/') > "$work/index.json"
mv "$work/index.json" "$work/textures/index.json"

echo "Архив..."
tar -C "$work" --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
  -cf - textures CREDITS.md | gzip -9 -n > "$out/milkdrop-textures.tar.gz"
ls -l "$out/milkdrop-textures.tar.gz"
sha256sum "$out/milkdrop-textures.tar.gz"
echo "картинок: $(ls "$work/textures" | wc -l)"
