#!/usr/bin/env bash
# milkviz against real MilkDrop 2 (the stand, run.sh): one frame of each preset of a list,
# on the same sound, time, noise textures, random shader values and random pictures — ours
# from utils/milkviz-test.mjs, MilkDrop's with milkviz's random ones (MDW_NOISE_DIR,
# MDW_SHADER_RANDOMS, MDW_RAND_TEXTURES, from the example shader_randoms and the .rand our
# page writes); PSNR and SSIM, the pictures side by side (ours on the left), MilkDrop's
# messages per preset. Not for production.
#
#   utils/milkdrop-wine/compare.sh <presets> <list> <sound> <frames> <out>
#
# <frames>: as milkviz-test.mjs --frames (that many drawn: MilkDrop's frame <frames> - 1).
# Sized to the machine, gently: MilkDrop runs side by side on half the cores (one software
# GL thread each; MDW_JOBS), ours in MDW_VIEWS Chromiums (2 from 16 cores), all under nice
# 19 with time limits. Prints "PSNR SSIM preset", "!" for a preset MilkDrop didn't draw
# right (a shader it couldn't compile: <out>/ref/<name>.log).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
cores=$(nproc)
jobs=${MDW_JOBS:-$(( cores / 2 > 0 ? cores / 2 : 1 ))}
views=${MDW_VIEWS:-$(( cores >= 16 ? 2 : 1 ))}
export LP_NUM_THREADS=1 MAGICK_THREAD_LIMIT=1

if [[ "${1:-}" == one ]]; then
  # one preset of the list in MilkDrop (run by xargs)
  presets=$2 p=$3 frames=$4 out=$5
  b=${p%.milk}; b=${b//\//__}
  "$root/target/release/examples/shader_randoms" "$presets/$p" "$out/sound.f32" "$frames" "$out/randoms/$b.txt" 2>/dev/null ||
    rm -f "$out/randoms/$b.txt"
  rand=; [[ -s "$out/ours/$b.rand" ]] && rand="$out/ours/$b.rand"
  mkdir -p "$out/ref/$b"
  MDW_SOUND="$out/sound.f32" MDW_NOISE_DIR="$out/noise" MDW_RAND_TEXTURES="$rand" MDW_SHADER_RANDOMS="$out/randoms/$b.txt" \
    nice -n 19 timeout 180 "$here/run.sh" "$presets/$p" "$out/ref/$b" "$((frames - 1))" \
    2> >(grep -v '^\[mdhost\]' > "$out/ref/$b.log") > /dev/null || true
  exit 0
fi
if [[ "${1:-}" == measure ]]; then
  # one preset's PSNR and SSIM and its pair of pictures (run by xargs)
  p=$2 frames=$3 out=$4
  b=${p%.milk}; b=${b//\//__}
  o="$out/ours/$b.png" r="$out/ref/$b/$((frames - 1)).ppm"
  [[ -s "$o" && -s "$r" ]] || { printf "%-8s %-8s %s\n" - - "$p" > "$out/pairs/$b.txt"; exit 0; }
  ps=$(magick compare -metric PSNR "$o" "$r" null: 2>&1 | cut -d' ' -f1 || true)
  ss=$(magick compare -metric SSIM "$o" "$r" null: 2>&1 | cut -d' ' -f1 || true)
  magick "$o" "$r" +append "$out/pairs/$b.png"
  bad=" "; grep -q '^\[shader\]' "$out/ref/$b.log" 2>/dev/null && bad="!"
  printf "%-8.2f %-8.3f %s%s\n" "$ps" "$ss" "$bad" "$p" > "$out/pairs/$b.txt"
  exit 0
fi

[[ $# -eq 5 ]] || { echo "использование: compare.sh <пресеты> <список> <звук> <кадров> <папка>"; exit 2; }
presets=$(cd "$1" && pwd); list=$(realpath "$2"); sound=$(realpath "$3"); frames=$4
mkdir -p "$5"; out=$(cd "$5" && pwd)
[[ -s "$root/build/milkdrop-wine/stage/vis_milk2.dll" ]] || { echo "нет стенда: utils/milkdrop-wine/setup.sh"; exit 1; }
mkdir -p "$out/ref" "$out/pairs" "$out/randoms" "$out/noise" "$out/ours"
grep -v '^[[:space:]]*$' "$list" | while IFS= read -r p; do
  if [[ -f "$presets/$p" ]]; then echo "$p"; else echo "нет файла: $presets/$p" >&2; fi
done > "$out/list"
[[ -s "$out/list" ]] || { echo "в списке нет ни одного пресета"; exit 1; }
ffmpeg -v error -y -i "$sound" -t 120 -f f32le -ac 2 -ar 44100 "$out/sound.f32"
(cd "$root" && cargo build -q --release -p milkviz --example shader_randoms &&
  cargo build -q --release -p milkviz --target wasm32-unknown-unknown)
"$root/target/release/examples/shader_randoms" --noise "$out/noise"

# the pictures for the shaders: the stand's (setup.sh links them), ours the same
textures=$(cd "$root/build/milkdrop-wine/stage/Milkdrop2/textures" && pwd -P)
# ours first (MilkDrop takes the random pictures our page picked): $views Chromiums
pids=()
port=8291
for (( v = 0; v < views; v++ )); do
  awk -v n="$views" -v v="$v" 'NR % n == v' "$out/list" > "$out/list.$v"
  [[ -s "$out/list.$v" ]] || continue
  while (: > "/dev/tcp/127.0.0.1/$port") 2>/dev/null; do port=$((port + 1)); done
  (cd "$root" && nice -n 19 timeout 3600 node utils/milkviz-test.mjs "$presets" "$sound" --shots "$out/ours" \
    --list "$out/list.$v" --frames "$frames" --port "$port" --textures "$textures" > "$out/ours.$v.log" 2>&1) &
  pids+=($!); port=$((port + 1))
done
for p in "${pids[@]}"; do wait "$p" || echo "наши кадры: см. $out/ours.*.log"; done

# then MilkDrop's, $jobs side by side, and the measures
xargs -a "$out/list" -d '\n' -P "$jobs" -I{} "$0" one "$presets" {} "$frames" "$out"
xargs -a "$out/list" -d '\n' -P "$jobs" -I{} nice -n 19 "$0" measure {} "$frames" "$out"
printf "%-8s %-8s %s\n" PSNR SSIM preset
while IFS= read -r p; do b=${p%.milk}; cat "$out/pairs/${b//\//__}.txt"; done < "$out/list"
