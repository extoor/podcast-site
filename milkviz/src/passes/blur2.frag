uniform vec4 c5; uniform vec4 c6;
void main() {
  vec2 uv = corner();
  vec2 uv2 = uv + srctexsize.zw * vec2(pm == 0 ? 1.0 : 0.0, 0.0);
  vec2 s = vec2(0.0, srctexsize.w);
  vec3 b = (at(uv2 + c5.z * s) + at(uv2 - c5.z * s)) * c5.x
    + (at(uv2 + c5.w * s) + at(uv2 - c5.w * s)) * c5.y;
  b *= c6.x;
  // darker at the edges (the first vertical pass only)
  float t = sqrt(min(min(uv.x, uv.y), 1.0 - max(uv.x, uv.y)));
  color = vec4(b * (c6.y + c6.z * clamp(t * c6.w, 0.0, 1.0)), 1.0);
}
