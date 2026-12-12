# MilkDrop 2's sources built with mingw-w64 (i686) for the Wine stand (utils/milkdrop-wine):
# what MSVC let through, fixed; then the stand's own hooks (fixed time, the preset, frame
# pictures) and what keeps two runs the same bit for bit. Run by build.sh on a fresh copy.
#   python3 patches.py <copy of milkdrop2/src>
import os, re, sys
root = sys.argv[1]
def edit(rel, old, new, count=1):
    p = os.path.join(root, rel)
    s = open(p, encoding="latin-1").read()
    if s.count(old) != count:
        sys.exit(f"{rel}: {s.count(old)} x {old[:60]!r}")
    open(p, "w", encoding="latin-1").write(s.replace(old, new))
# #include "..\nu\x.h": slashes
for d, _, fs in os.walk(root):
    for f in fs:
        if re.search(r"\.(c|cpp|h|hpp|rc)$", f, re.I) and not os.path.islink(os.path.join(d, f)):
            p = os.path.join(d, f)
            s = open(p, encoding="latin-1").read()
            t = re.sub(r'(#\s*include\s*[<"])([^>"]+)([>"])', lambda m: m.group(1) + m.group(2).replace("\\", "/") + m.group(3), s)
            if t != s: open(p, "w", encoding="latin-1").write(t)
# MSVC 6 compatibility typedefs mingw already has
edit("Wasabi/bfc/platform/types.h", "\ttypedef SSIZE_T ssize_t;", "#ifndef __MINGW32__\n\ttypedef SSIZE_T ssize_t;\n#endif")
edit("Agave/Language/api_language.h", "#if (_MSC_VER <= 1200)", "#if defined(_MSC_VER) && (_MSC_VER <= 1200)")
# x87 control word and the time stamp counter: GCC's own instead of MSVC's __asm
edit("vis_milk2/milkdropfs.cpp", "    __asm fldcw wSave\n", "    __asm__ volatile (\"fldcw %0\" :: \"m\" (wSave));\n")
s = open(os.path.join(root, "vis_milk2/utility.cpp"), encoding="latin-1").read()
rdtsc = re.compile(r"__asm\s*\{\s*_emit 0xf[^}]*\}", re.S)
s, n = rdtsc.subn("*dest = __rdtsc();", s)
if n != 2: sys.exit(f"rdtsc: {n}")
# cpuid for MMX and SSE: both there
s, n = re.subn(r"__asm\s*\{\s*mov eax, 1\s*cpuid\s*mov edi, (\w+)[^}]*\}", r"*\1 = 0x02800000;", s, flags=re.S)
if n != 2: sys.exit(f"cpuid: {n}")
# no SEH in g++: the bodies run plainly
s = s.replace("__try", "if (1)").replace("__except(EXCEPTION_EXECUTE_HANDLER)", "else")
s = s.replace('#include "utility.h"', '#include "utility.h"\n#include <x86intrin.h>', 1)
open(os.path.join(root, "vis_milk2/utility.cpp"), "w", encoding="latin-1").write(s)
# a list of a class declared just below it (MSVC looked the name up late)
edit("vis_milk2/plugin.h", "typedef Vector<CShaderParams*> CShaderParamsList;\n", "class CShaderParams;\ntypedef Vector<CShaderParams*> CShaderParamsList;\n")
# MSVC's non-conforming wide printf and the locale ones: mingw's names and arguments
for d, _, fs in os.walk(os.path.join(root, "vis_milk2")):
    for f in fs:
        if not f.endswith((".cpp", ".h")) or os.path.islink(os.path.join(d, f)): continue
        p = os.path.join(d, f)
        t = open(p, encoding="latin-1").read()
        u = re.sub(r"_swprintf_l\((\w+), ([^,]+), g_use_C_locale, ", r"swprintf(\1, sizeof(\1)/sizeof(\1[0]), \2, ", t)
        u = re.sub(r"_swscanf_l\(([^,]+), ([^,]+), g_use_C_locale, ", r"swscanf(\1, \2, ", u)
        u = re.sub(r"_sprintf_l\((\w+), ([^,]+), g_use_C_locale, ", r"sprintf(\1, \2, ", u)
        u = re.sub(r"_sscanf_l\(([^,]+), ([^,]+), g_use_C_locale, ", r"sscanf(\1, \2, ", u)
        u = re.sub(r'(?<![\w_])swprintf\((\w+), L"', r'_swprintf(\1, L"', u)
        if u != t: open(p, "w", encoding="latin-1").write(u)
# a goto over an initialised pointer (MSVC let it): declared first, set where it was
edit("vis_milk2/milkdropfs.cpp", "    WFVERTEX* pVerts = v1;", "    pVerts = v1;")
s = open(os.path.join(root, "vis_milk2/milkdropfs.cpp"), encoding="latin-1").read()
i = s.index("    pVerts = v1;")
j = s.rfind("\n{", 0, s.rfind("goto SKIP_DRAW_WAVE", 0, i))
s = s[:j + 2] + "\n    WFVERTEX* pVerts;" + s[j + 2:]
open(os.path.join(root, "vis_milk2/milkdropfs.cpp"), "w", encoding="latin-1").write(s)
# no Winamp to ask for Wasabi services: strings and dialogs from the plugin's resources
p = os.path.join(root, "Agave/Language/api_language.h")
s = open(p, encoding="latin-1").read().rstrip()
assert s.endswith("#endif")
open(p, "w", encoding="latin-1").write(s[:-len("#endif")] + '#include <mdw_lang.h>\n#endif\n')
s = open(os.path.join(root, "vis_milk2/vis.cpp"), encoding="latin-1").read()
a = s.index("\t\t\t// loader so that we can get the localisation service api for use")
b = s.index("\t\t\t// need to have this initialised before we try to do anything with localisation features")
s = s[:a] + s[b:]
s = s.replace("\t\t\tg_use_C_locale = WASABI_API_LNG->Get_C_NumericLocale();\n", "")
open(os.path.join(root, "vis_milk2/vis.cpp"), "w", encoding="latin-1").write(s)
edit("vis_milk2/config.cpp", "if (FALSE != WASABI_API_APP->DirectMouseWheel_ProcessDialogMessage(hwnd, msg, wParam, lParam, controls, ARRAYSIZE(controls)))", "if (0)")
edit("vis_milk2/utility.cpp", "\t\tWASABI_API_SYSCB->syscb_issueCallback(SysCallback::BROWSER, BrowserCallback::ONOPENURL, reinterpret_cast<intptr_t>(loc), reinterpret_cast<intptr_t>(&override));\n", "")
# the stand: time by the frame (MDW_FPS), the preset asked for (MDW_PRESET), pictures of
# frames (MDW_SHOTS) — see stubs.cpp
p = os.path.join(root, "vis_milk2/pluginshell.cpp")
s = open(p, encoding="latin-1").read()
s = s.replace("void CPluginShell::DoTime()\n{\n", "void CPluginShell::DoTime()\n{\n\tif (mdw_fps() > 0) { m_fps = mdw_fps(); m_time = (float)m_frame / m_fps; return; }\n", 1)
s = s.replace("void CPluginShell::EnforceMaxFPS()\n{\n", "void CPluginShell::EnforceMaxFPS()\n{\n\tif (mdw_fps() > 0) return;\n", 1)
s = s.replace("\t\tm_lpDX->m_lpDevice->Present(&src, &dst,NULL,NULL);\n", "\t\tmdw_frame(m_lpDX->m_lpDevice, m_frame, &src);\n\t\tm_lpDX->m_lpDevice->Present(&src, &dst,NULL,NULL);\n", 1)
s = s.replace("\telse\n\t\tm_lpDX->m_lpDevice->Present(NULL,NULL,NULL,NULL);\n", "\telse {\n\t\tmdw_frame(m_lpDX->m_lpDevice, m_frame, NULL);\n\t\tm_lpDX->m_lpDevice->Present(NULL,NULL,NULL,NULL);\n\t}\n", 1)
s = s.replace("#include \"pluginshell.h\"", "#include \"pluginshell.h\"\nvoid mdw_frame(IDirect3DDevice9 *dev, int frame, const RECT *src);\nfloat mdw_fps();", 1)
for need in ("mdw_fps() > 0) { m_fps", "mdw_fps() > 0) return;", "mdw_frame(m_lpDX->m_lpDevice, m_frame, &src)", "mdw_frame(m_lpDX->m_lpDevice, m_frame, NULL)", "void mdw_frame(IDirect3DDevice9"):
    if need not in s: sys.exit("pluginshell: " + need)
open(p, "w", encoding="latin-1").write(s)
edit("vis_milk2/plugin.cpp", "        LoadRandomPreset(0.0f);\n        m_bInitialPresetSelected = true;",
     "        extern const wchar_t *mdw_preset();\n        if (mdw_preset()) LoadPreset(mdw_preset(), 0.0f); else LoadRandomPreset(0.0f);\n        m_bInitialPresetSelected = true;")
# Wine's HLSL compiler (vkd3d) has no effect syntax: `= sampler_state { Texture = <…>; }`
# (include.fx, some presets) — MilkDrop binds textures by the samplers' names anyway
edit("vis_milk2/plugin.cpp", "    int len = lstrlen(szShaderText);\n    if (D3D_OK != pCompileShader(",
     "    extern void mdw_strip_samplers(char *);\n    mdw_strip_samplers(szShaderText);\n    int len = lstrlen(szShaderText);\n    if (D3D_OK != pCompileShader(")
# the noise textures seeded rand() from the clock: the same pictures each run instead
p = os.path.join(root, "vis_milk2/plugin.cpp")
s = open(p, encoding="latin-1").read()
if s.count("srand(q.LowPart ^ q.HighPart ^ warand());") != 2: sys.exit("plugin.cpp: srand")
open(p, "w", encoding="latin-1").write(s.replace("srand(q.LowPart ^ q.HighPart ^ warand());", "srand(warand());"))
# a hidden or resizing window skipped the frame while the host went on with the sound: the
# stand draws every frame it is given
edit("vis_milk2/pluginshell.cpp", "\t   )\n\t{\n\t\tSleep(30);\n\t\treturn true;\n\t}\n\n\t// test for lost device",
     "\t   )\n\t{\n\t\tfprintf(stderr, \"[mdw] frame %d: window hidden or resizing, drawn anyway\\n\", m_frame);\n\t}\n\n\t// test for lost device")
# blur textures were never written before the first warp shader reads them: whatever the video
# memory held (another picture each run) — black instead, the same each run
edit("vis_milk2/plugin.cpp", "                m_nBlurTexH[i] = h2;\n",
     "                m_nBlurTexH[i] = h2;\n                if (bSuccess) { IDirect3DSurface9 *mdw_s = NULL; if (m_lpBlur[i]->GetSurfaceLevel(0, &mdw_s) == D3D_OK) { GetDevice()->ColorFill(mdw_s, NULL, 0); mdw_s->Release(); } }\n")
# no "Press F1 for Help" over the first seconds
edit("vis_milk2/pluginshell.cpp", "int _show_press_f1_NOW = (m_show_press_f1_msg && m_time < PRESS_F1_DUR);", "int _show_press_f1_NOW = 0;")
# ... and swapped the noise's pixels by the clock too
edit("vis_milk2/plugin.cpp", "QueryPerformanceCounter(&q);", "QueryPerformanceCounter(&q); q.QuadPart = 0;", 2)
# MilkDrop asked D3DX for its legacy compiler (D3DXSHADER_USE_LEGACY_D3DX9_31_DLL); the stand
# compiles with Microsoft's d3dcompiler_47 (through Wine's d3dx9), which has no such flag;
# $MDW_SHADER_FLAGS — D3DCOMPILE_* flags instead (e.g. 0x8000 optimisation level 3, 0x1000
# backwards compatibility), none by default
edit("vis_milk2/plugin.cpp", "        m_dwShaderFlags = (1<<16);",
     "        { const char *mdw_e = getenv(\"MDW_SHADER_FLAGS\"); m_dwShaderFlags = mdw_e ? strtoul(mdw_e, NULL, 0) : 0; }")
# a preset's shader that won't compile: MilkDrop wrote it over the picture for 8 s — to
# stderr instead ("[shader] …"), the picture stays MilkDrop's own (its fallback shader)
edit("vis_milk2/plugin.cpp", "\t\t\telse {\n\t\t\t\tAddError(temp, 8.0f, ERR_PRESET, true);\n\t\t\t}\n\t\t\treturn false;",
     "\t\t\telse {\n\t\t\t\tfwprintf(stderr, L\"[shader] %ls\\n\", temp); fflush(stderr);\n\t\t\t}\n\t\t\treturn false;")
# milkviz's random values and pictures when asked for (stubs.cpp: MDW_NOISE_DIR,
# MDW_SHADER_RANDOMS, MDW_RAND_TEXTURES) — a comparison draws both on the same ones
edit("vis_milk2/plugin.cpp", "    pNoiseTex->UnlockRect(0);",
     "    { extern bool mdw_noise(const char *, int, int, void *, int, int); mdw_noise(\"2d\", size, zoom_factor, r.pBits, r.Pitch, 0); }\n    pNoiseTex->UnlockRect(0);")
edit("vis_milk2/plugin.cpp", "    pNoiseTex->UnlockBox(0);",
     "    { extern bool mdw_noise(const char *, int, int, void *, int, int); mdw_noise(\"3d\", size, zoom_factor, r.pBits, r.RowPitch, r.SlicePitch); }\n    pNoiseTex->UnlockBox(0);")
# MDW_VALUES_LOG: each frame's time, fps, frame and sound levels as the preset sees them, a line
# a frame ("VALUES <frame> …", as the example frame_values prints ours) — stubs.cpp
edit("vis_milk2/milkdropfs.cpp", "\t*pState->var_pf_frame\t\t= (double)GetFrame();",
     "\t*pState->var_pf_frame\t\t= (double)GetFrame();\n\t{ extern void mdw_values(const double *); double v[9] = { *pState->var_pf_frame, *pState->var_pf_time, *pState->var_pf_fps, *pState->var_pf_bass, *pState->var_pf_mid, *pState->var_pf_treb, *pState->var_pf_bass_att, *pState->var_pf_mid_att, *pState->var_pf_treb_att }; mdw_values(v); }")
# MDW_FRAME_LOG: each frame's values after its equations and range checks, "FRAME <frame> <name>=<value> …"
# (the motion values, colours, q1…q32), for a check against the example frame_values — stubs.cpp
edit("vis_milk2/milkdropfs.cpp", "        *pState->var_pf_echo_zoom = max(0.001, min( 1000, *pState->var_pf_echo_zoom));",
     "        *pState->var_pf_echo_zoom = max(0.001, min( 1000, *pState->var_pf_echo_zoom));\n"
     "        { extern void mdw_frame(int, const double *, int); double v[41 + 32] = { *pState->var_pf_zoom, *pState->var_pf_zoomexp, *pState->var_pf_rot, *pState->var_pf_warp, *pState->var_pf_cx, *pState->var_pf_cy, *pState->var_pf_dx, *pState->var_pf_dy, *pState->var_pf_sx, *pState->var_pf_sy, *pState->var_pf_decay, *pState->var_pf_gamma, *pState->var_pf_echo_zoom, *pState->var_pf_echo_alpha, *pState->var_pf_wave_r, *pState->var_pf_wave_g, *pState->var_pf_wave_b, *pState->var_pf_wave_a, *pState->var_pf_wave_x, *pState->var_pf_wave_y, *pState->var_pf_wave_mystery, *pState->var_pf_wave_mode, *pState->var_pf_ob_size, *pState->var_pf_ob_r, *pState->var_pf_ob_g, *pState->var_pf_ob_b, *pState->var_pf_ob_a, *pState->var_pf_ib_size, *pState->var_pf_ib_r, *pState->var_pf_ib_g, *pState->var_pf_ib_b, *pState->var_pf_ib_a, *pState->var_pf_mv_x, *pState->var_pf_mv_y, *pState->var_pf_mv_dx, *pState->var_pf_mv_dy, *pState->var_pf_mv_l, *pState->var_pf_mv_r, *pState->var_pf_mv_g, *pState->var_pf_mv_b, *pState->var_pf_mv_a };"
     " for (int k = 0; k < 32; k++) v[41 + k] = *pState->var_pf_q[k]; mdw_frame(GetFrame(), v, 41 + 32); }")
edit("vis_milk2/plugin.cpp", "                        if (!PickRandomTexture(prefix, szRootName))",
     "                        extern bool mdw_rand_texture(int, wchar_t *);\n                        if (!mdw_rand_texture(rand_slot, szRootName) && !PickRandomTexture(prefix, szRootName))")
p = os.path.join(root, "vis_milk2/milkdropfs.cpp")
s = open(p, encoding="latin-1").read()
old = "    // bind float4's\n    if (p->rand_frame ) pCT->SetVector( lpDevice, p->rand_frame , &m_rand_frame );\n    if (p->rand_preset) pCT->SetVector( lpDevice, p->rand_preset, &pState->m_rand_preset );\n"
if s.count(old) != 1: sys.exit("milkdropfs: rand_frame")
s = s.replace(old, """    // bind float4's
    extern int mdw_randoms(int, float *);
    extern void mdw_matrix(D3DMATRIX *, const float *);
    float mdw_v[8 + 28 * 12];
    int mdw_have = mdw_randoms(GetFrame(), mdw_v);
    // the composite's own rot_rand1..4, if the file has them
    int mdw_comp = mdw_have == 28 && (p == &m_shaders.comp.params || p == &m_OldShaders.comp.params) ? 4 : 0;
    D3DXVECTOR4 mdw_rf = mdw_have ? D3DXVECTOR4(mdw_v[0], mdw_v[1], mdw_v[2], mdw_v[3]) : m_rand_frame;
    D3DXVECTOR4 mdw_rp = mdw_have ? D3DXVECTOR4(mdw_v[4], mdw_v[5], mdw_v[6], mdw_v[7]) : pState->m_rand_preset;
    if (p->rand_frame ) pCT->SetVector( lpDevice, p->rand_frame , &mdw_rf );
    if (p->rand_preset) pCT->SetVector( lpDevice, p->rand_preset, &mdw_rp );
""")
old = "            pCT->SetMatrix(lpDevice, p->rot_mat[i], &temp);\n"
if s.count(old) != 2: sys.exit("milkdropfs: rot_mat")
s = s.replace(old, "            if (mdw_have) mdw_matrix(&temp, mdw_v + 8 + (i >= 20 ? i + mdw_comp : i) * 12);\n" + old)
open(p, "w", encoding="latin-1").write(s)
# every other message MilkDrop shows over the picture (a preset's code that won't compile …):
# to stderr too ("[error] …"), not drawn
edit("vis_milk2/plugin.cpp", "void CPlugin::AddError(wchar_t* szMsg, float fDuration, int category, bool bBold)\n{\n",
     "void CPlugin::AddError(wchar_t* szMsg, float fDuration, int category, bool bBold)\n{\n    fwprintf(stderr, L\"[error] %ls\\n\", szMsg); fflush(stderr);\n    if (category != ERR_NOTIFY) return;\n")
