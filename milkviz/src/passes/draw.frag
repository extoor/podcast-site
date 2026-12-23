#version 300 es
precision mediump float;
uniform sampler2D prev; uniform bool textured, texAlpha, smoothLine;
in vec4 vColor; in vec2 vUv; out vec4 color;
void main() {
  // projectM's smooth lines (the engine's SMOOTH): u across in pixels, v the reach
  if (smoothLine) { color = vec4(vColor.rgb, vColor.a * clamp(vUv.y - abs(vUv.x), 0.0, 1.0)); return; }
  // MilkDrop: the alpha the vertex's only; projectM: times the frame's (texAlpha)
  vec4 t = texture(prev, vUv);
  color = textured ? vec4(t.rgb * vColor.rgb, vColor.a * (texAlpha ? t.a : 1.0)) : vColor;
}
