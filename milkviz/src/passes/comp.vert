#version 300 es
in vec2 pos;
uniform vec4 squeeze;
out vec2 vUv;
void main() { vUv = (pos * 0.5 + 0.5) * squeeze.xy + squeeze.zw; gl_Position = vec4(pos, 0.0, 1.0); }
