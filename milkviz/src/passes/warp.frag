#version 300 es
precision highp float;
uniform sampler2D prev; uniform float decay; uniform bool keepAlpha;
in vec2 vUv; in float vA; out vec4 color;
void main() {
  vec2 t = abs(vUv.x) > 1.0e20 ? vec2(1.0, 0.0) : vUv;
  vec4 c = texture(prev, t);
  // projectM's warp: (decay, decay, decay, 1) times the frame, so its alpha stays
  color = vec4(c.rgb * decay, keepAlpha ? vA * c.a : vA);
}
