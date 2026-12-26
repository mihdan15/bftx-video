//! Jendela Pengaturan: daftar bagian dan kolom cari di kiri, isinya di kanan.
//!
//! Jendelanya melayang di atas halaman yang sedang dibuka, jadi video yang
//! sedang ditonton tetap berjalan di belakangnya. Esc, tombol silang, atau klik
//! di luarnya menutupnya. Tiap pengaturan langsung berlaku, jadi tidak ada
//! tombol simpan.

use bftx_video_core::model::Channel;
use bftx_video_core::{language, time, update};
use egui::{
    Align, Align2, Color32, Context, CornerRadius, CursorIcon, Event, Frame, Id, Key, Label, Layout, Margin, Modal,
    Modifiers, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, UiBuilder, UiKind,
    Vec2, WidgetInfo, accesskit, pos2, vec2,
};

use crate::captions::{self, CaptionLook};
use crate::parts::{self, Cx};
use crate::view::{Action, Content, UpdateState, ViewState};
use crate::widgets::{self, ButtonLook, Icon, PillLook};
use crate::{account, gerak, paint, theme};

/// Alamat kode sumber aplikasi.
const REPOSITORY: &str = "https://github.com/mihdan15/bftx-video";

// Judul tiap pengaturan. Dipakai di barisnya dan di hasil pencarian.
const GOOGLE: &str = "Akun Google";
const QUALITY: &str = "Kualitas video";
const SOUND: &str = "Bahasa audio";
const AUTOPLAY: &str = "Lanjut ke video berikutnya";
const CAPTIONS: &str = "Tampilkan subtitle";
const CAPTION_LOOK: &str = "Tampilan subtitle";
const NOTIFY: &str = "Beri tahu video baru";
const KEEP_HISTORY: &str = "Catat video yang ditonton";
const WATCH_HISTORY: &str = "Riwayat tontonan";
const SEARCH_HISTORY: &str = "Riwayat pencarian";
const DATA_FOLDER: &str = "Folder data";
const START_MENU: &str = "Tampilkan di menu Start";
const KEYBOARD: &str = "Tombol papan ketik";
const VERSION: &str = "Versi";
const CHECK_UPDATES: &str = "Beri tahu kalau ada versi baru";
const SOURCE: &str = "Kode sumber dan lisensi";

/// Satu bagian Pengaturan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Section {
    #[default]
    Account,
    Playback,
    Captions,
    Notify,
    Data,
    StartMenu,
    Keys,
    About,
}

/// Bagian-bagian di sisi kiri, menurut kelompoknya.
const GROUPS: [(&str, &[Section]); 3] = [
    ("Akun", &[Section::Account]),
    ("Menonton", &[Section::Playback, Section::Captions, Section::Notify]),
    ("Aplikasi", &[Section::Data, Section::StartMenu, Section::Keys, Section::About]),
];

impl Section {
    /// Semua bagian, urut seperti di sisi kiri.
    pub fn all() -> impl Iterator<Item = Section> {
        GROUPS.iter().flat_map(|(_, sections)| sections.iter().copied())
    }

    pub fn title(self) -> &'static str {
        match self {
            Section::Account => GOOGLE,
            Section::Playback => "Pemutaran",
            Section::Captions => "Subtitle",
            Section::Notify => "Notifikasi",
            Section::Data => "Data",
            Section::StartMenu => "Menu Start",
            Section::Keys => "Pintasan",
            Section::About => "Tentang",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Section::Account => Icon::Person,
            Section::Playback => Icon::Play,
            Section::Captions => Icon::Captions,
            Section::Notify => Icon::Bell,
            Section::Data => Icon::Folder,
            Section::StartMenu => Icon::Tiles,
            Section::Keys => Icon::Keyboard,
            Section::About => Icon::Info,
        }
    }
}

/// Yang bisa dicari: bagiannya, judul barisnya, dan kata lain yang mungkin
/// diketik orang untuk mencarinya.
const ENTRIES: [(Section, &str, &str); 16] = [
    (Section::Account, GOOGLE, "masuk login keluar logout youtube"),
    (Section::Playback, QUALITY, "resolusi otomatis 1080p 720p 480p 360p 240p hd"),
    (Section::Playback, SOUND, "suara dub asli indonesia inggris"),
    (Section::Playback, AUTOPLAY, "autoplay otomatis"),
    (Section::Captions, CAPTIONS, "cc teks"),
    (Section::Captions, CAPTION_LOOK, "ukuran huruf font warna latar tepi letak"),
    (Section::Notify, NOTIFY, "langganan kanal lonceng unggahan"),
    (Section::Data, KEEP_HISTORY, "riwayat"),
    (Section::Data, WATCH_HISTORY, "hapus"),
    (Section::Data, SEARCH_HISTORY, "hapus cari"),
    (Section::Data, DATA_FOLDER, "lokasi simpan berkas"),
    (Section::StartMenu, START_MENU, "pintasan shortcut windows"),
    (Section::Keys, KEYBOARD, "keyboard shortcut spasi"),
    (Section::About, VERSION, "update pembaruan unduh cek baru"),
    (Section::About, CHECK_UPDATES, "update pembaruan notifikasi"),
    (Section::About, SOURCE, "github gpl situs"),
];

/// Pengaturan yang cocok dengan `query`: semua katanya ada di judul, kata lain,
/// atau nama bagiannya.
fn matching(query: &str) -> Vec<(Section, &'static str)> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    ENTRIES
        .iter()
        .filter(|(section, title, more)| {
            let all = format!("{title} {more} {}", section.title()).to_lowercase();
            words.iter().all(|word| all.contains(word))
        })
        .map(|(section, title, _)| (*section, *title))
        .collect()
}

/// Jendela Pengaturan yang sedang terbuka.
pub struct Dialog {
    section: Section,
    /// Isi kolom cari pengaturan.
    query: String,
    /// Kolom carinya minta fokus pada bingkai berikutnya.
    focus: bool,
    /// Kapan jendelanya dibuka, dan kapan bagiannya terakhir berganti.
    opened: Option<f64>,
    turned: f64,
    /// Baris yang dipilih dari hasil pencarian. Tepinya menyala sebentar, dan
    /// isinya bergulir ke sana sekali.
    marked: Option<Mark>,
}

struct Mark {
    title: &'static str,
    since: f64,
    reached: bool,
}

/// Lama tepi baris hasil pencarian menyala, dalam detik.
const MARK_SHOWN: f64 = 1.8;

impl Dialog {
    pub fn new(section: Section) -> Dialog {
        Dialog { section, query: String::new(), focus: false, opened: None, turned: f64::NEG_INFINITY, marked: None }
    }

    /// Bagian yang sedang terbuka.
    pub fn section(&self) -> Section {
        self.section
    }

    /// Berpindah ke `section`.
    pub fn turn(&mut self, section: Section, now: f64) {
        self.marked = None;
        if section != self.section {
            self.section = section;
            self.turned = now;
        }
    }

    fn pick(&mut self, (section, title): (Section, &'static str), now: f64) {
        self.turn(section, now);
        self.marked = Some(Mark { title, since: now, reached: false });
    }

    /// Menandai baris `title` di `rect` kalau baru dipilih dari pencarian.
    fn mark(&mut self, ui: &Ui, title: &str, rect: Rect) {
        let Some(mark) = self.marked.as_mut().filter(|mark| mark.title == title) else { return };
        if !std::mem::replace(&mut mark.reached, true) {
            ui.scroll_to_rect(rect.expand(12.0), None);
        }
        let shown = 1.0 - gerak::linear(ui.ctx(), mark.since, MARK_SHOWN);
        if shown > 0.0 {
            let edge = Stroke::new(2.0, theme::ACCENT.gamma_multiply((shown * 2.0).min(1.0)));
            ui.painter().rect_stroke(rect, ROW_RADIUS, edge, StrokeKind::Inside);
        } else {
            self.marked = None;
        }
    }
}

const RADIUS: u8 = 20;
const SIDE_WIDTH: f32 = 224.0;
const HEADER: f32 = 56.0;
const PAD: i8 = 24;
const ROW_RADIUS: u8 = 14;

/// Menggambar jendelanya, kalau sedang terbuka.
pub fn show(ctx: &Context, window: Rect, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    let Some(mut dialog) = state.settings.take() else { return };
    let now = gerak::now(ctx);
    let shown = gerak::progress(ctx, *dialog.opened.get_or_insert(now), gerak::PAGE);
    let search = Id::unique("cari-pengaturan");
    keys(ctx, &mut dialog, search);

    let size = vec2((window.width() - 72.0).min(900.0), (window.height() - 56.0).min(700.0)).max(vec2(480.0, 320.0));
    let id = Id::unique("jendela-pengaturan");
    let area =
        Modal::default_area(id).default_size(size).anchor(Align2::CENTER_CENTER, vec2(0.0, (1.0 - shown) * 12.0));
    let modal = Modal::new(id)
        .area(area)
        .frame(Frame::NONE)
        .backdrop_color(Color32::from_black_alpha((150.0 * shown) as u8))
        .show(ctx, |ui| {
            ui.set_opacity(shown);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            introduce(ui, rect, "Pengaturan");
            let painter = ui.painter();
            paint::glow(painter, rect, RADIUS, Color32::from_black_alpha(140), 48);
            painter.rect_filled(rect, RADIUS, theme::PANEL);
            let side = rect.with_max_x(rect.left() + SIDE_WIDTH);
            painter.rect_filled(side, CornerRadius { nw: RADIUS, sw: RADIUS, ne: 0, se: 0 }, theme::BG);
            painter.rect_stroke(rect, RADIUS, Stroke::new(1.0, theme::LINE), StrokeKind::Outside);
            sections(ui, side, &mut dialog, search, now);
            let main = rect.with_min_x(side.right());
            let close = header(ui, main.with_max_y(main.top() + HEADER), dialog.section);
            body(ui, main.with_min_y(main.top() + HEADER), &mut dialog, cx, content);
            close
        });
    if modal.should_close() || modal.inner {
        state.last_section = dialog.section;
    } else {
        state.settings = Some(dialog);
    }
}

/// Memberi nama dan letak pada jendela melayang tempat `ui` berada, supaya
/// pembaca layar menyebutnya. Bawaan egui mengosongkan keduanya.
fn introduce(ui: &Ui, rect: Rect, title: &str) {
    let Some(modal) = ui.stack().iter().find(|stack| stack.kind() == Some(UiKind::Modal)) else { return };
    let rect = rect * ui.pixels_per_point();
    let (min, max) = (rect.min.to_vec2(), rect.max.to_vec2());
    ui.ctx().accesskit_node_builder(modal.unique_id, |node| {
        node.set_label(title);
        node.set_bounds(accesskit::Rect { x0: min.x.into(), y0: min.y.into(), x1: max.x.into(), y1: max.y.into() });
    });
}

/// Garis miring atau Ctrl + F membuka kolom cari. Esc mengosongkan kolom cari
/// lebih dulu sebelum menutup jendelanya.
fn keys(ctx: &Context, dialog: &mut Dialog, search: Id) {
    let typing = ctx.memory(|memory| memory.has_focus(search));
    let slash = |event: &Event| matches!(event, Event::Text(text) if text == "/");
    let asked = ctx.input_mut(|input| {
        let find = input.consume_key(Modifiers::COMMAND, Key::F);
        let before = input.events.len();
        if !typing {
            input.events.retain(|event| !slash(event));
        }
        find || input.events.len() < before
    });
    dialog.focus |= asked;
    if !dialog.query.is_empty() && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        dialog.query.clear();
    }
}

/// Sisi kiri: kolom cari dan daftar bagian, atau hasil pencarian.
fn sections(ui: &mut Ui, rect: Rect, dialog: &mut Dialog, search: Id, now: f64) {
    let field = Rect::from_min_size(rect.min + vec2(14.0, 14.0), vec2(rect.width() - 28.0, 38.0));
    let entered = search_field(ui, field, dialog, search);

    let list = Rect::from_min_max(pos2(rect.left(), field.bottom() + 8.0), rect.max - vec2(0.0, 8.0));
    let mut area = parts::column(ui, list, Align::Min);
    area.set_clip_rect(list.intersect(ui.clip_rect()));
    let found = matching(&dialog.query);
    if entered && let Some(first) = found.first() {
        dialog.pick(*first, now);
    }
    let salt = ("daftar-pengaturan", dialog.query.is_empty());
    ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(&mut area, |ui| {
        Frame::new().inner_margin(Margin { left: 10, right: 10, top: 0, bottom: 6 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let query = dialog.query.trim();
            if !query.is_empty() {
                if found.is_empty() {
                    let text = format!("Tidak ada pengaturan yang cocok dengan \"{query}\".");
                    Frame::new().inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| note(ui, &text, 13.0));
                }
                for entry in found {
                    if result_row(ui, entry).clicked() {
                        dialog.pick(entry, now);
                    }
                }
                return;
            }
            for (group, sections) in GROUPS {
                ui.add_space(6.0);
                let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
                let text = RichText::new(group).font(theme::semibold(12.0)).color(theme::FAINT);
                parts::text_in(ui, row.shrink2(vec2(10.0, 0.0)), Align::Min, text);
                for section in sections {
                    if section_row(ui, *section, dialog.section == *section).clicked() {
                        dialog.turn(*section, now);
                    }
                }
            }
        });
    });
}

/// Kolom cari pengaturan. Mengembalikan benar kalau Enter ditekan di dalamnya.
fn search_field(ui: &mut Ui, rect: Rect, dialog: &mut Dialog, id: Id) -> bool {
    let focused = ui.memory(|memory| memory.has_focus(id));
    let fill = if focused { theme::SURFACE_HIGH } else { theme::SURFACE };
    let frame =
        Frame::new().fill(fill).corner_radius(12).inner_margin(Margin { left: 36, right: 12, top: 9, bottom: 9 });
    let mut area = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    let response = area.add(
        TextEdit::singleline(&mut dialog.query)
            .id(id)
            .hint_text(RichText::new("Cari pengaturan").color(theme::FAINT))
            .font(theme::regular(13.5))
            .desired_width(rect.width())
            .frame(frame),
    );
    ui.ctx().accesskit_node_builder(id, |node| node.set_label("Cari pengaturan"));
    if std::mem::take(&mut dialog.focus) {
        response.request_focus();
    }
    let painter = ui.painter();
    let area = response.rect;
    if focused {
        let edge = Stroke::new(1.5, theme::ACCENT.gamma_multiply(0.8));
        painter.rect_stroke(area, 12, edge, StrokeKind::Inside);
    }
    let glass = Rect::from_center_size(pos2(area.left() + 19.0, area.center().y), Vec2::splat(14.0));
    widgets::paint_icon(painter, glass, Icon::Search, if focused { theme::TEXT } else { theme::MUTED });
    if !focused && dialog.query.is_empty() {
        let cap = Rect::from_center_size(pos2(area.right() - 20.0, area.center().y), vec2(22.0, 20.0));
        painter.rect_filled(cap, 6, Color32::from_white_alpha(16));
        painter.text(cap.center(), Align2::CENTER_CENTER, "/", theme::semibold(12.0), theme::MUTED);
    }
    response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

/// Satu bagian di sisi kiri.
fn section_row(ui: &mut Ui, section: Section, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 33.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, active, section.title()));
    let lit = widgets::lit(ui, &response);
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, 10, theme::PINK.gamma_multiply(0.2));
    } else {
        painter.rect_filled(rect, 10, Color32::from_white_alpha((12.0 * lit) as u8));
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 10, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
    }
    let ink = if active { theme::WHITE } else { theme::mix(theme::MUTED, theme::WHITE, lit) };
    let icon = Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), Vec2::splat(15.0));
    widgets::paint_icon(painter, icon, section.icon(), ink);
    let font = if active { theme::semibold(13.5) } else { theme::regular(13.5) };
    painter.text(pos2(rect.left() + 38.0, rect.center().y), Align2::LEFT_CENTER, section.title(), font, ink);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu hasil pencarian: judul pengaturannya, dan bagiannya di bawahnya.
fn result_row(ui: &mut Ui, (section, title): (Section, &'static str)) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{title}, {}", section.title())));
    let lit = widgets::lit(ui, &response);
    ui.painter().rect_filled(rect, 10, Color32::from_white_alpha((14.0 * lit) as u8));
    let texts = Rect::from_center_size(rect.center(), vec2(rect.width() - 20.0, 36.0));
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(parts::plain_label(RichText::new(title).font(theme::semibold(13.0)).color(theme::TEXT)));
    lines.add(parts::plain_label(RichText::new(section.title()).font(theme::regular(12.0)).color(theme::MUTED)));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Nama bagian yang terbuka dan tombol tutup. Mengembalikan benar kalau
/// jendelanya diminta tutup.
fn header(ui: &mut Ui, rect: Rect, section: Section) -> bool {
    let line = Rect::from_min_max(pos2(rect.left() + f32::from(PAD), rect.top()), rect.max);
    let mut area = ui.new_child(UiBuilder::new().max_rect(line).layout(Layout::left_to_right(Align::Center)));
    area.spacing_mut().item_spacing.x = 8.0;
    area.add(parts::plain_label(RichText::new("Pengaturan").font(theme::regular(14.0)).color(theme::MUTED)));
    let (arrow, _) = area.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
    widgets::paint_icon(area.painter(), arrow, Icon::Right, theme::FAINT);
    area.add(parts::plain_label(RichText::new(section.title()).font(theme::semibold(14.5)).color(theme::WHITE)));
    let close = Rect::from_center_size(pos2(rect.right() - 30.0, rect.center().y), Vec2::splat(30.0));
    let id = Id::unique("tutup-pengaturan");
    widgets::icon_button(ui, close, id, Icon::Close, "Tutup pengaturan", ButtonLook::Clear, true).clicked()
}

/// Isi bagian yang terbuka.
fn body(ui: &mut Ui, rect: Rect, dialog: &mut Dialog, cx: &mut Cx<'_>, content: &Content<'_>) {
    let shown = gerak::progress(ui.ctx(), dialog.turned, gerak::PAGE);
    let area = Rect::from_min_max(rect.min, rect.max - vec2(2.0, 6.0));
    let mut page = parts::column(ui, area.translate(vec2(0.0, (1.0 - shown) * 10.0)), Align::Min);
    page.set_clip_rect(area.intersect(ui.clip_rect()));
    page.multiply_opacity(shown);
    let section = dialog.section;
    ScrollArea::vertical().id_salt(("isi-pengaturan", section)).auto_shrink([false, false]).show(&mut page, |ui| {
        Frame::new().inner_margin(Margin { left: PAD, right: PAD, top: 2, bottom: PAD }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            match section {
                Section::Account => {
                    let top = ui.cursor().top();
                    account::section(ui, cx, content.account);
                    let whole = Rect::from_min_max(pos2(ui.min_rect().left(), top), ui.min_rect().max);
                    dialog.mark(ui, GOOGLE, whole.expand(8.0));
                }
                Section::Playback => playback(ui, dialog, cx, content),
                Section::Captions => subtitles(ui, dialog, cx, content),
                Section::Notify => notify(ui, dialog, cx, content),
                Section::Data => data(ui, dialog, cx, content),
                Section::StartMenu => start_menu(ui, dialog, cx, content),
                Section::Keys => shortcuts(ui, dialog),
                Section::About => about(ui, dialog, cx, content),
            }
        });
    });
}

/// Baris nyala atau mati. Mengembalikan benar kalau diklik.
fn switch(ui: &mut Ui, dialog: &mut Dialog, title: &'static str, detail: &str, on: bool) -> bool {
    let response = widgets::switch_row(ui, title, detail, on);
    dialog.mark(ui, title, response.rect);
    response.clicked()
}

/// Baris dengan satu tombol di kanannya. `name` nama tombolnya untuk pembaca
/// layar. Mengembalikan letak barisnya, dan benar kalau tombolnya diklik.
fn button_row(ui: &mut Ui, title: &str, detail: &str, button: &str, name: &str, look: PillLook) -> (Rect, bool) {
    let width = widgets::small_pill_width(ui, false, button);
    let (rect, control) = widgets::control_row(ui, title, detail, vec2(width, 36.0));
    let mut area = ui.new_child(UiBuilder::new().max_rect(control).layout(Layout::right_to_left(Align::Center)));
    (rect, widgets::small_pill(&mut area, None, button, name, look).clicked())
}

fn note(ui: &mut Ui, text: &str, size: f32) {
    ui.add(Label::new(RichText::new(text).font(theme::regular(size)).color(theme::MUTED)).wrap());
}

/// Kotak tempat sebuah pengaturan yang isinya lebih dari satu baris.
fn card(ui: &mut Ui, dialog: &mut Dialog, title: &'static str, add_contents: impl FnOnce(&mut Ui)) {
    let frame = Frame::new().fill(Color32::from_white_alpha(8)).corner_radius(ROW_RADIUS);
    let shown = frame.inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new(title).font(theme::semibold(15.0)).color(theme::WHITE));
        add_contents(ui);
    });
    dialog.mark(ui, title, shown.response.rect);
}

/// Judul, keterangan, dan deretan pilihannya. Mengembalikan pilihan yang baru.
fn chips_row<T: PartialEq + Clone>(
    ui: &mut Ui,
    dialog: &mut Dialog,
    title: &'static str,
    detail: &str,
    options: &[(String, T)],
    chosen: &T,
) -> Option<T> {
    let mut picked = None;
    card(ui, dialog, title, |ui| {
        ui.label(RichText::new(detail).font(theme::regular(13.0)).color(theme::MUTED));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (label, value) in options {
                if widgets::chip(ui, label, value == chosen).clicked() && value != chosen {
                    picked = Some(value.clone());
                }
            }
        });
    });
    picked
}

/// Kualitas yang bisa dikunci. Kosong berarti otomatis.
const QUALITIES: [Option<u32>; 6] = [None, Some(1080), Some(720), Some(480), Some(360), Some(240)];

/// Bahasa audio yang selalu ditawarkan, selain suara asli.
const SOUNDS: [&str; 2] = ["id", "en"];

fn playback(ui: &mut Ui, dialog: &mut Dialog, cx: &mut Cx<'_>, content: &Content<'_>) {
    let settings = content.settings;
    let detail = "Otomatis mengikuti kecepatan internet, besar gambar di layar, dan kemampuan PC. Paling tinggi 1080p.";
    let name = |quality: u32| format!("{quality}p");
    let options = QUALITIES.map(|quality| (quality.map_or_else(|| "Otomatis".to_owned(), name), quality));
    if let Some(quality) = chips_row(ui, dialog, QUALITY, detail, &options, &settings.quality) {
        cx.actions.push(Action::SetQuality(quality));
    }

    let detail = "Dub dalam bahasa ini diputar kalau videonya punya. Video lain tetap memakai suara asli.";
    // Bahasa lain yang pernah dipilih saat menonton ikut ditawarkan.
    let chosen = settings.sound.as_deref().map(|sound| language::base(sound.split('.').next().unwrap_or_default()));
    let mut options = vec![("Asli".to_owned(), None)];
    let own = chosen.as_deref().filter(|code| !SOUNDS.contains(code));
    for code in SOUNDS.into_iter().chain(own) {
        options.push((language::name(code).unwrap_or(code).to_owned(), Some(code.to_owned())));
    }
    if let Some(sound) = chips_row(ui, dialog, SOUND, detail, &options, &chosen) {
        cx.actions.push(Action::SetSound(sound));
    }

    let detail = "Setelah video selesai, video berikutnya di antrean atau video terkait diputar.";
    if switch(ui, dialog, AUTOPLAY, detail, settings.autoplay) {
        cx.actions.push(Action::SetAutoplay(!settings.autoplay));
    }
}

fn subtitles(ui: &mut Ui, dialog: &mut Dialog, cx: &mut Cx<'_>, content: &Content<'_>) {
    let settings = content.settings;
    let detail = "Dipakai kalau videonya punya subtitle. Bahasanya bisa dipilih saat menonton.";
    if switch(ui, dialog, CAPTIONS, detail, settings.captions) {
        cx.actions.push(Action::ToggleCaptions);
    }
    let look = settings.caption_look;
    card(ui, dialog, CAPTION_LOOK, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.add_space(8.0);
        captions::preview(ui, look);
        ui.add_space(2.0);
        if let Some(look) = captions::options(ui, look, 40.0, true) {
            cx.actions.push(Action::SetCaptionLook(look));
        }
        if look != CaptionLook::default() {
            let label = "Kembalikan seperti semula";
            if widgets::small_pill(ui, Some(Icon::Replay), label, label, PillLook::Quiet).clicked() {
                cx.actions.push(Action::SetCaptionLook(CaptionLook::default()));
            }
        }
    });
}

fn notify(ui: &mut Ui, dialog: &mut Dialog, cx: &mut Cx<'_>, content: &Content<'_>) {
    let settings = content.settings;
    let own = |channel: &&Channel| settings.rings(&channel.id) != settings.notify;
    let own = content.lists.channels.iter().filter(own).count();
    let mut detail =
        "Kanal langganan diperiksa setiap setengah jam selama aplikasi ini terbuka, juga saat jendelanya diperkecil. "
            .to_owned();
    detail += &match (own, settings.notify) {
        (0, _) => "Satu kanal bisa diatur sendiri dengan lonceng di halamannya.".to_owned(),
        (own, true) => format!("{own} kanal dikecualikan dengan lonceng di halamannya."),
        (own, false) => format!("Sekarang hanya {own} kanal yang loncengnya dinyalakan."),
    };
    if !content.start_menu {
        detail += " Tanpa pintasan di menu Start, Windows tidak menampilkan notifikasinya.";
    }
    if switch(ui, dialog, NOTIFY, &detail, settings.notify) {
        cx.actions.push(Action::SetNotify(!settings.notify));
    }
}

fn data(ui: &mut Ui, dialog: &mut Dialog, cx: &mut Cx<'_>, content: &Content<'_>) {
    let settings = content.settings;
    let detail = "Dipakai untuk melanjutkan video yang belum selesai dan untuk saran di beranda. Hanya disimpan di komputer ini.";
    if switch(ui, dialog, KEEP_HISTORY, detail, settings.keep_history) {
        cx.actions.push(Action::SetKeepHistory(!settings.keep_history));
    }
    let count = content.library.history.len();
    let kept = (count > 0).then(|| (format!("{count} video di komputer ini."), "Hapus riwayat tontonan"));
    if history_row(ui, dialog, WATCH_HISTORY, kept, "Belum ada video yang dicatat.") {
        cx.actions.push(Action::ClearHistory);
    }
    let count = content.library.searches.len();
    let kept = (count > 0)
        .then(|| (format!("{count} pencarian terakhir, tampil di bawah kolom cari."), "Hapus riwayat pencarian"));
    if history_row(ui, dialog, SEARCH_HISTORY, kept, "Belum ada pencarian yang dicatat.") {
        cx.actions.push(Action::ForgetSearches);
    }
    let Some(folder) = content.data_folder else {
        return note(ui, "Koleksi dan pengaturan tidak disimpan di komputer ini.", 14.0);
    };
    let detail =
        format!("Koleksi, pengaturan, dan sesi akun ada di {}. Tidak ada yang dikirim ke BFTX.", folder.display());
    let button = "Buka folder";
    let (rect, clicked) = button_row(ui, DATA_FOLDER, &detail, button, "Buka folder data", PillLook::Quiet);
    dialog.mark(ui, DATA_FOLDER, rect);
    if clicked {
        cx.actions.push(Action::OpenDataFolder);
    }
}

/// Baris sebuah riwayat. `kept` keterangan isinya dan nama tombol hapusnya,
/// atau kosong kalau riwayatnya belum berisi. Mengembalikan benar kalau diminta
/// dihapus.
fn history_row(
    ui: &mut Ui,
    dialog: &mut Dialog,
    title: &'static str,
    kept: Option<(String, &str)>,
    empty: &str,
) -> bool {
    let (rect, clicked) = match kept {
        Some((detail, name)) => button_row(ui, title, &detail, "Hapus", name, PillLook::Quiet),
        None => (widgets::control_row(ui, title, empty, Vec2::ZERO).0, false),
    };
    dialog.mark(ui, title, rect);
    clicked
}

fn start_menu(ui: &mut Ui, dialog: &mut Dialog, cx: &mut Cx<'_>, content: &Content<'_>) {
    let detail = "Lewat pintasan ini Windows mengenali nama BFTX Video, untuk kontrol media dan notifikasinya. Letaknya mengikuti program ini.";
    if switch(ui, dialog, START_MENU, detail, content.start_menu) {
        cx.actions.push(Action::SetStartMenu(!content.start_menu));
    }
}

/// Tombol yang ditekan bersama.
type Chord = &'static [&'static str];

/// Guna tiap tombol papan ketik, tombolnya, dan kata di antara dua tombol yang
/// ditulis di satu baris.
const KEYS: [(&str, &[Chord], &str); 17] = [
    ("Putar dan jeda", &[&["Spasi"], &["K"]], "atau"),
    ("Mundur dan maju 10 detik", &[&["J"], &["L"]], "dan"),
    ("Mundur dan maju 5 detik", &[&["Kiri"], &["Kanan"]], "dan"),
    ("Volume", &[&["Atas"], &["Bawah"]], "dan"),
    ("Bisukan", &[&["M"]], ""),
    ("Layar penuh", &[&["F"]], ""),
    ("Video selebar jendela", &[&["T"]], ""),
    ("Kecilkan video ke pojok", &[&["I"]], ""),
    ("Subtitle", &[&["C"]], ""),
    ("Video berikutnya", &[&["N"]], ""),
    ("Video sebelumnya di antrean", &[&["P"]], ""),
    ("Lompat ke bagian video", &[&["0"], &["9"]], "sampai"),
    ("Kecepatan putar", &[&["Shift", ","], &["Shift", "."]], "dan"),
    ("Kolom cari", &[&["/"], &["Ctrl", "F"]], "atau"),
    ("Kembali dan maju", &[&["Alt", "Kiri"], &["Alt", "Kanan"]], "dan"),
    ("Buka Pengaturan", &[&["Ctrl", "Koma"]], ""),
    ("Cari pengaturan", &[&["/"]], ""),
];

fn shortcuts(ui: &mut Ui, dialog: &mut Dialog) {
    let top = ui.cursor().top();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (index, (title, chords, between)) in KEYS.into_iter().enumerate() {
            key_row(ui, title, chords, between, index > 0);
        }
    });
    let whole = Rect::from_min_max(pos2(ui.min_rect().left(), top), ui.min_rect().max);
    dialog.mark(ui, KEYBOARD, whole);
}

/// Satu baris tombol papan ketik: gunanya di kiri, tombolnya di kanan. `line`
/// menarik garis pemisah di atasnya.
fn key_row(ui: &mut Ui, title: &str, chords: &[Chord], between: &str, line: bool) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
    response.widget_info(|| {
        let chords: Vec<String> = chords.iter().map(|chord| chord.join(" + ")).collect();
        WidgetInfo::labeled(Role::Label, true, format!("{title}: {}", chords.join(&format!(" {between} "))))
    });
    let painter = ui.painter();
    if line {
        painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, theme::LINE));
    }
    let middle = rect.center().y;
    painter.text(pos2(rect.left() + 4.0, middle), Align2::LEFT_CENTER, title, theme::regular(14.0), theme::TEXT);
    let mut right = rect.right() - 4.0;
    for (index, chord) in chords.iter().enumerate().rev() {
        for key in chord.iter().rev() {
            let text = painter.layout_no_wrap((*key).to_owned(), theme::semibold(12.5), theme::TEXT);
            let width = (text.size().x + 18.0).max(28.0);
            let cap = Rect::from_center_size(pos2(right - width / 2.0, middle), vec2(width, 26.0));
            painter.rect_filled(cap, 7, theme::SURFACE);
            painter.rect_stroke(cap, 7, Stroke::new(1.0, theme::SURFACE_HIGH), StrokeKind::Inside);
            painter.galley(cap.center() - text.size() / 2.0, text, theme::TEXT);
            right = cap.left() - 6.0;
        }
        if index > 0 {
            let at = pos2(right - 2.0, middle);
            let word = painter.text(at, Align2::RIGHT_CENTER, between, theme::regular(13.0), theme::MUTED);
            right = word.left() - 8.0;
        }
    }
}

fn about(ui: &mut Ui, dialog: &mut Dialog, cx: &mut Cx<'_>, content: &Content<'_>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
    let logo = Rect::from_min_size(pos2(rect.left(), rect.center().y - 28.0), Vec2::splat(56.0));
    paint::logo(ui.painter(), logo);
    let texts = Rect::from_min_max(pos2(logo.right() + 14.0, logo.top() + 4.0), pos2(rect.right(), logo.bottom()));
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 2.0;
    lines.add(parts::plain_label(RichText::new("BFTX Video").font(theme::bold(20.0)).color(theme::WHITE)));
    let text = "Aplikasi menonton YouTube untuk Windows dan Android.";
    lines.add(parts::plain_label(RichText::new(text).font(theme::regular(13.5)).color(theme::MUTED)));

    version_row(ui, dialog, cx, content);
    let on = content.settings.check_updates;
    if switch(ui, dialog, CHECK_UPDATES, "Sekali sehari aplikasi melihat nomor versi terbaru di GitHub.", on) {
        cx.actions.push(Action::SetCheckUpdates(!on));
    }

    ui.add_space(8.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    parts::text_in(ui, rect, Align::Min, RichText::new(SOURCE).font(theme::semibold(15.0)).color(theme::WHITE));
    dialog.mark(ui, SOURCE, rect);
    note(
        ui,
        "Kode sumbernya terbuka dengan lisensi GNU GPL versi 3 atau yang lebih baru. BFTX Video dibuat sendiri dan tidak didukung YouTube atau Google.",
        14.0,
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let buttons = [
            ("Buka GitHub", "Buka halaman BFTX Video di GitHub", REPOSITORY),
            ("Buka situs", "Buka situs BFTX Video", update::WEBSITE),
        ];
        for (label, name, address) in buttons {
            if widgets::small_pill(ui, None, label, name, PillLook::Quiet).clicked() {
                cx.actions.push(Action::OpenOutside(address.to_owned()));
            }
        }
    });
}

/// Versi yang sedang berjalan, dan apakah ada yang lebih baru.
fn version_row(ui: &mut Ui, dialog: &mut Dialog, cx: &mut Cx<'_>, content: &Content<'_>) {
    const CHECK: &str = "Cek versi baru";
    const AGAIN: &str = "Cek lagi";
    let checked = content.settings.update_checked;
    let (detail, button) = match content.update {
        UpdateState::Unknown if checked == 0 => ("Versi baru belum pernah dicek.".to_owned(), CHECK),
        UpdateState::Unknown => {
            let when = time::relative(checked, time::now()).to_lowercase();
            (format!("Versi baru terakhir dicek {when}."), CHECK)
        }
        UpdateState::Checking => ("Mencari versi baru di GitHub.".to_owned(), CHECK),
        UpdateState::Latest => ("Ini versi terbaru.".to_owned(), AGAIN),
        UpdateState::Failed => ("Versi baru tidak bisa dicek. Periksa sambungan internet.".to_owned(), AGAIN),
        UpdateState::Newer(version) => (format!("Versi {version} sudah bisa diunduh."), "Buka halaman unduhan"),
    };
    let newer = matches!(content.update, UpdateState::Newer(_));
    let look = if newer { PillLook::Primary } else { PillLook::Quiet };
    let title = format!("{VERSION} {}", update::RUNNING);
    let (rect, clicked) = button_row(ui, &title, &detail, button, button, look);
    dialog.mark(ui, VERSION, rect);
    if clicked && newer {
        cx.actions.push(Action::OpenOutside(update::WEBSITE.to_owned()));
    } else if clicked && *content.update != UpdateState::Checking {
        cx.actions.push(Action::CheckUpdate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_comes_first_and_the_version_last() {
        let listed: Vec<Section> = Section::all().collect();
        assert_eq!((listed.first(), listed.last()), (Some(&Section::Account), Some(&Section::About)));
        assert_eq!(Section::default(), Section::Account);
        assert_eq!(listed.len(), 8);
        for section in &listed {
            assert_eq!(listed.iter().filter(|other| *other == section).count(), 1, "{section:?}");
            assert!(ENTRIES.iter().any(|(of, ..)| of == section), "{section:?} tidak bisa dicari");
        }
    }

    #[test]
    fn settings_are_found_by_title_or_other_words() {
        assert_eq!(matching("dub"), [(Section::Playback, SOUND)]);
        assert_eq!(matching("  Font  SUBTITLE "), [(Section::Captions, CAPTION_LOOK)]);
        assert_eq!(matching("versi"), [(Section::About, VERSION), (Section::About, CHECK_UPDATES)]);
        assert_eq!(matching("riwayat hapus"), [(Section::Data, WATCH_HISTORY), (Section::Data, SEARCH_HISTORY)]);
        assert_eq!(matching("kulkas"), []);
        assert_eq!(matching("   "), []);
    }

    #[test]
    fn opening_a_section_again_does_not_replay_its_entrance() {
        let mut dialog = Dialog::new(Section::Data);
        dialog.pick((Section::About, VERSION), 5.0);
        assert_eq!((dialog.section, dialog.turned), (Section::About, 5.0));
        assert!(dialog.marked.is_some());
        dialog.turn(Section::About, 9.0);
        assert_eq!(dialog.turned, 5.0);
        assert!(dialog.marked.is_none(), "tandanya hilang begitu bagiannya diklik");
    }

    /// Tombol yang ditulis di sini juga yang dipakai jendela ini sendiri.
    #[test]
    fn every_key_is_listed_with_its_use() {
        for (title, chords, between) in KEYS {
            assert!(!chords.is_empty() && chords.iter().all(|chord| !chord.is_empty()), "{title}");
            assert_eq!(chords.len() > 1, !between.is_empty(), "{title}");
        }
    }
}
