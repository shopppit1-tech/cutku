// Pustaka efek lanjutan (nomor 27 ke atas) dan bentuk usapan transisi. Digabung di belakang shader.wgsl.

/// Titik di klip setelah digeser efek; dipakai efek yang membaca gambar atau siluet orang.
var<private> dq: vec2f;

fn vnoise(p: vec2f) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let w = f * f * (3.0 - 2.0 * f);
  return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), w.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), w.x), w.y);
}
/// Derau berawan, kira-kira 0,1 sampai 0,85.
fn fbm(p0: vec2f) -> f32 {
  var p = p0;
  var s = 0.0;
  var a = 0.5;
  for (var i = 0; i < 4; i++) {
    s += a * vnoise(p);
    p = rot(p, 0.6) * 2.03 + vec2f(17.1, 9.2);
    a *= 0.5;
  }
  return s;
}
fn light(c: vec3f, l: vec3f) -> vec3f { return 1.0 - (1.0 - c) * (1.0 - clamp(l, vec3f(0.0), vec3f(1.0))); }
fn boxd(p: vec2f, b: vec2f) -> f32 {
  let e = abs(p) - b;
  return length(max(e, vec2f(0.0))) + min(max(e.x, e.y), 0.0);
}
/// Pecahan acak: nomor pecahan dan jarak ke tepinya.
fn shard(p: vec2f) -> vec3f {
  let b = floor(p);
  var d1 = 9.0;
  var d2 = 9.0;
  var id = vec2f(0.0);
  for (var j = -1; j <= 1; j++) {
    for (var i = -1; i <= 1; i++) {
      let o = b + vec2f(f32(i), f32(j));
      let c = o + vec2f(hash(o + 3.0), hash(o + 71.0));
      let d = distance(p, c);
      if (d < d1) { d2 = d1; d1 = d; id = o; } else if (d < d2) { d2 = d; }
    }
  }
  return vec3f(id, d2 - d1);
}
fn mt(q: vec2f) -> f32 { return smoothstep(0.15, 0.85, textureSampleLevel(matte, samp, place(q), 0.0).r); }
/// Bagian siluet terbesar dalam jarak r.
fn halo(q: vec2f, r: f32) -> f32 {
  var m = 0.0;
  for (var i = 0; i < 20; i++) {
    let a = f32(i) * TAU / 20.0;
    m = max(m, mt(q + vec2f(cos(a), sin(a)) * r / size()));
  }
  return m;
}
/// Siluet yang diburamkan.
fn aura(q: vec2f, r: f32) -> f32 {
  var m = 0.0;
  for (var i = 0; i < 32; i++) {
    let d = sqrt((f32(i) + 0.5) / 32.0);
    let a = f32(i) * 2.3999632;
    m += mt(q + vec2f(cos(a), sin(a)) * d * r / size());
  }
  return m / 32.0;
}
/// Kekuatan tepi gambar 0..1.
fn edges(q: vec2f, w: f32) -> f32 {
  let e = vec2f(w) / size();
  let gx = luma(pick(q + vec2f(e.x, 0.0)).rgb) - luma(pick(q - vec2f(e.x, 0.0)).rgb);
  let gy = luma(pick(q + vec2f(0.0, e.y)).rgb) - luma(pick(q - vec2f(0.0, e.y)).rgb);
  return clamp(length(vec2f(gx, gy)) * 4.0, 0.0, 1.0);
}
/// Penyederhana sapuan kuas (Kuwahara): kuadran dengan warna paling rata yang dipakai.
fn paint(q: vec2f, r: f32) -> vec4f {
  let k = r / size() / 3.0;
  var best = vec4f(0.0);
  var low = 1e9;
  for (var n = 0; n < 4; n++) {
    let s = vec2f(f32(n & 1) * 2.0 - 1.0, f32(n >> 1) * 2.0 - 1.0);
    var m = vec4f(0.0);
    var v = vec3f(0.0);
    for (var j = 0; j < 4; j++) {
      for (var i = 0; i < 4; i++) {
        let c = pick(q + vec2f(f32(i), f32(j)) * s * k);
        m += c;
        v += c.rgb * c.rgb;
      }
    }
    m /= 16.0;
    let d = v / 16.0 - m.rgb * m.rgb;
    let t = d.r + d.g + d.b;
    if (t < low) { low = t; best = m; }
  }
  return best;
}

/// Sapuan kuas untuk lukisan minyak dan cat air.
fn paint2(k: i32, a: f32, q0: vec2f, foot: vec2f) -> vec4f {
  var q = q0;
  var r = 0.006 + 0.022 * a;
  if (k == 102) {
    q += (vec2f(fbm(q * 14.0), fbm(q * 14.0 + 40.0)) - 0.47) * 0.02 * a;
    r = 0.01 + 0.022 * a;
  }
  return paint(q, r);
}

/// Efek yang menggeser gambar.
fn distort2(k: i32, a: f32, t: f32, q0: vec2f) -> vec2f {
  var q = q0;
  let sz = size();
  let g = q * sz;
  let v = (q - 0.5) * sz;
  let l = length(v);
  switch (k) {
    case 36: { q += (vec2f(hash(vec2f(floor(t * 14.0), 1.0)), hash(vec2f(floor(t * 14.0), 2.0))) - 0.5) * 0.012 * a; }
    case 39: { let c = q - 0.5; q = 0.5 + c * (1.0 + dot(c, c) * a * 0.55); }
    case 41: { q = vec2f(0.5, 0.0) + rot((q - vec2f(0.5, 0.0)) * sz, sin(t * 2.6) * a * 0.22) * (1.0 - 0.14 * a) / sz; }
    case 42: { q = (q - 0.5) * (1.0 - 0.1 * a) + 0.5; q.y += (abs(sin(t * 4.2)) - 0.5) * a * 0.16; }
    case 43: { q = 0.5 + rot(v, sin(t * 3.4) * a * 0.2) * (1.0 - 0.18 * a) / sz; }
    case 44: {
      let p = fract(t * 1.1);
      let b = 0.26 * exp(-pow((p - 0.12) / 0.06, 2.0)) + 0.16 * exp(-pow((p - 0.34) / 0.06, 2.0));
      q = (q - 0.5) / (1.0 + a * b + 0.03 * a) + 0.5;
    }
    case 45: { q = (q - 0.5) / (1.0 + a * 0.7 * (1.0 - exp(-t * 0.3))) + 0.5; }
    case 46: { q = 0.5 + rot(v, t * a * 0.5) * (1.0 - 0.25 * a) / sz; }
    case 47: {
      let d = vec2f(vnoise(vec2f(t * 1.3, 1.0)), vnoise(vec2f(t * 1.1, 7.0))) - 0.5;
      q = 0.5 + rot(v, (vnoise(vec2f(t * 0.9, 13.0)) - 0.5) * a * 0.09) * (1.0 - 0.09 * a) / sz + d * a * 0.08;
    }
    case 49: { q = 0.5 + rot(v, a * 4.5 * (0.85 + 0.15 * sin(t * 1.5)) * pow(smoothstep(0.62, 0.0, l), 1.5)) / sz; }
    case 50: { q += v / max(l, 0.001) / sz * sin(l * 48.0 - t * 8.0) * a * 0.02 * smoothstep(0.0, 0.08, l); }
    case 51: { let r = min(l / 0.48, 1.0); q = 0.5 + v * mix(1.0, 0.3 + 0.7 * r * r, a) / sz; }
    case 52: { let r = max(1.0 - l / 0.6, 0.0); q = 0.5 + v * (1.0 + a * 1.6 * r * r) / sz; }
    case 53: { let c = floor(g * 330.0); q += (vec2f(hash(c), hash(c + 91.0)) - 0.5) * a * 0.045 / sz; }
    case 54: { let s = shard(g * 5.0 + 40.0); q += (vec2f(hash(s.xy + 5.0), hash(s.xy + 17.0)) - 0.5) * a * 0.16 / sz; }
    case 55: { let w = g * vec2f(8.0, 6.0) + vec2f(0.0, t * 1.8); q += (vec2f(fbm(w), fbm(w + 31.0)) - 0.47) * a * 0.06 / sz; }
    case 56: { let c = 0.11; q -= (fract(g / c) - 0.5) * c * a * 1.5 / sz; }
    case 57: { q += vec2f(sin(g.y * 16.0 + t * 2.0) + 0.6 * sin(g.y * 31.0 - t * 2.7), cos(g.x * 14.0 + t * 1.7)) * a * 0.009 / sz; }
    case 58: {
      let r = max(abs(q.x - 0.5), abs(q.y - 0.5)) * 2.0;
      let s = fract(log2(max(r, 0.0001)) * (0.5 + a) - t * 0.4);
      q = 0.5 + (q - 0.5) / max(r, 0.0001) * exp2(s - 1.0);
    }
    case 59: {
      let an = abs(fract(atan2(v.y, v.x) / TAU + 0.75 + t * 0.02) * 2.0 - 1.0);
      q = vec2f(an, clamp(1.0 - pow(l * (1.9 - 0.7 * a), 0.8), 0.0, 1.0));
    }
    case 60: { if (sz.x >= sz.y) { q.x = fract(q.x * 2.0) * 0.5 + 0.25; } else { q.y = fract(q.y * 2.0) * 0.5 + 0.25; } }
    case 61: { if (sz.x >= sz.y) { q.x = (fract(q.x * 3.0) + 1.0) / 3.0; } else { q.y = (fract(q.y * 3.0) + 1.0) / 3.0; } }
    case 62, 64: { q = fract(q * 2.0); }
    case 63: { q = fract(q * 3.0); }
    case 65: {
      let y = 0.6;
      if (q.y > y) {
        let d = q.y - y;
        q.y = y - d * 1.35;
        q.x += sin(d * 160.0 - t * 5.0) * 0.012 * a * smoothstep(0.0, 0.1, d);
      }
    }
    case 66: { q = (q - 0.5) / (1.0 - 0.45 * a) + 0.5; }
    case 97: { let c = (0.006 + 0.016 * a) / sz; q = (floor(q / c) + 0.5) * c; }
    case 98: { q.x += (hash(vec2f(floor(q.y * 90.0), floor(t * 10.0))) - 0.5) * 0.012 * a * step(0.8, hash(vec2f(floor(q.y * 12.0), floor(t * 7.0)))); }
    case 105: {
      let id = floor(g / vec2f(0.13, 0.055));
      let s = floor(t * 7.0);
      if (hash(id + s * 7.3) > 1.0 - a * 0.42) { q += (vec2f(hash(id + s), hash(id + s + 40.0)) - 0.5) * vec2f(0.34, 0.1) * a; }
    }
    default: {}
  }
  return q;
}

struct Bit { d: vec2f, id: f32, on: f32 };
/// Satu butir acak di kisi yang bergerak. v = arah gerak.
fn bit(g: vec2f, v: vec2f, seed: f32, dens: f32) -> Bit {
  let w = g - v + seed * 7.7;
  let id = floor(w);
  let o = vec2f(hash(id + seed * 13.0), hash(id + seed * 29.0)) * 0.5 + 0.25;
  return Bit(fract(w) - o, hash(id + seed * 41.0), step(1.0 - dens, hash(id + seed * 57.0)));
}
/// Benda kecil yang melayang: warna dan kepekatan.
fn flying(k: i32, g: vec2f, t: f32, a: f32) -> vec4f {
  var o = vec4f(0.0);
  for (var j = 3; j >= 1; j--) {
    let z = f32(j);
    let s = 2.6 + z * 1.5;
    var v = vec2f(sin(t * 0.7 + z * 2.0) * 0.5, t * (1.0 + 0.3 * z));
    if (k == 78 || k == 81 || k == 83 || k == 86) { v.y = -v.y * 0.8; }
    if (k == 83) { v = vec2f(sin(t * 0.4 + z), cos(t * 0.3 + z * 1.7)) * 0.5; }
    let b = bit(g * s, v, z, 0.3 + 0.65 * a);
    if (b.on < 0.5) { continue; }
    let sway = t * (1.5 + b.id * 2.0) + b.id * 40.0;
    let p = b.d + vec2f(sin(sway) * 0.06, 0.0);
    let r = rot(p, sway);
    let aa = 0.025;
    var c = vec4f(0.0);
    switch (k) {
      case 78: { c = vec4f(mix(vec3f(1.0, 0.3, 0.05), vec3f(1.0, 0.8, 0.35), b.id), clamp(0.0016 / dot(p, p), 0.0, 1.0) * (0.55 + 0.45 * sin(sway * 3.0)) * smoothstep(0.24, 0.08, length(p))); }
      case 79: { c = vec4f(mix(vec3f(1.0, 0.62, 0.75), vec3f(1.0, 0.86, 0.91), b.id), smoothstep(aa, -aa, length(r * vec2f(1.0, 1.9 + sin(sway * 0.7))) - 0.13)); }
      case 80: {
        let e = max(length(r - vec2f(0.0, 0.08)), length(r + vec2f(0.0, 0.08))) - 0.16;
        let vein = smoothstep(0.012, 0.0, abs(r.x)) * 0.25;
        c = vec4f(mix(vec3f(0.82, 0.3, 0.08), vec3f(0.95, 0.68, 0.16), b.id) * (1.0 - vein), smoothstep(aa, -aa, max(e, -9.0) - 0.0));
      }
      case 81: {
        let q = length(p);
        let rad = 0.09 + 0.09 * b.id;
        c = vec4f(0.82, 0.94, 1.0, smoothstep(0.022, 0.0, abs(q - rad)) * 0.75 + smoothstep(0.035, 0.0, length(p + rad * 0.45)) * 0.9 + smoothstep(rad, rad - 0.02, q) * 0.1);
      }
      case 83: { c = vec4f(0.85, 1.0, 0.45, clamp(0.0011 / dot(p, p), 0.0, 1.0) * pow(0.5 + 0.5 * sin(sway * 0.9), 2.0) * smoothstep(0.24, 0.05, length(p))); }
      case 85: { c = vec4f(hue(b.id), smoothstep(aa, -aa, boxd(vec2f(r.x, r.y * (1.2 + cos(sway * 2.0))), vec2f(0.045, 0.085)))); }
      case 86: {
        let q = rot(p, sin(sway) * 0.4) / (0.17 + 0.1 * b.id);
        c = vec4f(mix(vec3f(1.0, 0.16, 0.36), vec3f(1.0, 0.5, 0.66), b.id), smoothstep(0.07, -0.07, heart(vec2f(q.x, 0.5 - q.y))));
      }
      default: { c = vec4f(1.0, 0.83, 0.3, smoothstep(0.1, -0.1, star(r / 0.13, 1.0))); }
    }
    let fade = c.a * (1.12 - 0.14 * z);
    o = vec4f(mix(o.rgb, c.rgb, clamp(fade, 0.0, 1.0)), 1.0 - (1.0 - o.a) * (1.0 - clamp(fade, 0.0, 1.0)));
  }
  return o;
}
fn ramp5(l: f32, a: vec3f, b: vec3f, c: vec3f, d: vec3f, e: vec3f) -> vec3f {
  let x = clamp(l, 0.0, 1.0) * 4.0;
  return mix(mix(mix(mix(a, b, clamp(x, 0.0, 1.0)), c, clamp(x - 1.0, 0.0, 1.0)), d, clamp(x - 2.0, 0.0, 1.0)), e, clamp(x - 3.0, 0.0, 1.0));
}

/// Efek yang mewarnai hasil akhir.
fn stylize2(k: i32, a: f32, t: f32, c0: vec3f, al0: f32, q: vec2f, foot: vec2f) -> vec4f {
  var c = c0;
  var al = al0;
  let sz = size();
  let g = q * sz;
  let v = (q - 0.5) * sz;
  let half = sz * 0.5;
  let l = luma(c);
  let px = max(foot.y * sz.y, 0.0008);
  // Lebar garis tepi untuk gaya yang memakainya.
  var ew = 0.0;
  switch (k) {
    case 90: { ew = 0.0026; }
    case 93: { ew = 0.003; }
    case 96: { ew = 0.002; }
    case 98: { ew = 0.0026; }
    case 100: { ew = 0.0022; }
    case 102: { ew = 0.005; }
    default: {}
  }
  var ed = 0.0;
  if (ew > 0.0) { ed = edges(dq, ew); }
  switch (k) {
    case 29: { c = mix(vec3f(l), c, 1.0 + 0.35 * a); }
    case 32: {
      var s = vec3f(0.0);
      for (var j = 1; j <= 3; j++) {
        let b = bit(g * (1.4 + f32(j) * 0.8), vec2f(sin(t * 0.2 + f32(j)) * 0.3, -t * 0.12), f32(j), 0.75);
        let r = 0.13 + 0.1 * b.id;
        let d = length(b.d);
        s += b.on * (smoothstep(r, r - 0.03, d) * 0.45 + smoothstep(0.03, 0.0, abs(d - r + 0.015)) * 0.35) * mix(vec3f(1.0, 0.68, 0.32), hue(fract(b.id * 3.0)), 0.35) * (0.6 + 0.4 * sin(t + b.id * 30.0));
      }
      c = light(c, s * a);
    }
    case 33: {
      let e = abs(v) - (half - 0.07);
      let w = 0.0028;
      var on = 0.0;
      if ((abs(e.x) < w && e.y < w && e.y > -0.09) || (abs(e.y) < w && e.x < w && e.x > -0.09)) { on = 1.0; }
      if ((abs(v.x) < w * 0.6 && abs(v.y) < 0.03) || (abs(v.y) < w * 0.6 && abs(v.x) < 0.03)) { on = 1.0; }
      let bat = vec2f(sz.x - 0.155, 0.125);
      let bd = boxd(g - bat, vec2f(0.032, 0.015));
      if (abs(bd) < w || (bd < -0.006 && g.x < bat.x + 0.012) || boxd(g - bat - vec2f(0.038, 0.0), vec2f(0.003, 0.006)) < 0.0) { on = 1.0; }
      c = mix(c, vec3f(l), 0.25 * a) * (1.0 - 0.1 * a * step(0.5, fract(g.y * 180.0)));
      c = mix(c, vec3f(0.96), on * a);
      c = mix(c, vec3f(0.95, 0.12, 0.12), smoothstep(px, -px, length(g - vec2f(0.125, 0.125)) - 0.017) * step(fract(t * 0.8), 0.62) * min(a * 1.6, 1.0));
    }
    case 34: {
      let b = 0.06 + 0.07 * a;
      let y = min(g.y, sz.y - g.y);
      if (y < b) {
        let x = fract((g.x + t * 0.12) / (b * 0.9)) - 0.5;
        let h = boxd(vec2f(x * b * 0.9, y - b * 0.5), vec2f(b * 0.2, b * 0.16)) - b * 0.06;
        c = mix(vec3f(0.045), vec3f(0.93, 0.91, 0.86), smoothstep(px, -px, h));
        al = 1.0;
      }
    }
    case 35: {
      let m = 0.03 + 0.035 * a;
      let d = boxd(g - vec2f(sz.x * 0.5, (sz.y - m * 2.4) * 0.5), vec2f(sz.x * 0.5 - m, (sz.y - m * 2.4) * 0.5 - m));
      c = mix(c * vec3f(1.03, 1.0, 0.93) + 0.02, vec3f(0.965, 0.955, 0.93) * (0.985 + 0.03 * hash(floor(g * 300.0))), smoothstep(-px, px, d));
      if (d > 0.0) { al = 1.0; }
    }
    case 36: {
      let f = floor(t * 14.0);
      var o = (mix(vec3f(l), c, 0.72) * vec3f(1.12, 0.99, 0.76) + vec3f(0.05, 0.03, 0.0)) * (0.92 + 0.14 * hash(vec2f(f, 3.0)));
      o += (hash(floor(g * 360.0) + f * 7.0) - 0.5) * 0.13;
      o *= 1.0 - 0.5 * smoothstep(0.3, 0.75, length(q - 0.5));
      c = mix(c, o, min(a * 1.3, 1.0));
      c *= smoothstep(0.012, -0.012, boxd(v, half - 0.1) - 0.065);
    }
    case 37: {
      let f = floor(t * 12.0);
      for (var j = 0; j < 4; j++) {
        let x = hash(vec2f(f, f32(j) * 9.0 + 1.0));
        let on = step(1.0 - 0.7 * a, hash(vec2f(f, f32(j) * 5.0 + 2.0)));
        c += on * smoothstep(0.0022, 0.0, abs(q.x - x + sin(q.y * 9.0 + f) * 0.002)) * 0.35;
      }
      for (var j = 1; j <= 3; j++) {
        let b = bit(g * (5.0 + f32(j) * 4.0), vec2f(f * 3.37, f * 1.9), f32(j), 0.3 * a);
        let d = length(b.d * vec2f(1.0, 0.5 + b.id)) - 0.03 - 0.05 * b.id;
        c = mix(c, vec3f(step(0.5, b.id)), b.on * smoothstep(0.03, -0.01, d) * 0.8);
      }
      c = mix(c, c * vec3f(1.04, 1.0, 0.9), a);
    }
    case 38: {
      let f = floor(t * 30.0);
      let n = hash(floor(g * 260.0) + f * vec2f(13.0, 7.0));
      let band = smoothstep(0.2, 0.0, abs(fract(q.y + t * 0.3) - 0.5));
      c = mix(c, vec3f(n), a * (0.55 + 0.4 * band));
    }
    case 39: {
      let d = max(abs(dq.x - 0.5), abs(dq.y - 0.5)) - 0.5;
      c *= (1.0 - 0.18 * a * step(0.5, fract(g.y * 160.0))) * (1.0 - 0.45 * a * smoothstep(0.25, 0.72, length(q - 0.5)));
      c = light(c, vec3f(0.12) * a * smoothstep(0.35, 0.0, length(q - vec2f(0.28, 0.2))));
      c *= smoothstep(0.004, -0.004, d);
    }
    case 40: { c *= 1.0 - a * 0.7 * step(0.5, fract(g.y * 70.0)); }
    case 48: { c = mix(mix(c, vec3f(1.0), 0.3 * a), c * (1.0 - 0.9 * a), step(0.5, fract(t * 5.0))); }
    case 54: { let s = shard(g * 5.0 + 40.0); c = light(c * (1.0 - 0.18 * a * hash(s.xy + 2.0)), vec3f(0.75) * smoothstep(0.035, 0.0, s.z) * min(a * 1.5, 1.0)); }
    case 56: { let f = abs(fract(g / 0.11) - 0.5); c = light(c, vec3f(0.22) * a * smoothstep(0.42, 0.5, max(f.x, f.y))); }
    case 57: {
      let n = 1.0 - abs(fbm(g * 5.0 + vec2f(t * 0.3, t * 0.2)) - 0.47) * 7.0;
      c = mix(c, c * vec3f(0.35, 0.86, 1.0) + vec3f(0.0, 0.05, 0.1), a);
      c = light(c, vec3f(0.5, 0.9, 0.9) * pow(max(n, 0.0), 3.0) * 0.45 * a * (1.0 - q.y * 0.7));
      c *= 1.0 - 0.35 * a * q.y;
    }
    case 60, 61, 62, 63, 64: {
      var n = vec2f(2.0);
      if (k == 63) { n = vec2f(3.0); }
      if (k == 60 || k == 61) { n = vec2f(1.0); if (sz.x >= sz.y) { n.x = f32(k - 58); } else { n.y = f32(k - 58); } }
      if (k == 64) {
        let i = floor(q.x * 2.0) + 2.0 * floor(q.y * 2.0);
        let h = fract(i * 0.27 + 0.02);
        c = mix(c, mix(hue(fract(h + 0.5)) * 0.4, mix(hue(h), vec3f(1.0, 1.0, 0.85), 0.35), smoothstep(0.12, 0.85, floor(l * 4.0 + 0.5) / 4.0)), a);
      }
      let e = min(fract(q * n), 1.0 - fract(q * n)) / n * sz;
      let edge = min(select(1.0, e.x, n.x > 1.0 && min(g.x, sz.x - g.x) > 0.02), select(1.0, e.y, n.y > 1.0 && min(g.y, sz.y - g.y) > 0.02));
      c *= smoothstep(0.002, 0.002 + px, edge);
    }
    case 65: { if (q.y > 0.6) { c = c * mix(0.95, 0.5, (q.y - 0.6) * 2.5) * vec3f(0.86, 0.95, 1.05); } }
    case 66: { let d = boxd(v, half * (1.0 - 0.45 * a)); if (abs(d) < 0.002) { c = vec3f(1.0); } }
    case 67: {
      let o = g - vec2f(sz.x * 0.88, -0.12);
      let an = atan2(o.y, o.x);
      let r = vnoise(vec2f(an * 13.0, t * 0.5)) * 0.65 + vnoise(vec2f(an * 29.0 + 7.0, -t * 0.4)) * 0.45;
      c = light(c, vec3f(1.0, 0.86, 0.6) * pow(r, 1.6) * a * 1.5 * exp(-length(o) * 0.75) + vec3f(1.0, 0.8, 0.5) * a * 0.5 * exp(-dot(o, o) * 3.0));
    }
    case 68: {
      var s = vec3f(0.0);
      for (var j = 1; j <= 3; j++) {
        let b = bit(g * (3.0 + f32(j) * 2.0), vec2f(0.0), f32(j), 0.25 + 0.6 * a);
        let d = abs(b.d);
        let w = pow(0.5 + 0.5 * sin(t * (2.0 + b.id * 3.0) + b.id * 60.0), 2.5);
        s += b.on * w * (exp(-d.x * 75.0 - d.y * 10.0) + exp(-d.y * 75.0 - d.x * 10.0) + exp(-dot(d, d) * 900.0)) * mix(vec3f(1.0), vec3f(1.0, 0.85, 0.5), b.id);
      }
      c = light(c, s * 1.5);
    }
    case 69: {
      let r = (length(g - vec2f(sz.x * 0.5, 1.12)) - 0.78 * max(1.0, sz.x * 0.75)) / 0.2;
      let m = smoothstep(0.0, 0.18, r) * smoothstep(1.0, 0.82, r);
      c = light(c, hue(clamp(0.8 - r * 0.8, 0.0, 0.8)) * m * 0.75 * a);
    }
    case 70: {
      let p = vec2f(sz.x * (0.5 + 0.34 * sin(t * 0.5 + 0.6)), 0.24 + 0.05 * cos(t * 0.7));
      let d = g - p;
      var s = vec3f(1.0, 0.88, 0.68) * (0.022 / (dot(d, d) + 0.02)) + vec3f(0.5, 0.7, 1.0) * exp(-abs(d.y) * 130.0) * exp(-abs(d.x) * 1.6);
      let ax = sz * 0.5 - p;
      for (var j = 1; j <= 5; j++) {
        let e = length(g - (p + ax * f32(j) * 0.52));
        let r = 0.03 + 0.035 * f32((j * 3) % 5) * 0.6;
        s += hue(fract(f32(j) * 0.23)) * smoothstep(r, r * 0.7, e) * 0.2;
      }
      c = light(c, s * a);
    }
    case 71: {
      var s = vec3f(0.0);
      for (var j = 0; j < 7; j++) {
        let f = f32(j);
        let p = vec2f(sz.x * (0.5 + 0.48 * sin(t * 0.9 + f * 1.9)), 0.5 + 0.45 * cos(t * 1.2 + f * 2.6));
        s += hue(fract(f / 7.0 + t * 0.12)) * exp(-dot(g - p, g - p) * 22.0);
      }
      c = light(c * (1.0 - 0.45 * a), s * a * 0.95);
    }
    case 72: {
      var s = vec3f(0.0);
      for (var j = 0; j < 8; j++) {
        let f = f32(j);
        let o = vec2f(select(0.0, sz.x, (j & 1) == 1), sz.y);
        let an = -1.57 + (f32((j & 1) * 2 - 1)) * -1.0 * (0.25 + 0.5 * (0.5 + 0.5 * sin(t * 1.3 + f * 1.3)) + f * 0.05);
        let d = abs(dot(g - o, vec2f(-sin(an), cos(an))));
        s += mix(hue(fract(f * 0.13 + t * 0.07)), vec3f(1.0), smoothstep(0.003, 0.0, d)) * (0.0022 / (d + 0.002));
      }
      c = light(c * (1.0 - 0.4 * a), s * a);
    }
    case 73: {
      let p = vec2f(sz.x * (0.5 + 0.2 * sin(t * 0.8)), 0.5 + 0.06 * cos(t * 1.1));
      let m = smoothstep(0.36, 0.26, length((g - p) * vec2f(1.0, 0.85)));
      c *= mix(1.0 - 0.88 * a, 1.0 + 0.12 * a, m);
    }
    case 74: {
      let f = 0.82 + 0.18 * vnoise(vec2f(t * 7.0, 3.0)) + 0.08 * vnoise(vec2f(t * 17.0, 9.0));
      c = mix(c, c * vec3f(1.22, 0.86, 0.5) * f * (1.15 - 0.85 * smoothstep(0.15, 0.8, length(q - vec2f(0.5, 0.6)))), a);
    }
    case 75: {
      let x = g.x * 2.2 + fbm(vec2f(g.x * 2.0, t * 0.2)) * 1.6;
      let w = 0.3 + 0.3 * fbm(vec2f(x, t * 0.25));
      let y = w - q.y;
      let m = smoothstep(-0.02, 0.05, y) * exp(-max(y, 0.0) * 6.0) * (0.55 + 0.6 * vnoise(vec2f(x * 13.0, t * 0.8)));
      c = light(c * (1.0 - 0.3 * a), mix(vec3f(0.15, 1.0, 0.55), vec3f(0.55, 0.25, 1.0), smoothstep(0.0, 0.3, y)) * m * a * 1.2);
    }
    case 76: {
      var s = 0.0;
      for (var j = 1; j <= 3; j++) {
        let z = f32(j);
        let w = vec2f((g.x + g.y * 0.12) * (26.0 + 16.0 * z), g.y * (2.4 + z * 0.6) - t * (7.0 - z));
        let id = vec2f(floor(w.x), floor(w.y + hash(vec2f(floor(w.x), z)) * 9.0));
        let f = vec2f(fract(w.x) - 0.5, fract(w.y + hash(vec2f(floor(w.x), z)) * 9.0));
        s += step(1.0 - 0.75 * a, hash(id + z * 19.0)) * smoothstep(0.16, 0.0, abs(f.x)) * smoothstep(0.0, 0.5, f.y) * smoothstep(0.62, 0.55, f.y) * (0.75 - 0.15 * z);
      }
      c = light(mix(c, vec3f(l) * vec3f(0.8, 0.88, 1.0), 0.4 * a) * (1.0 - 0.18 * a), vec3f(0.8, 0.88, 1.0) * s);
    }
    case 77: {
      let n = fbm(g * 2.0 + vec2f(t * 0.22, fbm(g * 3.0 - vec2f(t * 0.1, 0.0)) * 1.4));
      c = mix(c, vec3f(0.87, 0.89, 0.92), clamp(n * 1.5 * a + (a - 0.7) * 2.2 * step(0.7, a), 0.0, 1.0));
    }
    case 78, 79, 80, 81, 83, 85, 86, 88: {
      let f = flying(k, g, t, a);
      if (k == 78 || k == 83) { c = light(c * (1.0 - 0.3 * a), f.rgb * f.a); } else { c = mix(c, f.rgb, f.a); }
    }
    case 82: {
      let s = floor(t * 1.6);
      let f = fract(t * 1.6);
      let pow1 = step(0.25, hash(vec2f(s, 4.0))) * exp(-f * 5.0) * (0.6 + 0.4 * step(0.5, fract(f * 9.0)));
      c = mix(c, vec3f(l) * vec3f(0.55, 0.66, 0.95), 0.6 * a) * (1.0 - 0.45 * a);
      let x = sz.x * (0.2 + 0.6 * hash(vec2f(s, 8.0))) + (fbm(vec2f(g.y * 3.0, s * 3.1)) - 0.47) * 0.55 + (vnoise(vec2f(g.y * 26.0, s)) - 0.5) * 0.05;
      c = light(c, (vec3f(0.55, 0.65, 0.9) * 0.55 + vec3f(0.8, 0.86, 1.0) * clamp(0.0035 / abs(g.x - x), 0.0, 1.0) * smoothstep(0.85, 0.6, q.y)) * pow1 * a * 1.3);
    }
    case 84: {
      let w = fbm(vec2f(g.x * 2.6, g.y * 2.0 + t * 0.5) + fbm(g * 3.0 + vec2f(0.0, t * 0.35)) * 1.5);
      c = mix(c, vec3f(0.78, 0.79, 0.82) * (0.55 + 0.65 * w), clamp((w - 0.42 + (q.y - 0.55) * 0.75) * 3.2, 0.0, 0.95) * a);
    }
    case 87: {
      var s = vec3f(0.0);
      for (var j = 0; j < 3; j++) {
        let f = t * 0.55 + f32(j) * 0.37 + 0.12;
        let id = vec2f(floor(f), f32(j) * 7.0);
        let p = fract(f);
        let o = vec2f(sz.x * (0.18 + 0.64 * hash(id + 1.0)), 0.2 + 0.3 * hash(id + 2.0));
        let col = mix(hue(hash(id + 3.0)), vec3f(1.0), 0.2);
        for (var i = 0; i < 22; i++) {
          let an = f32(i) * TAU / 11.0 + f32(i / 11) * 0.28;
          let r = (0.2 + 0.09 * f32(i / 11)) * (1.0 - exp(-p * 4.0));
          let e = g - o - vec2f(cos(an), sin(an)) * r - vec2f(0.0, p * p * 0.1);
          s += col * 0.00012 / (dot(e, e) + 0.00004) * pow(1.0 - p, 1.5);
        }
      }
      c = light(c * (1.0 - 0.35 * a), s * a * 1.5);
    }
    case 89: { c = mix(c, mix(vec3f(l), c, 1.25), a); }
    case 90: {
      let r = rot(g, 0.5) / 0.009;
      let d = length(fract(r) - 0.5);
      var o = floor(mix(vec3f(l), c, 1.4) * 5.0 + 0.5) / 5.0;
      o = mix(o, o * 0.72, smoothstep(0.05, -0.05, d - (0.62 - l) * 0.7));
      o *= 1.0 - smoothstep(0.18, 0.5, ed);
      c = mix(c, clamp(o * 1.12, vec3f(0.0), vec3f(1.0)), a);
    }
    case 91: { c = mix(c, ramp5(l * 1.08, vec3f(0.02, 0.0, 0.14), vec3f(0.36, 0.0, 0.62), vec3f(0.92, 0.16, 0.3), vec3f(1.0, 0.68, 0.08), vec3f(1.0, 1.0, 0.8)), a); }
    case 92: {
      let n = hash(floor(g * 300.0) + floor(t * 24.0) * 3.0);
      let o = vec3f(0.22, 1.0, 0.34) * (pow(l, 0.7) * 1.15 + (n - 0.5) * 0.2) * (1.0 - 0.2 * step(0.5, fract(g.y * 150.0)));
      c = mix(c, o * smoothstep(0.62, 0.42, length(v * vec2f(min(1.0, 1.0 / sz.x), 1.0))), a);
    }
    case 93: { c = mix(c, vec3f(0.55, 0.8, 1.0) * pow(1.0 - l, 1.5) * 0.9 + ed * 0.6, a); }
    case 94: { c = mix(c, mix(vec3f(0.16, 0.05, 0.42), vec3f(1.0, 0.76, 0.36), smoothstep(0.05, 0.92, l)), a); }
    case 95: {
      let e = vec2f(0.0028) / sz;
      let d = luma(pick(dq - e).rgb) - luma(pick(dq + e).rgb);
      c = mix(c, vec3f(clamp(0.5 + d * 2.6, 0.0, 1.0)) * mix(vec3f(1.0), c + 0.35, 0.35), a);
    }
    case 96: {
      var s = 1.0;
      let w = 0.011;
      let d1 = abs(fract((g.x + g.y) / w) - 0.5);
      let d2 = abs(fract((g.x - g.y) / w) - 0.5);
      let d3 = abs(fract(g.y / w * 1.3) - 0.5);
      if (l < 0.78) { s *= smoothstep(0.05, 0.2, d1 + l * 0.12); }
      if (l < 0.52) { s *= smoothstep(0.05, 0.2, d2 + l * 0.12); }
      if (l < 0.3) { s *= smoothstep(0.05, 0.2, d3); }
      s *= 1.0 - 0.8 * ed;
      c = mix(c, mix(vec3f(0.12, 0.12, 0.2), vec3f(0.97, 0.95, 0.89), s), a);
    }
    case 97: { let n = mix(7.0, 3.0, a); c = mix(c, floor(mix(vec3f(l), c, 1.35) * n + 0.5) / n, min(a * 1.8, 1.0)); }
    case 98: {
      let s = 0.72 + 0.28 * sin(g.y * 420.0 - t * 14.0);
      let o = mix(vec3f(0.02, 0.1, 0.22), vec3f(0.4, 0.95, 1.0), pow(l, 0.85)) * s + vec3f(0.3, 0.8, 1.0) * ed * 0.75;
      c = mix(c, o * (0.93 + 0.07 * sin(t * 31.0)) + vec3f(0.35, 0.8, 1.0) * smoothstep(0.03, 0.0, abs(fract(q.y * 0.5 - t * 0.2) - 0.25)) * 0.35, a);
    }
    case 99: {
      let m = smoothstep(0.08, 0.28, c.r - max(c.g, c.b)) ;
      c = mix(c, mix(vec3f(l) * 0.94, c * vec3f(1.12, 0.92, 0.92), m), a);
    }
    case 100: {
      let gr = step(0.965, max(fract(g.x * 14.0), fract(g.y * 14.0)));
      let o = mix(vec3f(0.05, 0.2, 0.52), vec3f(0.09, 0.29, 0.66), l) + gr * 0.09 + smoothstep(0.08, 0.5, ed) * vec3f(0.8, 0.85, 0.9);
      c = mix(c, o, a);
    }
    case 101: { c = mix(c, mix(vec3f(0.1, 0.1, 0.12), vec3f(0.98, 0.93, 0.8), smoothstep(0.43, 0.47, l + (hash(floor(g * 380.0)) - 0.5) * 0.05)), a); }
    case 102: {
      let p = 0.9 + 0.14 * fbm(g * 46.0) + 0.05 * vnoise(g * 180.0);
      let e = ed;
      c = mix(c, clamp(mix(vec3f(1.0), c, 0.82) * p * (1.0 - e * 0.35) + 0.04, vec3f(0.0), vec3f(1.0)), a);
    }
    case 103: {
      let w = g / vec2f(0.017, 0.026);
      let id = floor(w);
      let h = hash(vec2f(id.x, 3.0));
      let f = fract(id.y / 34.0 * (0.7 + h * 0.6) - t * (0.35 + 0.5 * h) + h * 7.0);
      let sub = floor(fract(w) * vec2f(4.0, 6.0));
      let ink = step(0.48, hash(sub + id * 7.0 + floor(t * 3.0 + h * 9.0))) * step(sub.x, 2.5) * step(sub.y, 4.5);
      let s = ink * pow(f, 3.5);
      c = light(mix(c, c * vec3f(0.3, 0.55, 0.36), a), mix(vec3f(0.1, 0.95, 0.35), vec3f(0.85, 1.0, 0.9), smoothstep(0.95, 1.0, f)) * s * a * 1.3);
    }
    case 104: {
      let th = abs(fract(q * 3.0) - 0.5);
      let line = max(step(0.5 - 0.0045 / sz.x, th.x), step(0.5 - 0.0045, th.y)) * step(0.02, min(min(q.x, 1.0 - q.x), min(q.y, 1.0 - q.y)));
      let e = abs(v) - vec2f(0.13, 0.1);
      let on = select(0.0, 1.0, (abs(e.x) < 0.0026 && e.y < 0.0026 && e.y > -0.035) || (abs(e.y) < 0.0026 && e.x < 0.0026 && e.x > -0.035));
      c = mix(c, vec3f(1.0), line * 0.45 * a);
      c = mix(c, vec3f(0.4, 1.0, 0.55), on * min(a * 1.6, 1.0));
      c *= 1.0 - 0.55 * a * step(0.0, max(abs(q.x - 0.5), abs(q.y - 0.5)) - 0.46);
    }
    case 105: {
      let id = floor(g / vec2f(0.13, 0.055));
      let s = floor(t * 7.0);
      let h = hash(id + s * 3.1 + 9.0);
      if (h > 1.0 - a * 0.16) { c = c.gbr; } else if (h > 1.0 - a * 0.24) { c = 1.0 - c; }
    }
    case 106: {
      let y = fract(t * 0.35);
      let d = q.y - y;
      let trail = exp(min(d, 0.0) * 9.0) * step(d, 0.0);
      let gr = step(0.93, max(fract(g.x * 22.0), fract(g.y * 22.0)));
      c = light(c, (vec3f(0.1, 0.75, 0.85) * trail * (0.35 + 0.65 * gr) + vec3f(0.7, 1.0, 1.0) * smoothstep(0.006, 0.0, abs(d))) * a);
    }
    case 107: {
      let f = 0.7 + 0.3 * vnoise(vec2f(t * 11.0, 1.0));
      let o = mix(vec3f(l), c, 0.35) * vec3f(0.86, 0.98, 0.86) * f;
      let n = smoothstep(0.22, 0.72, length((q - 0.5) * (1.0 + 0.12 * (fbm(g * 5.0 + t * 0.4) - 0.47))) + 0.2 * (fbm(g * 4.0) - 0.47));
      c = mix(c, mix(pow(o, vec3f(1.25)), vec3f(0.16, 0.0, 0.0), n * 0.92) + (hash(floor(g * 340.0) + floor(t * 24.0) * 5.0) - 0.5) * 0.07, a);
    }
    case 108: { c *= 1.0 - a * (0.3 + 0.6 * step(0.45, hash(vec2f(floor(t * 11.0), 6.0)))); }
    case 109: {
      let r = 0.31;
      let d = min(length(v - vec2f(0.2, 0.0)), length(v + vec2f(0.2, 0.0))) - r;
      c *= mix(1.0, smoothstep(0.012, -0.012, d) * (1.0 - 0.5 * smoothstep(-0.14, 0.0, d)), min(a * 1.6, 1.0));
    }
    case 110: {
      let e = 1.0 - pow(1.0 - clamp(t / 1.8, 0.0, 1.0), 2.0);
      if (abs(q.y - 0.5) > 0.5 * mix(1.0 - a, 1.0, e)) { c = vec3f(0.0); al = 1.0; }
    }
    default: {}
  }
  if (k >= 111 && u.info.y > 0.5) {
    let m = mt(dq);
    let far = 1.0 - m;
    switch (k) {
      case 111: {
        let line = max(halo(dq, 0.011) - m, 0.0);
        let glow = aura(dq, 0.06) * far;
        let col = hue(fract(t * 0.18 + q.y * 0.35 + 0.5));
        c = light(c * (1.0 - 0.45 * a * far), (mix(col, vec3f(1.0), 0.55) * line * 1.4 + col * glow * 1.5) * a);
      }
      case 112: {
        let r = aura(dq, 0.15) * far * (0.65 + 0.7 * fbm(g * 6.0 - vec2f(0.0, t * 1.2)));
        c = light(c * (1.0 - 0.3 * a * far), mix(vec3f(0.25, 0.6, 1.0), vec3f(0.85, 0.3, 1.0), fbm(g * 3.0 + t * 0.3)) * r * 2.4 * a);
      }
      case 113: { c = mix(c, vec3f(luma(c)), far * a); }
      case 114: { c *= 1.0 - far * a * 0.88; }
      case 115: {
        var o = vec3f(0.0);
        var w = 0.0;
        for (var j = 3; j >= 1; j--) {
          for (var s = -1; s <= 1; s += 2) {
            let d = vec2f(f32(s * j) * 0.15 * (0.9 + 0.1 * sin(t * 2.0)) / sz.x, 0.0);
            let e = mt(dq + d) * (0.85 - 0.2 * f32(j));
            o = mix(o, pick(dq + d).rgb * mix(vec3f(1.0), hue(fract(f32(j) * 0.3 + 0.45)), 0.35), e);
            w = max(w, e);
          }
        }
        c = mix(c, o / max(w, 0.001) * step(0.001, w) + c * (1.0 - step(0.001, w)), far * w * a);
      }
      case 116: {
        let cell = (0.012 + 0.05 * a) / sz;
        let s = pick((floor(dq / cell) + 0.5) * cell);
        c = mix(c, s.rgb / max(s.a, 0.001), far);
      }
      case 117: {
        var s = vec4f(0.0);
        for (var j = 0; j < 24; j++) { s += pick(0.5 + (dq - 0.5) * (1.0 - f32(j) / 23.0 * a * 0.5)); }
        c = mix(c, s.rgb / max(s.a, 0.001), far);
      }
      case 118: {
        let n = abs(fbm(g * 9.0 + vec2f(floor(t * 12.0) * 3.7, t * 2.0)) - 0.47);
        let e = halo(dq, 0.05) * far;
        c = light(c * (1.0 - 0.35 * a * far), (vec3f(0.55, 0.85, 1.0) * (smoothstep(0.035, 0.0, n) * e * 1.3 + aura(dq, 0.07) * far * 0.7) + max(halo(dq, 0.007) - m, 0.0) * 0.8) * a);
      }
      case 119: {
        var f = 0.0;
        for (var j = 0; j < 10; j++) {
          let h = f32(j) / 9.0;
          let s = vec2f((fbm(vec2f(g.x * 9.0, g.y * 6.0 + t * 3.0) + h) - 0.47) * 0.12 * h, h * 0.2);
          f = max(f, mt(dq + s / sz) * (1.0 - h));
        }
        f *= far * (0.55 + 0.9 * fbm(vec2f(g.x * 12.0, g.y * 8.0 + t * 4.0)));
        c = light(c * (1.0 - 0.35 * a * far), ramp5(f * 1.15, vec3f(0.0), vec3f(0.65, 0.08, 0.0), vec3f(1.0, 0.36, 0.03), vec3f(1.0, 0.76, 0.2), vec3f(1.0, 0.97, 0.75)) * a * 1.15);
      }
      default: {
        let r = 0.007 + 0.013 * a;
        let shade = halo(dq - vec2f(0.012, 0.014) / sz, r) * far * 0.5;
        c = mix(c * (1.0 - shade), vec3f(1.0), max(halo(dq, r) - m, 0.0));
      }
    }
  }
  return vec4f(clamp(c, vec3f(0.0), vec3f(1.0)), al);
}

/// Bentuk usapan nomor 11 ke atas. Positif = klip baru terlihat.
fn wipe2(n: i32, w: vec2f, asp: vec2f, k: f32) -> f32 {
  let v = (w - 0.5) * asp;
  let full = length(asp) * 0.5 + 0.02;
  let e = k * 1.02 - 0.01;
  // Untuk pola acak: lewat sedikit di kedua ujung supaya bersih.
  let r = k * 1.1 - 0.05;
  switch (n) {
    case 11: { let s = max(k * full * 3.4, 0.0001); return -heart(vec2f(v.x / s, 0.52 - v.y / s)) * s; }
    case 12: { return k * (asp.x + 1.04) * 0.5 - 0.01 - (abs(v.x) + abs(v.y)); }
    case 13: {
      let p = v / 0.13;
      let s = vec2f(1.0, 1.7320508);
      let a = p - s * floor(p / s) - s * 0.5;
      let p2 = p - s * 0.5;
      let b = p2 - s * floor(p2 / s) - s * 0.5;
      var h = a;
      if (dot(b, b) < dot(a, a)) { h = b; }
      let d = max(dot(abs(h), vec2f(0.5, 0.8660254)), abs(h.x));
      return (clamp(k * 2.0 - w.x, 0.0, 1.0) * 0.78 - 0.12 - d) * 0.13;
    }
    case 14: { return (e - fract(w.x * 10.0)) * 0.2; }
    case 15: {
      let c = v / 0.2;
      let odd = fract((floor(c.x) + floor(c.y)) * 0.5) * 2.0;
      return (clamp(k * 2.0 - odd, 0.0, 1.0) * 1.12 - 0.06 - fract(c.x)) * 0.2;
    }
    case 16: { return (r - hash(floor(v / 0.075) + 50.0)) * 0.5; }
    case 17: { return (r - clamp(fbm(v * 5.0 + 23.0) * 0.8 + length(v) / full * 0.45 - 0.1, 0.0, 1.0)) * 0.5; }
    case 18: { return k * 1.16 - 0.08 - w.x + sin(w.y * 16.0 + k * 9.0) * 0.04 + sin(w.y * 37.0) * 0.01; }
    case 19: { return max(k * 0.54 - 0.01 - abs(v.y), (k * 0.54 - 0.01) * asp.x - abs(v.x)); }
    case 20: { return e * 0.5 - abs(w.y - 0.5); }
    case 21: { return e - (1.0 - w.x + w.y) * 0.5; }
    case 22: { return e - abs(atan2(v.x, -v.y)) / 3.1415927; }
    case 23: { return (r - fract((v.x + v.y) * 5.0)) * 0.2; }
    case 24: { return (clamp(k * 2.0 - w.x, 0.0, 1.0) - 0.12 - length(fract(v / 0.085) - 0.5)) * 0.085; }
    case 25: {
      let a = atan2(v.y, v.x) / TAU + 0.5;
      return (r - (floor(length(v) / full * 4.0 - a) + 1.0 + a) / 5.0) * 0.8;
    }
    case 26: { return k * 1.2 - 0.1 - w.x + (abs(fract(w.y * 6.0) - 0.5) - 0.25) * 0.3; }
    case 27: { return (r - clamp(fbm(v * 4.0 + 61.0) * 1.25 - 0.08, 0.0, 1.0)) * 0.35; }
    case 28: { return k * (asp.x * 0.433 + 0.29) - 0.01 - max(abs(v.x) * 0.866 - v.y * 0.5, v.y); }
    case 29: {
      let row = floor(w.y * 9.0);
      let x = select(w.x, 1.0 - w.x, fract(row * 0.5) > 0.2);
      return clamp(k * 1.5 - hash(vec2f(row, 5.0)) * 0.5, 0.0, 1.0) * 1.04 - 0.02 - x;
    }
    case 30: {
      let y = w.y * 5.0 + (vnoise(vec2f(w.x * 5.0, 2.0)) - 0.5) * 0.35;
      let row = clamp(floor(y), 0.0, 4.0);
      let x = select(w.x, 1.0 - w.x, fract(row * 0.5) > 0.2);
      return clamp(k * 3.0 - row * 0.5, 0.0, 1.0) * 1.3 - 0.15 - x - (vnoise(vec2f(x * 2.5, w.y * 130.0)) - 0.5) * 0.2;
    }
    case 31: { return (k * 1.3 - 0.15 - clamp(fbm(v * 2.6 + 11.0) * 1.9 - 0.4, 0.0, 1.0)) * 0.06; }
    case 32: { return length(v) - (1.0 - k) * (full + 0.02) + 0.01; }
    case 33: { return (r - max(abs(v.x) / asp.x, abs(v.y)) * 2.0) * 0.5; }
    case 35: { return clamp(k * 1.7 - floor(w.y * 6.0) * 0.14, 0.0, 1.0) * 1.24 - 0.02 - w.x; }
    case 36: { return clamp(k * 1.7 - floor(w.x * 6.0) * 0.14, 0.0, 1.0) * 1.24 - 0.02 - (1.0 - w.y); }
    case 37: { return k * 0.64 - 0.02 - abs(w.x - 0.5) + sin(w.y * 3.1415927) * 0.05 * (1.0 - k); }
    case 38: { return k * (full + 0.14) - 0.01 - length(v); }
    default: {
      let id = floor(v / 0.09);
      return (r - clamp(length((id + 0.5) * 0.09) / full * 0.7 + hash(id + 30.0) * 0.3, 0.0, 1.0)) * 0.5;
    }
  }
}
