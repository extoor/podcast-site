// vms_desktop.lib (desktop mode, a closed binary): not used here — the stand draws in a window
#include <windows.h>
int setHook(HWND, HWND, int) { return 0; }
void removeHook() {}
void getItemData(int) {}
// the language service's strings: from the plugin's resources, a few buffers in turn (the
// plugin uses one string at a time, two or three in a call at most)
extern HINSTANCE api_orig_hinstance;  // WASABI_API_ORIG_HINST
#define WASABI_API_ORIG_HINST api_orig_hinstance
wchar_t *mdw_strw(UINT id) {
  static wchar_t buf[16][2048];
  static int at = 0;
  wchar_t *b = buf[at++ & 15];
  if (!LoadStringW(WASABI_API_ORIG_HINST, id, b, 2048)) b[0] = 0;
  return b;
}
char *mdw_str(UINT id) {
  static char buf[16][2048];
  static int at = 0;
  char *b = buf[at++ & 15];
  if (!LoadStringA(WASABI_API_ORIG_HINST, id, b, 2048)) b[0] = 0;
  return b;
}

// --- the stand (mdhost.exe): fixed frame time, the preset to load, pictures of frames ---
#include <d3d9.h>
#include <stdio.h>
#include <stdlib.h>
// MDW_FPS: frames a second of the fixed time (time = frame / fps); unset — real time
float mdw_fps() { const char *e = getenv("MDW_FPS"); return e ? (float)atof(e) : 0.0f; }
// MDW_PRESET: the preset to start with (a Windows path), in place of a random one
const wchar_t *mdw_preset() {
  static wchar_t w[1024];
  const char *e = getenv("MDW_PRESET");
  if (!e) return NULL;
  MultiByteToWideChar(CP_UTF8, 0, e, -1, w, 1024);
  return w;
}
// MDW_SHOTS: frames to take ("60" or "2,10,60"), MDW_OUT: a folder (Windows path) for
// <frame>.ppm — the picture as it goes to the screen (the back buffer, its visible part)
void mdw_frame(IDirect3DDevice9 *dev, int frame, const RECT *src) {
  const char *s = getenv("MDW_SHOTS"), *out = getenv("MDW_OUT");
  if (!s || !out) return;
  bool hit = false;
  for (const char *p = s; *p;) {
    int n = atoi(p); if (n == frame) hit = true;
    while (*p && *p != ',') p++; if (*p) p++;
  }
  if (!hit) return;
  IDirect3DSurface9 *bb = NULL, *sys = NULL;
  if (FAILED(dev->GetBackBuffer(0, 0, D3DBACKBUFFER_TYPE_MONO, &bb))) return;
  D3DSURFACE_DESC d; bb->GetDesc(&d);
  if (SUCCEEDED(dev->CreateOffscreenPlainSurface(d.Width, d.Height, d.Format, D3DPOOL_SYSTEMMEM, &sys, NULL))
      && SUCCEEDED(dev->GetRenderTargetData(bb, sys))) {
    D3DLOCKED_RECT r;
    if (SUCCEEDED(sys->LockRect(&r, NULL, D3DLOCK_READONLY))) {
      RECT a = src ? *src : RECT{0, 0, (LONG)d.Width, (LONG)d.Height};
      char name[1024]; snprintf(name, sizeof name, "%s\\%d.ppm", out, frame);
      FILE *f = fopen(name, "wb");
      if (f) {
        fprintf(f, "P6\n%ld %ld\n255\n", a.right - a.left, a.bottom - a.top);
        for (LONG y = a.top; y < a.bottom; y++) {
          const unsigned char *row = (const unsigned char *)r.pBits + y * r.Pitch;
          for (LONG x = a.left; x < a.right; x++) { const unsigned char *p = row + x * 4; fputc(p[2], f); fputc(p[1], f); fputc(p[0], f); }
        }
        fclose(f);
      }
      sys->UnlockRect();
    }
  }
  if (sys) sys->Release();
  bb->Release();
}

// `= sampler_state { … }` blanked out: Wine's HLSL compiler has no effect syntax
void mdw_strip_samplers(char *s) {
  for (char *p = strstr(s, "sampler_state"); p; p = strstr(p, "sampler_state")) {
    char *a = p;
    while (a > s && a[-1] != '=' && (a[-1] == ' ' || a[-1] == '\t')) a--;
    if (a > s && a[-1] == '=') a--;
    char *b = strchr(p, '}');
    if (!b) break;
    for (char *q = a; q <= b; q++) if (*q != '\n' && *q != '\r') *q = ' ';
    p = b + 1;
  }
}

// a message box would wait for a click: to stderr instead
extern "C" int WINAPI mdw_msgboxw(HWND, LPCWSTR text, LPCWSTR caption, UINT) {
  fwprintf(stderr, L"[MessageBox] %ls: %ls\n", caption ? caption : L"", text ? text : L"");
  fflush(stderr);
  return IDOK;
}
extern "C" int WINAPI mdw_msgboxa(HWND, LPCSTR text, LPCSTR caption, UINT) {
  fprintf(stderr, "[MessageBox] %s: %s\n", caption ? caption : "", text ? text : "");
  fflush(stderr);
  return IDOK;
}

// --- milkviz's random values and pictures, for a comparison (utils/milkviz-ref.sh gives
// projectM the same): unset — MilkDrop's own. Paths as they are: "/…" is the root of Z:. ---
#include <vector>
#include <string.h>
// MDW_NOISE_DIR: the noise textures, <dir>/2d-<size>-<zoom>.bgra and 3d-…, as milkviz's
// example shader_randoms writes them (A8R8G8B8 words, rows as MilkDrop fills them)
bool mdw_noise(const char *kind, int size, int zoom, void *bits, int row, int slice) {
  const char *dir = getenv("MDW_NOISE_DIR");
  if (!dir) return false;
  char name[1024]; snprintf(name, sizeof name, "%s/%s-%d-%d.bgra", dir, kind, size, zoom);
  FILE *f = fopen(name, "rb");
  if (!f) return false;
  int depth = strcmp(kind, "3d") ? 1 : size;
  bool ok = true;
  for (int z = 0; z < depth && ok; z++)
    for (int y = 0; y < size && ok; y++)
      ok = fread((char *)bits + z * slice + y * row, 4, size, f) == (size_t)size;
  fclose(f);
  return ok;
}
// MDW_VALUES_LOG: "VALUES <frame> <time> <fps> <bass> <mid> <treb> <bass_att> <mid_att>
// <treb_att>" a frame, appended (patches.py)
void mdw_values(const double *v) {
  const char *file = getenv("MDW_VALUES_LOG");
  if (!file) return;
  FILE *f = fopen(file, "a");
  if (!f) return;
  fprintf(f, "VALUES %d", (int)v[0]);
  for (int i = 1; i < 9; i++) fprintf(f, " %.9g", v[i]);
  fprintf(f, "\n");
  fclose(f);
}
// MDW_FRAME_LOG: a frame's values after its per-frame equations, appended (patches.py)
static const char *mdw_frame_names[] = { "zoom", "zoomexp", "rot", "warp", "cx", "cy", "dx", "dy", "sx", "sy", "decay", "gamma", "echo_zoom", "echo_alpha", "wave_r", "wave_g", "wave_b", "wave_a", "wave_x", "wave_y", "wave_mystery", "wave_mode", "ob_size", "ob_r", "ob_g", "ob_b", "ob_a", "ib_size", "ib_r", "ib_g", "ib_b", "ib_a", "mv_x", "mv_y", "mv_dx", "mv_dy", "mv_l", "mv_r", "mv_g", "mv_b", "mv_a" };
void mdw_frame(int frame, const double *v, int n) {
  const char *file = getenv("MDW_FRAME_LOG");
  if (!file) return;
  FILE *f = fopen(file, "a");
  if (!f) return;
  fprintf(f, "FRAME %d", frame);
  for (int i = 0; i < n; i++) {
    char q[8];
    int named = (int)(sizeof mdw_frame_names / sizeof *mdw_frame_names);
    const char *name = i < named ? mdw_frame_names[i] : (snprintf(q, sizeof q, "q%d", i - named + 1), q);
    fprintf(f, " %s=%.9g", name, v[i]);
  }
  fprintf(f, "\n");
  fclose(f);
}
// MDW_SHADER_RANDOMS: a line a frame (from the preset's first) — rand_frame (4), rand_preset
// (4), the 24 rotations (an HLSL float4x3 row by row, 12 each), then perhaps the composite's
// own rot_rand1…4; v takes 8 + 28 · 12. Gives how many rotations (24 or 28), 0: none
int mdw_randoms(int frame, float *v) {
  static std::vector<std::vector<float>> rows;
  static bool read = false;
  const char *file = getenv("MDW_SHADER_RANDOMS");
  if (!file) return 0;
  if (!read) {
    read = true;
    FILE *f = fopen(file, "r");
    if (f) {
      static char line[1 << 16];
      while (fgets(line, sizeof line, f)) {
        std::vector<float> r;
        char *p = line, *e;
        for (;;) { float x = strtof(p, &e); if (e == p) break; r.push_back(x); p = e; }
        rows.push_back(r);
      }
      fclose(f);
    }
  }
  if (frame < 0 || frame >= (int)rows.size()) return 0;
  size_t n = rows[frame].size();
  if (n != 8 + 24 * 12 && n != 8 + 28 * 12) return 0;
  memcpy(v, rows[frame].data(), n * sizeof(float));
  return (int)(n - 8) / 12;
}
void mdw_matrix(D3DMATRIX *m, const float *v) {
  for (int r = 0; r < 4; r++) for (int c = 0; c < 4; c++) m->m[r][c] = c < 3 ? v[r * 3 + c] : (r == 3);
}
// MDW_RAND_TEXTURES: "randNN <name>" a line (utils/milkviz-test.mjs writes it next to our
// shot): the picture of that random sampler; given with a dummy extension MilkDrop chops off
bool mdw_rand_texture(int slot, wchar_t *name) {
  const char *file = getenv("MDW_RAND_TEXTURES");
  if (!file || !*file) return false;
  FILE *f = fopen(file, "r");
  if (!f) return false;
  char s[64], n[512]; bool hit = false;
  char want[16]; snprintf(want, sizeof want, "rand%02d", slot);
  while (fscanf(f, "%63s %511s", s, n) == 2) if (!strcmp(s, want)) { hit = true; break; }
  fclose(f);
  if (!hit) return false;
  MultiByteToWideChar(CP_UTF8, 0, n, -1, name, 256);
  wcscat(name, L".x");
  return true;
}
