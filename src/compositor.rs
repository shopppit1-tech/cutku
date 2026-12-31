//! Penggabung gambar di GPU. Pratinjau dan ekspor memakai kode yang sama.
use crate::media::Frame;
use crate::model::*;
use crate::rupa::Maps;
use crate::scene::{Layer, Source, Wipe, fitted};
use anyhow::{Result, anyhow, bail};
use bytemuck::{Pod, Zeroable};
use eframe::wgpu::{self, util::DeviceExt};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// Batas yang diminta ke GPU untuk jendela aplikasi. GPU menolak permintaan di atas kemampuannya,
/// padahal banyak HP lama berhenti di tekstur 4096 piksel.
pub fn limits(backend: wgpu::Backend, allowed: &wgpu::Limits) -> wgpu::Limits {
    let base = if backend == wgpu::Backend::Gl { wgpu::Limits::downlevel_webgl2_defaults() } else { wgpu::Limits::default() };
    wgpu::Limits { max_texture_dimension_2d: 8192, ..base }.or_worse_values_from(allowed)
}
/// Sesuaikan jendela aplikasi dengan GPU perangkatnya.
pub fn fit_window(o: &mut eframe::NativeOptions) {
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(s) = &mut o.wgpu_options.wgpu_setup {
        // Jendela Android hanya bisa dipegang satu jalur. Bila Vulkan ikut memegangnya padahal tidak punya GPU, OpenGL ditolak.
        if cfg!(target_os = "android") {
            let vulkan = wgpu::Backends::VULKAN;
            let i = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: vulkan, ..wgpu::InstanceDescriptor::new_without_display_handle() });
            let none = pollster::block_on(i.enumerate_adapters(vulkan)).is_empty();
            s.instance_descriptor.backends = if none { wgpu::Backends::GL } else { vulkan };
        }
        s.device_descriptor = Arc::new(|a| wgpu::DeviceDescriptor { label: Some("cutku"), required_limits: limits(a.get_info().backend, &a.limits()), ..Default::default() });
    }
}

/// Frame NV12 BT.709 dari dekoder ekspor.
pub struct Nv12 {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}
#[derive(Clone)]
pub enum Tex {
    Rgba(Arc<Frame>),
    Nv12(Arc<Nv12>),
    /// Gambar yang sudah tergabung di bawah lapisan ini.
    Backdrop,
    /// Klip utama yang sudah dikecilkan, untuk latar buram.
    Small,
    /// Beberapa lapisan yang digambar dulu ke satu gambar.
    Group(Arc<Group>),
}
/// Isi satu gambar gabungan seukuran kanvas. Lebih dari satu lintasan dirata-rata.
pub struct Group {
    pub passes: Vec<Vec<Item>>,
    pub w: u32,
    pub h: u32,
}
impl Tex {
    fn id(&self) -> u64 {
        match self {
            Tex::Rgba(f) => f.id,
            Tex::Nv12(f) => f.id,
            _ => 1,
        }
    }
    pub fn size(&self) -> (u32, u32) {
        match self {
            Tex::Rgba(f) => (f.w, f.h),
            Tex::Nv12(f) => (f.w, f.h),
            Tex::Group(g) => (g.w, g.h),
            _ => (1, 1),
        }
    }
}
pub struct Item {
    pub layer: Layer,
    pub tex: Tex,
    pub matte: Option<Arc<Frame>>,
    pub lut: Option<(Arc<Lut3d>, f32)>,
    /// Peta bentuk, riasan, dan kuas potong latar.
    pub maps: Option<Arc<Maps>>,
}
impl Item {
    /// Memakai efek atau bentuk usapan dari pustaka lanjutan (efek.wgsl).
    fn heavy(&self) -> bool {
        self.layer.fx.iter().any(|f| f.kind as u8 >= FxKind::VBlur as u8) || matches!(self.layer.wipe, Wipe::Shape(..))
    }
    fn reads_backdrop(&self) -> bool {
        self.layer.blend != Blend::Normal || matches!(self.tex, Tex::Backdrop)
    }
}

pub struct Lut3d {
    pub id: u64,
    pub size: u32,
    pub data: Vec<[f32; 3]>,
}
impl Lut3d {
    /// Baca file .cube (3D).
    pub fn parse(s: &str) -> Result<Lut3d> {
        let (mut size, mut data) = (0u32, vec![]);
        for l in s.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let mut w = l.split_whitespace();
            let head = w.next().unwrap();
            let rest: Vec<f32> = w.filter_map(|x| x.parse().ok()).collect();
            match head {
                "LUT_3D_SIZE" => size = rest.first().map_or(0, |v| *v as u32),
                "LUT_1D_SIZE" => bail!("LUT 1D belum didukung; pakai file .cube 3D"),
                "DOMAIN_MIN" if rest != [0.0; 3] => bail!("LUT dengan rentang masukan khusus belum didukung"),
                "DOMAIN_MAX" if rest != [1.0; 3] => bail!("LUT dengan rentang masukan khusus belum didukung"),
                _ => {
                    if let Ok(r) = head.parse::<f32>() {
                        if rest.len() < 2 {
                            bail!("Baris LUT tidak lengkap");
                        }
                        data.push([r, rest[0], rest[1]]);
                    }
                }
            }
        }
        if !(2..=129).contains(&size) || data.len() != (size * size * size) as usize {
            bail!("File LUT tidak valid (ukuran {size}, {} baris)", data.len());
        }
        Ok(Lut3d { id: Frame::new(0, 0, vec![]).id, size, data })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Uniform([[f32; 4]; 29]);

struct Slot {
    key: (u32, u32, u8),
    a: wgpu::Texture,
    b: Option<wgpu::Texture>,
    frame: u64,
    matte: Option<(u32, u32, u64, wgpu::Texture)>,
    maps: Option<((u32, u32), u64, [wgpu::Texture; 3])>,
    ubo: wgpu::Buffer,
    /// (LUT, generasi tekstur bantu)
    bind: Option<((u64, u64), wgpu::BindGroup)>,
    used: u64,
}

struct Nv12Pass {
    y: wgpu::RenderPipeline,
    uv: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

pub struct Compositor {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipe: wgpu::RenderPipeline,
    /// Pustaka efek lanjutan. Disiapkan di latar belakang karena jauh lebih besar.
    full: Option<Arc<OnceLock<wgpu::RenderPipeline>>>,
    /// Tunggu pustaka efek sampai siap (ekspor), bukan menggambar tanpa efek dulu (pratinjau).
    pub wait: bool,
    /// Gambar terakhir digambar tanpa efek lanjutan karena belum siap.
    pub pending: bool,
    pub layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    dummy: wgpu::TextureView,
    dummy3: wgpu::TextureView,
    slots: HashMap<(u64, u32), Slot>,
    luts: HashMap<u64, (wgpu::TextureView, u64)>,
    clock: u64,
    nv12: Option<Nv12Pass>,
    /// Salinan gambar di bawah, untuk mode campuran dan lapisan penyesuaian.
    back: Option<wgpu::Texture>,
    small: Option<wgpu::Texture>,
    helpers: u64,
    /// Gambar gabungan tiap klip: teksturnya, dan kapan terakhir dipakai.
    groups: HashMap<(u64, u32), (wgpu::Texture, u64)>,
    scratch: Option<wgpu::Texture>,
    blender: Option<Blender>,
    depth: u64,
}

/// Perata beberapa gambar menjadi satu, untuk buram gerak.
struct Blender {
    pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}
const SOFT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub fn new_texture(d: &wgpu::Device, w: u32, h: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}
fn fill(q: &wgpu::Queue, t: &wgpu::Texture, data: &[u8], w: u32, h: u32, bpp: u32) {
    q.write_texture(
        t.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * bpp), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
}
/// f32 ke f16 untuk nilai positif.
fn half(v: f32) -> u16 {
    let b = v.clamp(0.0, 65504.0).to_bits();
    let e = ((b >> 23) & 0xff) as i32 - 112;
    if e <= 0 { 0 } else { (((e as u32) << 10) | ((b >> 13) & 0x3ff)) as u16 }
}

const SAMPLED: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING.union(wgpu::TextureUsages::COPY_DST);

fn tex_entry(binding: u32, dim: wgpu::TextureViewDimension) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: dim, multisampled: false },
        count: None,
    }
}
fn samp_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None }
}

impl Compositor {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        use wgpu::TextureViewDimension::{D2, D3};
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                tex_entry(1, D2),
                tex_entry(2, D2),
                tex_entry(3, D2),
                tex_entry(4, D3),
                samp_entry(5),
                tex_entry(6, D2),
                tex_entry(7, D2),
                tex_entry(8, D2),
                tex_entry(9, D2),
            ],
        });
        let pipe = layer_pipeline(&device, &layout, concat!(include_str!("shader.wgsl"), include_str!("ringan.wgsl")));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() });
        let d = new_texture(&device, 1, 1, FORMAT, SAMPLED);
        fill(&queue, &d, &[255; 4], 1, 1, 4);
        let dummy3 = lut_texture(&device, &queue, &Lut3d { id: 0, size: 2, data: vec![[0.0; 3]; 8] });
        Compositor {
            dummy: d.create_view(&Default::default()),
            dummy3,
            pipe,
            full: None,
            wait: false,
            pending: false,
            layout,
            sampler,
            slots: HashMap::new(),
            luts: HashMap::new(),
            clock: 0,
            nv12: None,
            back: None,
            small: None,
            helpers: 1,
            groups: HashMap::new(),
            scratch: None,
            blender: None,
            depth: 0,
            device,
            queue,
        }
    }
    /// GPU tanpa jendela, untuk ekspor dan tes.
    pub fn headless() -> Result<Self> {
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let ask = |fallback| {
            let o = wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, force_fallback_adapter: fallback, ..Default::default() };
            pollster::block_on(inst.request_adapter(&o))
        };
        let a = ask(false).or_else(|_| ask(true)).map_err(|e| anyhow!("Tidak ada GPU yang bisa dipakai: {e}"))?;
        let (d, q) = pollster::block_on(a.request_device(&wgpu::DeviceDescriptor { required_limits: a.limits(), ..Default::default() }))?;
        let mut c = Self::new(d, q);
        c.wait = true;
        Ok(c)
    }
    /// Tidak ada pustaka efek yang sedang ditunggu.
    pub fn ready(&self) -> bool {
        self.full.as_ref().map_or(self.single(), |f| f.get().is_some())
    }
    /// OpenGL hanya punya satu konteks: selama satu thread menyusun shader, thread lain tertahan, dan wgpu panik bila terlalu lama.
    fn single(&self) -> bool {
        self.device.adapter_info().backend == wgpu::Backend::Gl
    }
    /// Siapkan pustaka efek lebih awal bila bisa dikerjakan di belakang layar.
    pub fn preload(&mut self) {
        if !self.single() {
            self.warm();
        }
    }
    /// Mulai siapkan pustaka efek lanjutan tanpa menahan yang lain. Di OpenGL langsung diselesaikan di sini.
    pub fn warm(&mut self) -> &Arc<OnceLock<wgpu::RenderPipeline>> {
        let single = self.single();
        self.full.get_or_insert_with(|| {
            let cell = Arc::new(OnceLock::new());
            let (c, d, l) = (cell.clone(), self.device.clone(), self.layout.clone());
            let make = move || {
                c.get_or_init(|| layer_pipeline(&d, &l, concat!(include_str!("shader.wgsl"), include_str!("efek.wgsl"))));
            };
            if single {
                make();
            } else {
                std::thread::spawn(make);
            }
            cell
        })
    }

    pub fn target(&self, w: u32, h: u32) -> wgpu::Texture {
        use wgpu::TextureUsages as U;
        new_texture(&self.device, w, h, FORMAT, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC)
    }

    pub fn render(&mut self, items: &[Item], bg: [u8; 3], target: &wgpu::Texture) {
        self.tick();
        self.render_small(items, bg, target);
    }
    /// Tekstur yang lama tidak dipakai dibuang berdasarkan hitungan ini.
    pub fn tick(&mut self) {
        self.clock += 1;
    }
    /// Satu dari banyak gambar kecil pada saat yang sama: umur tekstur tidak ikut bertambah.
    pub fn render_small(&mut self, items: &[Item], bg: [u8; 3], target: &wgpu::Texture) {
        self.pending = false;
        let c = bg.map(|v| v as f64 / 255.0);
        self.paint(items, wgpu::Color { r: c[0], g: c[1], b: c[2], a: 1.0 }, target);
    }
    /// Gambar isi satu klip gabungan, atau rata-rata beberapa saat, ke tekstur miliknya.
    fn combine(&mut self, key: (u64, u32), g: &Group) {
        use wgpu::TextureUsages as U;
        let mean = g.passes.len() > 1;
        let format = if mean { SOFT } else { FORMAT };
        let fits = |t: &wgpu::Texture| (t.width(), t.height(), t.format()) == (g.w, g.h, format);
        if !self.groups.get(&key).is_some_and(|t| fits(&t.0)) {
            let t = new_texture(&self.device, g.w, g.h, format, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC);
            self.groups.insert(key, (t, 0));
            self.slots.remove(&key);
        }
        let e = self.groups.get_mut(&key).unwrap();
        e.1 = self.clock;
        let out = e.0.clone();
        self.depth += 1;
        if !mean {
            if let Some(v) = g.passes.first() {
                self.paint(v, wgpu::Color::TRANSPARENT, &out);
            }
            self.depth -= 1;
            return;
        }
        let tmp = match self.scratch.take().filter(|t| (t.width(), t.height()) == (g.w, g.h)) {
            Some(t) => t,
            None => self.target(g.w, g.h),
        };
        let d = self.device.clone();
        let b = self.blender.get_or_insert_with(|| {
            let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[tex_entry(0, wgpu::TextureViewDimension::D2)] });
            let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("rata"), source: wgpu::ShaderSource::Wgsl(include_str!("rata.wgsl").into()) });
            let one = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Constant, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
            let pipe = pipeline(&d, &layout, &m, "fs", SOFT, wgpu::PrimitiveTopology::TriangleList, Some(wgpu::BlendState { color: one, alpha: one }));
            Blender { pipe, layout }
        });
        let (pipe, bind) = (
            b.pipe.clone(),
            d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &b.layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tmp.create_view(&Default::default())) }] }),
        );
        let view = out.create_view(&Default::default());
        let k = 1.0 / g.passes.len() as f64;
        for (i, v) in g.passes.iter().enumerate() {
            self.paint(v, wgpu::Color::TRANSPARENT, &tmp);
            let mut enc = d.create_command_encoder(&Default::default());
            {
                let mut pass = begin(&mut enc, &view, (i == 0).then_some(wgpu::Color::TRANSPARENT));
                pass.set_pipeline(&pipe);
                pass.set_blend_constant(wgpu::Color { r: k, g: k, b: k, a: k });
                pass.set_bind_group(0, &bind, &[]);
                pass.draw(0..3, 0..1);
            }
            self.queue.submit([enc.finish()]);
        }
        self.scratch = Some(tmp);
        self.depth -= 1;
    }
    fn paint(&mut self, items: &[Item], bg: wgpu::Color, target: &wgpu::Texture) {
        use wgpu::TextureUsages as U;
        let full = items.iter().any(Item::heavy).then(|| {
            let (wait, f) = (self.wait, self.warm().clone());
            if wait { Some(f.wait().clone()) } else { f.get().cloned() }
        });
        self.pending |= matches!(full, Some(None));
        let full = full.flatten();
        let (w, h) = (target.width(), target.height());
        let view = target.create_view(&Default::default());
        let max = self.device.limits().max_texture_dimension_2d;
        let fits = |t: Option<&wgpu::Texture>, w: u32, h: u32| t.is_some_and(|t| (t.width(), t.height()) == (w, h));
        if items.iter().any(|i| i.reads_backdrop()) && !fits(self.back.as_ref(), w, h) {
            self.back = Some(new_texture(&self.device, w, h, FORMAT, SAMPLED));
            self.helpers += 1;
        }
        let (sw, sh) = ((w / 8).max(48), (h / 8).max(48));
        if items.iter().any(|i| i.layer.ghost > 0.0) && !fits(self.small.as_ref(), sw, sh) {
            self.small = Some(new_texture(&self.device, sw, sh, FORMAT, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING));
            self.helpers += 1;
        }
        // Urutan gambar: kunci slot, perlu salinan latar, lapisan kecil untuk latar buram, dan memakai pustaka lanjutan.
        let depth = self.depth << 56;
        let mut n: HashMap<u64, u32> = HashMap::new();
        for it in items {
            let id = it.layer.clip ^ depth;
            let k = n.entry(id).or_default();
            if let Tex::Group(g) = &it.tex {
                self.combine((id, *k), g);
            }
            *k += 1;
        }
        let mut order: Vec<((u64, u32), bool, bool, bool)> = vec![];
        let mut seen: HashMap<u64, u32> = HashMap::new();
        for it in items {
            let mut key = || {
                let n = seen.entry(it.layer.clip ^ depth).or_default();
                *n += 1;
                (it.layer.clip ^ depth, *n - 1)
            };
            let (tw, th) = it.tex.size();
            if tw == 0 || th == 0 || tw > max || th > max {
                continue;
            }
            let k = key();
            if it.layer.ghost > 0.0 {
                self.prepare(k, it, sw, sh);
                order.push((k, false, true, it.heavy()));
                let mut l = it.layer.clone();
                l.source = Source::Adjust;
                l.fx = vec![Fx { kind: FxKind::Blur, amount: 0.35 + 0.65 * l.ghost, speed: 0.0 }];
                (l.color, l.lut, l.filter, l.grade, l.stab, l.crop, l.flip_h, l.flip_v, l.scale) = (ColorAdj::default(), None, None, None, None, Crop::default(), false, false, 1.0);
                let k = key();
                self.prepare(k, &Item { layer: l, tex: Tex::Small, matte: None, lut: None, maps: None }, w, h);
                order.push((k, false, false, false));
                continue;
            }
            self.prepare(k, it, w, h);
            order.push((k, it.reads_backdrop(), false, it.heavy()));
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        let draw = |pass: &mut wgpu::RenderPass, k: &(u64, u32), heavy: bool| {
            pass.set_pipeline(full.as_ref().filter(|_| heavy).unwrap_or(&self.pipe));
            pass.set_bind_group(0, &self.slots[k].bind.as_ref().unwrap().1, &[]);
            pass.draw(0..4, 0..1);
        };
        for (k, _, _, heavy) in order.iter().filter(|o| o.2) {
            let v = self.small.as_ref().unwrap().create_view(&Default::default());
            draw(&mut begin(&mut enc, &v, Some(wgpu::Color::BLACK)), k, *heavy);
        }
        let mut clear = Some(bg);
        let main: Vec<_> = order.iter().filter(|o| !o.2).collect();
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let (mut i, mut fresh) = (0, false);
        // Setiap lapisan yang membaca latar memulai lintasan baru setelah latar disalin.
        loop {
            {
                let mut pass = begin(&mut enc, &view, clear.take());
                while i < main.len() && (fresh || !main[i].1) {
                    draw(&mut pass, &main[i].0, main[i].3);
                    fresh = false;
                    i += 1;
                }
            }
            if i >= main.len() {
                break;
            }
            enc.copy_texture_to_texture(target.as_image_copy(), self.back.as_ref().unwrap().as_image_copy(), size);
            fresh = true;
        }
        self.queue.submit([enc.finish()]);
        let c = self.clock;
        self.slots.retain(|_, s| s.used + 90 > c);
        self.luts.retain(|_, s| s.1 + 600 > c);
        self.groups.retain(|_, s| s.1 + 90 > c);
    }

    fn prepare(&mut self, key: (u64, u32), it: &Item, cw: u32, ch: u32) {
        use wgpu::TextureFormat as F;
        let (d, q) = (&self.device, &self.queue);
        let (w, h) = it.tex.size();
        let nv = matches!(it.tex, Tex::Nv12(_));
        let kind = match it.tex {
            Tex::Rgba(_) => 0u8,
            Tex::Nv12(_) => 1,
            Tex::Backdrop => 2,
            Tex::Small => 3,
            Tex::Group(_) => 4,
        };
        if self.slots.get(&key).is_none_or(|s| s.key != (w, h, kind)) {
            let slot = Slot {
                key: (w, h, kind),
                a: if kind >= 2 { new_texture(d, 1, 1, FORMAT, SAMPLED) } else { new_texture(d, w, h, if nv { F::R8Unorm } else { FORMAT }, SAMPLED) },
                b: nv.then(|| new_texture(d, w / 2, h / 2, F::Rg8Unorm, SAMPLED)),
                frame: 0,
                matte: None,
                maps: None,
                ubo: d.create_buffer(&wgpu::BufferDescriptor { label: None, size: size_of::<Uniform>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
                bind: None,
                used: 0,
            };
            self.slots.insert(key, slot);
        }
        let s = self.slots.get_mut(&key).unwrap();
        s.used = self.clock;
        if s.frame != it.tex.id() {
            match &it.tex {
                Tex::Rgba(f) => fill(q, &s.a, &f.data, w, h, 4),
                Tex::Nv12(f) => {
                    let n = (w * h) as usize;
                    fill(q, &s.a, &f.data[..n], w, h, 1);
                    fill(q, s.b.as_ref().unwrap(), &f.data[n..], w / 2, h / 2, 2);
                }
                _ => {}
            }
            s.frame = it.tex.id();
        }
        let matte = it.matte.as_ref().filter(|_| it.layer.needs_matte());
        if let Some(m) = matte {
            if s.matte.as_ref().is_none_or(|x| (x.0, x.1) != (m.w, m.h)) {
                s.matte = Some((m.w, m.h, 0, new_texture(d, m.w, m.h, FORMAT, SAMPLED)));
                s.bind = None;
            }
            let x = s.matte.as_mut().unwrap();
            if x.2 != m.id {
                fill(q, &x.3, &m.data, m.w, m.h, 4);
                x.2 = m.id;
            }
        }
        if let Some(m) = &it.maps {
            if s.maps.as_ref().is_none_or(|x| x.0 != (m.w, m.h)) {
                s.maps = Some(((m.w, m.h), 0, [F::Rgba16Float, FORMAT, FORMAT].map(|f| new_texture(d, m.w, m.h, f, SAMPLED))));
                s.bind = None;
            }
            let x = s.maps.as_mut().unwrap();
            if x.1 != m.id {
                fill(q, &x.2[0], bytemuck::cast_slice(&m.warp), m.w, m.h, 8);
                fill(q, &x.2[1], &m.tint, m.w, m.h, 4);
                fill(q, &x.2[2], &m.touch, m.w, m.h, 4);
                x.1 = m.id;
            }
        }
        let lut = it.lut.as_ref().map(|l| &l.0);
        let lid = lut.map_or(0, |l| l.id);
        // Hanya lapisan yang memakai tekstur bantu yang perlu diikat ulang saat ukurannya berubah.
        let gen_id = if kind == 2 || kind == 3 || it.reads_backdrop() { self.helpers } else { 0 };
        if let Some(l) = lut {
            self.luts.entry(l.id).or_insert_with(|| (lut_texture(d, q, l), 0)).1 = self.clock;
        }
        if s.bind.as_ref().is_none_or(|b| b.0 != (lid, gen_id)) {
            let v = |t: &wgpu::Texture| t.create_view(&Default::default());
            let a = match kind {
                2 => v(self.back.as_ref().unwrap()),
                3 => v(self.small.as_ref().unwrap()),
                4 => v(&self.groups[&key].0),
                _ => v(&s.a),
            };
            let (b, m) = (s.b.as_ref().map(v), s.matte.as_ref().map(|m| v(&m.3)));
            let back = self.back.as_ref().filter(|_| gen_id > 0).map(v);
            let maps = s.maps.as_ref().map(|m| m.2.each_ref().map(v));
            let map = |i: usize| maps.as_ref().map_or(&self.dummy, |m| &m[i]);
            let e = |binding, view| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) };
            let g = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: s.ubo.as_entire_binding() },
                    e(1, &a),
                    e(2, b.as_ref().unwrap_or(&self.dummy)),
                    e(3, m.as_ref().unwrap_or(&self.dummy)),
                    e(4, self.luts.get(&lid).map_or(&self.dummy3, |l| &l.0)),
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    e(6, back.as_ref().unwrap_or(&self.dummy)),
                    e(7, map(0)),
                    e(8, map(1)),
                    e(9, map(2)),
                ],
            });
            s.bind = Some(((lid, gen_id), g));
        }
        let un = uniform(it, cw, ch, nv, matte.is_some(), lut.map_or(2, |l| l.size));
        q.write_buffer(&s.ubo, 0, bytemuck::bytes_of(&un));
    }

    /// Ubah gambar RGBA menjadi bidang Y dan UV lalu salin ke `buf`.
    pub fn to_nv12(&mut self, src: &wgpu::Texture, y: &wgpu::Texture, uv: &wgpu::Texture, buf: &wgpu::Buffer) {
        let d = &self.device;
        let (w, h) = (src.width(), src.height());
        let p = self.nv12.get_or_insert_with(|| {
            let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[tex_entry(0, wgpu::TextureViewDimension::D2), samp_entry(1)] });
            let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("nv12"), source: wgpu::ShaderSource::Wgsl(include_str!("nv12.wgsl").into()) });
            let t = wgpu::PrimitiveTopology::TriangleList;
            Nv12Pass { y: pipeline(d, &layout, &m, "luma", wgpu::TextureFormat::R8Unorm, t, None), uv: pipeline(d, &layout, &m, "chroma", wgpu::TextureFormat::Rg8Unorm, t, None), layout }
        });
        let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &p.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src.create_view(&Default::default())) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        let mut enc = d.create_command_encoder(&Default::default());
        for (pipe, t) in [(&p.y, y), (&p.uv, uv)] {
            let view = t.create_view(&Default::default());
            let mut pass = begin(&mut enc, &view, Some(wgpu::Color::BLACK));
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        let stride = align(w);
        for (t, offset, tw, th) in [(y, 0, w, h), (uv, stride as u64 * h as u64, w / 2, h / 2)] {
            enc.copy_texture_to_buffer(
                t.as_image_copy(),
                wgpu::TexelCopyBufferInfo { buffer: buf, layout: wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(stride), rows_per_image: Some(th) } },
                wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
            );
        }
        self.queue.submit([enc.finish()]);
    }

    /// Baca balik gambar RGBA (untuk tes dan gambar sampul).
    pub fn read(&self, t: &wgpu::Texture) -> Result<Vec<u8>> {
        let (w, h) = (t.width(), t.height());
        let stride = align(w * 4);
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: stride as u64 * h as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        buf.map_async(wgpu::MapMode::Read, .., |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        let m = buf.get_mapped_range(..).map_err(|e| anyhow!("{e}"))?;
        Ok(m.chunks(stride as usize).flat_map(|r| r[..w as usize * 4].iter().copied()).collect())
    }
}

pub fn align(v: u32) -> u32 {
    v.div_ceil(256) * 256
}

fn begin<'a>(enc: &'a mut wgpu::CommandEncoder, view: &wgpu::TextureView, clear: Option<wgpu::Color>) -> wgpu::RenderPass<'a> {
    let load = clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear);
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load, store: wgpu::StoreOp::Store } })],
        ..Default::default()
    })
}

fn lut_texture(d: &wgpu::Device, q: &wgpu::Queue, l: &Lut3d) -> wgpu::TextureView {
    let px: Vec<u16> = l.data.iter().flat_map(|c| [half(c[0]), half(c[1]), half(c[2]), half(1.0)]).collect();
    d.create_texture_with_data(
        q,
        &wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: l.size, height: l.size, depth_or_array_layers: l.size },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: SAMPLED,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytemuck::cast_slice(&px),
    )
    .create_view(&Default::default())
}

pub fn layer_pipeline(d: &wgpu::Device, l: &wgpu::BindGroupLayout, src: &str) -> wgpu::RenderPipeline {
    let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("lapisan"), source: wgpu::ShaderSource::Wgsl(src.into()) });
    pipeline(d, l, &m, "fs", FORMAT, wgpu::PrimitiveTopology::TriangleStrip, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING))
}

fn pipeline(d: &wgpu::Device, l: &wgpu::BindGroupLayout, m: &wgpu::ShaderModule, fs: &str, format: wgpu::TextureFormat, topology: wgpu::PrimitiveTopology, blend: Option<wgpu::BlendState>) -> wgpu::RenderPipeline {
    let layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(l)], immediate_size: 0 });
    d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: wgpu::VertexState { module: m, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState { topology, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module: m, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })] }),
        multiview_mask: None,
        cache: None,
    })
}

/// Ukuran lapisan dalam piksel kanvas (sebelum rotasi).
pub fn layer_size(l: &Layer, tex: (u32, u32), cw: u32, ch: u32) -> (f32, f32) {
    let (w, h) = whole_size(l, tex, cw, ch);
    (w * l.stretch.0, h * l.stretch.1)
}
fn whole_size(l: &Layer, tex: (u32, u32), cw: u32, ch: u32) -> (f32, f32) {
    match &l.source {
        Source::Adjust => (cw as f32, ch as f32),
        Source::Group(_) => (cw as f32 * l.scale, ch as f32 * l.scale),
        Source::Text(_) => {
            let k = l.scale / crate::text::raster_scale(l.scale);
            (tex.0 as f32 * k, tex.1 as f32 * k)
        }
        Source::Media { media, .. } => {
            let a = if media.height > 0 { media.width as f32 / media.height as f32 } else { tex.0 as f32 / tex.1 as f32 };
            let (w, h) = fitted(cw as f32 / ch as f32, a, l.crop);
            (w * cw as f32 * l.scale, h * ch as f32 * l.scale)
        }
    }
}

fn uniform(it: &Item, cw: u32, ch: u32, nv: bool, matte: bool, lut: u32) -> Uniform {
    let l = &it.layer;
    let (cwf, chf) = (cw as f32, ch as f32);
    let (tw, th) = it.tex.size();
    let (w, h) = layer_size(l, (tw, th), cw, ch);
    let (cx, cy) = ((0.5 + l.x) * cwf, (0.5 + l.y) * chf);
    let (s, c) = l.rotation.to_radians().sin_cos();
    // Sudut kiri atas dan dua vektor sisi.
    let (ax, ay, bx, by) = (w * c, w * s, -h * s, h * c);
    let (ox, oy) = (cx - (ax + bx) / 2.0, cy - (ay + by) / 2.0);
    let text = matches!(l.source, Source::Text(_));
    let grow = if text && l.fx.iter().any(|f| matches!(f.kind, FxKind::Blur | FxKind::MotionBlur | FxKind::ZoomBlur | FxKind::Glow | FxKind::RgbSplit | FxKind::Glitch | FxKind::VBlur | FxKind::SpinBlur | FxKind::FocusPulse | FxKind::Swirl | FxKind::Shatter | FxKind::Ripple)) { 0.6 } else if text { 1e-4 } else { 0.0 };
    let crop = if text { [0.0, 0.0, 1.0, 1.0] } else { [l.crop.left, l.crop.top, 1.0 - l.crop.right, 1.0 - l.crop.bottom] };
    let mut st = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]];
    if let Some([dx, dy, ang, sc]) = l.stab {
        // Kebalikan dari geser+putar+skala, dengan rasio gambar.
        let a = tw as f32 / th.max(1) as f32;
        let (sn, cs) = (-ang).sin_cos();
        let k = 1.0 / sc.max(0.01);
        let (m00, m01, m10, m11) = (cs * k, -sn * k / a, sn * k * a, cs * k);
        st = [[m00, m01, -(m00 * dx + m01 * dy), 0.0], [m10, m11, -(m10 * dx + m11 * dy), 0.0]];
    }
    let shrink = (tw as f32 * (crop[2] - crop[0]) / w.max(1.0)).max(th as f32 * (crop[3] - crop[1]) / h.max(1.0));
    let taps = if shrink > 1.6 { (shrink / 1.5).ceil().clamp(2.0, 5.0) } else { 1.0 };
    let col = &l.color;
    let key = l.chroma.unwrap_or_default();
    let k = key.color.map(|v| v as f32 / 255.0);
    let m = l.mask.unwrap_or_default();
    let shape = l.mask.map_or(0.0, |m| match m.shape {
        MaskShape::Ellipse => 1.0,
        MaskShape::Rectangle => 2.0,
        MaskShape::Linear => 3.0,
        MaskShape::Mirror => 4.0,
        MaskShape::Heart => 5.0,
        MaskShape::Star => 6.0,
    });
    let (wk, wp) = match l.wipe {
        Wipe::None => (0.0, 0.0),
        Wipe::Left(p) => (1.0, p),
        Wipe::Up(p) => (2.0, p),
        Wipe::Circle(p) => (3.0, p),
        Wipe::Right(p) => (4.0, p),
        Wipe::Down(p) => (5.0, p),
        Wipe::Split(p) => (6.0, p),
        Wipe::Clock(p) => (7.0, p),
        Wipe::Blinds(p) => (8.0, p),
        Wipe::Diagonal(p) => (9.0, p),
        Wipe::Star(p) => (10.0, p),
        Wipe::Shape(n, p) => (n as f32, p),
    };
    let f = |b: bool| if b { 1.0 } else { 0.0 };
    let mut fx = [[0.0; 4]; 5];
    for (o, e) in fx.iter_mut().zip(&l.fx) {
        *o = [e.kind as u8 as f32 + 1.0, e.amount.clamp(0.0, 1.0), e.speed, l.time];
    }
    let fig = &l.figure;
    let paint = fig.paint.as_ref().filter(|p| it.maps.is_some() && !p.is_empty());
    let brush = paint.map_or(0.0, |p| if p.keeps() { 1.0 } else { 2.0 });
    let mode = if !matte && paint.is_none() {
        0.0
    } else if l.bg_blur > 0.0 && !l.remove_bg {
        2.0
    } else if l.remove_bg || paint.is_some() {
        1.0
    } else {
        0.0
    };
    let most = |f: fn(&Beauty) -> f32| fig.faces.iter().map(f).fold(0.0, f32::max);
    let hide = most(|b| b.hide) * if fig.faces.iter().any(|b| b.mosaic && b.hide > 0.0) { -1.0 } else { 1.0 };
    let lamp = l.relight.unwrap_or(Relight { amount: 0.0, dim: 0.0, ..Default::default() });
    let line = l.cutout.map_or([0.0; 4], |o| [o.color[0] as f32 / 255.0, o.color[1] as f32 / 255.0, o.color[2] as f32 / 255.0, o.width]);
    Uniform([
        [ax / cwf, bx / cwf, ox / cwf, 0.0],
        [ay / chf, by / chf, oy / chf, 0.0],
        crop,
        st[0],
        st[1],
        [col.exposure, col.contrast, col.saturation, col.temperature],
        [col.tint, col.highlights, col.shadows, col.vignette],
        [col.sharpen, l.denoise, it.lut.as_ref().map_or(0.0, |l| l.1), l.opacity],
        [k[0], k[1], k[2], f(l.chroma.is_some())],
        [key.similarity, key.smoothness, key.spill, 0.0],
        [m.x, m.y, m.width, m.height],
        [m.rotation.to_radians(), m.feather, f(m.invert), shape],
        [wk, wp, grow, cwf / chf],
        [f(nv), f(matte), f(l.flip_h), taps],
        [1.0 / tw as f32, 1.0 / th as f32, w / h.max(0.001), lut as f32],
        fx[0],
        fx[1],
        fx[2],
        fx[3],
        fx[4],
        [l.blend as u8 as f32, l.skin, mode, l.bg_blur],
        line,
        [cwf, chf, (h / chf).max(1e-4), f(l.wipe_local)],
        [col.brightness, col.brilliance, col.hue, col.fade],
        [col.grain, col.hdr, l.time, f(l.flip_v)],
        [lamp.x, lamp.y, lamp.amount, lamp.radius],
        [lamp.color[0] as f32 / 255.0, lamp.color[1] as f32 / 255.0, lamp.color[2] as f32 / 255.0, lamp.dim],
        [l.skin_bright, l.skin_tone, f(it.maps.is_some()), most(|b| b.blemish)],
        [fig.body.muscle, brush, hide, key.shadow],
    ])
}
