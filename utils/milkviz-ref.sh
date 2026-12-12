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
#       (PM_AUDIO_LOG); the y of the warp waves, the hue mix by fShader, a textured
#       shape's alpha, the main wave's mode 3 and its alpha by volume, colours of the decay,
#       borders and motion vectors wrapping past 1, a composite shader reading the frame before
#       the warp, a warp shader's samplers past the edge by their names, a custom wave of dots
#       not smoothed, everything drawn half a pixel right and down (Direct3D 9's pixel
#       centres; video echo and gamma too, on their quad a pixel past the window), textured
#       shapes read bilinearly, wrapping as MilkDrop's warp and blur leave the sampler, thick
#       lines a whole pixel right and down, motion vectors far past the screen cut short (as
#       Direct3D 9 clips them), the main wave's modes 4, 6, 7 a third of the width in points,
#       as in MilkDrop's code; a blurring preset's first frame drawn into the frame (projectM's
#       blur textures, made then, left the screen bound); atan2(0, 0) as 0 (Direct3D 9's);
#       motion vectors' trails bilinearly from the mesh's vertices (ReversePropagatePoint);
#       `%` in 32 bits and `|`, `&` in 64 as the x87 converts, whole numbers read as doubles;
#       + - * / sqr sqrt cut to 24 bits toward zero and x / 0 not 0, as MilkDrop's x87 runs;
#       texture files with their mip levels, sampled through them; the waveform all 576
#       samples, a custom wave's samples taken as in MilkDrop's DrawCustomWaves; milkviz's
#       sound of each frame (PM_SOUND_FRAMES: levels, aligned waveform, spectrum);
#       milkviz's random values and pictures (PM_NOISE_DIR, PM_SHADER_RANDOMS, PM_RAND_TEXTURES);
#       a start on black (not on the frame of projectM's idle preset with its logo) —
#       builds it and the harness
#   utils/milkviz-ref.sh compare <presets folder> <list> <sound> <frames> <out folder> [textures]
#       frame <frames> of each preset of the list (paths in the folder, a line each) in both,
#       PSNR and SSIM a line each, pictures side by side (ours on the left) in <out>/pairs
#   MILKVIZ_PROFILE=projectm utils/milkviz-ref.sh build | compare …
#       the same for milkviz's projectM profile: projectM as it is (only what the tool needs
#       patched — the frame time, the logs, the start on black, the hue's random start),
#       built apart (…-asis), against our frames drawn with --profile projectm
#
# Needs: git, cmake, a C/C++ compiler, EGL and GL headers (libegl-dev, libgl-dev), glm,
# ffmpeg, ImageMagick, node and Chromium (utils/milkviz-test.mjs). A development tool.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/build/milkviz-ref"
tag=${PM_TAG:-v4.1.8}
step=0.016666666666666666
# the start of the hue: MilkDrop 2 never calls CPlugin::Randomize, where m_fRandStart is set,
# so its phases are 0 (and milkviz's in the MilkDrop profile); the projectM profile's, for seed
# 1: xorshift64 from 1, eight steps, then (x >> 33) % 64841, 53751, 42661, 31571, times 0.01
rand_start=0,0,0,0
[[ "${MILKVIZ_PROFILE:-}" == projectm ]] && rand_start=541.41,62.47,210.40,231.07
# gently (a long run once hung a 4-core machine with 11 GB), sized to the machine: reference
# jobs side by side (a quarter of the cores, at least one), two threads each for the software
# GL of the reference (llvmpipe) and ImageMagick; at the same time our frames of the batch in
# headless Chromium — one from 16 cores up, two, each its share of the batch; all under nice
# 19; a step is stopped when free memory falls below an eighth of it (1500 MB at least);
# presets a batch — 20, 40 from 32 GB
cores=$(nproc)
mem=$(awk '/^MemTotal:/ { print int($2 / 1024) }' /proc/meminfo)
jobs=${MILKVIZ_JOBS:-$(( cores >= 8 ? cores / 4 : 1 ))}
views=${MILKVIZ_VIEWS:-$(( cores >= 16 ? 2 : 1 ))}
batch=${MILKVIZ_BATCH:-$(( mem >= 32000 ? 40 : 20 ))}
min_free=${MILKVIZ_MIN_FREE_MB:-$(( mem / 8 > 1500 ? mem / 8 : 1500 ))}
export LP_NUM_THREADS=2 MAGICK_THREAD_LIMIT=2

# projectM as it is (the projectM profile) or as MILKVIZ's MilkDrop: built apart
profile=${MILKVIZ_PROFILE:-milkdrop}
asis=$([[ $profile == projectm ]] && echo -asis || true)
export MILKVIZ_PROFILE=$profile

build() {
  mkdir -p "$dir"
  if [[ ! -d "$dir/projectm" ]]; then
    git clone -q --depth 1 --branch "$tag" --recurse-submodules --shallow-submodules \
      https://github.com/projectM-visualizer/projectm.git "$dir/projectm"
  fi
  (cd "$dir/projectm" && git checkout -q -- . && git submodule -q foreach git checkout -q -- . &&
    python3 - <<'EOF'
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
# the per-frame values after each frame's equations in the log: PM_VALUES_LOG names them
# (zoom,q1,wave_mode,…); "VALUES <frame> <value> …", as milkviz's example frame_values prints
p = "src/libprojectM/MilkdropPreset/MilkdropPreset.cpp"
s = open(p).read()
old = "    m_perFrameContext.ExecutePerFrameCode();\n"
assert s.count(old) == 1
s = s.replace(old, old + """    if (const char* names = std::getenv("PM_VALUES_LOG"))
    {
        static unsigned long frame = 0;
        std::string list(names);
        std::fprintf(stderr, "VALUES %lu", frame++);
        for (std::size_t at = 0; at <= list.size();)
        {
            auto end = list.find(',', at);
            if (end == std::string::npos) end = list.size();
            auto* value = projectm_eval_context_register_variable(m_perFrameContext.perFrameCodeContext,
                                                                   list.substr(at, end - at).c_str());
            std::fprintf(stderr, " %.6f", static_cast<double>(*value));
            at = end + 1;
        }
        std::fprintf(stderr, "\\n");
    }
""")
open(p, "w").write("#include <cstdio>\n#include <cstdlib>\n#include <string>\n" + s)
# the random start of the hue (MilkDrop's m_fRandStart) from PM_RAND_START, the four values
# milkviz takes for the test page's seed: presets with fShader can be compared
p = "src/libprojectM/MilkdropPreset/PresetState.cpp"
s = open(p).read()
old = "    hueRandomOffsets[3] = static_cast<float>(distrib(randomGenerator) % 31571L) * 0.01f;\n"
assert s.count(old) == 1
s = s.replace(old, old + """    if (const char* fixed = std::getenv("PM_RAND_START"))
    {
        std::sscanf(fixed, "%f,%f,%f,%f", &hueRandomOffsets[0], &hueRandomOffsets[1],
                    &hueRandomOffsets[2], &hueRandomOffsets[3]);
    }
""")
open(p, "w").write("#include <cstdio>\n#include <cstdlib>\n" + s)
# a preset starts on the last frame of the one before; the one before ours is projectM's idle
# preset, with its logo: a reference run starts on black, as MilkDrop's first preset does
p = "src/libprojectM/ProjectM.cpp"
s = open(p).read()
old = "    if (m_activePreset)\n    {\n        preset->DrawInitialImage("
assert s.count(old) == 1
s = s.replace(old, "    if (m_activePreset && !std::getenv(\"PM_FRAME_STEP\"))\n    {\n        preset->DrawInitialImage(")
open(p, "w").write("#include <cstdlib>\n" + s)
# what is random in the shaders, as milkviz draws it (its example shader_randoms writes it):
# the noise textures from PM_NOISE_DIR, and rand_frame, rand_preset and the rotation
# matrices of each frame (the composite's own rot_rand1…4 too) from the file
# PM_SHADER_RANDOMS — a preset's shaders on its noise
# and random values can be compared pixel by pixel
p = "src/libprojectM/Renderer/MilkdropNoise.cpp"
s = open(p).read()
for dim, count in [("2D", "size * size"), ("3D", "size * size * size")]:
    old = "auto MilkdropNoise::generate%s(int size, int zoomFactor) -> std::vector<uint32_t>\n{\n" % dim
    assert s.count(old) == 1
    s = s.replace(old, old + """    if (const char* dir = std::getenv("PM_NOISE_DIR"))
    {
        std::ifstream in(std::string(dir) + "/%s-" + std::to_string(size) + "-" + std::to_string(zoomFactor) + ".bgra", std::ios::binary);
        std::vector<uint32_t> data(static_cast<std::size_t>(%s));
        if (in.read(reinterpret_cast<char*>(data.data()), static_cast<std::streamsize>(data.size() * 4)))
        {
            return data;
        }
    }
""" % (dim.lower(), count))
open(p, "w").write("#include <cstdlib>\n#include <fstream>\n#include <string>\n" + s)
p = "src/libprojectM/MilkdropPreset/MilkdropShader.cpp"
s = open(p).read()
old = '    m_shader.SetUniformMat3x4("rot_rand4", tempMatrices[23]);\n'
assert s.count(old) == 1
s = s.replace(old, old + """    if (const char* file = std::getenv("PM_SHADER_RANDOMS"))
    {
        static std::vector<std::vector<float>> rows;
        static bool read = false;
        if (!read)
        {
            read = true;
            std::ifstream in(file);
            for (std::string line; std::getline(in, line);)
            {
                std::istringstream values(line);
                rows.emplace_back(std::istream_iterator<float>(values), std::istream_iterator<float>());
            }
        }
        auto const n = static_cast<std::size_t>(presetState.renderContext.frame);
        if (n < rows.size() && (rows[n].size() == 8 + 24 * 12 || rows[n].size() == 8 + 28 * 12))
        {
            auto const& v = rows[n];
            // the composite's own rot_rand1…4 after the 24, if the file has them
            int const comp = rows[n].size() == 8 + 28 * 12 && m_type == ShaderType::CompositeShader ? 4 : 0;
            m_shader.SetUniformFloat4("rand_frame", {v[0], v[1], v[2], v[3]});
            m_shader.SetUniformFloat4("rand_preset", {v[4], v[5], v[6], v[7]});
            static const char* const names[24] = {"rot_s1", "rot_s2", "rot_s3", "rot_s4", "rot_d1", "rot_d2", "rot_d3", "rot_d4",
                "rot_f1", "rot_f2", "rot_f3", "rot_f4", "rot_vf1", "rot_vf2", "rot_vf3", "rot_vf4",
                "rot_uf1", "rot_uf2", "rot_uf3", "rot_uf4", "rot_rand1", "rot_rand2", "rot_rand3", "rot_rand4"};
            for (int i = 0; i < 24; i++)
            {
                // the translated shader multiplies the vector by column j of this as MilkDrop's
                // float4x3 by its column j: so MilkDrop's rows go in as they are (projectM's
                // own glm matrices go in turned: rotations the other way, no translation)
                glm::mat4 m(0.0f);
                for (int c = 0; c < 3; c++)
                {
                    for (int r = 0; r < 4; r++)
                    {
                        m[c][r] = v[8 + (i >= 20 ? i + comp : i) * 12 + r * 3 + c];
                    }
                }
                m_shader.SetUniformMat3x4(names[i], m);
            }
        }
    }
""")
open(p, "w").write("#include <cstdlib>\n#include <fstream>\n#include <iterator>\n#include <sstream>\n#include <string>\n#include <vector>\n" + s)
# and the pictures of the random samplers (sampler_randNN) as milkviz took them: from the file
# PM_RAND_TEXTURES, a line "randNN <name>" each (utils/milkviz-test.mjs writes it next to our
# shot); a slot it doesn't name — projectM's own random pick
p = "src/libprojectM/Renderer/TextureManager.cpp"
s = open(p).read()
old = "    if (prefix.empty())\n    {\n        // Just pick a random index."
assert s.count(old) == 1
s = s.replace(old, """    if (const char* file = std::getenv("PM_RAND_TEXTURES"))
    {
        std::ifstream in(file);
        for (std::string slot, name; in >> slot >> name;)
        {
            if (slot == lowerCaseName.substr(0, 6))
            {
                auto desc = GetTexture(name);
                return {desc.Texture(), desc.Sampler(), randomName, randomName};
            }
        }
    }
""" + old)
open(p, "w").write("#include <cstdlib>\n#include <fstream>\n#include <string>\n" + s)
# the sound of each frame from milkviz (PM_SOUND_FRAMES, its example sound_frames: the levels,
# the aligned waveform — all 576 samples, projectM's own build takes the first 480 —, the
# spectrum), in place of projectM's own analysis: the drawing
# compared on the same sound
p = "src/libprojectM/ProjectM.cpp"
s = open(p).read()
old = "    auto audioData = m_audioStorage.GetFrameAudioData();\n"
assert s.count(old) == 1
s = s.replace(old, old + """    if (const char* soundFrames = std::getenv("PM_SOUND_FRAMES"))
    {
        static std::FILE* file = std::fopen(soundFrames, "rb");
        constexpr long count = 7 + 2 * Audio::AudioBufferSamples + 2 * Audio::SpectrumSamples;
        float record[count];
        if (file && std::fseek(file, static_cast<long>(m_frameCount) * count * 4, SEEK_SET) == 0 &&
            std::fread(record, 4, count, file) == static_cast<size_t>(count))
        {
            const float* r = record;
            audioData.bass = r[0];
            audioData.mid = r[1];
            audioData.treb = r[2];
            audioData.bassAtt = r[3];
            audioData.midAtt = r[4];
            audioData.trebAtt = r[5];
            audioData.vol = (r[0] + r[1] + r[2]) * 0.333f;
            audioData.volAtt = (r[3] + r[4] + r[5]) * 0.333f;
            r += 7;
            std::copy(r, r + audioData.waveformLeft.size(), audioData.waveformLeft.begin());
            r += Audio::AudioBufferSamples;
            std::copy(r, r + audioData.waveformRight.size(), audioData.waveformRight.begin());
            r += Audio::AudioBufferSamples;
            std::copy(r, r + Audio::SpectrumSamples, audioData.spectrumLeft.begin());
            r += Audio::SpectrumSamples;
            std::copy(r, r + Audio::SpectrumSamples, audioData.spectrumRight.begin());
        }
    }
""")
open(p, "w").write("#include <cstdio>\n#include <cstdlib>\n#include <algorithm>\n" + s)
# what only the tool needs ends here; the rest makes projectM draw as MilkDrop's code does,
# and the "as is" build (MILKVIZ_PROFILE=projectm) leaves it out: projectM's own drawing, to check
# milkviz's projectM profile against
import os, sys
if os.environ.get("MILKVIZ_PROFILE") == "projectm":
    sys.exit(0)
# a composite shader's sampler_main: in MilkDrop the frame before the warp (ApplyShaderParams
# binds TEX_VS to m_lpVS[0], swapped with m_lpVS[1] only at the end of RenderFrame) — with this
# frame's motion vectors in it, as the blur levels read it; projectM gives it the warped frame
p = "src/libprojectM/MilkdropPreset/MilkdropPreset.cpp"
s = open(p).read()
old = "    m_flipTexture.Draw(m_framebuffer.GetColorAttachmentTexture(m_currentFrameBuffer, 0), nullptr, true, false);\n"
assert s.count(old) == 1
s = s.replace(old, "    m_flipTexture.Draw(m_framebuffer.GetColorAttachmentTexture(m_finalComposite.HasCompositeShader() ? m_previousFrameBuffer : m_currentFrameBuffer, 0), nullptr, true, false);\n")
open(p, "w").write(s)
# with a warp shader, how a sampler of the frame reads past its edge is the sampler's name's
# (fc_main: clamped; ApplyShaderParams); projectM then binds its own sampler on unit 0 with
# the preset's wrap (bTexWrap) over whichever sampler of the shader is there
p = "src/libprojectM/MilkdropPreset/PerPixelMesh.cpp"
s = open(p).read()
old = """    presetState.mainTexture.lock()->Bind(0);

    // Set wrap mode and bind the sampler to get interpolation right.
    if (*perFrameContext.wrap > 0.0001f)
    {
        m_perPixelSampler.WrapMode(GL_REPEAT);
    }
    else
    {
        m_perPixelSampler.WrapMode(GL_CLAMP_TO_EDGE);
    }
    m_perPixelSampler.Bind(0);
"""
assert s.count(old) == 1
s = s.replace(old, "    if (!m_warpShader)\n    {\n" + old + "    }\n")
open(p, "w").write(s)
# the composite grid's uv: MilkDrop adds half a texel for Direct3D 9, whose pixel centres
# fall half a pixel off the texels'; in GL they fall on them, and projectM's half texel moves
# every point-sampled texture of a composite shader by a pixel
p = "src/libprojectM/MilkdropPreset/FinalComposite.cpp"
s = open(p).read()
for old in ["            vertex.u = u + halfTexelWidth;\n", "            vertex.v = v + halfTexelHeight;\n"]:
    assert s.count(old) == 1
s = s.replace("            vertex.u = u + halfTexelWidth;\n", "            vertex.u = u;\n            (void)halfTexelWidth;\n")
s = s.replace("            vertex.v = v + halfTexelHeight;\n", "            vertex.v = v;\n            (void)halfTexelHeight;\n")
open(p, "w").write(s)
# projectM's frame stands the other way up from MilkDrop's, and its warp shader flips v for it
# but not the y of the four warp waves: MilkDrop's code has m_verts[n].y there (milkdropfs.cpp,
# "warping:"), which is -pos.y in projectM's frame
p = "src/libprojectM/MilkdropPreset/Shaders/PresetWarpVertexShaderGlsl330.vert"
s = open(p).read()
assert s.count("pos.y * warpFactors") == 4
s = s.replace("pos.y * warpFactors", "(-pos.y) * warpFactors")
# MilkDrop takes the zoom's power on the CPU (powf): a negative zoom to a whole power is a
# number; GLSL's pow is undefined for a negative base, and projectM's mesh breaks up
old = "    float zoom2 = pow(zoom, pow(zoomExp, radius * 2.0 - 1.0));"
assert s.count(old) == 1
s = s.replace(old, """    float zoomPower = pow(zoomExp, radius * 2.0 - 1.0);
    float zoom2 = zoom >= 0.0 ? pow(zoom, zoomPower)
        : (zoomPower == floor(zoomPower)
            ? (mod(zoomPower, 2.0) == 0.0 ? 1.0 : -1.0) * pow(-zoom, zoomPower)
            : 0.0 / 0.0);""")
open(p, "w").write(s)
# the hue of the composite without a shader: MilkDrop mixes it with white by fShader
# (ShowToUser_NoShaders: shade * fShaderAmount + 1 * (1 - fShaderAmount)); projectM leaves
# the mix out and tints every such preset
p = "src/libprojectM/MilkdropPreset/VideoEcho.cpp"
s = open(p).read()
old = "            m_shade[i][k] = 0.5f + 0.5f * m_shade[i][k];\n"
assert s.count(old) == 1
s = s.replace(old, old + "            m_shade[i][k] = m_shade[i][k] * m_presetState.shader + 1.0f * (1.0f - m_presetState.shader);\n")
open(p, "w").write(s)
# a textured shape's alpha is its vertex colour's only (MilkDrop: D3DTSS_ALPHAOP SELECTARG1
# DIFFUSE); projectM multiplies it by the previous frame's alpha, which blending left below 1
p = "src/libprojectM/MilkdropPreset/Shaders/TexturedDrawFragmentShaderGlsl330.frag"
s = open(p).read()
old = "    color = fragment_color * texture(texture_sampler, fragment_texture.st);"
assert s.count(old) == 1
open(p, "w").write(s.replace(old, "    color = vec4(fragment_color.rgb * texture(texture_sampler, fragment_texture.st).rgb, fragment_color.a);"))
# the composite without a shader takes echo, gamma and the four filters from the frame's
# equations (MilkDrop: var_pf_echo_zoom, var_pf_gamma, var_pf_invert …); projectM reads them
# from the preset file only, and builds the filters only if the file turns one on
p = "src/libprojectM/MilkdropPreset/FinalComposite.cpp"
s = open(p).read()
old = """        if (presetState.brighten ||
            presetState.darken ||
            presetState.solarize ||
            presetState.invert)
        {
            m_filters = std::make_unique<Filters>(presetState);
        }"""
assert s.count(old) == 1
s = s.replace(old, "        m_filters = std::make_unique<Filters>(presetState);")
old = """        // Apply old-school filters
        m_videoEcho->Draw();
        if (m_filters)
        {
            m_filters->Draw();
        }"""
assert s.count(old) == 1
s = s.replace(old, """        // Apply old-school filters, with the frame's values
        auto& state = const_cast<PresetState&>(presetState);
        auto const z = state.videoEchoZoom; auto const a = state.videoEchoAlpha;
        auto const o = state.videoEchoOrientation; auto const g = state.gammaAdj;
        bool const b = state.brighten, d = state.darken, so = state.solarize, i = state.invert;
        state.videoEchoZoom = static_cast<float>(*perFrameContext.echo_zoom);
        state.videoEchoAlpha = static_cast<float>(*perFrameContext.echo_alpha);
        state.videoEchoOrientation = static_cast<int>(*perFrameContext.echo_orient) % 4;
        state.gammaAdj = static_cast<float>(*perFrameContext.gamma);
        state.brighten = *perFrameContext.brighten != 0.0;
        state.darken = *perFrameContext.darken != 0.0;
        state.solarize = *perFrameContext.solarize != 0.0;
        state.invert = *perFrameContext.invert != 0.0;
        m_videoEcho->Draw();
        if (m_filters)
        {
            m_filters->Draw();
        }
        state.videoEchoZoom = z; state.videoEchoAlpha = a; state.videoEchoOrientation = o;
        state.gammaAdj = g; state.brighten = b; state.darken = d; state.solarize = so; state.invert = i;""")
open(p, "w").write(s)
# the main wave's mode from the frame's equations (MilkDrop: (int)var_pf_wave_mode % NUM_WAVES,
# "since it can be changed from per-frame code"); projectM keeps the file's
p = "src/libprojectM/MilkdropPreset/Waveform.cpp"
s = open(p).read()
old = "    m_mode = static_cast<WaveformMode>(m_presetState.waveMode % static_cast<int>(WaveformMode::Count));\n"
assert s.count(old) == 1
s = s.replace(old, """    auto const mode = static_cast<WaveformMode>(static_cast<int>(*presetPerFrameContext.wave_mode) % static_cast<int>(WaveformMode::Count));
    if (mode != m_mode || !m_waveformMath)
    {
        m_mode = mode;
        m_waveformMath.reset();
    }
""")
# and so its additive, thick and dots flags (var_pf_wave_additive, _thick, _usedots)
for old, new in [("m_presetState.additiveWaves)", "*presetPerFrameContext.wave_additive != 0.0)"),
                 ("m_presetState.waveThick || m_presetState.waveDots ?",
                  "*presetPerFrameContext.wave_thick != 0.0 || *presetPerFrameContext.wave_usedots != 0.0 ?"),
                 ("m_presetState.waveDots ? GL_POINTS", "*presetPerFrameContext.wave_usedots != 0.0 ? GL_POINTS")]:
    assert s.count(old) == 1
    s = s.replace(old, new)
open(p, "w").write(s)
# motion vectors: MilkDrop draws plain 1-pixel lines at least one texel long (DrawMotionVectors:
# min_len = 1 / m_nTexSizeX); projectM smooths them (wider, brighter where they pile up) and
# makes them at least 1.25 pixels each way long
p = "src/libprojectM/MilkdropPreset/MotionVectors.cpp"
s = open(p).read()
old = "    float const minimumLength = sqrtf(inverseWidth * inverseWidth + inverseHeight * inverseHeight);"
assert s.count(old) == 1
s = s.replace(old, "    float const minimumLength = 1.0f / static_cast<float>(m_presetState.renderContext.viewportSizeX);\n    (void)inverseWidth; (void)inverseHeight;")
assert s.count("    glEnable(GL_LINE_SMOOTH);\n") == 1
s = s.replace("    glEnable(GL_LINE_SMOOTH);\n", "")
open(p, "w").write(s)
# and it reads the warp's u/v of a vector at the mirrored point, its v turned: the same under a
# shift, but around a centre off the middle (cy) the vectors turn about the mirrored one;
# MilkDrop's ReversePropagatePoint takes the mesh at the vector's own point
p = "src/libprojectM/MilkdropPreset/Shaders/PresetMotionVectorsVertexShaderGlsl330.vert"
s = open(p).read()
old = "texture(warp_coordinates, vec2(pos.x, 1.0 - pos.y)).xy"
assert s.count(old) == 1
s = s.replace(old, "texture(warp_coordinates, pos).xy")
old = "        vec2 dist = oldUV - pos;"
assert s.count(old) == 1
open(p, "w").write(s.replace(old, "        oldUV.y = 1.0 - oldUV.y;\n        vec2 dist = oldUV - pos;"))
# decay is a vertex colour in MilkDrop, a byte (D3DCOLOR_RGBA_01: (int)(decay * 255) & 0xff,
# wrapping past 1); projectM passes the float on, clamped, and dim pixels of the 8-bit frame
# stop fading earlier
p = "src/libprojectM/MilkdropPreset/PerPixelMesh.cpp"
s = open(p).read()
old = "    float decay = std::min(static_cast<float>(*perFrameContext.decay), 1.0f);\n"
assert s.count(old) == 1
s = s.replace(old, "    float decay = static_cast<float>(static_cast<int>(static_cast<float>(*perFrameContext.decay) * 255.0f) & 0xff) / 255.0f;\n")
open(p, "w").write(s)
# the colours of the motion vectors and the borders too: bytes that wrap (a rainbow of
# ob_r = sin(…) below 0 comes out bright in MilkDrop); projectM's floats are clamped
wrap = "static_cast<float>(static_cast<int>(static_cast<float>({}) * 255.0f) & 0xff) / 255.0f"
p = "src/libprojectM/MilkdropPreset/MotionVectors.cpp"
s = open(p).read()
for c in "rgba":
    old = "static_cast<float>(*presetPerFrameContext.mv_%s)" % c
    if c == "a":
        old += ")"
    assert s.count(old) == 1, old
    s = s.replace(old, wrap.format("*presetPerFrameContext.mv_" + c) + (")" if c == "a" else ""))
open(p, "w").write(s)
p = "src/libprojectM/MilkdropPreset/Border.cpp"
s = open(p).read()
old = "            glVertexAttrib4f(1, r, g, b, a);"
assert s.count(old) == 1
s = s.replace(old, "            glVertexAttrib4f(1, " + ", ".join(wrap.format(c) for c in "rgba") + ");")
open(p, "w").write(s)
# % in MilkDrop's ns-eel: fabs of both, fistp, unsigned div — never negative; projectm-eval
# keeps the sign
p = "vendor/projectm-eval/projectm-eval/TreeFunctions.c"
s = open(p).read()
old = "    PRJM_EVAL_I divisor = (PRJM_EVAL_I) *val2_ptr;\n"
assert s.count(old) == 2
s = s.replace(old, old + "    if (divisor < 0) divisor = -divisor;\n")
for left in ["(PRJM_EVAL_I) *val1_ptr", "(PRJM_EVAL_I)(**ret_val)"]:
    old = "(" + left + " % divisor)"
    assert s.count(old) == 1
    s = s.replace(old, "((" + left + " < 0 ? -(" + left + ") : (" + left + ")) % divisor)")
# and as x87 converts (fistp, truncating): `%` to 32 bits, `|` and `&` to 64; out of range the
# "integer indefinite" (0x80000000, unsigned for `%`): "braggadocio"'s
# (sample*0983624912364)%10000000 is one value for all samples, not a scatter of stars
old = "typedef int64_t PRJM_EVAL_I;\n#endif\n"
assert s.count(old) == 1
s = s.replace(old, old + """static uint32_t pm_fistp32(PRJM_EVAL_F v)
{
    double a = fabs((double) v);
    return a < 2147483648.0 ? (uint32_t) a : 0x80000000u;
}
static int64_t pm_fistp64(PRJM_EVAL_F v)
{
    return fabs((double) v) < 9223372036854775808.0 ? (int64_t) v : INT64_MIN;
}
""")
for left in ["(PRJM_EVAL_I) *val1_ptr", "(PRJM_EVAL_I)(**ret_val)"]:
    old = "((" + left + " < 0 ? -(" + left + ") : (" + left + ")) % divisor)"
    assert s.count(old) == 1
    arg = left.replace("(PRJM_EVAL_I)", "").strip()
    s = s.replace(old, "(pm_fistp32(" + arg + ") % pm_fistp32(*val2_ptr))")
for a, op in [("(PRJM_EVAL_I)(**ret_val)", "|"), ("(PRJM_EVAL_I)(*val1_ptr)", "|"),
              ("(PRJM_EVAL_I)(**ret_val)", "&"), ("(PRJM_EVAL_I)(*val1_ptr)", "&")]:
    old = "(" + a + " " + op + " (PRJM_EVAL_I)(*val2_ptr))"
    assert s.count(old) == 1, old
    s = s.replace(old, "(pm_fistp64(" + a.replace("(PRJM_EVAL_I)", "") + ") " + op + " pm_fistp64(*val2_ptr))")
open(p, "w").write(s)
# x87 as MilkDrop runs its code: truncating (_RC_CHOP, ns-eel around each run) at single
# precision (_PC_24: Direct3D 9 sets it, and MilkDrop's MungeFPCW), every result stored to a
# double at once — + - * / and their assignments, sqr, sqrt cut to a 24-bit mantissa toward
# zero; a plain fdiv, the exception masked (x / 0 infinite, 0 / 0 not a number), where
# projectm-eval gives 0 for a divisor within 0.00001 of 0
p = "vendor/projectm-eval/projectm-eval/TreeFunctions.c"
s = open(p).read()
old = "static int64_t pm_fistp64(PRJM_EVAL_F v)\n"
assert s.count(old) == 1
s = s.replace(old, """static PRJM_EVAL_F pm_x87(double v)
{
    union { double d; uint64_t u; } x;
    x.d = v;
    if (isfinite(v)) x.u &= ~((UINT64_C(1) << 29) - 1);
    return (PRJM_EVAL_F) x.d;
}
""" + old)
for fn, old, new in [
    ("add", "assign_ret_val(*val1_ptr + *val2_ptr);", "assign_ret_val(pm_x87(*val1_ptr + *val2_ptr));"),
    ("sub", "assign_ret_val(*val1_ptr - *val2_ptr);", "assign_ret_val(pm_x87(*val1_ptr - *val2_ptr));"),
    ("mul", "assign_ret_val(*val1_ptr * *val2_ptr);", "assign_ret_val(pm_x87(*val1_ptr * *val2_ptr));"),
    ("div", "assign_ret_val(*val1_ptr / *val2_ptr);", "assign_ret_val(pm_x87(*val1_ptr / *val2_ptr));"),
    ("add_op", "assign_ret_val(**ret_val + *val2_ptr);", "assign_ret_val(pm_x87(**ret_val + *val2_ptr));"),
    ("sub_op", "assign_ret_val(**ret_val - *val2_ptr);", "assign_ret_val(pm_x87(**ret_val - *val2_ptr));"),
    ("mul_op", "assign_ret_val(**ret_val * *val2_ptr);", "assign_ret_val(pm_x87(**ret_val * *val2_ptr));"),
    ("div_op", "assign_ret_val(**ret_val / *val2_ptr);", "assign_ret_val(pm_x87(**ret_val / *val2_ptr));"),
    ("sqr", "assign_ret_val((*value_ptr) * (*value_ptr));", "assign_ret_val(pm_x87((*value_ptr) * (*value_ptr)));"),
    ("sqrt", "assign_ret_val(sqrt(fabs(*math_arg_ptr)));", "assign_ret_val(pm_x87(sqrt(fabs(*math_arg_ptr))));"),
]:
    at = s.index("prjm_eval_function_decl(" + fn + ")\n")
    end = s.index("\n}\n", at)
    body = s[at:end]
    assert body.count(old) == 1, fn
    body = body.replace(old, new)
    if fn in ("div", "div_op"):
        guard = body[body.index("    if(fabs(*val2_ptr) < COMPARE_CLOSEFACTOR)"):]
        guard = guard[:guard.index("    }\n") + 6]
        body = body.replace(guard, "")
    s = s[:at] + body + s[end:]
open(p, "w").write(s)
# a whole number in the code is a double in ns-eel; projectm-eval reads it with atoi, 32 bits
# wrapping (0983624912364 came out 77401580)
# texture files: MilkDrop loads them with all their mip levels (D3DX_DEFAULT) and samples them
# with MIPFILTER as MINFILTER (linear or point); projectM loads level 0 only. Mipmaps for
# files, and samplers *_MIPMAP_* for them (the frame, blur and noise textures have one level)
p = "src/libprojectM/Renderer/TextureManager.cpp"
s = open(p).read()
old = "        SOIL_LOAD_RGBA,\n        SOIL_CREATE_NEW_ID,\n        SOIL_FLAG_MULTIPLY_ALPHA, &width, &height);"
assert s.count(old) == 1
s = s.replace(old, old.replace("SOIL_FLAG_MULTIPLY_ALPHA,", "SOIL_FLAG_MULTIPLY_ALPHA | SOIL_FLAG_MIPMAPS,"))
old = "    m_samplers.emplace(std::pair<GLint, GLint>(GL_REPEAT, GL_NEAREST), std::make_shared<Sampler>(GL_REPEAT, GL_NEAREST));\n"
assert s.count(old) == 1
s = s.replace(old, old + "".join(
    "    m_samplers.emplace(std::pair<GLint, GLint>(%s, %s), std::make_shared<Sampler>(%s, %s));\n" % (w, f, w, f)
    for w in ["GL_CLAMP_TO_EDGE", "GL_REPEAT"] for f in ["GL_LINEAR_MIPMAP_LINEAR", "GL_NEAREST_MIPMAP_NEAREST"]))
mip = "(filterMode == GL_LINEAR ? GL_LINEAR_MIPMAP_LINEAR : GL_NEAREST_MIPMAP_NEAREST)"
old = "    return {m_textures[unqualifiedName], m_samplers.at({wrapMode, filterMode}), fullName, unqualifiedName};"
assert s.count(old) == 1
s = s.replace(old, "    return {m_textures[unqualifiedName], m_samplers.at({wrapMode, m_textures[unqualifiedName]->IsUserTexture() ? %s : filterMode}), fullName, unqualifiedName};" % mip)
old = "            return {texture, m_samplers.at({wrapMode, filterMode}), name, unqualifiedName};;"
assert s.count(old) == 1
s = s.replace(old, "            return {texture, m_samplers.at({wrapMode, %s}), name, unqualifiedName};" % mip)
open(p, "w").write(s)
p = "src/libprojectM/Renderer/Sampler.cpp"
s = open(p).read()
old = "    glSamplerParameteri(m_samplerId, GL_TEXTURE_MAG_FILTER, filterMode);"
assert s.count(old) == 2
s = s.replace(old, "    glSamplerParameteri(m_samplerId, GL_TEXTURE_MAG_FILTER, filterMode == GL_LINEAR_MIPMAP_LINEAR ? GL_LINEAR : filterMode == GL_NEAREST_MIPMAP_NEAREST ? GL_NEAREST : filterMode);")
open(p, "w").write(s)
for p in ["vendor/projectm-eval/projectm-eval/Scanner.l", "vendor/projectm-eval/projectm-eval/Scanner.c"]:
    s = open(p).read()
    old = "yylval->NUM = (PRJM_EVAL_F)atoi(yytext);"
    assert s.count(old) == 1, p
    open(p, "w").write(s.replace(old, "yylval->NUM = (PRJM_EVAL_F)atof(yytext);"))
# ns-eel keeps the first 16 letters of a variable's name (NSEEL_MAX_VARIABLE_NAMELEN in
# ns-eel.h), and its `=` stores 0 for an infinity, a NaN or a denormal
# (nseel_asm_assign: an exponent of all zeros or all ones); projectm-eval keeps names whole and
# stores what it gets
p = "vendor/projectm-eval/projectm-eval/TreeVariables.c"
s = open(p).read()
old = "        if (strcasecmp(var->variable->name, name) == 0)"
assert s.count(old) == 1
open(p, "w").write(s.replace(old, "        if (strncasecmp(var->variable->name, name, 16) == 0)"))
p = "vendor/projectm-eval/projectm-eval/TreeFunctions.c"
s = open(p).read()
old = """    invoke_arg(1, &value_ptr);

    assign_ret_val(*value_ptr);
}"""
assert s.count(old) == 1
open(p, "w").write(s.replace(old, """    invoke_arg(1, &value_ptr);

    {
        union { double d; uint64_t u; } v = { (double)*value_ptr };
        unsigned e = (unsigned)((v.u >> 52) & 0x7ff);
        assign_ret_val((e == 0 || e == 0x7ff) ? 0.0 : v.d);
    }
}"""))
# the waveform as MilkDrop keeps it: all 576 samples after the alignment (the 480 drawn, then
# the rest — 0 once shifted), smoothed all through for the main wave, which reads past 480
# (fL[i+32], fR[i+25+offset]); projectM passes 480 on, into a buffer of 512 whose tail it
# smooths on from frame to frame
for p, old, new, n in [
    ("src/libprojectM/Audio/FrameAudioData.hpp", "std::array<float, WaveformSamples> waveform",
     "std::array<float, AudioBufferSamples> waveform", 2),
    ("src/libprojectM/Audio/PCM.cpp", "begin() + WaveformSamples, data.waveform", "end(), data.waveform", 2),
    ("src/libprojectM/MilkdropPreset/Waveforms/WaveformMath.hpp", "std::array<float, WaveformMaxPoints> m_pcmData",
     "std::array<float, 576> m_pcmData", 2),
    ("src/libprojectM/MilkdropPreset/Waveforms/WaveformMath.cpp",
     "    // Get the correct audio sample type for the current waveform mode.\n",
     "    m_pcmDataL.fill(0.0f);\n    m_pcmDataR.fill(0.0f);\n    // Get the correct audio sample type for the current waveform mode.\n", 1),
    ("src/libprojectM/MilkdropPreset/Waveforms/WaveformMath.cpp",
     "begin(presetState.audioData.waveformLeft) + Audio::WaveformSamples", "end(presetState.audioData.waveformLeft)", 1),
    ("src/libprojectM/MilkdropPreset/Waveforms/WaveformMath.cpp",
     "begin(presetState.audioData.waveformRight) + Audio::WaveformSamples", "end(presetState.audioData.waveformRight)", 1),
]:
    s = open(p).read()
    assert s.count(old) == n, p
    open(p, "w").write(s.replace(old, new))
# a custom wave's samples as MilkDrop takes them (DrawCustomWaves): a wave of n samples from
# (480 - n) / 2 on, the channels sep / 2 to either side, a spectrum stretched over 512 - sep;
# what it reads past a channel's samples is what lies next to them in its sound — left wave,
# right wave (576 each), left spectrum, right spectrum (512 each); before the left wave lie the
# shell's levels, taken as 0. projectM stretches the 480 samples over the wave, sep left out
p = "src/libprojectM/MilkdropPreset/CustomWaveform.cpp"
s = open(p).read()
at = s.index("    // PCM data smoothing\n")
end = s.index("    // Smooth backwards")
s = s[:at] + """    const float mix1 = std::pow(m_smoothing * 0.98f, 0.5f);
    const float mix2 = 1.0f - mix1;
    static float sound[2 * 576 + 2 * 512];
    std::copy(m_presetState.audioData.waveformLeft.begin(), m_presetState.audioData.waveformLeft.end(), sound);
    std::copy(m_presetState.audioData.waveformRight.begin(), m_presetState.audioData.waveformRight.end(), sound + 576);
    std::copy(m_presetState.audioData.spectrumLeft.begin(), m_presetState.audioData.spectrumLeft.end(), sound + 2 * 576);
    std::copy(m_presetState.audioData.spectrumRight.begin(), m_presetState.audioData.spectrumRight.end(), sound + 2 * 576 + 512);
    const int maxSamples = m_spectrum ? 512 : 480;
    const int j0 = m_spectrum ? 0 : (maxSamples - sampleCount) / 2 - m_sep / 2;
    const int j1 = m_spectrum ? 0 : (maxSamples - sampleCount) / 2 + m_sep / 2;
    const float step = m_spectrum ? static_cast<float>(maxSamples - m_sep) / static_cast<float>(sampleCount) : 1.0f;
    const auto at = [&](int ch, int j) -> float {
        const int k = (m_spectrum ? 2 * 576 + ch * 512 : ch * 576) + j;
        return k >= 0 && k < 2 * 576 + 2 * 512 ? sound[k] : 0.0f;
    };
    (void)pcmL;
    (void)pcmR;

    std::array<float, CustomWaveformMaxSamples> sampleDataL{};
    std::array<float, CustomWaveformMaxSamples> sampleDataR{};

    sampleDataL[0] = at(0, j0);
    sampleDataR[0] = at(1, j1);

    // Smooth forward
    for (int sample = 1; sample < sampleCount; sample++)
    {
        sampleDataL[sample] = at(0, static_cast<int>(static_cast<float>(sample) * step) + j0) * mix2 + sampleDataL[sample - 1] * mix1;
        sampleDataR[sample] = at(1, static_cast<int>(static_cast<float>(sample) * step) + j1) * mix2 + sampleDataR[sample - 1] * mix1;
    }

""" + s[end:]
open(p, "w").write(s)
# the main wave's mode 3 (centered spiro, alpha by volume): MilkDrop sets the alpha by the
# texture's size, not times wave_a, and squares the treble's own level (its "treble_rel" is
# mysound.imm[2]: 0 on silence, nothing drawn), not the level relative to the last seconds
for p, old, new in [
    ("src/libprojectM/Audio/Loudness.hpp", "    auto CurrentRelative() const -> float;\n",
     "    auto CurrentRelative() const -> float;\n    auto Current() const -> float { return m_current; }\n"),
    ("src/libprojectM/Audio/FrameAudioData.hpp", "    float trebAtt{0.f};\n", "    float trebAtt{0.f};\n    float trebImm{0.f};\n"),
    ("src/libprojectM/Audio/PCM.cpp", "    data.trebAtt = m_treble.AverageRelative();\n",
     "    data.trebAtt = m_treble.AverageRelative();\n    data.trebImm = m_treble.Current();\n"),
    ("src/libprojectM/MilkdropPreset/Waveform.cpp", "        m_tempAlpha *= std::pow(m_presetState.audioData.treb, 2.0f);\n",
     "        m_tempAlpha *= std::pow(m_presetState.audioData.trebImm, 2.0f);\n"),
    ("src/libprojectM/ProjectM.cpp", "            audioData.trebAtt = r[5];\n",
     "            audioData.trebAtt = r[5];\n            audioData.trebImm = r[6];\n"),
]:
    s = open(p).read()
    assert s.count(old) == 1, p
    open(p, "w").write(s.replace(old, new))
p = "src/libprojectM/MilkdropPreset/Waveform.cpp"
s = open(p).read()
at = s.index("    else if (m_mode == WaveformMode::CenteredSpiroVolume)")
end = s.index("        m_tempAlpha *= 1.3f;", at)
part = s[at:end]
for k in ["0.075f", "0.15f", "0.22f", "0.33f"]:
    assert part.count("m_tempAlpha *= " + k + ";") == 1
    part = part.replace("m_tempAlpha *= " + k + ";", "m_tempAlpha = " + k + ";")
s = s[:at] + part + s[end:]
# and the alpha by volume multiplies the mode's alpha (MilkDrop: alpha *= (vol - start) /
# (end - start), clamped after); projectM puts wave_a times that in its place
at = s.index("void Waveform::ModulateOpacityByVolume")
at = s.index("{", at)
end = s.index("\n}\n", at)
s = s[:at] + """{
    (void)presetPerFrameContext;
    m_tempAlpha *= (m_presetState.audioData.vol - m_presetState.modWaveAlphaStart) /
                   (m_presetState.modWaveAlphaEnd - m_presetState.modWaveAlphaStart);""" + s[end:]
open(p, "w").write(s)
# a custom wave of dots is not smoothed in MilkDrop (DrawCustomWaves: SmoothWave only when not
# bUseDots); projectM smooths every wave, twice the dots
p = "src/libprojectM/MilkdropPreset/CustomWaveform.cpp"
s = open(p).read()
old = "    auto smoothedVertexCount = SmoothWave(pointsTransformed.data(), sampleCount, pointsSmoothed.data());\n"
assert s.count(old) == 1
s = s.replace(old, """    auto smoothedVertexCount = sampleCount;
    if (m_useDots)
    {
        std::copy(pointsTransformed.begin(), pointsTransformed.end(), pointsSmoothed.begin());
    }
    else
    {
        smoothedVertexCount = SmoothWave(pointsTransformed.data(), sampleCount, pointsSmoothed.data());
    }
""")
open(p, "w").write(s)
# what is drawn (waves, shapes, borders, motion vectors, the darkened centre) lands half a
# pixel right of and below GL's place in MilkDrop: Direct3D 9 puts pixel centres on whole
# screen coordinates; its warp makes up for that with a half-texel u/v, so it stays (as
# milkviz's engine does it, Engine::push): in clip space +1 / width, -1 / height. The
# composite without a shader too: MilkDrop draws its quad a pixel past the window all round
# (ShowToUser_NoShaders: 1 + 1 / width, uv 0 to 1), and there the frame comes out a little
# smaller and read between texels (milkviz.js: squeeze); projectM's frame on the screen is
# upside down (the harness turns it), so there the half pixel is up: +1 / height
p = "src/libprojectM/MilkdropPreset/PresetState.hpp"
s = open(p).read()
old = "#include <Renderer/RenderContext.hpp>\n"
assert s.count(old) == 1
s = s.replace(old, old + "#include <glm/gtc/matrix_transform.hpp>\n")
old = "    static const glm::mat4 orthogonalProjectionFlipped;"
assert s.count(old) == 1
s = s.replace(old, old + """
    static glm::mat4 AsDirect3D9(const glm::mat4& projection, const Renderer::RenderContext& context)
    {
        // half a pixel less a sixteenth: Direct3D 9's top-left rule on edges right on a pixel centre
        return glm::translate(glm::mat4(1.0f), glm::vec3(0.875f / static_cast<float>(context.viewportSizeX),
                                                         -0.875f / static_cast<float>(context.viewportSizeY), 0.0f)) *
               projection;
    }""")
open(p, "w").write(s)
for f, n in [("Border", 1), ("DarkenCenter", 1), ("MotionVectors", 1), ("Waveform", 1), ("CustomWaveform", 1), ("CustomShape", 3)]:
    p = "src/libprojectM/MilkdropPreset/%s.cpp" % f
    s = open(p).read()
    for m in ["orthogonalProjectionFlipped", "orthogonalProjection"]:
        old = '"vertex_transformation", PresetState::%s)' % m
        new = '"vertex_transformation", PresetState::AsDirect3D9(PresetState::%s, m_presetState.renderContext))' % m
        s = s.replace(old, new)
    assert s.count("AsDirect3D9") == n, f
    open(p, "w").write(s)
p = "src/libprojectM/MilkdropPreset/VideoEcho.cpp"
s = open(p).read()
old = '"vertex_transformation", PresetState::orthogonalProjection)'
assert s.count(old) == 1
s = s.replace(old, '"vertex_transformation", glm::translate(glm::mat4(1.0f), glm::vec3(1.0f / static_cast<float>(m_presetState.renderContext.viewportSizeX), 1.0f / static_cast<float>(m_presetState.renderContext.viewportSizeY), 0.0f)) * PresetState::orthogonalProjection)')
open(p, "w").write(s)
# a textured shape reads the frame as MilkDrop's stage 0 is left by the warp and blur:
# bilinear (stages 0 and 1 always are), wrapping by bTexWrap after a warp without shader
# (WarpedBlit_NoShaders), always after a warp shader (RestoreShaderParams), clamped after
# blur (BlurPasses); projectM binds no sampler for it, the frame's texture nearest and
# wrapping
p = "src/libprojectM/MilkdropPreset/PresetState.hpp"
s = open(p).read()
old = "    bool texWrap{true};\n"
assert s.count(old) == 1
s = s.replace(old, old + "    bool shapeWrap{true};\n")
open(p, "w").write(s)
p = "src/libprojectM/MilkdropPreset/BlurTexture.hpp"
s = open(p).read()
old = "    void SetRequiredBlurLevel(BlurLevel level);\n"
assert s.count(old) == 1
s = s.replace(old, old + "    auto RequiredBlurLevel() const -> BlurLevel { return m_blurLevel; }\n")
open(p, "w").write(s)
p = "src/libprojectM/MilkdropPreset/MilkdropPreset.cpp"
s = open(p).read()
old = "    // Draw audio-data-related stuff\n    for (auto& shape : m_customShapes)\n"
assert s.count(old) == 1
s = s.replace(old, "    m_state.shapeWrap = m_state.warpShaderVersion > 0\n"
              "        ? m_state.blurTexture.RequiredBlurLevel() == BlurTexture::BlurLevel::None\n"
              "        : *m_perFrameContext.wrap > 0.5;\n" + old)
open(p, "w").write(s)
p = "src/libprojectM/MilkdropPreset/CustomShape.cpp"
s = open(p).read()
old = ("            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT);\n"
       "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT);\n")
assert s.count(old) == 1
s = s.replace(old, "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);\n"
              "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);\n"
              "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, m_presetState.shapeWrap ? GL_REPEAT : GL_CLAMP_TO_EDGE);\n"
              "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, m_presetState.shapeWrap ? GL_REPEAT : GL_CLAMP_TO_EDGE);\n")
old = "            glDrawArrays(GL_TRIANGLE_FAN, 0, sides + 2);\n            glBindVertexArray(0);\n\n            glBindTexture(GL_TEXTURE_2D, 0);\n"
assert s.count(old) == 1
s = s.replace(old, "            glDrawArrays(GL_TRIANGLE_FAN, 0, sides + 2);\n            glBindVertexArray(0);\n\n"
              "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);\n"
              "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);\n"
              "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_REPEAT);\n"
              "            glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_REPEAT);\n"
              "            glBindTexture(GL_TEXTURE_2D, 0);\n")
open(p, "w").write(s)
# thick lines and dots: MilkDrop draws them four times, a pixel right, then down, then left
# (x_inc, y_inc = 2 / size in its vertices, turned over by D3DXMatrixOrthoLH(2, -2));
# projectM moves custom waves and shapes by half that, and the main wave, drawn with the
# other projection, up
for f in ["CustomWaveform", "CustomShape"]:
    p = "src/libprojectM/MilkdropPreset/%s.cpp" % f
    s = open(p).read()
    for k, d in [("X", "X"), ("Y", "X" if f == "CustomWaveform" else "Y")]:
        old = "increment%s = 1.0f / static_cast<float>(m_presetState.renderContext.viewportSize%s);" % (k, d)
        assert s.count(old) == 1, (f, old)
        s = s.replace(old, "increment%s = 2.0f / static_cast<float>(m_presetState.renderContext.viewportSize%s);" % (k, k))
    open(p, "w").write(s)
p = "src/libprojectM/MilkdropPreset/Waveform.cpp"
s = open(p).read()
old = "smoothedWave[j].y += incrementY;"
assert s.count(old) == 1
open(p, "w").write(s.replace(old, "smoothedWave[j].y -= incrementY;"))
# a motion vector thousands of frames long (mv_l = 10000) drawn as it is: llvmpipe's line
# setup loses its precision that far out and fills wedges; Direct3D 9 clips such a line to
# the screen. Cut short along its own direction at a box a frame wider all round: on the
# screen the same line
p = "src/libprojectM/MilkdropPreset/Shaders/PresetMotionVectorsVertexShaderGlsl330.vert"
s = open(p).read()
old = "        pos += dist;\n"
assert s.count(old) == 1
s = s.replace(old, """        float t = 1.0;
        for (int i = 0; i < 2; i++)
        {
            if (dist[i] > 0.0) t = min(t, (2.0 - pos[i]) / dist[i]);
            else if (dist[i] < 0.0) t = min(t, (-1.0 - pos[i]) / dist[i]);
        }
        pos += dist * max(t, 0.0);
""")
open(p, "w").write(s)
# the main wave's modes 4, 6 and 7: MilkDrop takes at most a third of the width in points
# (nVerts = m_nTexSizeX/3, 170 at 512), projectM a third of what it had (96): its dots
# came out as dashes
for f in ["DerivativeLine", "Line", "DoubleLine"]:
    p = "src/libprojectM/MilkdropPreset/Waveforms/%s.cpp" % f
    s = open(p).read()
    old = "        m_samples /= 3;\n"
    assert s.count(old) == 1, f
    open(p, "w").write(s.replace(old, "        m_samples = presetState.renderContext.viewportSizeX / 3;\n"))
# the blur textures made on the first frame (AllocateTextures) leave framebuffer 0 bound, and
# Update takes that for the one to go back to: the shapes and waves of a blurring preset's
# first frame went to the screen, not into the frame (its second frame came out black)
p = "src/libprojectM/MilkdropPreset/BlurTexture.cpp"
s = open(p).read()
old = "    AllocateTextures(sourceTexture);\n"
assert s.count(old) == 1
s = s.replace(old, """    GLint keptRead;
    GLint keptDraw;
    glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &keptRead);
    glGetIntegerv(GL_DRAW_FRAMEBUFFER_BINDING, &keptDraw);
    AllocateTextures(sourceTexture);
    glBindFramebuffer(GL_READ_FRAMEBUFFER, keptRead);
    glBindFramebuffer(GL_DRAW_FRAMEBUFFER, keptDraw);
""")
open(p, "w").write(s)
# atan2(0, 0): GL leaves atan(0, 0) undefined (Mesa's is not 0), Direct3D 9's atan2 is min/max
# times a reciprocal with 0 * inf = 0, so 0 ("Royal - Mashup (30)" masks its warp by it)
p = "vendor/hlslparser/src/GLSLGenerator.cpp"
s = open(p).read()
old = """    else if (String_Equal(name, "atan2"))
    {
        name = "atan";
    }"""
assert s.count(old) == 1
s = s.replace(old, old.replace('"atan"', '"_pm_atan2"'))
old = "\tm_writer.WriteLine( 0, \"vec4 %s(bvec4 cond, vec4 trueExpr"
assert s.count(old) == 1
helpers = "".join(
    "\tm_writer.WriteLine( 0, \"%s _pm_atan2(%s y, %s x) { %s r; %s return r; }\" );\n"
    % (t, t, t, t, " ".join("r%s = y%s == 0.0 && x%s == 0.0 ? 0.0 : atan(y%s, x%s);" % ((c,) * 5) for c in cs))
    for t, cs in [("float", [""]), ("vec2", [".x", ".y"]), ("vec3", [".x", ".y", ".z"]),
                  ("vec4", [".x", ".y", ".z", ".w"])])
s = s.replace(old, helpers + old)
open(p, "w").write(s)
# a motion vector's trail: MilkDrop's ReversePropagatePoint takes the last frame's u/v of the
# four mesh vertices round the vector's point, bilinearly; projectM reads them from a frame of
# u/v the warp drew (RG16F, the mesh's triangles interpolated at texel centres): a column of
# vectors on a column of vertices took in its neighbours ("Marphet's Shrine": rot 0 on the
# column, not beside it). The u/v of each vertex as the warp's vertex shader has them, on the CPU
p = "src/libprojectM/MilkdropPreset/PerPixelMesh.hpp"
s = open(p).read()
old = "private:\n    /**\n     * Warp mesh vertex with all required attributes."
assert s.count(old) == 1
s = s.replace(old, """    /**
     * The last frame's u/v at a point of the frame (0..1, the motion vectors' own), as
     * MilkDrop's ReversePropagatePoint has it; false off the mesh or before it was drawn.
     */
    bool ReversePropagatePoint(float fx, float fy, float& u, float& v) const;

""" + old)
old = "    VertexList m_vertices; //!< The calculated mesh vertices.\n"
assert s.count(old) == 1
s = s.replace(old, old + """    bool m_meshDrawn{false};
    float m_lastAspect[4]{};
    float m_lastWarpTime{};
    float m_lastWarpScaleInverse{};
    float m_lastWarpFactors[4]{};
""")
open(p, "w").write(s)
p = "src/libprojectM/MilkdropPreset/PerPixelMesh.cpp"
s = open(p).read()
old = "    // Decay\n"
assert s.count(old) == 1
s = s.replace(old, """    m_meshDrawn = true;
    m_lastAspect[0] = presetState.renderContext.aspectX;
    m_lastAspect[1] = presetState.renderContext.aspectY;
    m_lastAspect[2] = presetState.renderContext.invAspectX;
    m_lastAspect[3] = presetState.renderContext.invAspectY;
    m_lastWarpTime = warpTime;
    m_lastWarpScaleInverse = warpScaleInverse;
    for (int i = 0; i < 4; i++)
    {
        m_lastWarpFactors[i] = warpFactors[i];
    }

""" + old)
s += """
namespace libprojectM {
namespace MilkdropPreset {

bool PerPixelMesh::ReversePropagatePoint(float fx, float fy, float& u, float& v) const
{
    if (!m_meshDrawn || m_vertices.empty())
    {
        return false;
    }
    // MilkDrop's rows count from fy = 0; projectM's warp draws vertex y = 1 - 2 fy there
    int const y0 = static_cast<int>(fy * static_cast<float>(m_gridSizeY));
    float const dy = fy * static_cast<float>(m_gridSizeY) - static_cast<float>(y0);
    int const x0 = static_cast<int>(fx * static_cast<float>(m_gridSizeX));
    float const dx = fx * static_cast<float>(m_gridSizeX) - static_cast<float>(x0);
    if (x0 < 0 || y0 < 0 || x0 + 1 > m_gridSizeX || y0 + 1 > m_gridSizeY)
    {
        return false;
    }
    float const* const f = m_lastWarpFactors;
    float const wt = m_lastWarpTime;
    float const ws = m_lastWarpScaleInverse;
    // PresetWarpVertexShaderGlsl330.vert, in float
    auto const uvOf = [&](int gx, int gy, float& outU, float& outV) {
        auto const& m = m_vertices.at(static_cast<size_t>((m_gridSizeY - gy) * (m_gridSizeX + 1) + gx));
        float const zoomPower = powf(m.zoomExp, m.radius * 2.0f - 1.0f);
        float const zoom2 = m.zoom >= 0.0f ? powf(m.zoom, zoomPower)
                                           : (zoomPower == floorf(zoomPower)
                                                  ? (fmodf(zoomPower, 2.0f) == 0.0f ? 1.0f : -1.0f) * powf(-m.zoom, zoomPower)
                                                  : NAN);
        float const zoom2Inverse = 1.0f / zoom2;
        float uu = m.x * m_lastAspect[0] * 0.5f * zoom2Inverse + 0.5f;
        float vv = m.y * m_lastAspect[1] * 0.5f * zoom2Inverse + 0.5f;
        uu = (uu - m.centerX) / m.stretchX + m.centerX;
        vv = (vv - m.centerY) / m.stretchY + m.centerY;
        uu += m.warp * 0.0035f * sinf(wt * 0.333f + ws * (m.x * f[0] - (-m.y) * f[3]));
        vv += m.warp * 0.0035f * cosf(wt * 0.375f - ws * (m.x * f[2] + (-m.y) * f[1]));
        uu += m.warp * 0.0035f * cosf(wt * 0.753f - ws * (m.x * f[1] - (-m.y) * f[2]));
        vv += m.warp * 0.0035f * sinf(wt * 0.825f + ws * (m.x * f[0] + (-m.y) * f[3]));
        float const u2 = uu - m.centerX;
        float const v2 = vv - m.centerY;
        float const c = cosf(m.rot);
        float const s = sinf(m.rot);
        uu = u2 * c - v2 * s + m.centerX;
        vv = u2 * s + v2 * c + m.centerY;
        uu -= m.distanceX;
        vv -= m.distanceY;
        outU = (uu - 0.5f) * m_lastAspect[2] + 0.5f;
        outV = (vv - 0.5f) * m_lastAspect[3] + 0.5f;
    };
    float cu;
    float cv;
    u = 0.0f;
    v = 0.0f;
    uvOf(x0, y0, cu, cv);
    u += cu * (1 - dx) * (1 - dy);
    v += cv * (1 - dx) * (1 - dy);
    uvOf(x0 + 1, y0, cu, cv);
    u += cu * dx * (1 - dy);
    v += cv * dx * (1 - dy);
    uvOf(x0, y0 + 1, cu, cv);
    u += cu * (1 - dx) * dy;
    v += cv * (1 - dx) * dy;
    uvOf(x0 + 1, y0 + 1, cu, cv);
    u += cu * dx * dy;
    v += cv * dx * dy;
    return true;
}

} // namespace MilkdropPreset
} // namespace libprojectM
"""
open(p, "w").write("#include <cmath>\n" + s)
p = "src/libprojectM/MilkdropPreset/MotionVectors.hpp"
s = open(p).read()
old = "class MotionVectors : public Renderer::RenderItem\n"
assert s.count(old) == 1
s = s.replace(old, "class PerPixelMesh;\n\n" + old)
old = "    void Draw(const PerFrameContext& presetPerFrameContext, std::shared_ptr<Renderer::Texture> motionTexture);"
assert s.count(old) == 1
s = s.replace(old, old.replace("motionTexture)", "motionTexture, const PerPixelMesh& mesh)"))
old = "        int32_t index{};\n"
assert s.count(old) == 1
s = s.replace(old, old + "        float u{};\n        float v{};\n")
open(p, "w").write(s)
p = "src/libprojectM/MilkdropPreset/MotionVectors.cpp"
s = open(p).read()
old = "void MotionVectors::Draw(const PerFrameContext& presetPerFrameContext, std::shared_ptr<Renderer::Texture> motionTexture)"
assert s.count(old) == 1
s = s.replace(old, old.replace("motionTexture)", "motionTexture, const PerPixelMesh& mesh)"))
old = "    glVertexAttribIPointer(2, 1, GL_INT, sizeof(MotionVectorVertex), reinterpret_cast<void*>(offsetof(MotionVectorVertex, index)));\n"
assert s.count(old) == 1
s = s.replace(old, old + "    glEnableVertexAttribArray(3);\n    glVertexAttribPointer(3, 2, GL_FLOAT, GL_FALSE, sizeof(MotionVectorVertex), reinterpret_cast<void*>(offsetof(MotionVectorVertex, u)));\n")
old = "                    lineVertices[vertex].x = posX;\n"
assert s.count(old) == 1
s = s.replace(old, """                    float oldU;
                    float oldV;
                    if (!mesh.ReversePropagatePoint(posX, posY, oldU, oldV))
                    {
                        continue;
                    }
                    lineVertices[vertex].u = oldU;
                    lineVertices[vertex].v = oldV;
""" + old)
open(p, "w").write('#include "PerPixelMesh.hpp"\n' + s)
p = "src/libprojectM/MilkdropPreset/MilkdropPreset.cpp"
s = open(p).read()
old = "m_motionVectors.Draw(m_perFrameContext, m_motionVectorUVMap->Texture());"
assert s.count(old) == 1
open(p, "w").write(s.replace(old, "m_motionVectors.Draw(m_perFrameContext, m_motionVectorUVMap->Texture(), m_perPixelMesh);"))
p = "src/libprojectM/MilkdropPreset/Shaders/PresetMotionVectorsVertexShaderGlsl330.vert"
s = open(p).read()
old = "layout(location = 2) in int vertex_index;\n"
assert s.count(old) == 1
s = s.replace(old, old + "layout(location = 3) in vec2 vertex_old_uv;\n")
old = "texture(warp_coordinates, pos).xy"
assert s.count(old) == 1
open(p, "w").write(s.replace(old, "vertex_old_uv"))
# and drawn where MilkDrop draws it (DrawMotionVectors: fy * 2 - 1, the other way from shapes):
# mirrored from the mesh point it reads, fy from the top of the picture; projectM turns y over
p = "src/libprojectM/MilkdropPreset/Shaders/PresetMotionVectorsVertexShaderGlsl330.vert"
s = open(p).read()
old = "    pos.y = -pos.y;\n"
assert s.count(old) == 1
open(p, "w").write(s.replace(old, ""))
EOF
  )
  cmake -S "$dir/projectm" -B "$dir/pm-build$asis" -DCMAKE_BUILD_TYPE=Release -DENABLE_PLAYLIST=OFF \
    -DENABLE_SYSTEM_PROJECTM_EVAL=OFF -DBUILD_TESTING=OFF -DCMAKE_INSTALL_PREFIX="$dir/pm-install$asis" > "$dir/cmake$asis.log"
  nice -n 19 cmake --build "$dir/pm-build$asis" -j"$(( cores / 2 > 1 ? cores / 2 : 1 ))" > "$dir/build$asis.log"
  cmake --install "$dir/pm-build$asis" >> "$dir/build$asis.log"
  gcc -O2 -Wall -o "$dir/milkviz-ref$asis" "$root/utils/milkviz-ref.c" -I"$dir/pm-install$asis/include" \
    -L"$dir/pm-install$asis/lib" -lprojectM-4 -lEGL -lGL -Wl,-rpath,"$dir/pm-install$asis/lib"
  echo "собрано: $dir/milkviz-ref$asis"
}

# a heavy step, gently: its own process group at the lowest priority, killed with all its
# children when free memory falls below $min_free MB (the run stops then) or after $1 seconds
guarded() {
  local limit=$1 pid free
  shift
  setsid nice -n 19 timeout "$limit" "$@" &
  pid=$!
  while kill -0 "$pid" 2>/dev/null; do
    free=$(awk '/^MemAvailable:/ { print int($2 / 1024) }' /proc/meminfo)
    if (( free < min_free )); then
      kill -KILL -- "-$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      echo "мало памяти ($free МБ свободно, нужно $min_free): прогон остановлен"
      exit 1
    fi
    sleep 1
  done
  wait "$pid"
}

compare() {
  local presets list sound frames out textures
  presets=$(cd "$1" && pwd)
  list=$(realpath "$2")
  sound=$(realpath "$3")
  frames=$4
  out=$5
  textures=${6:-}
  [[ -x "$dir/milkviz-ref$asis" ]] || { echo "нет эталона: MILKVIZ_PROFILE=$profile utils/milkviz-ref.sh build"; exit 1; }
  mkdir -p "$out/ref" "$out/pairs" "$out/batches"
  out=$(cd "$out" && pwd)
  # the raw samples of the same sound (Chromium decodes MP3 with FFmpeg too)
  local raw="$out/sound.f32"
  [[ -s "$raw" ]] || guarded 300 ffmpeg -v error -y -i "$sound" -t 120 -f f32le -ac 2 -ar 44100 "$raw"
  # our noise textures for the reference (the same for every preset; its random values are
  # each preset's own, written by one)
  (cd "$root" && cargo build -q --release -p milkviz --example shader_randoms) ||
    { echo "пример shader_randoms не собран"; exit 1; }
  mkdir -p "$out/noise" "$out/randoms"
  "$root/target/release/examples/shader_randoms" --noise "$out/noise" || { echo "шум не записан"; exit 1; }
  # the reference draws with our sound of each frame (levels, aligned waveform, spectrum):
  # projectM's analysis is not MilkDrop's; the projectM profile keeps projectM's own
  local sound_frames=
  if [[ $profile != projectm ]]; then
    (cd "$root" && cargo build -q --release -p milkviz --example sound_frames) ||
      { echo "пример sound_frames не собран"; exit 1; }
    sound_frames="$out/sound.frames"
    "$root/target/release/examples/sound_frames" "$raw" "$((frames + 1))" "$sound_frames" ||
      { echo "звук кадров не записан"; exit 1; }
  fi
  # the list in batches: a fresh Chromium for each, nothing piles up over a long run
  rm -f "$out/batches/"* "$out/ours/"*.rand
  : > "$out/ours.log"
  grep -v '^[[:space:]]*$' "$list" | split -l "$batch" - "$out/batches/"
  printf "%-8s %-8s %s\n" PSNR SSIM preset
  # the engine once, before Chromiums side by side would each build it
  (cd "$root" && cargo build -q --release -p milkviz --target wasm32-unknown-unknown) ||
    { echo "движок не собран"; exit 1; }
  local part p b v ref_pid port
  local -a pids ports=()
  # free ports for the test pages (another run may be using some)
  for (( port = 8191; ${#ports[@]} < views && port < 8391; port++ )); do
    (: > "/dev/tcp/127.0.0.1/$port") 2>/dev/null || ports+=("$port")
  done
  for part in "$out/batches/"*; do
    # the reference frames, $jobs side by side (one guarded group, so the watchdog stops
    # all), and ours at the same time: $views Chromiums, every $views-th preset each
    (PM_FRAME_STEP=$step PM_RAND_START=$rand_start PM_SOUND_FRAMES=$sound_frames guarded 1800 xargs -a "$part" -d '\n' -P "$jobs" -I{} \
      "$0" one "$presets" {} "$raw" "$frames" "$out" "$textures") &
    ref_pid=$!
    pids=()
    for (( v = 0; v < views; v++ )); do
      awk -v n="$views" -v v="$v" 'NR % n == v' "$part" > "$part.$v"
      [[ -s "$part.$v" ]] || continue
      (cd "$root" && guarded 900 node utils/milkviz-test.mjs "$presets" "$sound" --shots "$out/ours" \
        --list "$part.$v" --frames "$frames" --port "${ports[v]}" --profile "$profile" \
        ${textures:+--textures "$textures"} > "$out/ours.$v.log" 2>&1) &
      pids+=($!)
    done
    wait "$ref_pid" || { echo "эталон не нарисован"; exit 1; }
    for (( v = 0; v < ${#pids[@]}; v++ )); do
      wait "${pids[v]}" || { echo "наши кадры не сняты: $out/ours.$v.log"; exit 1; }
    done
    cat "$out/ours."*.log >> "$out/ours.log"
    rm -f "$out/ours."*.log "$part".*
    # PSNR and SSIM side by side too, printed in the list's order
    guarded 900 xargs -a "$part" -d '\n' -P "$jobs" -I{} "$0" measure {} "$frames" "$out"
    while IFS= read -r p; do
      b=${p%.milk}
      cat "$out/pairs/${b//\//__}.txt" 2>/dev/null || printf "%-8s %-8s %s\n" - - "$p"
    done < "$part"
  done
}

# one preset's reference frame (a step of compare, run by xargs)
one() {
  local presets=$1 p=$2 raw=$3 frames=$4 out=$5 textures=$6 b i
  b=${p%.milk}
  b=${b//\//__}
  # the preset's random shader values as ours (rand_frame, rand_preset, the rotations)
  "$root/target/release/examples/shader_randoms" "$presets/$p" "$raw" "$frames" "$out/randoms/$b.txt" ||
    { echo "! $p: случайные значения не записаны"; return 0; }
  # the pictures our page took for its random samplers: written when ours loads the preset,
  # side by side with this (10 min at most; then projectM picks its own)
  local picked=
  if grep -qaiE 'sampler_rand[0-9]{2}' "$presets/$p"; then
    for (( i = 0; i < 600; i++ )); do [[ -e "$out/ours/$b.rand" ]] && break; sleep 1; done
    [[ -e "$out/ours/$b.rand" ]] && picked="$out/ours/$b.rand"
  fi
  PM_NOISE_DIR="$out/noise" PM_SHADER_RANDOMS="$out/randoms/$b.txt" PM_RAND_TEXTURES="$picked" \
    timeout 120 "$dir/milkviz-ref$asis" "$presets/$p" "$raw" "$frames" "$out/ref/$b-" ${textures:+"$textures"} \
    2>/dev/null || echo "! $p: эталон не нарисован"
}

# one preset's PSNR and SSIM, and the pair of pictures (a step of compare, run by xargs)
measure() {
  local p=$1 frames=$2 out=$3 b o r ps ss
  b=${p%.milk}
  b=${b//\//__}
  o="$out/ours/$b.png"
  r="$out/ref/$b-$frames.ppm"
  rm -f "$out/pairs/$b.txt"
  [[ -s "$o" && -s "$r" ]] || return 0
  ps=$(magick compare -metric PSNR "$o" "$r" null: 2>&1 | cut -d' ' -f1 || true)
  ss=$(magick compare -metric SSIM "$o" "$r" null: 2>&1 | cut -d' ' -f1 || true)
  magick "$o" "$r" +append "$out/pairs/$b.png"
  printf "%-8.2f %-8.3f %s\n" "$ps" "$ss" "$p" > "$out/pairs/$b.txt"
}

case "${1:-}" in
  build) build ;;
  compare) shift; compare "$@" ;;
  one) shift; one "$@" ;;
  measure) shift; measure "$@" ;;
  *) echo "использование: utils/milkviz-ref.sh build | compare <пресеты> <список> <звук> <кадр> <папка> [текстуры]"; exit 2 ;;
esac
