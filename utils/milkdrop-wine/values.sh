#!/usr/bin/env bash
# milkviz's values against real MilkDrop 2's, frame by frame: each preset of a list runs on the
# stand (run.sh, MDW_FRAME_LOG and MDW_VALUES_LOG) and in the example frame_values on the same
# sound; prints, a preset a line, the first frame where a value differs (relatively more than
# 1e-5, or one is NaN and the other not) and which — "same" when none does in all the frames.
# The sound's levels (bass … treb_att) are checked too. Not for production.
#
#   utils/milkdrop-wine/values.sh <presets> <list> <sound> <frames> <out>
#
# MDW_REREAD=1: only compare the logs of an earlier run again.
# Sized to the machine: MilkDrop on all the cores side by side (MDW_JOBS), under nice 19.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
names=zoom,zoomexp,rot,warp,cx,cy,dx,dy,sx,sy,decay,gamma,echo_zoom,echo_alpha,wave_r,wave_g,wave_b,wave_a,wave_x,wave_y,wave_mystery,wave_mode,ob_size,ob_r,ob_g,ob_b,ob_a,ib_size,ib_r,ib_g,ib_b,ib_a,mv_x,mv_y,mv_dx,mv_dy,mv_l,mv_r,mv_g,mv_b,mv_a
names=$names,$(seq -s, -f 'q%g' 1 32),bass,mid,treb,bass_att,mid_att,treb_att

if [[ "${1:-}" == one ]]; then
  presets=$2 p=$3 frames=$4 out=$5
  b=${p%.milk}; b=${b//\//__}
  if [[ -z "${MDW_REREAD:-}" ]]; then
  rm -rf "$out/$b"; mkdir -p "$out/$b/shots"
  MDW_SOUND="$out/sound.f32" MDW_FRAME_LOG="$out/$b/stand.log" MDW_VALUES_LOG="$out/$b/levels.log" \
    nice -n 19 timeout 300 "$here/run.sh" "$presets/$p" "$out/$b/shots" "$((frames - 1))" > /dev/null 2>&1 || true
  rm -rf "$out/$b/shots"
  nice -n 19 timeout 300 "$root/target/release/examples/frame_values" "$presets/$p" "$out/sound.f32" "$frames" "$names" \
    > "$out/$b/ours.log" 2> /dev/null || true
  fi
  python3 -I - "$out/$b" "$names" "$p" <<'PY'
import math, sys
d, names, p = sys.argv[1], sys.argv[2].split(","), sys.argv[3]
import os
def lines(name):
    # a missing log: no per-frame equations; a broken line (a run cut short): skipped
    if not os.path.exists(d + "/" + name):
        return []
    return [f for f in (l.split() for l in open(d + "/" + name, errors="replace"))
            if len(f) > 2 and f[1].isdigit()]
stand = {}
for f in lines("stand.log"):
    stand[int(f[1])] = dict(kv.split("=", 1) for kv in f[2:] if "=" in kv)  # a frame's last line wins
for f in lines("levels.log"):
    v = stand.setdefault(int(f[1]), {})
    v.update(zip(["bass", "mid", "treb", "bass_att", "mid_att", "treb_att"], f[4:10]))
first = None
for l in open(d + "/ours.log", errors="replace"):
    f = l.split()
    if len(f) < 2 or f[0] != "VALUES":
        continue
    n = int(f[1]); ref = stand.get(n)
    if ref is None:
        continue
    bad = []
    for name, ours in zip(names, f[2:]):
        if name not in ref:
            continue
        a, b = float(ours), float(ref[name])
        if math.isnan(a) and math.isnan(b):
            continue
        if math.isnan(a) != math.isnan(b) or abs(a - b) > 1e-5 * max(1.0, abs(b)):
            bad.append(f"{name} {a:.6g}/{b:.6g}")
    if bad:
        first = (n, bad)
        break
if not stand:
    print(f"none\t{p}")
elif first:
    print(f"{first[0]}\t{p}\t{'; '.join(first[1][:6])}")
else:
    print(f"same\t{p}")
PY
  exit 0
fi

presets=$(cd "$1" && pwd) list=$2 sound=$3 frames=$4 out=$5
mkdir -p "$out"; out=$(cd "$out" && pwd)
jobs=${MDW_JOBS:-$(nproc)}
[[ -n "${MDW_REREAD:-}" ]] || {
(cd "$root" && cargo build -q --release -p milkviz --example frame_values)
ffmpeg -loglevel error -y -i "$sound" -f f32le -ac 2 -ar 44100 "$out/sound.f32"
}
export MDW_REREAD
grep -v '^\s*$' "$list" | xargs -d '\n' -P "$jobs" -I{} "$0" one "$presets" {} "$frames" "$out" | sort -n > "$out/result.txt"
cat "$out/result.txt"
