/* A Winamp for one visualization plugin (MilkDrop 2), for the reference stand: loads the
   plugin, hands it the sound frame by frame and lets it draw; no playback, no UI.
     mdhost.exe <plugin.dll> <sound.f32> <frames>
   sound.f32: interleaved stereo float32 at 44100 Hz; frame n hands over the 576 samples
   before n / fps s (MDW_FPS, 60 by default) as Winamp does: 8-bit, signed.
   The plugin's own hooks (stubs.cpp) take MDW_FPS, MDW_PRESET, MDW_SHOTS and MDW_OUT. */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#define USE_VIS_HDR_HWND
typedef struct winampVisModule {
  char *description; HWND hwndParent; HINSTANCE hDllInstance; int sRate, nCh, latencyMs, delayMs,
  spectrumNch, waveformNch; unsigned char spectrumData[2][576]; unsigned char waveformData[2][576];
  void (__cdecl *Config)(struct winampVisModule *); int (__cdecl *Init)(struct winampVisModule *);
  int (__cdecl *Render)(struct winampVisModule *); void (__cdecl *Quit)(struct winampVisModule *);
  void *userData;
} winampVisModule;
typedef struct { int version; char *description; winampVisModule *(__cdecl *getModule)(int); } winampVisHeader;
typedef winampVisHeader *(__cdecl *GetHeader)(HWND);

/* Winamp's random numbers for the plugin (IPC_GET_RANDFUNC): a fixed seed, the same run each time */
static unsigned int seed = 1;
static long rand_calls;
static int __cdecl host_rand(void) { rand_calls++; seed = seed * 1103515245u + 12345u; return (int)((seed >> 16) & 0x7fff); }

static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) {
  if (m == WM_USER) {                 /* WM_WA_IPC */
    switch (l) {
      case 3015: return (LRESULT)host_rand;   /* IPC_GET_RANDFUNC */
      case 3025: return 1;                    /* IPC_GET_API_SERVICE: none */
      case 104: return 1;                     /* IPC_ISPLAYING: playing */
      default: return 0;                      /* IPC_GETVERSION 0: no embedding, a plain window */
    }
  }
  return DefWindowProcA(h, m, w, l);
}

int main(int argc, char **argv) {
  if (argc < 4) { fprintf(stderr, "usage: mdhost <plugin.dll> <sound.f32> <frames>\n"); return 2; }
  const char *e = getenv("MDW_FPS");
  double fps = e ? atof(e) : 60.0;
  int frames = atoi(argv[3]);
  FILE *f = fopen(argv[2], "rb");
  if (!f) { fprintf(stderr, "no sound %s\n", argv[2]); return 2; }
  fseek(f, 0, SEEK_END); long bytes = ftell(f); fseek(f, 0, SEEK_SET);
  float *pcm = (float *)malloc(bytes); fread(pcm, 1, bytes, f); fclose(f);
  long n = bytes / 8;                  /* stereo frames */

  WNDCLASSA wc = {0}; wc.lpfnWndProc = proc; wc.hInstance = GetModuleHandleA(NULL); wc.lpszClassName = "Winamp v1.x";
  RegisterClassA(&wc);
  HWND wa = CreateWindowA("Winamp v1.x", "Winamp", 0, 0, 0, 0, 0, NULL, NULL, wc.hInstance, NULL);

  HMODULE dll = LoadLibraryA(argv[1]);
  if (!dll) { fprintf(stderr, "LoadLibrary %s: %lu\n", argv[1], GetLastError()); return 1; }
  GetHeader get = (GetHeader)GetProcAddress(dll, "winampVisGetHeader");
  winampVisHeader *hdr = get(wa);
  winampVisModule *mod = hdr->getModule(0);
  mod->hwndParent = wa; mod->hDllInstance = dll; mod->sRate = 44100; mod->nCh = 2;
  if (mod->Init(mod)) { fprintf(stderr, "Init failed\n"); return 1; }

  for (int k = 0; k < frames; k++) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) { TranslateMessage(&msg); DispatchMessageA(&msg); }
    long end = (long)(k / fps * 44100 + 0.5);
    if (end < 576) end = 576;
    if (end > n) end = n;
    for (int i = 0; i < 576; i++) {
      long j = end - 576 + i;
      for (int c = 0; c < 2; c++) {
        float s = j >= 0 ? pcm[j * 2 + c] : 0;
        int v = (int)(s * 32767.0f) >> 8;      /* Winamp: the 16-bit sample's high byte */
        if (v > 127) v = 127; if (v < -128) v = -128;
        mod->waveformData[c][i] = (unsigned char)(signed char)v;
      }
    }
    if (mod->Render(mod)) break;
  }
  fprintf(stderr, "[mdhost] warand calls: %ld\n", rand_calls);
  mod->Quit(mod);
  return 0;
}
