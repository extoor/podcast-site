#version 300 es
in vec2 pos; in vec2 uv; in float alpha;
uniform vec2 u_aspect; uniform float u_seam;
out vec4 v_diffuse; out vec4 v_uv; out vec2 v_rad_ang;
void main() {
  vec2 p = pos * u_aspect;
  float ang = pos == vec2(0.0) ? 0.0 : atan(p.y, p.x);
  // the left half of the middle row: -pi for the bottom half, pi for the top
  if (pos.y == 0.0 && pos.x < 0.0) ang = u_seam;
  // its alpha: the new preset's share in a soft change (MilkDrop: _vDiffuse.w)
  v_diffuse = vec4(1.0, 1.0, 1.0, alpha);
  v_uv = vec4(uv.x, 1.0 - uv.y, pos.x * 0.5 + 0.5, 0.5 - pos.y * 0.5);
  v_rad_ang = vec2(length(p), ang);
  gl_Position = vec4(pos, 0.0, 1.0);
}
