//! Memasang gambar video sebagai gambar egui.
//!
//! Tekstur dari `surface` dibuka di perangkat yang menggambar jendela, lalu
//! dipasang ke penggambarnya. Yang berpindah hanya pegangannya, bukan
//! gambarnya, kecuali di kartu grafis yang tidak bisa berbagi tekstur.

use egui::{TextureId, Vec2, vec2};

use super::surface::{Latest, Surfaces};
use crate::gpu::Canvas;

/// Gambar video yang siap digambar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Picture {
    pub id: TextureId,
    /// Ukuran aslinya dalam piksel.
    pub size: Vec2,
}

pub struct Screen {
    canvas: Canvas,
    generation: u64,
    textures: Vec<TextureId>,
    /// Gambar yang diserahkan lewat RAM, dan nomornya.
    copied: Option<(TextureId, u64)>,
}

impl Screen {
    pub fn new(canvas: Canvas) -> Screen {
        Screen { canvas, generation: 0, textures: Vec::new(), copied: None }
    }

    /// Gambar terbaru dari pemutar. Dipanggil sekali per bingkai.
    pub fn picture(&mut self, surfaces: &Surfaces) -> Option<Picture> {
        let latest = surfaces.latest()?;
        surfaces.mark_shown(&latest);
        let id = if surfaces.uses_memory() { self.copy(surfaces, &latest) } else { self.share(surfaces, &latest) }?;
        Some(Picture { id, size: vec2(latest.size.0 as f32, latest.size.1 as f32) })
    }

    /// Tekstur bersama berisi gambar `latest`. Kalau kartu grafisnya tidak bisa
    /// membukanya, gambar berikutnya diserahkan lewat RAM.
    fn share(&mut self, surfaces: &Surfaces, latest: &Latest) -> Option<TextureId> {
        if latest.generation != self.generation {
            let shared = surfaces.share(latest.generation)?;
            self.release();
            let opened = shared.and_then(|shared| {
                shared.iter().try_for_each(|shared| {
                    self.textures.push(self.canvas.open(shared.handle())?);
                    Ok(())
                })
            });
            if opened.is_err() {
                self.release();
                surfaces.use_memory();
                return None;
            }
            self.generation = latest.generation;
        }
        self.textures.get(latest.slot).copied()
    }

    /// Menyalin gambar `latest` dari RAM, kalau belum.
    fn copy(&mut self, surfaces: &Surfaces, latest: &Latest) -> Option<TextureId> {
        if let Some((id, frames)) = self.copied
            && frames == latest.frames
        {
            return Some(id);
        }
        let pixels = surfaces.pixels(latest)?;
        let old = self.copied.take().map(|(id, _)| id);
        let id = self.canvas.put(old, [latest.size.0, latest.size.1], &pixels).ok()?;
        self.copied = Some((id, latest.frames));
        Some(id)
    }

    fn release(&mut self) {
        for id in self.textures.drain(..).chain(self.copied.take().map(|(id, _)| id)) {
            self.canvas.close(id);
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use egui::epaint::{ClippedPrimitive, Mesh, Primitive};
    use egui::{Color32, Pos2, Rect};

    use super::*;
    use crate::gpu::Gpu;

    const BLUE: [u8; 3] = [255, 0, 0];
    const RED: [u8; 3] = [0, 0, 255];

    /// Warna di tengah jendela yang seluruhnya berisi `picture`.
    fn drawn(gpu: &mut Gpu, picture: Picture) -> Color32 {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(16.0, 16.0));
        let mut mesh = Mesh::with_texture(picture.id);
        mesh.add_rect_with_uv(area, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        let shape = ClippedPrimitive { clip_rect: area, primitive: Primitive::Mesh(mesh) };
        gpu.draw(1.0, Color32::BLACK, &[shape]).unwrap();
        gpu.read().unwrap()[(8, 8)]
    }

    /// Benar kalau `found` sewarna `color` (biru, hijau, merah).
    fn is(found: Color32, color: [u8; 3]) -> bool {
        [found.b(), found.g(), found.r()].iter().zip(color).all(|(found, wanted)| found.abs_diff(wanted) <= 1)
    }

    /// Penggambar jendela dan perangkat pemutarnya, dua-duanya dengan prosesor,
    /// jadi sama di semua komputer.
    fn ready() -> (Gpu, Screen, Surfaces) {
        let gpu = Gpu::in_memory([16, 16]).unwrap();
        let canvas = gpu.canvas();
        assert!(canvas.is_slow() && !canvas.is_modern());
        let surfaces = Surfaces::new(canvas.adapter()).unwrap();
        (gpu, Screen::new(canvas), surfaces)
    }

    #[test]
    fn pictures_reach_the_window() {
        for through_memory in [false, true] {
            let (mut gpu, mut screen, surfaces) = ready();
            if through_memory {
                surfaces.use_memory();
            }
            assert_eq!(screen.picture(&surfaces), None, "belum ada gambar");
            assert!(surfaces.paint((64, 36), RED));
            let picture = screen.picture(&surfaces).unwrap();
            assert_eq!(picture.size, vec2(64.0, 36.0));
            assert!(is(drawn(&mut gpu, picture), RED), "lewat memori: {through_memory}");

            // Gambar dan ukuran berikutnya menggantikan yang lama.
            assert!(surfaces.paint((64, 36), BLUE));
            assert!(is(drawn(&mut gpu, screen.picture(&surfaces).unwrap()), BLUE));
            assert!(surfaces.paint((32, 18), RED));
            let picture = screen.picture(&surfaces).unwrap();
            assert_eq!(picture.size, vec2(32.0, 18.0));
            assert!(is(drawn(&mut gpu, picture), RED));
            assert_eq!(surfaces.uses_memory(), through_memory);
            assert_eq!(surfaces.seen(), 3);
        }
    }

    #[test]
    fn a_card_that_cannot_share_goes_through_memory() {
        let (mut gpu, mut screen, surfaces) = ready();
        assert!(surfaces.paint((64, 36), RED));
        assert!(is(drawn(&mut gpu, screen.picture(&surfaces).unwrap()), RED));
        // Seperti saat teksturnya tidak bisa dibuka: gambar berikutnya lewat
        // memori, dan jendelanya tidak menampilkan yang lama.
        surfaces.use_memory();
        assert_eq!(screen.picture(&surfaces), None);
        assert!(surfaces.paint((64, 36), BLUE));
        assert!(is(drawn(&mut gpu, screen.picture(&surfaces).unwrap()), BLUE));
    }

    #[test]
    fn a_picture_on_screen_is_not_painted_over() {
        let (mut gpu, mut screen, surfaces) = ready();
        assert!(surfaces.paint((64, 36), RED));
        let shown = screen.picture(&surfaces).unwrap();
        // Tiga gambar berikutnya tidak sempat ditampilkan.
        for _ in 0..3 {
            assert!(surfaces.paint((64, 36), BLUE));
        }
        assert!(is(drawn(&mut gpu, shown), RED), "yang sedang tampil tetap utuh");
        assert_eq!(surfaces.latest().unwrap().frames, 4);
        assert_eq!(surfaces.seen(), 1);
        surfaces.clear();
        assert_eq!(screen.picture(&surfaces), None);
    }
}
