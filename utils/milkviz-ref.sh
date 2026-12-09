#!/usr/bin/env bash
# A check of the MilkDrop visualizer (milkviz) against a reference: libprojectM 4 as a tool —
# built from its sources in build/milkviz-ref/, linked to utils/milkviz-ref.c, none of its
# code taken into the project. projectM is not MilkDrop itself (its sound analysis differs
# from MilkDrop's code, for one), so a difference is judged by MilkDrop's source; on silence
# the sound levels of both are exactly 1, and only the drawing is compared.
#
#   utils/milkviz-ref.sh build
#       clones projectM (tag $PM_TAG), patches it for the local build only — frame time from
#       the frame number (PM_FRAME_STEP), the sound levels of each frame in the log
#       (PM_AUDIO_LOG), the y of the warp waves and the hue mix by fShader as in MilkDrop's
#       code, a start on black (not on the frame of projectM's idle preset with its logo) —
#       builds it and
#       the harness
#   utils/milkviz-ref.sh compare <presets folder> <list> <sound> <frames> <out folder> [textures]
#       frame <frames> of each preset of the list (paths in the folder, a line each) in both,
#       PSNR and SSIM a line each, pictures side by side (ours on the left) in <out>/pairs
#
# Needs: git, cmake, a C/C++ compiler, EGL and GL headers (libegl-dev, libgl-dev), glm,
# ffmpeg, ImageMagick, node and Chromium (utils/milkviz-test.mjs). A development tool.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/build/milkviz-ref"
tag=${PM_TAG:-v4.1.8}
step=0.016666666666666666

build() {
  mkdir -p "$dir"
  if [[ ! -d "$dir/projectm" ]]; then
    git clone -q --depth 1 --branch "$tag" --recurse-submodules --shallow-submodules \
      https://github.com/projectM-visualizer/projectm.git "$dir/projectm"
  fi
  (cd "$dir/projectm" && git checkout -q -- . && python3 - <<'EOF'
p = "src/libprojectM/TimeKeeper.cpp"
s = open(p).read()
s = s.replace("#include <random>\n", "#include <random>\n#include <cstdlib>\n", 1)
old = "    double currentFrameTime = std::chrono::duration<double>(currentTime - m_startTime).count();"
assert old in s
s = s.replace(old, old + """
    static const char* step = std::getenv("PM_FRAME_STEP");
    static long frames = -1;
    if (step) { currentFrameTime = std::atof(step) * static_cast<double>(frames < 0 ? 0 : frames); frames++; }""", 1)
open(p, "w").write(s)
p = "src/libprojectM/Audio/PCM.cpp"
s = open(p).read()
old = "    m_treble.Update(m_spectrumL, secondsSinceLastFrame, frame);\n"
assert s.count(old) == 1
s = s.replace(old, old + """    if (std::getenv("PM_AUDIO_LOG"))
    {
        std::fprintf(stderr, "AUDIO %u %.6f %.6f %.6f %.6f %.6f %.6f %.6f\\n", frame, secondsSinceLastFrame,
                     m_bass.CurrentRelative(), m_middles.CurrentRelative(), m_treble.CurrentRelative(),
                     m_bass.AverageRelative(), m_middles.AverageRelative(), m_treble.AverageRelative());
    }
""")
open(p, "w").write("#include <cstdio>\n#include <cstdlib>\n" + s)
# projectM's frame stands the other way up from MilkDrop's, and its warp shader flips v for it
# but not the y of the four warp waves: MilkDrop's code has m_verts[n].y there (milkdropfs.cpp,
# "warping:"), which is -pos.y in projectM's frame
p = "src/libprojectM/MilkdropPreset/Shaders/PresetWarpVertexShaderGlsl330.vert"
s = open(p).read()
assert s.count("pos.y * warpFactors") == 4
open(p, "w").write(s.replace("pos.y * warpFactors", "(-pos.y) * warpFactors"))
# the hue of the composite without a shader: MilkDrop mixes it with white by fShader
# (ShowToUser_NoShaders: shade * fShaderAmount + 1 * (1 - fShaderAmount)); projectM leaves
# the mix out and tints every such preset
p = "src/libprojectM/MilkdropPreset/VideoEcho.cpp"
s = open(p).read()
old = "            m_shade[i][k] = 0.5f + 0.5f * m_shade[i][k];\n"
assert s.count(old) == 1
s = s.replace(old, old + "            m_shade[i][k] = m_shade[i][k] * m_presetState.shader + 1.0f * (1.0f - m_presetState.shader);\n")
open(p, "w").write(s)
# a preset starts on the last frame of the one before; the one before ours is projectM's idle
# preset, with its logo: a reference run starts on black, as MilkDrop's first preset does
p = "src/libprojectM/ProjectM.cpp"
s = open(p).read()
old = "    if (m_activePreset)\n    {\n        preset->DrawInitialImage("
assert s.count(old) == 1
s = s.replace(old, "    if (m_activePreset && !std::getenv(\"PM_FRAME_STEP\"))\n    {\n        preset->DrawInitialImage(")
open(p, "w").write("#include <cstdlib>\n" + s)
EOF
  )
  cmake -S "$dir/projectm" -B "$dir/pm-build" -DCMAKE_BUILD_TYPE=Release -DENABLE_PLAYLIST=OFF \
    -DENABLE_SYSTEM_PROJECTM_EVAL=OFF -DBUILD_TESTING=OFF -DCMAKE_INSTALL_PREFIX="$dir/pm-install" > "$dir/cmake.log"
  nice -n 19 cmake --build "$dir/pm-build" -j2 > "$dir/build.log"
  cmake --install "$dir/pm-build" >> "$dir/build.log"
  gcc -O2 -Wall -o "$dir/milkviz-ref" "$root/utils/milkviz-ref.c" -I"$dir/pm-install/include" \
    -L"$dir/pm-install/lib" -lprojectM-4 -lEGL -lGL -Wl,-rpath,"$dir/pm-install/lib"
  echo "собрано: $dir/milkviz-ref"
}

compare() {
  local presets list sound frames out textures
  presets=$(cd "$1" && pwd)
  list=$(realpath "$2")
  sound=$(realpath "$3")
  frames=$4
  out=$5
  textures=${6:-}
  [[ -x "$dir/milkviz-ref" ]] || { echo "нет эталона: utils/milkviz-ref.sh build"; exit 1; }
  mkdir -p "$out/ref" "$out/pairs"
  out=$(cd "$out" && pwd)
  # the raw samples of the same sound (Chromium decodes MP3 with FFmpeg too)
  local raw="$out/sound.f32"
  [[ -s "$raw" ]] || nice ffmpeg -v error -y -i "$sound" -t 120 -f f32le -ac 2 -ar 44100 "$raw"
  while IFS= read -r p; do
    [[ -z "$p" ]] && continue
    local b=${p%.milk}
    b=${b//\//__}
    PM_FRAME_STEP=$step nice timeout 120 "$dir/milkviz-ref" "$presets/$p" "$raw" "$frames" \
      "$out/ref/$b-" ${textures:+"$textures"} 2>/dev/null || echo "! $p: эталон не нарисован"
  done < "$list"
  (cd "$root" && nice timeout 1800 node utils/milkviz-test.mjs "$presets" "$sound" --shots "$out/ours" \
    --list "$list" --frames "$frames" --port 8191 ${textures:+--textures "$textures"} > "$out/ours.log" 2>&1) ||
    { echo "наши кадры не сняты: $out/ours.log"; exit 1; }
  printf "%-8s %-8s %s\n" PSNR SSIM preset
  while IFS= read -r p; do
    [[ -z "$p" ]] && continue
    local b=${p%.milk}
    b=${b//\//__}
    local o="$out/ours/$b.png" r="$out/ref/$b-$frames.ppm"
    if [[ ! -s "$o" || ! -s "$r" ]]; then
      echo "-        -        $p"
      continue
    fi
    local ps ss
    ps=$(magick compare -metric PSNR "$o" "$r" null: 2>&1 | cut -d' ' -f1 || true)
    ss=$(magick compare -metric SSIM "$o" "$r" null: 2>&1 | cut -d' ' -f1 || true)
    printf "%-8.2f %-8.3f %s\n" "$ps" "$ss" "$p"
    magick "$o" "$r" +append "$out/pairs/$b.png"
  done < "$list"
}

case "${1:-}" in
  build) build ;;
  compare) shift; compare "$@" ;;
  *) echo "использование: utils/milkviz-ref.sh build | compare <пресеты> <список> <звук> <кадр> <папка> [текстуры]"; exit 2 ;;
esac
