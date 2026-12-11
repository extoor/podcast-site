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
