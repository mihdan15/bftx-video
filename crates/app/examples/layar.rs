//! Memeriksa gambar video di jendela yang sebenarnya, di luar layar dan tanpa
//! suara: `cargo run -p bftx-video-app --example layar -- <id video> <potret.png>`.
//!
//! Videonya digambar memenuhi jendela selama beberapa detik, lalu jendelanya
//! dipotret dan ditutup. Yang ditulis: kartu grafis, gambar video per detik
//! yang sampai ke jendela, dan RAM.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use bftx_video_app::player::{Pace, Player, Screen, Source, State};
use bftx_video_app::theme;
use bftx_video_app::window::{self, Frame, Options, Program};
use bftx_video_core::Engine;
use egui::{Color32, Rect, pos2};

struct Probe {
    engine: Arc<Engine>,
    player: Player,
    screen: Screen,
    sources: Receiver<Result<Source, String>>,
    target: PathBuf,
    name: String,
    first: Option<Instant>,
    counted: u64,
    drawn: u64,
    last: u64,
    shots: Receiver<Arc<egui::ColorImage>>,
    for_shots: Sender<Arc<egui::ColorImage>>,
    asked: bool,
    started: Instant,
}

impl Program for Probe {
    fn background(&self) -> Color32 {
        Color32::BLACK
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &Frame) {
        match self.sources.try_recv() {
            Ok(Ok(source)) => self.player.load(source, 30.0),
            Ok(Err(err)) => {
                println!("Gagal: {err}");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(_) => {}
        }
        if let State::Failed(message) = self.player.snapshot().state {
            println!("Gagal: {message}");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if let Ok(image) = self.shots.try_recv() {
            let size = (image.width() as u32, image.height() as u32);
            let picture = image::RgbaImage::from_raw(size.0, size.1, image.as_raw().to_vec()).unwrap();
            picture.save(&self.target).unwrap();
            println!("Potret       : {} x {} piksel, {}", size.0, size.1, self.target.display());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.started.elapsed() > Duration::from_secs(25) {
            println!("Gagal: belum selesai setelah 25 detik, {:?}", self.player.snapshot());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let area = ui.ctx().content_rect();
        ui.painter().rect_filled(area, 0, Color32::BLACK);
        let Some(picture) = self.screen.picture(self.player.surfaces()) else { return };
        ui.painter().image(picture.id, area, whole, Color32::WHITE);

        let frames = self.player.surfaces().latest().map_or(0, |latest| latest.frames);
        let first = *self.first.get_or_insert_with(|| {
            self.counted = frames;
            Instant::now()
        });
        self.drawn += u64::from(frames != self.last);
        self.last = frames;
        if !self.asked && first.elapsed() > Duration::from_secs(5) {
            self.asked = true;
            let time = first.elapsed().as_secs_f64();
            println!("Kartu grafis : {}", self.name);
            println!(
                "Gambar video : {:.0} x {:.0}, {:.1} per detik disalin, {:.1} per detik sampai di jendela",
                picture.size.x,
                picture.size.y,
                (frames - self.counted) as f64 / time,
                self.drawn as f64 / time
            );
            println!("Pemutar      : {:?}", self.player.snapshot());
            println!("Lewat memori : {}", self.player.surfaces().uses_memory());
            let sender = self.for_shots.clone();
            let repaint = ui.ctx().clone();
            ui.ctx().request_screenshot(move |image| {
                let _ = sender.send(image);
                repaint.request_repaint();
            });
        }
        let _ = &self.engine;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [id, target] = args.as_slice() else { return println!("Pemakaian: layar <id video> <potret.png>") };
    let (id, target) = (id.clone(), PathBuf::from(target));

    let viewport = egui::ViewportBuilder::default()
        .with_title("Uji layar BFTX Video")
        .with_inner_size([1280.0, 720.0])
        .with_decorations(false)
        // Di luar layar, tanpa fokus, tanpa tombol di bilah tugas.
        .with_position([-20000.0, -20000.0])
        .with_active(false)
        .with_taskbar(false);
    let run = window::run(Options { viewport, icon: theme::icon }, move |ctx, frame| {
        let (canvas, repaint) = (frame.canvas(), ctx.clone());
        let adapter = canvas.adapter();
        // Di utas lain, seperti di aplikasinya. Pemutar yang dibuat di utas
        // jendela menunggu utas itu tiap ada gambar.
        let opened =
            std::thread::spawn(move || Player::new(adapter, Arc::new(Pace::new(0)), move || repaint.request_repaint()));
        let mut player = opened.join().expect("utasnya selesai").expect("pemutarnya bisa dibuka");
        player.set_volume(0.0, true);
        let engine = Arc::new(Engine::new());
        let (sender, sources) = mpsc::channel();
        let (for_work, pace) = (Arc::clone(&engine), Arc::clone(player.pace()));
        std::thread::spawn(move || {
            let playable = for_work.playable(&id).map_err(|err| err.to_string());
            let _ = sender.send(playable.and_then(|playable| Source::build(&for_work, &playable, 0, &pace, None)));
        });
        let (for_shots, shots) = mpsc::channel();
        Box::new(Probe {
            engine,
            player,
            screen: Screen::new(canvas),
            sources,
            target,
            name: frame.graphics().to_owned(),
            first: None,
            counted: 0,
            drawn: 0,
            last: 0,
            shots,
            for_shots,
            asked: false,
            started: Instant::now(),
        })
    });
    if let Err(err) = run {
        println!("Jendela tidak bisa dibuka: {err}");
    }
}
