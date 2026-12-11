#!/usr/bin/env python3
"""Writes the "spectrum cubes" presets of the Quasar set next to this file: a 3D spectrum
analyzer of cubes for milkviz (and MilkDrop). By extoor and Claude, 2026; MIT, as milkviz.

A field of 12 bands by 11 rows of cubes, up to 5 high. An invisible custom wave in
spectrum mode keeps the spectrum in gmegabuf (the waves run after the frame code: it reads
the last frame's); the frame code makes the bands of it (log spaced, levelled: the spectrum
rises x1.134 a 16th of the range, as measured on music; heights in dB to the peak, up fast
and down slowly); the rows slide forward all the time, a row every 0.15 s, a little lower
(x0.93 a row): the field is the last 1.6 s of the music, the back row live (MilkDrop 1: it
rises from under the field and the front one falls off its edge; 2: from and into the
floor); a cell never goes below one cube.
"... cubes" is MilkDrop 1 only: a cube is six equilateral triangles of a custom shape (three
faces of two each), so the view can't turn round the field: it sways, drifts and breathes.
"... cubes glow" draws it with MilkDrop 2 shaders: a custom shape keeps the heights in a
small block of pixels in the frame's corner (red = height/8, a cell 1/128 of the width),
the warp shader reads them and traces a ray through the field for each pixel, with the
camera turning left and right round it (orthographic, lit from a fixed light, seams between
cubes), and leaves a glowing smoke over the peaks; the composite shader adds a glow on the
bass, stars, scan lines and a vignette, and hides the block.

  python3 milkviz/presets/quasar/cubes.py
"""
import os

A, B, K, PER = 12, 11, 5, 1020   # bands, rows, cubes up, triangles a shape (MilkDrop 1: 4 shapes, so A*B*K*6 <= 4*PER)
assert A*B*K*6 <= 4*PER


def lines(prefix, code):
    out=[]; n=1
    for l in code.strip("\n").split("\n"):
        out.append(f"{prefix}{n}={l.strip()}"); n+=1
    return out
head = """[preset00]
fRating=5.000
fGammaAdj=1.000
fDecay=0.000
fVideoEchoZoom=1.000
fVideoEchoAlpha=0.000
nVideoEchoOrientation=0
nWaveMode=0
bAdditiveWaves=0
bWaveDots=0
bWaveThick=0
bModWaveAlphaByVolume=0
bMaximizeWaveColor=0
bTexWrap=0
bDarkenCenter=0
bRedBlueStereo=0
bBrighten=0
bDarken=0
bSolarize=0
bInvert=0
fWaveAlpha=0.000
fWaveScale=1.000
fWaveSmoothing=0.000
fWaveParam=0.000
fModWaveAlphaStart=0.750
fModWaveAlphaEnd=0.950
fWarpAnimSpeed=1.000
fWarpScale=1.000
fZoomExponent=1.000
fShader=0.000
zoom=1.000
rot=0.000
cx=0.500
cy=0.500
dx=0.000
dy=0.000
warp=0.000
sx=1.000
sy=1.000
wave_r=0.000
wave_g=0.000
wave_b=0.000
wave_x=0.500
wave_y=0.500
ob_size=0.000
ob_r=0.000
ob_g=0.000
ob_b=0.000
ob_a=0.000
ib_size=0.000
ib_r=0.000
ib_g=0.000
ib_b=0.000
ib_a=0.000
nMotionVectorsX=12.000
nMotionVectorsY=9.000
mv_dx=0.000
mv_dy=0.000
mv_l=0.000
mv_r=1.000
mv_g=1.000
mv_b=1.000
mv_a=0.000""".split("\n")

wave = [f"wavecode_0_enabled=1", "wavecode_0_samples=512", "wavecode_0_sep=0", "wavecode_0_bSpectrum=1",
        "wavecode_0_bUseDots=1", "wavecode_0_bDrawThick=0", "wavecode_0_bAdditive=0",
        "wavecode_0_scaling=1.00000", "wavecode_0_smoothing=0.00000",
        "wavecode_0_r=1.000", "wavecode_0_g=1.000", "wavecode_0_b=1.000", "wavecode_0_a=0.000"]
# the spectrum, kept for the frame code (it runs before the waves: one frame late)
wave += lines("wave_0_per_point", """
gmegabuf(1000 + floor(sample*511 + .5)) = value1;
a = 0;
""")
for w in range(1, 4):
    wave += [f"wavecode_{w}_enabled=0"]


def shape(n, on, sides, inst, code):
    out = [f"shapecode_{n}_enabled={on}", f"shapecode_{n}_sides={sides}", f"shapecode_{n}_additive=0",
           f"shapecode_{n}_thickOutline=0", f"shapecode_{n}_textured=0", f"shapecode_{n}_num_inst={inst}",
           f"shapecode_{n}_x=0.500", f"shapecode_{n}_y=0.500", f"shapecode_{n}_rad=0.100", f"shapecode_{n}_ang=0.000",
           f"shapecode_{n}_tex_ang=0.000", f"shapecode_{n}_tex_zoom=1.000",
           f"shapecode_{n}_r=1.000", f"shapecode_{n}_g=1.000", f"shapecode_{n}_b=1.000", f"shapecode_{n}_a=1.000",
           f"shapecode_{n}_r2=1.000", f"shapecode_{n}_g2=1.000", f"shapecode_{n}_b2=1.000", f"shapecode_{n}_a2=1.000",
           f"shapecode_{n}_border_r=0.000", f"shapecode_{n}_border_g=0.000", f"shapecode_{n}_border_b=0.000",
           f"shapecode_{n}_border_a=0.000"]
    return out + (lines(f"shape_{n}_per_frame", code) if on else [])


# MilkDrop 1: the cubes of triangles, four shapes
cube = f"""
k = {PER}*SHAPE + instance;
cube = floor(k/6);  tri = k - cube*6;
ck = cube % {K};  col = floor(cube/{K});
ca = col % {A};  cb = floor(col/{A});
h = max(1, gmegabuf(2000 + cb*{A} + ca));
show = (cb < {B}) * (ck < h + .999);
lv = min(ck, h - 1);
// the cube's place, in units of the frame's shorter side, then turned by q9, scaled by q10
s = min(.055, .043*q6)*q10;
cbs = cb + q13;
gx = (ca - cbs - {(A-B)/2})*.866*s;
// the new back row rises from under the field, the front one falls off its edge
rise = min(1, q13*3);
drop = if(equal(cb, 0), -(1 - rise)*h, 0) + if(equal(cb, {B-1}), -q13*q13*3, 0);
gy = -(ca + cbs - {(A+B-2)/2})*.5*s + (lv + drop - 1.6)*s;
px = gx*cos(q9) - gy*sin(q9) + q7;
py = gx*sin(q9) + gy*cos(q9) + q8;
t2 = tri*1.0472 + 1.5708 - q9;
z2 = s*.5774;
// a face is two triangles; both shrink toward the face's centre: dark seams between faces
fc = (floor(tri/2)*2 + .5)*1.0472 + 1.5708 - q9;
ox = .5*s*sin(fc);  oy = .5*s*cos(fc);
x = .5 + (px + ox + .9*(z2*sin(t2) - ox))/q6;
y = .5 + (py + oy + .9*(z2*cos(t2) - oy))/q5;
rad = 1.85*z2;  ang = .7854 + t2;
face = floor(tri/2);
shade = (face == 2)*1 + (face == 1)*.7 + (face == 0)*.46;
age = 1 - .3*cbs/{B-1};
// the falling front row goes out at the end of its fall
show *= if(equal(cb, {B-1}), 1 - max(0, q13 - .7)/.3, 1);
lift = .75 + .25*min(1, h/{K});
hue = 6.2832*ca/{A} + .4*sin(.05*time);
r = (.55 + .45*sin(hue))*shade*age*lift;
g = (.55 + .45*sin(hue + 2.094))*shade*age*lift;
b = (.55 + .45*sin(hue + 4.189))*shade*age*lift;
r2 = r;  g2 = g;  b2 = b;
a = show;  a2 = show;  border_a = 0;
"""
md1_shapes = sum((shape(n, 1, 3, PER, cube.replace("SHAPE", str(n))) for n in range(4)), [])

# MilkDrop 2: the heights as a block of squares in the bottom left corner, for the shaders
data = f"""
ca = instance % {A};  cb = floor(instance/{A});
du = 1/128;  dv = du*q6/q5;
x = (ca + .5)*du;  y = (cb + .5)*dv;
rad = 1.5*dv;  ang = .7854;
r = max(1, gmegabuf(2000 + cb*{A} + ca))/8;  g = 0;  b = 0;
r2 = r;  g2 = 0;  b2 = 0;  a = 1;  a2 = 1;  border_a = 0;
"""
md2_shapes = shape(0, 1, 4, A*B, data) + sum((shape(n, 0, 3, 1, "") for n in range(1, 4)), [])

frame = lines("per_frame_init_", """
// extoor + Claude, 2026 (MIT): a 3D spectrum of cubes; made by milkviz/presets/quasar/cubes.py
n = 0;  loop(3000, gmegabuf(n) = 0; n += 1);
gain = .001;  shifted = 0;  kick = 0;
""")
frame += lines("per_frame_", f"""
decay = 0;  q6 = aspecty;  q5 = aspectx;
// the motion: a sway (MilkDrop 1: in the frame's plane; 2: the camera turns round the
// field, q11, and tilts, q12), drifting, breathing, a kick on the bass
kick = max(kick*.9, min(.08, .05*max(0, bass - 1.15)));
q9 = .17*sin(.11*time) + .05*sin(.29*time + 1);
q10 = 1 + .045*sin(.19*time) + kick;
q7 = .03*sin(.13*time + 2);  q8 = .02*sin(.21*time) - .02 + .3*kick;
q11 = .7854 + .55*sin(.083*time) + .15*sin(.21*time + 2);
q12 = .58 + .1*sin(.13*time + 1);
// {A} bands of the spectrum, log spaced (7.4 octaves from bin 1), the loudest bin of each,
// levelled (the spectrum rises with frequency: x1.134 a 16th of the range, as measured on
// music); the height: 25 dB to the peak
peak = 0;  i = 0;
loop({A}, lo = floor(i*{19.2/A:.4f} + pow(2, i*7.4/{A}) + .5);  hi = floor((i + 1)*{19.2/A:.4f} + pow(2, (i + 1)*7.4/{A}) + .5);  m = 0;  j = lo;  loop(hi - lo, m = max(m, gmegabuf(1000 + j));  j += 1);  m /= pow({1.134**(16/A):.4f}, i);  gmegabuf(2200 + i) = m;  peak = max(peak, m);  i += 1);
gain = max(max(peak, .0001), gain*.998);
// up fast, down slowly: the cubes bounce
i = 0;
loop({A}, v = {K}*max(0, 1 + log(max(gmegabuf(2200 + i), .000001)/gain)/2.8);  cur = gmegabuf(2100 + i);  cur = if(above(v, cur), cur + (v - cur)*.45, max(0, cur - 7/max(fps, 10)));  gmegabuf(2100 + i) = cur;  i += 1);
// the rows slide forward all the time (q13: 0..1 of a row), a little lower; every 0.15 s they
// move a cell on and the field slides back a row: the same picture; the back row is live
shift = above(time - shifted, .15);  shifted = if(shift, time, shifted);
q13 = min(1, (time - shifted)/.15);
sink = pow(.93, 1/(max(fps, 10)*.15));
i = {A*B-1};
loop({A*(B-1)}, gmegabuf(2000 + i) = if(shift, gmegabuf(2000 + i - {A}), gmegabuf(2000 + i))*sink;  i -= 1);
i = 0;
loop({A}, gmegabuf(2000 + i) = gmegabuf(2100 + i);  i += 1);
""")

warp = f"""shader_body {{
  float du = 1.0/128;
  float dv = du*texsize.x*texsize.w;
  // the camera: orthographic, turned round the field by q11, tilted down by q12
  float3 F = float3(sin(q11)*cos(q12), -sin(q12), cos(q11)*cos(q12));
  float3 R = float3(cos(q11), 0, -sin(q11));
  float3 U = float3(sin(q11)*sin(q12), cos(q12), cos(q11)*sin(q12));
  float S = 15/q10*max(1, 1.25*texsize.y*texsize.z);
  float2 sc = float2((uv_orig.x - .5)*texsize.x*texsize.w - q7, .5 - uv_orig.y - q8)*S;
  float3 P = float3(0, .6, 0) + R*sc.x + U*sc.y - F*40;
  // the field: x 0..{A} (bands), z 0..{B} (rows; the back one, b 0, at z {B}), y up
  float3 lo = float3(-{A/2}, 0, -{B/2} - q13);
  float3 hi = float3({A/2}, {K+0.5}, {B/2} - q13);
  float3 iv = 1/(F + (abs(F) < 1e-5)*1e-5);
  float3 ta = (lo - P)*iv;
  float3 tb = (hi - P)*iv;
  float3 tn = min(ta, tb);
  float3 tx = max(ta, tb);
  float t0 = max(max(tn.x, tn.y), tn.z);
  float t1 = min(min(tx.x, tx.y), tx.z);
  float3 col = 0;
  float hit = 0;
  if (t0 < t1) {{
    float3 N = (tn.x >= t0) ? float3(-sign(F.x), 0, 0) : ((tn.z >= t0) ? float3(0, 0, -sign(F.z)) : float3(0, 1, 0));
    float3 p = P + F*(t0 + 1e-4);
    float ix = clamp(floor(p.x - lo.x), 0, {A-1});
    float iz = clamp(floor(p.z - lo.z), 0, {B-1});
    float sx = sign(F.x);
    float sz = sign(F.z);
    float nx = (ix + lo.x + (sx > 0) - P.x)*iv.x;
    float nz = (iz + lo.z + (sz > 0) - P.z)*iv.z;
    float t = t0;
    float h = 0;
    float bot = 0;   // the columns stand on the floor
    for (int n = 0; n < {A+B+2}; n++) {{
      // tex2Dlod: a loop that breaks is dynamic flow, no derivatives in it (ps_3_0)
      h = tex2Dlod(sampler_pc_main, float4((ix + .5)*du, 1 - ({B-1} - iz + .5)*dv, 0, 0)).x*8;
      // the new back row grows from the floor, the front one sinks into it
      float top = h*((iz > {B-1.5}) ? saturate(q13*3) : ((iz < .5) ? 1 - q13 : 1));
      float te = min(min(nx, nz), t1);
      float yi = P.y + F.y*t;
      if (yi <= top && yi >= bot) {{ hit = 1; break; }}
      if (yi > top && P.y + F.y*te <= top) {{ t = (top - P.y)/F.y; N = float3(0, 1, 0); hit = 1; break; }}
      if (te >= t1) break;
      if (nx < nz) {{ ix += sx; t = nx; nx += abs(iv.x); N = float3(-sx, 0, 0); }}
      else {{ iz += sz; t = nz; nz += abs(iv.z); N = float3(0, 0, -sz); }}
      if (ix < 0 || ix > {A-1} || iz < 0 || iz > {B-1}) break;
    }}
    if (hit > 0) {{
      float3 q = P + F*t;
      float b = {B-1} - iz + q13;
      float hue = 6.2832*ix/{A} + .4*sin(.05*time);
      float3 base = .55 + .45*sin(hue + float3(0, 2.094, 4.189));
      float light = .38 + .62*saturate(dot(N, normalize(float3(.45, 1, -.3))));
      // the seams between cubes: at whole heights and cell edges
      float3 f = frac(q - float3(lo.x, bot, lo.z));
      float3 e = min(f, 1 - f);
      float2 g2 = (N.y > .5) ? e.xz : ((abs(N.x) > .5) ? float2(e.z, e.y) : float2(e.x, e.y));
      float seam = .62 + .38*smoothstep(.02, .07, min(g2.x, g2.y));
      col = base*light*seam*(1 - .3*b/{B-1})*(.75 + .25*saturate(h/{K}));
    }}
  }}
  // elsewhere the last frame rises a little and waves: a glowing smoke over the cubes
  // (nothing from past the edges, nor from the block of heights)
  float2 uv2 = uv_orig + float2(.0025*sin(uv_orig.y*31 + time*2.3) + .0015*sin(uv_orig.y*13 - time*1.1), .0035);
  float inside = step(0, uv2.x)*step(uv2.x, 1)*step(uv2.y, 1)*(1 - step(uv2.x, {A+3}*du)*step(1 - {B+3}*dv, uv2.y));
  float3 smoke = (lerp(tex2D(sampler_main, uv2).xyz, GetBlur1(uv2), .3)*float3(.90, .91, .95) - .006)*inside;
  ret = (hit > 0) ? col : smoke;
}}"""

comp = f"""shader_body {{
  float du = 1.0/128;
  float dv = du*texsize.x*texsize.w;
  // the block of heights in the corner: not shown, nor its glow
  float2 d = float2(uv.x/({A+8}*du), (1 - uv.y)/({B+8}*dv));
  float keep = saturate(max(d.x, d.y)*4 - 3);
  float3 c = tex2D(sampler_main, uv).xyz*step(1, max(uv.x/({A+2}*du), (1 - uv.y)/({B+2}*dv)));
  float3 glow = (GetBlur1(uv)*.6 + GetBlur2(uv)*1.0)*keep;
  ret = c + glow*(.16 + .22*saturate(bass_att - .8));
  // stars behind, twinkling
  float2 st = uv*texsize.xy*texsize_noise_lq.zw*.5;
  float n = tex2D(sampler_noise_lq, st).x;
  float tw = .5 + .5*sin(time*3 + n*40);
  ret += pow(n, 40)*tw*.9*(1 - saturate(length(c)*3));
  // scan lines and a vignette
  ret *= .9 + .1*sin(uv.y*texsize.y*1.5708);
  ret *= 1 - .55*pow(rad, 2.2);
}}"""
shaders = lines("warp_", "\n".join("`" + l for l in warp.split("\n")))
shaders += lines("comp_", "\n".join("`" + l for l in comp.split("\n")))

here = os.path.dirname(os.path.abspath(__file__))
for name, top, rest in (("extoor + Claude - spectrum cubes.milk", ["PSVERSION=0", "PSVERSION_WARP=0", "PSVERSION_COMP=0"], md1_shapes),
                        ("extoor + Claude - spectrum cubes glow.milk",
                         ["PSVERSION=4", "PSVERSION_WARP=4", "PSVERSION_COMP=4"], md2_shapes + shaders)):
    text = ["MILKDROP_PRESET_VERSION=201"] + top + head + wave + frame + rest
    with open(os.path.join(here, name), "w", newline="") as f:
        f.write("\r\n".join(text) + "\r\n")
