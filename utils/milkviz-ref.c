// Reference frames for the MilkDrop visualizer (milkviz): renders a preset with
// libprojectM 4 — used as a tool, linked dynamically, none of its code is taken — on the same
// sound and the same frame times as utils/milkviz-test.mjs: frame n is drawn at n / 60 s,
// after the samples up to that moment. projectM measures time by the clock; the reference
// build needs a fixed step (PM_FRAME_STEP, see utils/milkviz-ref.sh, which builds it).
//
//   milkviz-ref <preset.milk> <sound.f32> <frames> <out prefix> [textures folder] [size]
//
// sound.f32 — raw 32-bit float stereo LRLR at 44.1 kHz (ffmpeg -f f32le -ac 2 -ar 44100).
// Writes <out prefix><n>.ppm for each frame n in $PM_SHOTS (comma-separated; by default only
// the last). A window-less OpenGL 3.3 context: EGL on Mesa's surfaceless platform, pbuffer.
#include <EGL/egl.h>
#include <EGL/eglext.h>
#define GL_GLEXT_PROTOTYPES
#include <GL/gl.h>
#include <GL/glext.h>
#include <projectM-4/projectM.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int fail(const char* what) {
  fprintf(stderr, "milkviz-ref: %s\n", what);
  return 1;
}

// a preset projectM could not load: it would go on drawing its own idle preset (and logo)
static int load_failed = 0;
static void on_failed(const char* file, const char* message, void* data) {
  (void)file;
  (void)data;
  fprintf(stderr, "milkviz-ref: projectM не загрузил пресет: %s\n", message);
  load_failed = 1;
}

static int wanted(const char* list, long n, long last) {
  if (!list) return n == last;
  for (const char* p = list; *p;) {
    char* end;
    long v = strtol(p, &end, 10);
    if (end == p) break;
    if (v == n) return 1;
    p = *end == ',' ? end + 1 : end;
  }
  return 0;
}

int main(int argc, char** argv) {
  if (argc < 5) return fail("использование: milkviz-ref <пресет> <звук.f32> <кадров> <префикс> [текстуры] [размер]");
  const char* preset = argv[1];
  long frames = strtol(argv[3], NULL, 10);
  const char* prefix = argv[4];
  const char* textures = argc > 5 ? argv[5] : NULL;
  int size = argc > 6 ? atoi(argv[6]) : 512;
  if (frames < 1 || size < 16 || size > 4096) return fail("неверное число кадров или размер");

  FILE* f = fopen(argv[2], "rb");
  if (!f) return fail("нет звукового файла");
  fseek(f, 0, SEEK_END);
  long bytes = ftell(f);
  fseek(f, 0, SEEK_SET);
  long total = bytes / 8; // stereo frames
  float* pcm = malloc((size_t)total * 8);
  if (!pcm || fread(pcm, 8, (size_t)total, f) != (size_t)total) return fail("звук не прочитан");
  fclose(f);

  PFNEGLGETPLATFORMDISPLAYEXTPROC platform =
      (PFNEGLGETPLATFORMDISPLAYEXTPROC)eglGetProcAddress("eglGetPlatformDisplayEXT");
  if (!platform) return fail("нет eglGetPlatformDisplayEXT");
  EGLDisplay dpy = platform(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
  if (!eglInitialize(dpy, NULL, NULL)) return fail("EGL не запустился");
  const EGLint cfg_attr[] = {EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_BIT,
                             EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
                             EGL_NONE};
  EGLConfig cfg;
  EGLint n;
  if (!eglChooseConfig(dpy, cfg_attr, &cfg, 1, &n) || n < 1) return fail("нет конфигурации EGL");
  const EGLint pb_attr[] = {EGL_WIDTH, size, EGL_HEIGHT, size, EGL_NONE};
  EGLSurface surf = eglCreatePbufferSurface(dpy, cfg, pb_attr);
  eglBindAPI(EGL_OPENGL_API);
  const EGLint ctx_attr[] = {EGL_CONTEXT_MAJOR_VERSION, 3, EGL_CONTEXT_MINOR_VERSION, 3,
                             EGL_CONTEXT_OPENGL_PROFILE_MASK, EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT, EGL_NONE};
  EGLContext ctx = eglCreateContext(dpy, cfg, EGL_NO_CONTEXT, ctx_attr);
  if (surf == EGL_NO_SURFACE || ctx == EGL_NO_CONTEXT || !eglMakeCurrent(dpy, surf, surf, ctx))
    return fail("нет контекста OpenGL 3.3");
  // projectM sizes its dots in the shader (gl_PointSize: thick waves 2 px, as MilkDrop's
  // D3DRS_POINTSIZE), which desktop GL ignores unless asked; GLES and WebGL always use it
  glEnable(GL_PROGRAM_POINT_SIZE);

  projectm_handle pm = projectm_create();
  if (!pm) return fail("projectM не создан");
  projectm_set_window_size(pm, (size_t)size, (size_t)size);
  projectm_set_mesh_size(pm, 48, 48);
  projectm_set_fps(pm, 60);
  projectm_set_preset_duration(pm, 1e9);
  projectm_set_hard_cut_enabled(pm, false);
  projectm_set_preset_locked(pm, true);
  if (textures) projectm_set_texture_search_paths(pm, &textures, 1);
  projectm_set_preset_switch_failed_event_callback(pm, on_failed, NULL);
  projectm_load_preset_file(pm, preset, false);
  if (load_failed) return 1;

  const char* shots = getenv("PM_SHOTS");
  unsigned char* px = malloc((size_t)size * size * 4);
  long fed = 0;
  for (long i = 0; i < frames; i++) {
    long end = (long)(i / 60.0 * 44100 + 0.5);
    if (end < 576) end = 576;
    if (end > total) end = total;
    long from = fed > end - 576 ? fed : end - 576;
    if (end > from) projectm_pcm_add_float(pm, pcm + from * 2, (unsigned)(end - from), PROJECTM_STEREO);
    fed = end;
    glViewport(0, 0, size, size);
    projectm_opengl_render_frame(pm);
    if (wanted(shots, i + 1, frames)) {
      glFinish();
      // what projectM shows: its output copy binds only the draw framebuffer (0), the read
      // one stays its own — the frame before an MD2 shader composite (MD1's composite is
      // drawn back into it, so there the two agree, the other way up)
      glBindFramebuffer(GL_READ_FRAMEBUFFER, 0);
      glReadPixels(0, 0, size, size, GL_RGBA, GL_UNSIGNED_BYTE, px);
      char name[4096];
      snprintf(name, sizeof name, "%s%ld.ppm", prefix, i + 1);
      FILE* o = fopen(name, "wb");
      if (!o) return fail("не записать кадр");
      fprintf(o, "P6\n%d %d\n255\n", size, size);
      // rows top-down: projectM's frame on the screen stands the other way up from
      // MilkDrop's (MilkDrop's main wave at wave_y = 1 is at the top — the note on 1.04 in
      // its plugin.cpp — and its shapes' y maps the same way; projectM puts both at the
      // bottom), and GL reads it from the bottom: so it is MilkDrop's way up
      for (int y = size - 1; y >= 0; y--)
        for (int x = 0; x < size; x++) fwrite(px + ((size_t)y * size + x) * 4, 1, 3, o);
      fclose(o);
    }
  }
  projectm_destroy(pm);
  eglTerminate(dpy);
  return 0;
}
