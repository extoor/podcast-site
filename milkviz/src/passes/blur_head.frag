#version 300 es
precision highp float;
uniform sampler2D src; uniform vec4 srctexsize; uniform vec2 dst; uniform int pm;
out vec4 color;
vec3 at(vec2 uv) { return texture(src, pm == 0 ? vec2(uv.x, 1.0 - uv.y) : uv).rgb; }
vec2 corner() {
  if (pm == 0) return vec2((gl_FragCoord.x - 0.5) / dst.x, (gl_FragCoord.y + 0.5) / dst.y);
  return gl_FragCoord.xy / dst;
}
