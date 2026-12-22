#version 300 es
in vec2 pos; in vec4 rgba; in vec2 uv;
uniform float pointSize;
out vec4 vColor; out vec2 vUv;
void main() { vColor = rgba; vUv = uv; gl_PointSize = pointSize; gl_Position = vec4(pos, 0.0, 1.0); }
