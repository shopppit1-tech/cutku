@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn luma(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  let c = textureLoad(src, vec2i(pos.xy), 0).rgb;
  return vec4f((16.0 + 219.0 * dot(c, vec3f(0.2126, 0.7152, 0.0722))) / 255.0, 0.0, 0.0, 1.0);
}
@fragment fn chroma(@builtin(position) pos: vec4f) -> @location(0) vec4f {
  // Kolom croma rata kiri: bobot 1-2-1 di sekitar piksel luma genap.
  let s = vec2f(textureDimensions(src));
  let p = floor(pos.xy) * 2.0;
  let c = (textureSampleLevel(src, samp, (p + vec2f(0.0, 1.0)) / s, 0.0).rgb + textureSampleLevel(src, samp, (p + vec2f(1.0, 1.0)) / s, 0.0).rgb) * 0.5;
  let y = dot(c, vec3f(0.2126, 0.7152, 0.0722));
  return vec4f((128.0 + 224.0 * vec2f((c.b - y) / 1.8556, (c.r - y) / 1.5748)) / 255.0, 0.0, 1.0);
}
