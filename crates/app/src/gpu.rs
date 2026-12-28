//! Menggambar isi jendela lewat Direct3D 11.
//!
//! Direct3D 11 ada di semua Windows 10 dan 11. Yang dipakai kartu grafis yang
//! mengurus layar, jadi di laptop dengan dua kartu grafis yang besar tetap
//! tidur. Kalau kartu grafisnya tidak bisa dipakai, Windows menggambarnya
//! dengan prosesor.
//!
//! Satu penggambar bisa dipakai bergantian untuk beberapa jendela. Tiap jendela
//! punya [`Surface`] sendiri, sedangkan gambar dan hurufnya dipakai bersama.

use std::collections::HashMap;
use std::mem::{offset_of, size_of, size_of_val};

use egui::epaint::textures::{TextureFilter, TextureOptions, TextureWrapMode, TexturesDelta};
use egui::epaint::{ClippedPrimitive, ImageData, ImageDelta, Primitive, Vertex};
use egui::{Color32, ColorImage, Rect, TextureId};
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_MWA_NO_ALT_ENTER, DXGI_MWA_NO_WINDOW_CHANGES, DXGI_PRESENT, DXGI_RGBA, DXGI_SCALING_NONE,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIDevice1, IDXGIDevice3, IDXGIFactory2,
    IDXGISwapChain1,
};
use windows::core::{IUnknown, Interface, PCSTR, Result, s};

/// Hasil susunan `assets/gambar/gambar.hlsl`.
const CORNER: &[u8] = include_bytes!("../assets/gambar/sudut.bin");
const PIXEL: &[u8] = include_bytes!("../assets/gambar/piksel.bin");

/// Kalau variabel lingkungan ini ada, kartu grafisnya dianggap tidak bisa
/// dipakai. Untuk pemeriksaan.
const ENV_NONE: &str = "BFTX_MUSIK_TANPA_GRAFIS";

/// Isi terkecil tiap penampung segitiga, dalam bita. Kalau kurang, ukurannya
/// dilipatduakan sampai cukup.
const SMALLEST_BUFFER: usize = 64 * 1024;
/// Gambar yang disiapkan untuk layar: satu tampil, satu sedang digambar.
const BUFFERS: u32 = 2;

/// Penggambar jendela, atau satu gambar di memori.
pub struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    /// Yang sedang digambari.
    surface: Surface,
    corner: ID3D11VertexShader,
    pixel: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    /// Ukuran jendela dalam titik, untuk [`CORNER`].
    window: ID3D11Buffer,
    window_size: [f32; 4],
    corners: Buffer,
    indices: Buffer,
    pictures: HashMap<TextureId, Picture>,
    samplers: HashMap<TextureOptions, ID3D11SamplerState>,
    card: String,
    level: D3D_FEATURE_LEVEL,
}

/// Tempat hasil gambarnya: isi satu jendela, atau gambar di memori.
#[derive(Default)]
pub struct Surface {
    /// Kosong kalau yang digambar bukan jendela.
    screen: Option<IDXGISwapChain1>,
    canvas: Option<ID3D11Texture2D>,
    target: Option<ID3D11RenderTargetView>,
    size: [u32; 2],
    /// Warna yang terakhir dipasang di belakang gambarnya.
    behind: Option<Color32>,
    /// Yang menampilkan gambar jendela tembus pandang.
    glass: Option<Glass>,
}

/// Penyusun layar Windows (DirectComposition), yang menampilkan gambar tembus
/// pandang di jendelanya. Tidak ditanya apa-apa lagi, tetapi gambarnya hilang
/// kalau ini dilepas.
struct Glass {
    _composer: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

/// Satu gambar egui di kartu grafis.
struct Picture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    options: TextureOptions,
}

impl Gpu {
    /// Penggambar jendela `window` yang isinya `size` piksel. Kalau ada yang
    /// gagal dengan kartu grafisnya, yang menggambar prosesor.
    pub fn for_window(window: HWND, size: [u32; 2]) -> Result<Gpu> {
        if std::env::var_os(ENV_NONE).is_some() {
            return Err(windows::core::Error::new(E_FAIL, "dimatikan untuk pemeriksaan"));
        }
        Gpu::with(D3D_DRIVER_TYPE_HARDWARE, window, size).or_else(|_| Gpu::with(D3D_DRIVER_TYPE_WARP, window, size))
    }

    fn with(kind: D3D_DRIVER_TYPE, window: HWND, size: [u32; 2]) -> Result<Gpu> {
        let (device, context, level) = device(kind)?;
        let shown = DXGI_SWAP_CHAIN_DESC1 {
            // Selama ukurannya ditarik, gambar lama tetap di pojok kiri atas,
            // tidak ikut melar.
            Scaling: DXGI_SCALING_NONE,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..swap_chain(size)
        };
        // Aman: jendelanya hidup lebih lama daripada penggambarnya.
        let screen = unsafe {
            // Satu bingkai saja yang boleh antre, supaya klik cepat terlihat.
            let _ = device.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1);
            let factory = factory(&device)?;
            let screen = factory.CreateSwapChainForHwnd(&device, window, &shown, None, None)?;
            let _ = factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
            screen
        };
        Gpu::new(device, context, level, Some(screen), size)
    }

    /// Tempat gambar tembus pandang untuk `window`, yang dibuat dengan
    /// WS_EX_NOREDIRECTIONBITMAP. Bagian yang tidak digambari memperlihatkan
    /// jendela di belakangnya. Dipakai lewat [`Gpu::turn_to`].
    pub fn see_through(&self, window: HWND, size: [u32; 2]) -> Result<Surface> {
        let shown = DXGI_SWAP_CHAIN_DESC1 {
            // Satu-satunya cara yang diterima DirectComposition. Tidak terlihat
            // bedanya, karena gambarnya selalu seukuran jendelanya.
            Scaling: DXGI_SCALING_STRETCH,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            ..swap_chain(size)
        };
        // Aman: jendelanya hidup lebih lama daripada tempat gambarnya.
        unsafe {
            let screen = factory(&self.device)?.CreateSwapChainForComposition(&self.device, &shown, None)?;
            let composer: IDCompositionDevice = DCompositionCreateDevice2(None::<&IUnknown>)?;
            let target = composer.CreateTargetForHwnd(window, true)?;
            let visual = composer.CreateVisual()?;
            visual.SetContent(&screen)?;
            target.SetRoot(&visual)?;
            composer.Commit()?;
            let glass = Glass { _composer: composer, _target: target, _visual: visual };
            Ok(Surface { screen: Some(screen), glass: Some(glass), ..Default::default() })
        }
    }

    /// Mulai sekarang menggambar di `surface`. Mengembalikan yang digambari
    /// sampai sekarang. Gambar terakhirnya tetap tampil di jendelanya.
    pub fn turn_to(&mut self, surface: Surface) -> Surface {
        // Aman: melepas gambar yang masih terpasang.
        unsafe { self.context.ClearState() };
        std::mem::replace(&mut self.surface, surface)
    }

    /// Melepas gambar jendela lain yang sedang tidak digambari.
    pub fn empty(&mut self, surface: &mut Surface) {
        std::mem::swap(&mut self.surface, surface);
        // Kalau gagal, gambarnya hanya tetap di memori.
        let _ = self.resize([1, 1]);
        std::mem::swap(&mut self.surface, surface);
    }

    /// Penggambar gambar seluas `size` piksel di memori, dengan prosesor.
    /// Dibaca lagi dengan [`Gpu::read`].
    pub fn in_memory(size: [u32; 2]) -> Result<Gpu> {
        let (device, context, level) = device(D3D_DRIVER_TYPE_WARP)?;
        Gpu::new(device, context, level, None, size)
    }

    fn new(
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        level: D3D_FEATURE_LEVEL,
        screen: Option<IDXGISwapChain1>,
        size: [u32; 2],
    ) -> Result<Gpu> {
        let (mut corner, mut pixel, mut layout, mut blend, mut raster) = (None, None, None, None, None);
        let element = |name: PCSTR, format: DXGI_FORMAT, offset: usize| D3D11_INPUT_ELEMENT_DESC {
            SemanticName: name,
            Format: format,
            AlignedByteOffset: offset as u32,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            ..Default::default()
        };
        let elements = [
            element(s!("POSITION"), DXGI_FORMAT_R32G32_FLOAT, offset_of!(Vertex, pos)),
            element(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, offset_of!(Vertex, uv)),
            element(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, offset_of!(Vertex, color)),
        ];
        let mut over = D3D11_BLEND_DESC::default();
        over.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_INV_DEST_ALPHA,
            DestBlendAlpha: D3D11_BLEND_ONE,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        let both_sides = D3D11_RASTERIZER_DESC {
            FillMode: D3D11_FILL_SOLID,
            CullMode: D3D11_CULL_NONE,
            DepthClipEnable: true.into(),
            ScissorEnable: true.into(),
            ..Default::default()
        };
        // Aman: semua keterangan dan penampungnya hidup selama panggilan ini.
        unsafe {
            device.CreateVertexShader(CORNER, None, Some(&mut corner))?;
            device.CreatePixelShader(PIXEL, None, Some(&mut pixel))?;
            device.CreateInputLayout(&elements, CORNER, Some(&mut layout))?;
            device.CreateBlendState(&over, Some(&mut blend))?;
            device.CreateRasterizerState(&both_sides, Some(&mut raster))?;
        }
        let window = buffer(&device, size_of::<[f32; 4]>(), D3D11_BIND_CONSTANT_BUFFER, D3D11_USAGE_DEFAULT)?;
        let card = card(&device).unwrap_or_default();
        let mut gpu = Gpu {
            surface: Surface { screen, ..Default::default() },
            corner: made(corner)?,
            pixel: made(pixel)?,
            layout: made(layout)?,
            blend: made(blend)?,
            raster: made(raster)?,
            window,
            window_size: [0.0; 4],
            corners: Buffer::new(D3D11_BIND_VERTEX_BUFFER),
            indices: Buffer::new(D3D11_BIND_INDEX_BUFFER),
            pictures: HashMap::new(),
            samplers: HashMap::new(),
            card,
            level,
            device,
            context,
        };
        gpu.resize(size)?;
        Ok(gpu)
    }

    /// Kartu grafis yang dipakai dan versi drivernya.
    pub fn card(&self) -> &str {
        &self.card
    }

    /// Sisi gambar terpanjang yang bisa dipakai kartu grafis ini.
    pub fn longest_side(&self) -> usize {
        if self.level.0 >= D3D_FEATURE_LEVEL_11_0.0 { 16384 } else { 8192 }
    }

    /// Menyesuaikan gambar dengan isi jendela seluas `size` piksel.
    pub fn resize(&mut self, size: [u32; 2]) -> Result<()> {
        let size = size.map(|side| side.max(1));
        let surface = &mut self.surface;
        if size == surface.size && surface.target.is_some() {
            return Ok(());
        }
        // Gambar lamanya harus dilepas semua sebelum ukurannya berganti.
        surface.target = None;
        surface.canvas = None;
        let mut target = None;
        // Aman: tidak ada lagi yang memakai gambar lamanya.
        unsafe {
            self.context.ClearState();
            let canvas: ID3D11Texture2D = match &surface.screen {
                Some(screen) => {
                    screen.ResizeBuffers(0, size[0], size[1], DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                    screen.GetBuffer(0)?
                }
                None => texture(&self.device, size, D3D11_USAGE_DEFAULT, D3D11_BIND_RENDER_TARGET, None)?,
            };
            self.device.CreateRenderTargetView(&canvas, None, Some(&mut target))?;
            surface.canvas = Some(canvas);
        }
        surface.target = Some(made(target)?);
        surface.size = size;
        Ok(())
    }

    /// Menerima gambar baru dan yang berubah dari egui. Yang gagal diterima
    /// tetap di `delta`, untuk dicoba lagi. Yang sudah tidak dipakai dibuang
    /// dengan [`Gpu::free`] sesudah bingkainya digambar.
    pub fn receive(&mut self, delta: &mut TexturesDelta) -> Result<()> {
        while let Some((&id, changes)) = delta.set.iter().next() {
            for change in changes {
                self.receive_one(id, change)?;
            }
            delta.set.remove(&id);
        }
        Ok(())
    }

    pub fn free(&mut self, delta: &mut TexturesDelta) {
        for id in delta.free.drain() {
            self.pictures.remove(&id);
        }
    }

    fn receive_one(&mut self, id: TextureId, change: &ImageDelta) -> Result<()> {
        let ImageData::Color(image) = &change.image;
        let [width, height] = image.resolution().map(|side| side as u32);
        if width == 0 || height == 0 {
            return Ok(());
        }
        if !self.samplers.contains_key(&change.options) {
            self.samplers.insert(change.options, sampler(&self.device, change.options)?);
        }
        let (pixels, row) = (image.as_raw(), 4 * width);
        if let Some([left, top]) = change.pos {
            let Some(picture) = self.pictures.get_mut(&id) else { return Ok(()) };
            let (left, top) = (left as u32, top as u32);
            let part = D3D11_BOX { left, top, front: 0, right: left + width, bottom: top + height, back: 1 };
            // Aman: `pixels` berisi `height` baris sepanjang `row`.
            unsafe {
                self.context.UpdateSubresource(&picture.texture, 0, Some(&part), pixels.as_ptr().cast(), row, 0);
            }
            picture.options = change.options;
            return Ok(());
        }
        let content = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: row, SysMemSlicePitch: 0 };
        let size = [width, height];
        let texture = texture(&self.device, size, D3D11_USAGE_DEFAULT, D3D11_BIND_SHADER_RESOURCE, Some(&content))?;
        let mut view = None;
        // Aman: gambarnya baru saja dibuat.
        unsafe { self.device.CreateShaderResourceView(&texture, None, Some(&mut view))? };
        self.pictures.insert(id, Picture { texture, view: made(view)?, options: change.options });
        Ok(())
    }

    /// Menggambar `shapes` di atas warna `background`. `scale` jumlah piksel
    /// per titik.
    pub fn draw(&mut self, scale: f32, background: Color32, shapes: &[ClippedPrimitive]) -> Result<()> {
        let Some(target) = self.surface.target.clone() else { return Ok(()) };
        let meshes = || {
            shapes.iter().filter_map(|shape| match &shape.primitive {
                Primitive::Mesh(mesh) if !mesh.indices.is_empty() => Some((shape.clip_rect, mesh)),
                _ => None,
            })
        };
        let filled = meshes().next().is_some();
        if filled {
            self.corners.fill(&self.device, &self.context, meshes().map(|(_, mesh)| bytes(&mesh.vertices)))?;
            self.indices.fill(&self.device, &self.context, meshes().map(|(_, mesh)| bytes(&mesh.indices)))?;
        }
        let [width, height] = self.surface.size.map(|side| side as f32);
        let window_size = [width / scale, height / scale, 0.0, 0.0];
        let whole = D3D11_VIEWPORT { Width: width, Height: height, MaxDepth: 1.0, ..Default::default() };
        // Aman: semua yang dipasang hidup sampai gambarnya selesai.
        unsafe {
            if self.window_size != window_size {
                self.window_size = window_size;
                self.context.UpdateSubresource(&self.window, 0, None, window_size.as_ptr().cast(), 0, 0);
            }
            self.context.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            self.context.ClearRenderTargetView(&target, &background.to_normalized_gamma_f32());
            if !filled {
                return Ok(());
            }
            self.context.OMSetBlendState(&self.blend, None, u32::MAX);
            self.context.RSSetState(&self.raster);
            self.context.RSSetViewports(Some(&[whole]));
            self.context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.IASetInputLayout(&self.layout);
            let (stride, offset) = (size_of::<Vertex>() as u32, 0);
            self.context.IASetVertexBuffers(0, 1, Some(&self.corners.buffer), Some(&stride), Some(&offset));
            self.context.IASetIndexBuffer(self.indices.buffer.as_ref(), DXGI_FORMAT_R32_UINT, 0);
            self.context.VSSetShader(&self.corner, None);
            self.context.VSSetConstantBuffers(0, Some(&[Some(self.window.clone())]));
            self.context.PSSetShader(&self.pixel, None);
        }
        let (mut first_index, mut first_corner) = (0, 0);
        let (mut picture_now, mut options_now) = (None, None);
        for (clip, mesh) in meshes() {
            let (index, corner) = (first_index, first_corner);
            first_index += mesh.indices.len() as u32;
            first_corner += mesh.vertices.len() as i32;
            let Some(area) = clip_area(clip, scale, self.surface.size) else { continue };
            let Some(picture) = self.pictures.get(&mesh.texture_id) else { continue };
            // Aman: sama seperti di atas.
            unsafe {
                if picture_now != Some(mesh.texture_id) {
                    picture_now = Some(mesh.texture_id);
                    self.context.PSSetShaderResources(0, Some(&[Some(picture.view.clone())]));
                }
                if options_now != Some(picture.options) {
                    options_now = Some(picture.options);
                    self.context.PSSetSamplers(0, Some(&[self.samplers.get(&picture.options).cloned()]));
                }
                self.context.RSSetScissorRects(Some(&[area]));
                self.context.DrawIndexed(mesh.indices.len() as u32, index, corner);
            }
        }
        Ok(())
    }

    /// Menampilkan yang sudah digambar di layar, bersamaan dengan penyegaran
    /// layar berikutnya.
    pub fn show(&mut self, background: Color32) -> Result<()> {
        let Surface { screen: Some(screen), behind, .. } = &mut self.surface else { return Ok(()) };
        // Aman: gambarnya sudah selesai disusun.
        unsafe {
            if *behind != Some(background) {
                *behind = Some(background);
                let [r, g, b, a] = background.to_normalized_gamma_f32();
                let _ = screen.SetBackgroundColor(&DXGI_RGBA { r, g, b, a });
            }
            screen.Present(1, DXGI_PRESENT(0)).ok()?;
        }
        Ok(())
    }

    /// Sebab kartu grafisnya terputus, kalau memang terputus.
    pub fn lost(&self) -> Option<windows::core::Error> {
        // Aman: hanya bertanya.
        unsafe { self.device.GetDeviceRemovedReason() }.err()
    }

    /// Melepas memori sementara milik driver, selama jendelanya tidak tampil.
    /// `empty` juga melepas gambar jendelanya, sampai digambar lagi.
    pub fn rest(&mut self, empty: bool) {
        if empty {
            // Kalau gagal, gambarnya hanya tetap di memori.
            let _ = self.resize([1, 1]);
        }
        if let Ok(device) = self.device.cast::<IDXGIDevice3>() {
            // Aman: yang masih dipakai tidak ikut dilepas.
            unsafe {
                self.context.ClearState();
                self.context.Flush();
                device.Trim();
            }
        }
    }

    /// Yang terakhir digambar, sebelum ditampilkan.
    pub fn read(&self) -> Result<ColorImage> {
        let canvas = made(self.surface.canvas.clone())?;
        let copy = texture(&self.device, self.surface.size, D3D11_USAGE_STAGING, D3D11_BIND_FLAG(0), None)?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let [width, height] = self.surface.size.map(|side| side as usize);
        let mut pixels = Vec::with_capacity(4 * width * height);
        // Aman: tiap baris dibaca selebar gambarnya, dari letak yang diberikan
        // Direct3D.
        unsafe {
            self.context.CopyResource(&copy, &canvas);
            self.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for row in 0..height {
                let start = mapped.pData.cast::<u8>().add(row * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start, 4 * width));
            }
            self.context.Unmap(&copy, 0);
        }
        if self.surface.glass.is_none() {
            // Yang tampil di layar tidak tembus pandang.
            pixels.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = u8::MAX);
        }
        Ok(ColorImage::from_rgba_premultiplied([width, height], &pixels))
    }
}

/// Penampung segitiga yang diisi ulang tiap bingkai.
struct Buffer {
    buffer: Option<ID3D11Buffer>,
    room: usize,
    kind: D3D11_BIND_FLAG,
}

impl Buffer {
    fn new(kind: D3D11_BIND_FLAG) -> Buffer {
        Buffer { buffer: None, room: 0, kind }
    }

    /// Mengisi penampungnya dengan `parts`, berurutan.
    fn fill<'a>(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        parts: impl Iterator<Item = &'a [u8]> + Clone,
    ) -> Result<()> {
        let needed: usize = parts.clone().map(<[u8]>::len).sum();
        let buffer = match self.buffer.take().filter(|_| needed <= self.room) {
            Some(buffer) => buffer,
            None => {
                self.room = needed.next_power_of_two().max(SMALLEST_BUFFER);
                buffer(device, self.room, self.kind, D3D11_USAGE_DYNAMIC)?
            }
        };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // Aman: penampungnya cukup untuk semua bagian.
        unsafe {
            context.Map(&buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            let mut at = mapped.pData.cast::<u8>();
            for part in parts {
                at.copy_from_nonoverlapping(part.as_ptr(), part.len());
                at = at.add(part.len());
            }
            context.Unmap(&buffer, 0);
        }
        self.buffer = Some(buffer);
        Ok(())
    }
}

/// Isi `values` sebagai bita.
fn bytes<T: Plain>(values: &[T]) -> &[u8] {
    // Aman: `Plain` hanya untuk jenis tanpa sela di antara isinya.
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}

/// Jenis yang seluruh bitanya berisi angka.
trait Plain {}
impl Plain for u32 {}
impl Plain for Vertex {}
const _: () = assert!(size_of::<Vertex>() == 4 * size_of::<f32>() + size_of::<Color32>());

/// Bagian layar yang boleh digambari, dalam piksel. `None` kalau kosong.
fn clip_area(clip: Rect, scale: f32, [width, height]: [u32; 2]) -> Option<RECT> {
    let place = |at: f32, longest: u32| (at * scale).round().clamp(0.0, longest as f32) as i32;
    let area = RECT {
        left: place(clip.min.x, width),
        top: place(clip.min.y, height),
        right: place(clip.max.x, width),
        bottom: place(clip.max.y, height),
    };
    (area.left < area.right && area.top < area.bottom).then_some(area)
}

/// Keterangan yang sama untuk gambar semua jendela.
fn swap_chain([width, height]: [u32; 2]) -> DXGI_SWAP_CHAIN_DESC1 {
    DXGI_SWAP_CHAIN_DESC1 {
        Width: width.max(1),
        Height: height.max(1),
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: BUFFERS,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        ..Default::default()
    }
}

fn factory(device: &ID3D11Device) -> Result<IDXGIFactory2> {
    // Aman: hanya bertanya dari mana kartu grafisnya.
    unsafe { device.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent() }
}

fn device(kind: D3D_DRIVER_TYPE) -> Result<(ID3D11Device, ID3D11DeviceContext, D3D_FEATURE_LEVEL)> {
    let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
    let (mut device, mut context, mut level) = (None, None, D3D_FEATURE_LEVEL::default());
    // Aman: semua penampungnya hidup selama panggilan ini.
    unsafe {
        D3D11CreateDevice(
            None::<&IDXGIAdapter>,
            kind,
            HMODULE::default(),
            // Hanya dipakai dari utas jendela.
            D3D11_CREATE_DEVICE_SINGLETHREADED,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            Some(&mut level),
            Some(&mut context),
        )?;
    }
    Ok((made(device)?, made(context)?, level))
}

/// Nama kartu grafis dan versi drivernya.
fn card(device: &ID3D11Device) -> Result<String> {
    // Aman: hanya membaca keterangan.
    let (about, version) = unsafe {
        let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
        (adapter.GetDesc()?, adapter.CheckInterfaceSupport(&IDXGIDevice::IID))
    };
    let name = String::from_utf16_lossy(&about.Description);
    let name = name.trim_end_matches('\0').trim();
    let Ok(version) = version else { return Ok(name.to_owned()) };
    let version = version as u64;
    let [first, second, third, last] = [48, 32, 16, 0].map(|shift| (version >> shift) & 0xffff);
    Ok(format!("{name} {first}.{second}.{third}.{last}"))
}

fn buffer(device: &ID3D11Device, room: usize, kind: D3D11_BIND_FLAG, usage: D3D11_USAGE) -> Result<ID3D11Buffer> {
    let written = if usage == D3D11_USAGE_DYNAMIC { D3D11_CPU_ACCESS_WRITE.0 as u32 } else { 0 };
    let about = D3D11_BUFFER_DESC {
        ByteWidth: room as u32,
        Usage: usage,
        BindFlags: kind.0 as u32,
        CPUAccessFlags: written,
        ..Default::default()
    };
    let mut buffer = None;
    // Aman: keterangannya hidup selama panggilan ini.
    unsafe { device.CreateBuffer(&about, None, Some(&mut buffer))? };
    made(buffer)
}

fn texture(
    device: &ID3D11Device,
    [width, height]: [u32; 2],
    usage: D3D11_USAGE,
    kind: D3D11_BIND_FLAG,
    content: Option<&D3D11_SUBRESOURCE_DATA>,
) -> Result<ID3D11Texture2D> {
    let about = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: usage,
        BindFlags: kind.0 as u32,
        CPUAccessFlags: if usage == D3D11_USAGE_STAGING { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 },
        MiscFlags: 0,
    };
    let mut texture = None;
    // Aman: isinya sudah sepanjang yang disebut keterangannya.
    unsafe { device.CreateTexture2D(&about, content.map(std::ptr::from_ref), Some(&mut texture))? };
    made(texture)
}

fn sampler(device: &ID3D11Device, options: TextureOptions) -> Result<ID3D11SamplerState> {
    use TextureFilter::{Linear, Nearest};
    let edge = match options.wrap_mode {
        TextureWrapMode::ClampToEdge => D3D11_TEXTURE_ADDRESS_CLAMP,
        TextureWrapMode::Repeat => D3D11_TEXTURE_ADDRESS_WRAP,
        TextureWrapMode::MirroredRepeat => D3D11_TEXTURE_ADDRESS_MIRROR,
    };
    let about = D3D11_SAMPLER_DESC {
        Filter: match (options.minification, options.magnification) {
            (Linear, Linear) => D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT,
            (Linear, Nearest) => D3D11_FILTER_MIN_LINEAR_MAG_MIP_POINT,
            (Nearest, Linear) => D3D11_FILTER_MIN_POINT_MAG_LINEAR_MIP_POINT,
            (Nearest, Nearest) => D3D11_FILTER_MIN_MAG_MIP_POINT,
        },
        AddressU: edge,
        AddressV: edge,
        AddressW: edge,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        ..Default::default()
    };
    let mut sampler = None;
    // Aman: keterangannya hidup selama panggilan ini.
    unsafe { device.CreateSamplerState(&about, Some(&mut sampler))? };
    made(sampler)
}

/// Direct3D selalu mengisi penampungnya kalau panggilannya berhasil.
fn made<T>(value: Option<T>) -> Result<T> {
    value.ok_or_else(windows::core::Error::empty)
}

#[cfg(test)]
mod tests {
    use std::ffi::CStr;
    use std::fs;
    use std::path::Path;

    use egui::epaint::{Mesh, WHITE_UV};
    use egui::{Pos2, pos2, vec2};
    use windows::Win32::Graphics::Direct3D::Fxc::{
        D3DCOMPILE_ENABLE_STRICTNESS, D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCOMPILER_STRIP_DEBUG_INFO,
        D3DCOMPILER_STRIP_REFLECTION_DATA, D3DCompile, D3DStripShader,
    };

    use super::*;

    const SIDE: u32 = 32;
    /// Seluruh sebuah gambar.
    const WHOLE: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

    /// Persegi `area` dalam titik, seluruhnya berwarna `color` dari pojok kiri
    /// atas gambar `texture`.
    fn block(area: Rect, clip: Rect, color: Color32, texture: TextureId, uv: Rect) -> ClippedPrimitive {
        let mut mesh = Mesh::with_texture(texture);
        mesh.add_rect_with_uv(area, uv, color);
        ClippedPrimitive { clip_rect: clip, primitive: Primitive::Mesh(mesh) }
    }

    fn everything() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(SIDE as f32, SIDE as f32))
    }

    /// Penggambar dengan satu gambar putih, dan satu gambar dua warna.
    fn ready() -> (Gpu, TextureId, TextureId) {
        let mut gpu = Gpu::in_memory([SIDE, SIDE]).expect("Windows selalu bisa menggambar dengan prosesor");
        let (white, halves) = (TextureId::Managed(0), TextureId::User(7));
        let mut delta = TexturesDelta::default();
        delta.push(white, ImageDelta::full(ColorImage::filled([1, 1], Color32::WHITE), TextureOptions::LINEAR));
        let mut image = ColorImage::filled([2, 1], Color32::RED);
        image[(1, 0)] = Color32::BLUE;
        delta.push(halves, ImageDelta::full(image, TextureOptions::NEAREST));
        gpu.receive(&mut delta).unwrap();
        (gpu, white, halves)
    }

    /// Menggambar satu bingkai di atas hitam, dan membuang gambar yang sudah
    /// tidak dipakai.
    fn picture_of(gpu: &mut Gpu, delta: &mut TexturesDelta, shapes: &[ClippedPrimitive]) -> ColorImage {
        gpu.receive(delta).unwrap();
        gpu.draw(1.0, Color32::BLACK, shapes).unwrap();
        gpu.free(delta);
        gpu.read().unwrap()
    }

    /// Warna di `x`, `y` sama dengan `expected`, dengan selisih satu tingkat
    /// karena deraunya.
    #[track_caller]
    fn assert_color(image: &ColorImage, x: usize, y: usize, expected: [u8; 3]) {
        let found = image[(x, y)];
        let found = [found.r(), found.g(), found.b()];
        let near = found.iter().zip(expected).all(|(found, expected)| found.abs_diff(expected) <= 1);
        assert!(near, "di {x},{y}: {found:?}, bukan {expected:?}");
    }

    #[test]
    fn shapes_land_where_egui_puts_them() {
        let (mut gpu, white, halves) = ready();
        let uv = Rect::from_min_max(WHITE_UV, WHITE_UV);
        let left = Rect::from_min_max(pos2(0.0, 0.0), pos2(8.0, 16.0));
        let shapes = [
            block(left, everything(), Color32::from_rgb(200, 100, 50), white, uv),
            // Yang di luar batasnya terpotong.
            block(everything(), Rect::from_min_max(pos2(8.0, 0.0), pos2(12.0, 16.0)), Color32::GREEN, white, uv),
            // Merah di kiri, biru di kanan, dari gambar dua warna.
            block(Rect::from_min_max(pos2(0.0, 8.0), pos2(8.0, 16.0)), everything(), Color32::WHITE, halves, WHOLE),
        ];
        // Dua piksel per titik: gambarnya 16 x 16 titik.
        gpu.draw(2.0, Color32::from_rgb(10, 20, 30), &shapes).unwrap();
        let image = gpu.read().unwrap();
        assert_eq!(image.resolution(), [SIDE as usize, SIDE as usize]);
        assert_color(&image, 2, 2, [200, 100, 50]);
        assert_color(&image, 15, 14, [200, 100, 50]);
        assert_color(&image, 16, 14, [0, 255, 0]);
        assert_color(&image, 23, 31, [0, 255, 0]);
        assert_color(&image, 24, 14, [10, 20, 30]);
        assert_color(&image, 3, 20, [255, 0, 0]);
        assert_color(&image, 12, 20, [0, 0, 255]);
    }

    #[test]
    fn see_through_colors_mix_like_egui_expects() {
        let (mut gpu, white, _) = ready();
        let uv = Rect::from_min_max(WHITE_UV, WHITE_UV);
        let half = Color32::from_rgba_unmultiplied(255, 255, 255, 128);
        gpu.draw(1.0, Color32::BLACK, &[block(everything(), everything(), half, white, uv)]).unwrap();
        assert_color(&gpu.read().unwrap(), 9, 9, [128, 128, 128]);
        // Bingkai kosong hanya berisi warna latarnya.
        gpu.draw(1.0, Color32::from_rgb(7, 8, 9), &[]).unwrap();
        assert_color(&gpu.read().unwrap(), 9, 9, [7, 8, 9]);
    }

    #[test]
    fn a_part_of_a_picture_can_be_replaced() {
        let (mut gpu, _, halves) = ready();
        let mut delta = TexturesDelta::default();
        let green = ColorImage::filled([1, 1], Color32::GREEN);
        delta.push(halves, ImageDelta::partial([1, 0], green, TextureOptions::NEAREST));
        let shapes = [block(everything(), everything(), Color32::WHITE, halves, WHOLE)];
        let image = picture_of(&mut gpu, &mut delta, &shapes);
        assert_color(&image, 4, 4, [255, 0, 0]);
        assert_color(&image, 28, 4, [0, 255, 0]);

        // Gambar yang sudah dibuang tidak digambar lagi, dan ukuran baru
        // dipakai mulai bingkai berikutnya.
        delta.free(halves);
        gpu.free(&mut delta);
        gpu.resize([8, 4]).unwrap();
        let image = picture_of(&mut gpu, &mut delta, &shapes);
        assert_eq!(image.resolution(), [8, 4]);
        assert_color(&image, 4, 2, [0, 0, 0]);
    }

    #[test]
    fn one_painter_serves_two_windows() {
        let (mut gpu, white, halves) = ready();
        let uv = Rect::from_min_max(WHITE_UV, WHITE_UV);
        gpu.draw(1.0, Color32::BLACK, &[block(everything(), everything(), Color32::RED, white, uv)]).unwrap();
        // Jendela kedua, dengan ukuran sendiri dan gambar yang sama.
        let mut first = gpu.turn_to(Surface::default());
        gpu.resize([8, 4]).unwrap();
        gpu.draw(1.0, Color32::BLACK, &[block(everything(), everything(), Color32::WHITE, halves, WHOLE)]).unwrap();
        let image = gpu.read().unwrap();
        assert_eq!(image.resolution(), [8, 4]);
        assert_color(&image, 4, 2, [255, 0, 0]);
        // Yang pertama masih utuh, sampai dilepas.
        let second = gpu.turn_to(first);
        assert_color(&gpu.read().unwrap(), 9, 9, [255, 0, 0]);
        first = gpu.turn_to(second);
        gpu.empty(&mut first);
        assert_eq!(gpu.read().unwrap().resolution(), [8, 4], "yang sedang digambari tetap");
        gpu.turn_to(first);
        assert_eq!(gpu.read().unwrap().resolution(), [1, 1]);
    }

    #[test]
    fn a_picture_that_fails_waits_for_the_next_try() {
        let (mut gpu, _, _) = ready();
        let (good, bad) = (TextureId::User(20), TextureId::User(21));
        let mut delta = TexturesDelta::default();
        let picture = |width| ImageDelta::full(ColorImage::filled([width, 1], Color32::GREEN), TextureOptions::NEAREST);
        delta.push(good, picture(1));
        // Penggambar dengan prosesor menerima gambar yang jauh lebih lebar
        // daripada kartu grafis, tetapi yang selebar ini tidak.
        delta.push(bad, picture(1 << 24));
        assert!(gpu.receive(&mut delta).is_err());
        assert!(delta.set.contains_key(&bad));
        assert!(gpu.lost().is_none(), "kartu grafisnya tidak terputus");
        // Dicoba lagi: yang tadi gagal sudah diganti.
        delta.set.remove(&bad);
        delta.push(bad, picture(1));
        gpu.receive(&mut delta).unwrap();
        assert!(delta.set.is_empty());
        for id in [good, bad] {
            let image =
                picture_of(&mut gpu, &mut delta, &[block(everything(), everything(), Color32::WHITE, id, WHOLE)]);
            assert_color(&image, 5, 5, [0, 255, 0]);
        }
    }

    /// Teks egui digambar utuh: huruf dari atlasnya sampai ke gambarnya.
    #[test]
    fn text_from_egui_is_drawn() {
        let ctx = egui::Context::default();
        let mut gpu = Gpu::in_memory([200, 60]).unwrap();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 60.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let font = egui::FontId::proportional(30.0);
            ui.painter().text(pos2(10.0, 10.0), egui::Align2::LEFT_TOP, "Musik", font, Color32::WHITE);
        });
        let shapes = ctx.tessellate(output.shapes, output.pixels_per_point);
        let image = picture_of(&mut gpu, &mut output.textures_delta, &shapes);
        let bright = image.pixels().iter().filter(|pixel| pixel.r() > 200).count();
        assert!((150..2500).contains(&bright), "piksel terang: {bright}");
    }

    /// Bagian `gambar.hlsl`, sasarannya, dan berkas hasilnya.
    const SHADERS: [(&CStr, &CStr, &str, &[u8]); 2] =
        [(c"corner", c"vs_4_0", "sudut.bin", CORNER), (c"pixel", c"ps_4_0", "piksel.bin", PIXEL)];

    #[test]
    fn the_shaders_match_their_source() {
        for (name, target, file, kept) in SHADERS {
            let hint = "jalankan `cargo test -p bftx-musik-app --lib -- --ignored write_the_shaders`";
            assert!(compiled(name, target) == kept, "{file} bukan dari gambar.hlsl yang sekarang, {hint}");
        }
    }

    #[test]
    #[ignore = "menulis ulang sudut.bin dan piksel.bin"]
    fn write_the_shaders() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/gambar");
        for (name, target, file, _) in SHADERS {
            fs::write(folder.join(file), compiled(name, target)).unwrap();
        }
    }

    /// Bagian `name` dari `gambar.hlsl` yang sudah disusun, tanpa keterangan
    /// untuk penyusunnya.
    fn compiled(name: &CStr, target: &CStr) -> Vec<u8> {
        let source = include_bytes!("../assets/gambar/gambar.hlsl");
        let (name, target) = (PCSTR(name.as_ptr().cast()), PCSTR(target.as_ptr().cast()));
        let how = D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3;
        let extra = D3DCOMPILER_STRIP_DEBUG_INFO.0 | D3DCOMPILER_STRIP_REFLECTION_DATA.0;
        let (mut made, mut problems) = (None, None);
        // Aman: sumber dan penampungnya hidup selama panggilan ini.
        unsafe {
            let outcome = D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                s!("gambar.hlsl"),
                None,
                None,
                name,
                target,
                how,
                0,
                &mut made,
                Some(&mut problems),
            );
            if let Some(problems) = problems {
                panic!("{}", CStr::from_ptr(problems.GetBufferPointer().cast()).to_string_lossy());
            }
            outcome.unwrap();
            let made = made.unwrap();
            let bare = D3DStripShader(made.GetBufferPointer(), made.GetBufferSize(), extra as u32).unwrap();
            std::slice::from_raw_parts(bare.GetBufferPointer().cast(), bare.GetBufferSize()).to_vec()
        }
    }
}
