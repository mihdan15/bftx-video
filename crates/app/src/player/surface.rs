//! Memindahkan gambar video dari pemutar Windows ke jendela.
//!
//! Pemutar Windows menulis gambarnya ke tekstur Direct3D 11, sedangkan
//! jendela digambar dengan Direct3D 12 lewat wgpu. Teksturnya dibuat bisa
//! dipakai bersama, jadi gambar tidak pernah turun ke RAM: pemutar menulis ke
//! satu tekstur, jendela membaca tekstur lain yang sudah selesai ditulis.
//!
//! Ada empat tekstur yang dipakai bergiliran. Pemutar tidak pernah menulis ke
//! gambar terbaru, dan tidak ke dua gambar yang terakhir ditampilkan, karena
//! kartu grafis mungkin masih membacanya.

use std::sync::{Mutex, MutexGuard};

use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
use windows::Media::Playback::MediaPlayer;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_FENCE_FLAG_NONE, D3D11_RESOURCE_MISC_SHARED,
    D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11CreateDevice, ID3D11Device, ID3D11Device5, ID3D11DeviceContext, ID3D11DeviceContext4, ID3D11Fence,
    ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_SHARED_RESOURCE_READ, IDXGIAdapter, IDXGIFactory4,
    IDXGIResource1, IDXGISurface,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface;
use windows::core::{Interface, Result};

/// Jumlah tekstur yang bergiliran.
pub const SLOTS: usize = 4;

/// Paling lama menunggu kartu grafis menyelesaikan satu gambar.
const COPY_TIMEOUT_MS: u32 = 100;

/// Pegangan tekstur bersama, ditutup sendiri saat dibuang.
pub struct Shared(HANDLE);

// Aman: pegangan NT boleh dipakai dari utas mana pun.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // Aman: pegangan ini dibuat di sini dan hanya ditutup sekali.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Slot {
    surface: IDirect3DSurface,
    texture: ID3D11Texture2D,
}

// Aman: keduanya objek Direct3D 11 dari perangkat yang dilindungi untuk banyak
// utas (`SetMultithreadProtected`), dan `surface` hanya pembungkusnya.
unsafe impl Send for Slot {}

#[derive(Default)]
struct Ring {
    size: (u32, u32),
    /// Bertambah tiap tekstur dibuat ulang karena ukuran videonya berubah.
    generation: u64,
    slots: Vec<Slot>,
    latest: Option<usize>,
    /// Dua gambar yang terakhir ditampilkan jendela.
    shown: [Option<usize>; 2],
    /// Jumlah gambar yang sudah dipindahkan.
    frames: u64,
    /// Bertambah tiap videonya diganti, supaya gambar video lama yang
    /// terlambat selesai tidak ikut tampil.
    session: u64,
}

/// Gambar terbaru yang siap ditampilkan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Latest {
    pub generation: u64,
    pub slot: usize,
    pub size: (u32, u32),
    pub frames: u64,
}

/// Perangkat Direct3D 11 yang menerima gambar dari pemutar.
pub struct Surfaces {
    device: ID3D11Device,
    context: ID3D11DeviceContext4,
    fence: ID3D11Fence,
    event: Shared,
    /// Dipegang selama satu gambar disalin.
    copying: Mutex<()>,
    ring: Mutex<Ring>,
}

impl Surfaces {
    /// Membuka perangkat di kartu grafis `adapter`, yang harus sama dengan
    /// kartu grafis jendela. `None` berarti kartu grafis pertama.
    pub fn new(adapter: Option<LUID>) -> Result<Surfaces> {
        // Aman: semua penunjuk di bawah berasal dari variabel yang masih
        // hidup selama pemanggilan.
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let adapter: IDXGIAdapter = match adapter {
                Some(luid) => factory.EnumAdapterByLuid(luid)?,
                None => factory.EnumAdapters(0)?,
            };
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (Some(device), Some(context)) = (device, context) else {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            };
            // Perangkat ini dipakai pemutar dan utas gambar bersamaan.
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);

            let mut fence: Option<ID3D11Fence> = None;
            device.cast::<ID3D11Device5>()?.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence)?;
            let fence = fence.ok_or(windows::Win32::Foundation::E_FAIL)?;
            let event = Shared(CreateEventW(None, false, false, None)?);
            Ok(Surfaces {
                context: context.cast()?,
                device,
                fence,
                event,
                copying: Mutex::new(()),
                ring: Mutex::new(Ring::default()),
            })
        }
    }

    fn ring(&self) -> MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Menyalin gambar pemutar yang sekarang ke tekstur berikutnya. Dipanggil
    /// dari utas pemutar. Mengembalikan `false` kalau belum ada gambar.
    pub fn receive(&self, player: &MediaPlayer) -> Result<bool> {
        let session = player.PlaybackSession()?;
        let size = (session.NaturalVideoWidth()?, session.NaturalVideoHeight()?);
        if size.0 == 0 || size.1 == 0 {
            return Ok(false);
        }

        // Kalau gambar sebelumnya masih disalin, yang ini dilewati.
        let Ok(_copying) = self.copying.try_lock() else { return Ok(false) };
        let mut ring = self.ring();
        if ring.size != size {
            let slots = (0..SLOTS).map(|_| self.slot(size)).collect::<Result<Vec<Slot>>>()?;
            let (generation, frames, session) = (ring.generation + 1, ring.frames, ring.session);
            *ring = Ring { size, generation, slots, frames, session, ..Ring::default() };
        }
        let busy = [ring.latest, ring.shown[0], ring.shown[1]];
        let Some(next) = (0..SLOTS).find(|slot| !busy.contains(&Some(*slot))) else { return Ok(false) };
        let surface = ring.slots[next].surface.clone();
        let (session, value) = (ring.session, ring.frames + 1);
        drop(ring);

        player.CopyFrameToVideoSurface(&surface)?;
        // Gambar baru diumumkan setelah kartu grafis selesai menulisnya.
        // Aman: pagar, konteks, dan pegangannya hidup selama `self`.
        unsafe {
            self.context.Signal(&self.fence, value)?;
            self.context.Flush();
            while self.fence.GetCompletedValue() < value {
                self.fence.SetEventOnCompletion(value, self.event.0)?;
                if WaitForSingleObject(self.event.0, COPY_TIMEOUT_MS) != WAIT_OBJECT_0 {
                    return Ok(false);
                }
            }
        }

        let mut ring = self.ring();
        ring.frames = value;
        if ring.session == session {
            ring.latest = Some(next);
        }
        Ok(true)
    }

    fn slot(&self, (width, height): (u32, u32)) -> Result<Slot> {
        let describe = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
        };
        // Aman: `describe` dan `texture` hidup selama pemanggilan.
        unsafe {
            let mut texture: Option<ID3D11Texture2D> = None;
            self.device.CreateTexture2D(&describe, None, Some(&mut texture))?;
            let texture = texture.ok_or(windows::Win32::Foundation::E_FAIL)?;
            let surface: IDirect3DSurface =
                CreateDirect3D11SurfaceFromDXGISurface(&texture.cast::<IDXGISurface>()?)?.cast()?;
            Ok(Slot { surface, texture })
        }
    }

    /// Gambar terbaru, kalau sudah ada.
    pub fn latest(&self) -> Option<Latest> {
        let ring = self.ring();
        let slot = ring.latest?;
        Some(Latest { generation: ring.generation, slot, size: ring.size, frames: ring.frames })
    }

    /// Mencatat gambar yang sedang ditampilkan, supaya tidak ditimpa.
    pub fn mark_shown(&self, latest: Latest) {
        let mut ring = self.ring();
        if ring.generation == latest.generation && ring.shown[0] != Some(latest.slot) {
            ring.shown = [Some(latest.slot), ring.shown[0]];
        }
    }

    /// Pegangan bersama untuk semua tekstur angkatan `generation`. `None`
    /// kalau teksturnya sudah diganti lagi.
    pub fn share(&self, generation: u64) -> Option<Result<Vec<Shared>>> {
        let ring = self.ring();
        (ring.generation == generation && !ring.slots.is_empty()).then(|| {
            let share = |slot: &Slot| -> Result<Shared> {
                let resource: IDXGIResource1 = slot.texture.cast()?;
                // Aman: teksturnya dibuat dengan bendera SHARED_NTHANDLE.
                let handle = unsafe { resource.CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0, None)? };
                Ok(Shared(handle))
            };
            ring.slots.iter().map(share).collect()
        })
    }

    /// Membuang gambar terakhir, misalnya saat videonya diganti.
    pub fn clear(&self) {
        let mut ring = self.ring();
        ring.latest = None;
        ring.session += 1;
    }
}
