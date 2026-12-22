uniform vec4 w; uniform vec4 d; uniform vec3 sbw;
void main() {
  vec2 uv2 = corner() + srctexsize.zw * vec2(1.0, pm == 2 ? -1.0 : 1.0);
  vec2 s = vec2(srctexsize.z, 0.0);
  vec3 b = (at(uv2 + d.x * s) + at(uv2 - d.x * s)) * w.x
    + (at(uv2 + d.y * s) + at(uv2 - d.y * s)) * w.y
    + (at(uv2 + d.z * s) + at(uv2 - d.z * s)) * w.z
    + (at(uv2 + d.w * s) + at(uv2 - d.w * s)) * w.w;
  color = vec4(b * sbw.z * sbw.x + sbw.y, 1.0);
}
