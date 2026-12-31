// Pengganti efek.wgsl untuk klip yang tidak memakai pustaka efek lanjutan: jauh lebih cepat disiapkan GPU.
var<private> dq: vec2f;
fn paint2(k: i32, a: f32, q: vec2f, foot: vec2f) -> vec4f { return pick(q); }
fn distort2(k: i32, a: f32, t: f32, q: vec2f) -> vec2f { return q; }
fn stylize2(k: i32, a: f32, t: f32, c: vec3f, al: f32, q: vec2f, foot: vec2f) -> vec4f { return vec4f(c, al); }
fn wipe2(n: i32, w: vec2f, asp: vec2f, k: f32) -> f32 { return 1.0; }
