#version 300 es
in vec2 pos; in vec2 uv; in float alpha;
out vec2 vUv; out float vA;
void main() { vUv = uv; vA = alpha; gl_Position = vec4(pos, 0.0, 1.0); }
