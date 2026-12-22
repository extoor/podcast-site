#version 300 es
in vec2 pos; in vec2 uv; in vec2 ra; in float alpha;
uniform vec3 u_shade[4];
out vec4 v_diffuse; out vec2 v_uv; out vec2 v_rad_ang;
void main() {
  float x = pos.x * 0.5 + 0.5, y = pos.y * 0.5 + 0.5;
  v_diffuse = vec4(u_shade[0] * x * y + u_shade[1] * (1.0 - x) * y
    + u_shade[2] * x * (1.0 - y) + u_shade[3] * (1.0 - x) * (1.0 - y), alpha);
  v_uv = uv; v_rad_ang = ra;
  gl_Position = vec4(pos, 0.0, 1.0);
}
