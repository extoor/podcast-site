#!/bin/sh
# Real MilkDrop 2 (vis_milk2.dll, built by build.sh) under Wine on a virtual X screen: one
# preset from frame 0, time = frame / fps, the sound of build/milkdrop-wine/stage/sound.f32
# (or $MDW_SOUND, raw float32 stereo 44.1 kHz) as Winamp hands it; the frames asked for go to
# <out>/<frame>.ppm, 512×512 (MilkDrop sizes its window from the screen: 0.625 of 880,
# down to 64s). Two runs give the same pictures bit for bit. MilkDrop's messages (shader
# errors and the like) go to stderr, "[MessageBox] …"; mdhost ends with the number of
# random numbers asked for.
#   utils/milkdrop-wine/run.sh <preset.milk> <out> <frames, e.g. 2,30,60> [fps, 60]
set -e
here=$(cd "$(dirname "$0")" && pwd)
work=$(cd "$here/../../build/milkdrop-wine" && pwd)
preset=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
mkdir -p "$2"; out=$(cd "$2" && pwd)
sound=$(cd "$(dirname "${MDW_SOUND:-$work/stage/sound.f32}")" && pwd)/$(basename "${MDW_SOUND:-sound.f32}")
last=$(echo "$3" | tr , '\n' | sort -n | tail -1)
win() { echo "Z:$1" | tr / '\\'; }
# a folder of its own for each run (MilkDrop reads and writes milk2.ini next to the plugin:
# runs side by side would see each other's): links to the stage, a fresh milk2.ini
run=$(mktemp -d "$work/run.XXXXXX")
trap 'rm -rf "$run"' EXIT
for f in vis_milk2.dll mdhost.exe d3dcompiler_43.dll d3dcompiler_47.dll; do ln -s "$work/stage/$f" "$run/$f"; done
mkdir -p "$run/Milkdrop2/presets"
ln -s "$work/stage/Milkdrop2/data" "$run/Milkdrop2/data"
ln -s "$work/stage/Milkdrop2/textures" "$run/Milkdrop2/textures"
cp "$here/milk2.ini" "$run/milk2.ini"
cd "$run"
export WINEPREFIX="$work/prefix" WINEDEBUG=-all WINEDLLOVERRIDES="d3dcompiler_43,d3dcompiler_47=n,b"
MDW_FPS=${4:-60} MDW_PRESET=$(win "$preset") MDW_SHOTS=$3 MDW_OUT=$(win "$out") \
  timeout 300 xvfb-run -a -s "-screen 0 1280x880x24" wine mdhost.exe vis_milk2.dll "$(win "$sound")" $((last + 1)) 2>&1 \
  | grep -v 'X connection' >&2 || true
ls "$out"/*.ppm >/dev/null
