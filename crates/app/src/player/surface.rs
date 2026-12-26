//! Memindahkan gambar video dari pemutar Windows ke jendela.
//!
//! Pemutar Windows menulis gambarnya ke tekstur Direct3D 11 milik perangkat
//! tersendiri, dari utasnya sendiri. Teksturnya dipakai bersama perangkat yang
//! menggambar jendela, jadi gambarnya tidak pernah turun ke RAM: pemutar
//! menulis ke satu tekstur, jendela membaca tekstur lain yang sudah selesai
//! ditulis. Kartu grafis yang tidak bisa berbagi tekstur tetap dilayani, dengan
//! gambar yang disalin lewat RAM.
//!
//! Ada empat tekstur yang dipakai bergiliran. Pemutar tidak pernah menulis ke
//! gambar terbaru, dan tidak ke dua gambar yang terakhir ditampilkan, karena
//! kartu grafis mungkin masih membacanya.
//!
//! Yang dipakai hanya yang ada di semua kartu grafis sejak DirectX 10. Dekoder
//! video di kartu grafisnya tidak wajib: tanpa itu Windows mendekode dengan
//! prosesor. Kalau gambarnya tetap gagal disalin di kartu grafisnya, yang
//! menyalin juga prosesor.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
use windows::Media::Playback::MediaPlayer;
use windows::Win32::Foundation::{E_FAIL, HANDLE, HMODULE, LUID};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
    D3D11_CREATE_DEVICE_FLAG, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_QUERY_DESC, D3D11_QUERY_EVENT, D3D11_RESOURCE_MISC_SHARED, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
    ID3D11Query, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter, IDXGIFactory4, IDXGIResource, IDXGISurface,
};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface;
use windows::core::{BOOL, Interface, Result};

use crate::gpu;

/// Jumlah tekstur yang bergiliran.
pub const SLOTS: usize = 4;

/// Paling lama menunggu kartu grafis menyelesaikan satu gambar.
const COPY_TIMEOUT: Duration = Duration::from_millis(250);
/// Selesai tidaknya ditanyakan tiap sekian lama.
const COPY_LOOK: Duration = Duration::from_micros(300);
/// Gambar yang gagal disalin berturut-turut sebelum pindah ke prosesor.
const MOST_FAILURES: u32 = 8;

/// Tekstur yang dibuka jendela di perangkatnya sendiri.
pub struct Shared {
    handle: HANDLE,
    /// Pegangannya berlaku selama teksturnya ada.
    _texture: ID3D11Texture2D,
}

impl Shared {
    pub fn handle(&self) -> HANDLE {
        self.handle
    }
}

struct Slot {
    surface: IDirect3DSurface,
    texture: ID3D11Texture2D,
    /// Isi gambarnya, kalau diserahkan lewat RAM.
    pixels: Arc<Vec<u8>>,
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
    /// Jumlah gambar yang sudah dipindahkan, nomor gambar yang terakhir
    /// ditampilkan jendela, dan jumlah yang pernah ditampilkan.
    frames: u64,
    last_seen: u64,
    seen: u64,
    /// Bertambah tiap videonya diganti, supaya gambar video lama yang
    /// terlambat selesai tidak ikut tampil.
    session: u64,
}

/// Giliran satu gambar baru: tekstur tempat menulisnya, dan kapan gilirannya
/// dimulai.
struct Turn<'a> {
    receiver: Arc<Receiver>,
    slot: usize,
    surface: IDirect3DSurface,
    texture: ID3D11Texture2D,
    size: (u32, u32),
    session: u64,
    generation: u64,
    frame: u64,
    _copying: MutexGuard<'a, ()>,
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
struct Receiver {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    /// Pertanyaan ke kartu grafis: apakah gambarnya sudah selesai ditulis.
    done: ID3D11Query,
    /// Yang bekerja prosesor.
    slow: bool,
}

/// Tempat gambar dari pemutar, untuk diambil jendela.
pub struct Surfaces {
    receiver: Mutex<Arc<Receiver>>,
    /// Gambarnya diserahkan lewat RAM.
    through_memory: AtomicBool,
    /// Gambar yang gagal disalin berturut-turut.
    failures: AtomicU32,
    /// Kartu grafisnya dianggap tidak bisa menyalin, untuk pemeriksaan.
    refuses: bool,
    /// Dipegang selama satu gambar disalin.
    copying: Mutex<()>,
    ring: Mutex<Ring>,
}

impl Surfaces {
    /// Membuka perangkat di kartu grafis `adapter`, yang harus sama dengan
    /// kartu grafis jendela. `None` berarti kartu grafis pertama.
    pub fn new(adapter: Option<LUID>) -> Result<Surfaces> {
        let receiver = Receiver::at(adapter).or_else(|_| Receiver::slow())?;
        let pretended = std::env::var(gpu::ENV_GRAPHICS).is_ok_and(|mode| mode == "tanpa video");
        Ok(Surfaces {
            through_memory: AtomicBool::new(receiver.slow),
            receiver: Mutex::new(Arc::new(receiver)),
            failures: AtomicU32::new(0),
            refuses: pretended,
            copying: Mutex::new(()),
            ring: Mutex::new(Ring::default()),
        })
    }

    fn receiver(&self) -> Arc<Receiver> {
        Arc::clone(&self.receiver.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    fn ring(&self) -> MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Menyalin gambar pemutar yang sekarang ke tekstur berikutnya. Dipanggil
    /// dari utas pemutar. Mengembalikan `false` kalau belum ada gambar.
    pub fn receive(&self, player: &MediaPlayer) -> Result<bool> {
        let session = player.PlaybackSession()?;
        let size = (session.NaturalVideoWidth()?, session.NaturalVideoHeight()?);
        let copied = match self.next(size) {
            Ok(Some(turn)) => self.copy(player, &turn),
            Ok(None) => return Ok(false),
            Err(err) => Err(err),
        };
        if copied.is_ok() {
            self.failures.store(0, Ordering::Relaxed);
        } else if self.failures.fetch_add(1, Ordering::Relaxed) + 1 >= MOST_FAILURES && !self.receiver().slow {
            self.use_processor()?;
        }
        copied
    }

    fn copy(&self, player: &MediaPlayer, turn: &Turn<'_>) -> Result<bool> {
        if self.refuses && !turn.receiver.slow {
            return Err(E_FAIL.into());
        }
        player.CopyFrameToVideoSurface(&turn.surface)?;
        self.publish(turn)
    }

    /// Mulai gambar berikutnya, yang menyalin prosesor.
    fn use_processor(&self) -> Result<()> {
        let slow = Arc::new(Receiver::slow()?);
        *self.receiver.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = slow;
        self.use_memory();
        Ok(())
    }

    /// Tekstur untuk gambar berikutnya seluas `size`. `None` kalau belum ada
    /// yang bebas.
    fn next(&self, size: (u32, u32)) -> Result<Option<Turn<'_>>> {
        if size.0 == 0 || size.1 == 0 {
            return Ok(None);
        }
        // Kalau gambar sebelumnya masih disalin, yang ini dilewati.
        let Ok(copying) = self.copying.try_lock() else { return Ok(None) };
        let receiver = self.receiver();
        let mut ring = self.ring();
        if ring.size != size {
            let slots = (0..SLOTS).map(|_| self.slot(&receiver, size)).collect::<Result<Vec<Slot>>>()?;
            let old = std::mem::take(&mut *ring);
            let generation = old.generation + 1;
            *ring = Ring { size, generation, slots, latest: None, shown: [None; 2], ..old };
        }
        let busy = [ring.latest, ring.shown[0], ring.shown[1]];
        let Some(slot) = (0..SLOTS).find(|slot| !busy.contains(&Some(*slot))) else { return Ok(None) };
        Ok(Some(Turn {
            receiver,
            slot,
            surface: ring.slots[slot].surface.clone(),
            texture: ring.slots[slot].texture.clone(),
            size,
            session: ring.session,
            generation: ring.generation,
            frame: ring.frames + 1,
            _copying: copying,
        }))
    }

    /// Mengumumkan gambar baru, setelah kartu grafis selesai menulisnya.
    fn publish(&self, turn: &Turn<'_>) -> Result<bool> {
        if !turn.receiver.finished() {
            return Ok(false);
        }
        let pixels = if self.uses_memory() { Some(turn.receiver.read(&turn.texture, turn.size)?) } else { None };

        let mut ring = self.ring();
        ring.frames = turn.frame;
        if ring.session == turn.session && ring.generation == turn.generation {
            if let Some(pixels) = pixels {
                ring.slots[turn.slot].pixels = Arc::new(pixels);
            }
            ring.latest = Some(turn.slot);
        }
        Ok(true)
    }

    /// Seperti [`Surfaces::receive`], dengan gambar polos. `color` berurutan
    /// biru, hijau, dan merah.
    #[cfg(test)]
    pub(super) fn paint(&self, size: (u32, u32), color: [u8; 3]) -> bool {
        let Some(turn) = self.next(size).unwrap() else { return false };
        let pixels = [color[0], color[1], color[2], 255].repeat(size.0 as usize * size.1 as usize);
        // Aman: isinya sepanjang gambarnya.
        let context = &turn.receiver.context;
        unsafe { context.UpdateSubresource(&turn.texture, 0, None, pixels.as_ptr().cast(), 4 * size.0, 0) };
        self.publish(&turn).unwrap()
    }

    fn slot(&self, receiver: &Receiver, size: (u32, u32)) -> Result<Slot> {
        let shared = D3D11_TEXTURE2D_DESC { MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32, ..describe(size) };
        let about = if self.uses_memory() { describe(size) } else { shared };
        // Aman: `about` dan `texture` hidup selama pemanggilan.
        unsafe {
            let mut texture: Option<ID3D11Texture2D> = None;
            if receiver.device.CreateTexture2D(&about, None, Some(&mut texture)).is_err() {
                self.through_memory.store(true, Ordering::Relaxed);
                receiver.device.CreateTexture2D(&describe(size), None, Some(&mut texture))?;
            }
            let texture = texture.ok_or(E_FAIL)?;
            let surface: IDirect3DSurface =
                CreateDirect3D11SurfaceFromDXGISurface(&texture.cast::<IDXGISurface>()?)?.cast()?;
            Ok(Slot { surface, texture, pixels: Arc::default() })
        }
    }

    /// Gambar terbaru, kalau sudah ada.
    pub fn latest(&self) -> Option<Latest> {
        let ring = self.ring();
        let slot = ring.latest?;
        Some(Latest { generation: ring.generation, slot, size: ring.size, frames: ring.frames })
    }

    /// Jumlah gambar yang sudah tampil di jendela.
    pub fn seen(&self) -> u64 {
        self.ring().seen
    }

    /// Mencatat gambar yang sedang ditampilkan, supaya tidak ditimpa.
    pub fn mark_shown(&self, latest: &Latest) {
        let mut ring = self.ring();
        if ring.last_seen != latest.frames {
            ring.last_seen = latest.frames;
            ring.seen += 1;
        }
        if ring.generation == latest.generation && ring.shown[0] != Some(latest.slot) {
            ring.shown = [Some(latest.slot), ring.shown[0]];
        }
    }

    /// Semua tekstur angkatan `generation`, untuk dibuka perangkat jendela.
    /// `None` kalau teksturnya sudah diganti lagi.
    pub fn share(&self, generation: u64) -> Option<Result<Vec<Shared>>> {
        let ring = self.ring();
        (ring.generation == generation && !ring.slots.is_empty()).then(|| {
            let share = |slot: &Slot| -> Result<Shared> {
                let resource: IDXGIResource = slot.texture.cast()?;
                // Aman: teksturnya dibuat dengan bendera SHARED, dan ikut
                // dipegang bersama pegangannya.
                let handle = unsafe { resource.GetSharedHandle()? };
                Ok(Shared { handle, _texture: slot.texture.clone() })
            };
            ring.slots.iter().map(share).collect()
        })
    }

    /// Isi gambar `latest`, kalau diserahkan lewat RAM dan belum diganti.
    pub fn pixels(&self, latest: &Latest) -> Option<Arc<Vec<u8>>> {
        let ring = self.ring();
        let slot = ring.slots.get(latest.slot).filter(|_| ring.generation == latest.generation)?;
        Some(Arc::clone(&slot.pixels)).filter(|pixels| !pixels.is_empty())
    }

    /// Benar kalau gambarnya diserahkan lewat RAM.
    pub fn uses_memory(&self) -> bool {
        self.through_memory.load(Ordering::Relaxed)
    }

    /// Mulai gambar berikutnya, menyerahkan gambarnya lewat RAM.
    pub fn use_memory(&self) {
        self.through_memory.store(true, Ordering::Relaxed);
        let mut ring = self.ring();
        ring.latest = None;
        ring.size = (0, 0);
    }

    /// Membuang gambar terakhir, misalnya saat videonya diganti.
    pub fn clear(&self) {
        let mut ring = self.ring();
        ring.latest = None;
        ring.session += 1;
    }
}

impl Receiver {
    /// Perangkat di kartu grafis `adapter`, atau di kartu grafis pertama.
    fn at(adapter: Option<LUID>) -> Result<Receiver> {
        // Aman: hanya mencari kartu grafisnya.
        let adapter: IDXGIAdapter = unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            match adapter {
                Some(luid) => factory.EnumAdapterByLuid(luid)?,
                None => factory.EnumAdapters(0)?,
            }
        };
        // Kartu grafis lama dan penggambar dengan prosesor menolak yang
        // pertama.
        let kind = D3D_DRIVER_TYPE_UNKNOWN;
        let opened = open(Some(&adapter), kind, D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
            .or_else(|_| open(Some(&adapter), kind, D3D11_CREATE_DEVICE_FLAG(0)))?;
        Receiver::new(opened, false)
    }

    /// Perangkat yang semuanya dikerjakan prosesor. Selalu ada di Windows 10
    /// dan 11.
    fn slow() -> Result<Receiver> {
        Receiver::new(open(None, D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_FLAG(0))?, true)
    }

    fn new((device, context): (ID3D11Device, ID3D11DeviceContext), slow: bool) -> Result<Receiver> {
        let about = D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 };
        let mut done: Option<ID3D11Query> = None;
        // Aman: penampungnya hidup selama panggilan ini. Perangkatnya dipakai
        // pemutar dan utas gambar bersamaan, jadi dilindungi.
        unsafe {
            let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            device.CreateQuery(&about, Some(&mut done))?;
        }
        Ok(Receiver { device, context, done: done.ok_or(E_FAIL)?, slow })
    }

    /// Menunggu sampai semua yang tadi diminta ke kartu grafis selesai.
    fn finished(&self) -> bool {
        let started = Instant::now();
        // Aman: pertanyaan dan tempat jawabannya hidup selama panggilan ini.
        unsafe {
            self.context.End(&self.done);
            self.context.Flush();
            loop {
                let mut done = BOOL::default();
                let asked = self.context.GetData(&self.done, Some((&raw mut done).cast()), size_of::<BOOL>() as u32, 0);
                if asked.is_err() || done.as_bool() {
                    return asked.is_ok();
                }
                if started.elapsed() > COPY_TIMEOUT {
                    return false;
                }
                thread::sleep(COPY_LOOK);
            }
        }
    }

    /// Isi `texture` seluas `size`, berurutan biru, hijau, merah, dan satu bita
    /// yang tidak dipakai.
    fn read(&self, texture: &ID3D11Texture2D, (width, height): (u32, u32)) -> Result<Vec<u8>> {
        let about = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
            ..describe((width, height))
        };
        let row = 4 * width as usize;
        let mut pixels = Vec::with_capacity(row * height as usize);
        // Aman: tiap baris dibaca selebar gambarnya, dari letak yang diberikan
        // Direct3D.
        unsafe {
            let mut copy: Option<ID3D11Texture2D> = None;
            self.device.CreateTexture2D(&about, None, Some(&mut copy))?;
            let copy = copy.ok_or(E_FAIL)?;
            self.context.CopyResource(&copy, texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for line in 0..height as usize {
                let start = mapped.pData.cast::<u8>().add(line * mapped.RowPitch as usize);
                pixels.extend_from_slice(std::slice::from_raw_parts(start, row));
            }
            self.context.Unmap(&copy, 0);
        }
        Ok(pixels)
    }
}

/// Membuka perangkat berjenis `kind` di `adapter` dengan `extra` sebagai
/// syarat tambahan.
fn open(
    adapter: Option<&IDXGIAdapter>,
    kind: D3D_DRIVER_TYPE,
    extra: D3D11_CREATE_DEVICE_FLAG,
) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    // Aman: semua penampungnya hidup selama panggilan ini.
    unsafe {
        D3D11CreateDevice(
            adapter,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | extra,
            Some(gpu::levels()),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    Ok((device.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?))
}

/// Tekstur untuk satu gambar video seluas `size`.
fn describe((width, height): (u32, u32)) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}
