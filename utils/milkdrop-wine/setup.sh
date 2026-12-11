#!/usr/bin/env bash
# The stand of real MilkDrop 2 under Wine, from nothing: packages, sources, Microsoft's shader
# compiler, a Wine prefix, the sound, then build.sh. Everything goes to build/milkdrop-wine/
# (not in git); run again after the dev container is rebuilt (the packages go with it).
#
#   utils/milkdrop-wine/setup.sh [sound file]   (default build/test-media/sound.mp3)
#
# What comes from where:
#   - MilkDrop 2's sources (Nullsoft, BSD-3-Clause): github.com/projectM-visualizer/milkdrop2;
#   - its data/*.fx (include.fx, the default shaders): MilkDrop3's copy,
#     github.com/milkdrop2077/MilkDrop3, code/resources/Milkdrop2/data (the plain MilkDrop 2
#     repository has none);
#   - d3dcompiler_47.dll (Microsoft's HLSL compiler, 32-bit): from Electron's win32-ia32
#     release, checked by sha256. Wine's own compiler (vkd3d) has no `if` in ps_2_0 and no
#     effect syntax; the stand gives Wine's d3dx9 Microsoft's compiler under both names
#     (d3dcompiler_43 and _47). The DirectX redistributable of June 2010 (its d3dx9_43 and the
#     legacy compiler MilkDrop asked for) is gone from Microsoft's site.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
work="$repo/build/milkdrop-wine"
sound=${1:-$repo/build/test-media/sound.mp3}
MILKDROP2=f05b0d811a87a17c4624170c26c93bac39b05bde
MILKDROP3=6b39088f789441e18cc1665519ee7ffe439cece5
ELECTRON=v33.2.1
ELECTRON_SHA256=3d625e4905574f382e7a06eb7c372c59cfb691939e6464e65f54b253057342b4
mkdir -p "$work"
cd "$work"

need=(wine wine32:i386 wine64 libwine:i386 mingw-w64 xvfb xauth libgl1-mesa-dri:i386 libgl1:i386 libglx-mesa0:i386 ffmpeg)
if ! dpkg -s "${need[@]}" >/dev/null 2>&1; then
  dpkg --print-foreign-architectures | grep -qx i386 || sudo dpkg --add-architecture i386
  sudo apt-get update -q
  sudo apt-get install -y -q --no-install-recommends "${need[@]}"
fi

fetch() {  # <repo url> <commit> <folder> [sparse path]
  [ -d "$3/.git" ] || git clone -q --filter=blob:none --no-checkout "$1" "$3"
  git -C "$3" fetch -q origin "$2" 2>/dev/null || true
  if [ -n "${4:-}" ]; then git -C "$3" sparse-checkout set "$4"; fi
  git -C "$3" checkout -q "$2"
}
fetch https://github.com/projectM-visualizer/milkdrop2 "$MILKDROP2" milkdrop2
fetch https://github.com/milkdrop2077/MilkDrop3 "$MILKDROP3" milkdrop3 code/resources/Milkdrop2/data

mkdir -p stage/Milkdrop2/data stage/Milkdrop2/presets stage/out
cp milkdrop3/code/resources/Milkdrop2/data/*.fx stage/Milkdrop2/data/
ln -sfn ../../../milkviz-textures/set/textures stage/Milkdrop2/textures

if [ ! -f stage/d3dcompiler_47.dll ]; then
  zip="electron-$ELECTRON-win32-ia32.zip"
  [ -f "$zip" ] || curl -fsSL -o "$zip" "https://github.com/electron/electron/releases/download/$ELECTRON/$zip"
  echo "$ELECTRON_SHA256  $zip" | sha256sum -c --quiet -
  python3 -I -c 'import sys, zipfile; open(sys.argv[2], "wb").write(zipfile.ZipFile(sys.argv[1]).read("d3dcompiler_47.dll"))' "$zip" stage/d3dcompiler_47.dll
  cp stage/d3dcompiler_47.dll stage/d3dcompiler_43.dll
fi

if [ ! -d prefix ]; then
  WINEPREFIX="$work/prefix" WINEDEBUG=-all xvfb-run -a wineboot -i >/dev/null 2>&1 || true
fi
# Winamp hands a visualizer 576 samples a channel each frame; mdhost reads them from here
ffmpeg -loglevel error -y -i "$sound" -f f32le -ac 2 -ar 44100 stage/sound.f32
head -c 4000000 /dev/zero > stage/silence.f32

"$here/build.sh"
