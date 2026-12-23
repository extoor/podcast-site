#version 300 es
precision mediump float;
uniform sampler2D frame;
uniform float gamma, echoZoom, echoAlpha; uniform int echoOrient;
uniform bvec4 effects;
uniform vec3 shade[4];
in vec2 vUv; out vec4 color;
void main() {
  vec3 c = texture(frame, vUv).rgb;
  if (echoAlpha > 0.001) {
    vec2 e = (vUv - 0.5) / echoZoom;
    if (echoOrient % 2 == 1) e.x = -e.x;
    if (echoOrient >= 2) e.y = -e.y;
    c = mix(c, texture(frame, e + 0.5).rgb, echoAlpha);
  }
  vec3 top = mix(shade[0], shade[1], vUv.x), bottom = mix(shade[2], shade[3], vUv.x);
  c = clamp(c * mix(bottom, top, vUv.y) * gamma, 0.0, 1.0);
  if (effects.x) c = 1.0 - (1.0 - c) * (1.0 - c);
  if (effects.y) c = c * c;
  if (effects.z) c = 2.0 * c * (1.0 - c);
  if (effects.w) c = 1.0 - c;
  color = vec4(c, 1.0);
}
