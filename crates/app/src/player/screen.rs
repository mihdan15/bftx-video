//! Memasang tekstur video sebagai gambar egui.
//!
//! Tekstur dari `surface` dibuka di perangkat Direct3D 12 milik jendela, lalu
//! didaftarkan ke penggambar egui. Yang berpindah hanya pegangannya, bukan
//! gambarnya.

use eframe::egui::{TextureId, Vec2, vec2};
use eframe::egui_wgpu::RenderState;
use eframe::wgpu;
use eframe::wgpu::hal::api::Dx12;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use super::surface::{Shared, Surfaces};

/// Kartu grafis yang menggambar jendela. `None` kalau jendelanya tidak
/// digambar dengan Direct3D 12.
pub fn adapter(render: &RenderState) -> Option<LUID> {
    // Aman: perangkatnya hanya dibaca, tidak dihancurkan.
    unsafe { render.device.as_hal::<Dx12>().map(|device| device.raw_device().GetAdapterLuid()) }
}

/// Gambar video yang siap digambar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    pub id: TextureId,
    /// Ukuran aslinya dalam piksel.
    pub size: Vec2,
}

pub struct Screen {
    render: RenderState,
    generation: u64,
    textures: Vec<TextureId>,
}

impl Screen {
    pub fn new(render: RenderState) -> Screen {
        Screen { render, generation: 0, textures: Vec::new() }
    }

    /// Gambar terbaru dari pemutar. Dipanggil sekali per bingkai.
    pub fn picture(&mut self, surfaces: &Surfaces) -> Option<Picture> {
        let latest = surfaces.latest()?;
        if latest.generation != self.generation {
            let shared = surfaces.share(latest.generation)?.ok()?;
            self.release();
            self.textures = shared.iter().map(|shared| self.open(shared, latest.size)).collect::<Option<_>>()?;
            self.generation = latest.generation;
        }
        surfaces.mark_shown(latest);
        let id = *self.textures.get(latest.slot)?;
        Some(Picture { id, size: vec2(latest.size.0 as f32, latest.size.1 as f32) })
    }

    fn open(&self, shared: &Shared, (width, height): (u32, u32)) -> Option<TextureId> {
        // Warnanya sudah gama, sama seperti gambar egui lain, jadi bukan sRGB.
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let describe = wgpu::TextureDescriptor {
            label: Some("bftx-video-gambar"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        };
        let device = &self.render.device;
        // Aman: teksturnya dibuka di perangkat yang sama dengan yang dipakai
        // wgpu, dengan ukuran dan format aslinya. Direct3D 12 menaikkan
        // tekstur bersama dari keadaan umum ke keadaan baca dengan sendirinya,
        // jadi keadaan awalnya boleh disebut keadaan baca.
        let texture = unsafe {
            let raw = {
                let hal = device.as_hal::<Dx12>()?;
                let mut resource: Option<ID3D12Resource> = None;
                hal.raw_device().OpenSharedHandle(shared.handle(), &mut resource).ok()?;
                wgpu::hal::dx12::Device::texture_from_raw(resource?, format, wgpu::TextureDimension::D2, size, 1, 1)
            };
            device.create_texture_from_hal::<Dx12>(raw, &describe, wgpu::TextureUses::RESOURCE)
        };
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Some(self.render.renderer.write().register_native_texture(device, &view, wgpu::FilterMode::Linear))
    }

    fn release(&mut self) {
        let mut renderer = self.render.renderer.write();
        for id in self.textures.drain(..) {
            renderer.free_texture(&id);
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.release();
    }
}
