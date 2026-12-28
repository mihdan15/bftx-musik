//! Dialog Pengaturan: daftar bagian dan kolom cari di kiri, isinya di kanan.
//!
//! Dialognya melayang di atas halaman yang sedang dibuka dan tertutup dengan
//! Esc, tombol silang, atau klik di luarnya. Tiap pengaturan langsung
//! berlaku, jadi tidak ada tombol simpan.

use bftx_musik_core::equalizer::{self, BANDS, Gains};
use bftx_musik_core::model::HomeMusic;
use bftx_musik_core::palette::{self, ACCENTS, Palette, THEMES};
use bftx_musik_core::{translate, update};
use egui::{
    self, Align, Color32, Context, CornerRadius, CursorIcon, Event, Frame, Id, Key, Label, Layout, Margin, Modal,
    Modifiers, OpenUrl, Popup, Rect, RectAlign, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
    TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::pages::{CHECKING, SESSION_EXPIRED, SIGNING_IN};
use crate::store::{LyricsSize, MiniLook};
use crate::view::{AccountState, Action, Content, Setting, UpdateState, ViewState};
use crate::widgets::{self, ButtonLook, ChipState, ChoiceLook, CoverShape, Fader, Icon, PillLook};
use crate::{gerak, news, paint, parts, theme};

/// Alamat kode sumber aplikasi.
const REPOSITORY: &str = "https://github.com/mihdan15/bftx-musik";

/// Penjelasan sebelum masuk dengan akun Google.
const SIGN_IN_ABOUT: &str = "Masuk dengan akun Google untuk membuka playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music Anda di Koleksi. Halaman masuknya halaman Google sendiri di jendela terpisah, jadi BFTX Musik tidak melihat kata sandi Anda.";
const SIGN_IN_RISK: &str = "Yang disimpan hanya kuki sesi untuk youtube.com, terenkripsi untuk akun Windows ini. YouTube tidak mengizinkan aplikasi tidak resmi memakai akun, jadi Google bisa saja membatasi akun yang dipakai di sini.";

/// Nama tombol Keluar untuk pembaca layar.
const SIGN_OUT: &str = "Keluar dari akun Google";

// Judul tiap pengaturan. Dipakai di barisnya dan di hasil pencarian.
const AUTOPLAY: &str = "Putar lagu serupa setelah antrean habis";
const NORMALIZE: &str = "Samakan kekerasan suara";
const EQUALIZER: &str = "Equalizer";
const PRESET: &str = "Setelan siap pakai";
const TRANSLATE: &str = "Terjemahkan lirik";
const TRANSLATE_TO: &str = "Bahasa terjemahan";
const LATIN: &str = "Bacaan Latin";
const LYRICS_SIZE: &str = "Ukuran tulisan lirik";
const THEME: &str = "Tema";
const ACCENT: &str = "Warna aksen";
const BACKDROP: &str = "Latar dari sampul lagu";
const SIDE_COVER: &str = "Sampul di sisi kiri";
const HOME_MUSIC: &str = "Musik di beranda";
const MINI_LOOK: &str = "Bentuk mini player";
const OPEN_MINI: &str = "Buka mini player";
const MINI_ON_TOP: &str = "Tetap di atas jendela lain";
const MINI_LYRICS: &str = "Baris lirik di mini player";
const GOOGLE: &str = "Akun Google";
const TRAY: &str = "Tutup ke baki sistem";
const START_MENU: &str = "Pintasan di menu Start";
const DATA_FOLDER: &str = "Folder data";
const PLAY_HISTORY: &str = "Riwayat putar";
const SEARCH_HISTORY: &str = "Riwayat pencarian";
const CHECK_UPDATES: &str = "Beri tahu kalau ada versi baru";
const VERSION: &str = "Versi";
const NEWS: &str = "Yang baru di versi ini";
const SOURCE: &str = "Kode sumber dan lisensi";

/// Satu bagian Pengaturan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Section {
    #[default]
    Playback,
    Equalizer,
    Lyrics,
    Theme,
    Look,
    Mini,
    Account,
    Window,
    Data,
    Keys,
    About,
}

/// Bagian-bagian di sisi kiri, menurut kelompoknya.
const GROUPS: [(&str, &[Section]); 4] = [
    ("Mendengarkan", &[Section::Playback, Section::Equalizer, Section::Lyrics]),
    ("Tampilan", &[Section::Theme, Section::Look, Section::Mini]),
    ("Akun", &[Section::Account]),
    ("Aplikasi", &[Section::Window, Section::Data, Section::Keys, Section::About]),
];

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Playback => "Pemutaran",
            Section::Equalizer => "Equalizer",
            Section::Lyrics => "Lirik",
            Section::Theme => "Tema",
            Section::Look => "Tampilan",
            Section::Mini => "Mini player",
            Section::Account => "Akun Google",
            Section::Window => "Jendela",
            Section::Data => "Data",
            Section::Keys => "Pintasan",
            Section::About => "Tentang",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Section::Playback => Icon::Play,
            Section::Equalizer => Icon::Sliders,
            Section::Lyrics => Icon::Lines,
            Section::Theme => Icon::Palette,
            Section::Look => Icon::Screen,
            Section::Mini => Icon::Mini,
            Section::Account => Icon::Person,
            Section::Window => Icon::Window,
            Section::Data => Icon::Folder,
            Section::Keys => Icon::Keyboard,
            Section::About => Icon::Info,
        }
    }
}

/// Yang bisa dicari: bagiannya, judul barisnya, dan kata lain yang mungkin
/// diketik orang untuk mencarinya.
const ENTRIES: [(Section, &str, &str); 28] = [
    (Section::Playback, AUTOPLAY, "autoplay radio otomatis lanjut"),
    (Section::Playback, NORMALIZE, "normalisasi volume nyaring loudness"),
    (Section::Equalizer, EQUALIZER, "eq nada suara"),
    (Section::Equalizer, PRESET, "preset bas bass treble vokal rock pop akustik"),
    (Section::Lyrics, TRANSLATE, "terjemahan translate google"),
    (Section::Lyrics, TRANSLATE_TO, "tujuan indonesia inggris translate"),
    (Section::Lyrics, LATIN, "romaji romanisasi jepang korea arab"),
    (Section::Lyrics, LYRICS_SIZE, "huruf teks besar kecil font"),
    (Section::Theme, THEME, "warna gelap terang dark light mode"),
    (Section::Theme, ACCENT, "pink merah oranye kuning hijau biru ungu"),
    (Section::Look, BACKDROP, "blur kabur gambar"),
    (Section::Look, SIDE_COVER, "gambar album"),
    (Section::Look, HOME_MUSIC, "fyp internasional luar negeri barat kpop lokal indonesia"),
    (Section::Mini, MINI_LOOK, "kartu panel atas dynamic island notch"),
    (Section::Mini, OPEN_MINI, "jendela kecil"),
    (Section::Mini, MINI_ON_TOP, "always on top"),
    (Section::Mini, MINI_LYRICS, "jendela kecil"),
    (Section::Account, GOOGLE, "masuk login keluar youtube"),
    (Section::Window, TRAY, "tray close latar belakang"),
    (Section::Window, START_MENU, "shortcut unknown app"),
    (Section::Data, DATA_FOLDER, "lokasi simpan berkas"),
    (Section::Data, PLAY_HISTORY, "hapus"),
    (Section::Data, SEARCH_HISTORY, "hapus cari"),
    (Section::Keys, "Tombol papan ketik", "keyboard shortcut spasi"),
    (Section::About, VERSION, "update pembaruan unduh"),
    (Section::About, NEWS, "perubahan fitur pembaruan update"),
    (Section::About, CHECK_UPDATES, "update pembaruan pemberitahuan"),
    (Section::About, SOURCE, "github gpl situs"),
];

/// Pengaturan yang cocok dengan `query`: semua katanya ada di judul, kata
/// lain, atau nama bagiannya.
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

/// Dialog yang sedang terbuka.
pub struct Dialog {
    section: Section,
    /// Isi kolom cari pengaturan.
    query: String,
    /// Kolom carinya minta fokus pada bingkai berikutnya.
    focus: bool,
    /// Kapan dialognya dibuka, dan kapan bagiannya terakhir berganti.
    opened: Option<f64>,
    turned: f64,
    /// Baris yang dipilih dari hasil pencarian. Tepinya menyala sebentar, dan
    /// daftarnya bergulir ke sana sekali.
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

    fn turn(&mut self, section: Section, now: f64) {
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
            let stroke = Stroke::new(2.0, theme::accent_text().gamma_multiply((shown * 2.0).min(1.0)));
            ui.painter().rect_stroke(rect, 14, stroke, StrokeKind::Inside);
        } else {
            self.marked = None;
        }
    }
}

const RADIUS: u8 = 20;
const SIDE_WIDTH: f32 = 224.0;
const HEADER: f32 = 56.0;
const PAD: i8 = 24;

/// Menggambar dialognya, kalau sedang terbuka.
pub fn show(
    ctx: &Context,
    window: Rect,
    state: &mut ViewState,
    images: &mut Images,
    content: &Content<'_>,
    actions: &mut Vec<Action>,
) {
    let Some(mut dialog) = state.settings.take() else { return };
    let now = ctx.input(|input| input.time);
    let shown = gerak::progress(ctx, *dialog.opened.get_or_insert(now), gerak::PAGE);
    let search = Id::unique("cari-pengaturan");
    keys(ctx, &mut dialog, search);

    let size = vec2((window.width() - 72.0).min(900.0), (window.height() - 56.0).min(640.0)).max(vec2(480.0, 320.0));
    let id = Id::unique("pengaturan");
    let response = Modal::new(id)
        .area(
            Modal::default_area(id)
                .default_size(size)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, (1.0 - shown) * 12.0)),
        )
        .frame(Frame::NONE)
        .backdrop_color(Color32::from_black_alpha((150.0 * shown) as u8))
        .show(ctx, |ui| {
            ui.set_opacity(shown);
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            response.widget_info(|| WidgetInfo::labeled(Role::Dialog, true, "Pengaturan"));
            let painter = ui.painter();
            paint::glow(painter, rect, RADIUS, theme::shadow(140), 48);
            painter.rect_filled(rect, RADIUS, theme::panel());
            let side = rect.with_max_x(rect.left() + SIDE_WIDTH);
            painter.rect_filled(side, CornerRadius { nw: RADIUS, sw: RADIUS, ne: 0, se: 0 }, theme::bg());
            painter.rect_stroke(rect, RADIUS, Stroke::new(1.0, theme::line()), StrokeKind::Outside);
            sections(ui, side, &mut dialog, search, now);
            let main = rect.with_min_x(side.right());
            let close = header(ui, main.with_max_y(main.top() + HEADER), dialog.section);
            body(ui, main.with_min_y(main.top() + HEADER), &mut dialog, images, content, actions);
            close
        });
    if response.should_close() || response.inner || dialog_left(actions) {
        state.settings_section = dialog.section;
    } else {
        state.settings = Some(dialog);
    }
}

/// Mini player menggantikan jendela besar, jadi dialognya ikut tertutup.
fn dialog_left(actions: &[Action]) -> bool {
    actions.contains(&Action::ToggleMini)
}

/// Garis miring membuka kolom cari. Esc mengosongkan kolom cari lebih dulu
/// sebelum menutup dialognya.
fn keys(ctx: &Context, dialog: &mut Dialog, search: Id) {
    let typing = ctx.memory(|memory| memory.focused().is_some_and(|id| id == search));
    if !typing && ctx.input(|input| input.events.iter().any(|event| *event == Event::Text("/".to_owned()))) {
        ctx.input_mut(|input| input.events.retain(|event| *event != Event::Text("/".to_owned())));
        dialog.focus = true;
    }
    if !dialog.query.is_empty() && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
        dialog.query.clear();
    }
}

/// Sisi kiri: kolom cari dan daftar bagian, atau hasil pencarian.
fn sections(ui: &mut Ui, rect: Rect, dialog: &mut Dialog, search: Id, now: f64) {
    let field = Rect::from_min_size(rect.min + vec2(14.0, 14.0), vec2(rect.width() - 28.0, 38.0));
    let focused = ui.memory(|memory| memory.has_focus(search));
    let fill = if focused { theme::surface_high() } else { theme::surface() };
    let frame =
        Frame::new().fill(fill).corner_radius(12).inner_margin(Margin { left: 36, right: 12, top: 9, bottom: 9 });
    let response = ui.new_child(UiBuilder::new().max_rect(field).layout(Layout::left_to_right(Align::Center))).add(
        TextEdit::singleline(&mut dialog.query)
            .id(search)
            .hint_text(RichText::new("Cari pengaturan").color(theme::faint()))
            .font(theme::regular(13.5))
            .desired_width(field.width())
            .frame(frame),
    );
    if std::mem::take(&mut dialog.focus) {
        response.request_focus();
    }
    let painter = ui.painter();
    let area = response.rect;
    if focused {
        painter.rect_stroke(area, 12, Stroke::new(1.5, theme::accent_text().gamma_multiply(0.8)), StrokeKind::Inside);
    }
    let glass = Rect::from_center_size(pos2(area.left() + 19.0, area.center().y), Vec2::splat(14.0));
    widgets::paint_icon(painter, glass, Icon::Search, if focused { theme::text() } else { theme::muted() });
    if !focused && dialog.query.is_empty() {
        let cap = Rect::from_center_size(pos2(area.right() - 20.0, area.center().y), vec2(22.0, 20.0));
        painter.rect_filled(cap, 6, theme::veil(16));
        painter.text(cap.center(), egui::Align2::CENTER_CENTER, "/", theme::mono(12.0), theme::muted());
    }

    let list = Rect::from_min_max(pos2(rect.left(), field.bottom() + 8.0), rect.max - vec2(0.0, 8.0));
    let builder = UiBuilder::new().max_rect(list).layout(Layout::top_down(Align::Min));
    let mut area = ui.new_child(builder.ui_stack_info(theme::on_fill(theme::bg())));
    area.set_clip_rect(list.intersect(ui.clip_rect()));
    let found = matching(&dialog.query);
    if response.lost_focus()
        && ui.input(|input| input.key_pressed(Key::Enter))
        && let Some(first) = found.first()
    {
        dialog.pick(*first, now);
    }
    let salt = ("daftar-pengaturan", dialog.query.is_empty());
    ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(&mut area, |ui| {
        Frame::new().inner_margin(Margin { left: 10, right: 10, top: 0, bottom: 6 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            if !dialog.query.trim().is_empty() {
                if found.is_empty() {
                    let text = format!("Tidak ada pengaturan yang cocok dengan \"{}\".", dialog.query.trim());
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        note(ui, &text, 13.0);
                    });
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
                let text = RichText::new(group).font(theme::semibold(12.0)).color(theme::faint());
                parts::text_in(ui, row.shrink2(vec2(10.0, 0.0)), Align::Min, text);
                for section in sections {
                    if section_row(ui, *section, dialog.section == *section).clicked() {
                        dialog.marked = None;
                        dialog.turn(*section, now);
                    }
                }
            }
        });
    });
}

/// Satu bagian di sisi kiri.
fn section_row(ui: &mut Ui, section: Section, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 33.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Tab, true, active, section.title()));
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, 10, theme::accent().gamma_multiply(0.2));
    } else if lit {
        painter.rect_filled(rect, 10, theme::veil(12));
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 10, Stroke::new(1.5, theme::accent_text()), StrokeKind::Inside);
    }
    let ink = if active || lit { theme::strong() } else { theme::muted() };
    let icon = Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), Vec2::splat(15.0));
    widgets::paint_icon(painter, icon, section.icon(), ink);
    let font = if active { theme::semibold(13.5) } else { theme::regular(13.5) };
    painter.text(pos2(rect.left() + 38.0, rect.center().y), egui::Align2::LEFT_CENTER, section.title(), font, ink);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu hasil pencarian: judul pengaturannya, dan bagiannya di bawahnya.
fn result_row(ui: &mut Ui, (section, title): (Section, &'static str)) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{title}, {}", section.title())));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 10, theme::veil(14));
    }
    let texts = Rect::from_center_size(rect.center(), vec2(rect.width() - 20.0, 36.0));
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(parts::plain_label(RichText::new(title).font(theme::semibold(13.0)).color(theme::text())));
    lines.add(parts::plain_label(RichText::new(section.title()).font(theme::regular(12.0)).color(theme::muted())));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Nama bagian yang terbuka dan tombol tutup. Mengembalikan benar kalau
/// dialognya diminta tutup.
fn header(ui: &mut Ui, rect: Rect, section: Section) -> bool {
    let line = Rect::from_min_max(pos2(rect.left() + f32::from(PAD), rect.top()), rect.max);
    let mut area = ui.new_child(UiBuilder::new().max_rect(line).layout(Layout::left_to_right(Align::Center)));
    area.spacing_mut().item_spacing.x = 8.0;
    area.add(parts::plain_label(RichText::new("Pengaturan").font(theme::regular(14.0)).color(theme::muted())));
    let (arrow, _) = area.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
    widgets::paint_icon(area.painter(), arrow, Icon::Right, theme::faint());
    area.add(parts::plain_label(RichText::new(section.title()).font(theme::semibold(14.5)).color(theme::strong())));
    let close = Rect::from_center_size(pos2(rect.right() - 30.0, rect.center().y), Vec2::splat(28.0));
    let id = Id::unique("tutup-pengaturan");
    widgets::icon_button(ui, close, id, Icon::Close, "Tutup pengaturan", ButtonLook::Ghost, true).clicked()
}

/// Isi bagian yang terbuka.
fn body(
    ui: &mut Ui,
    rect: Rect,
    dialog: &mut Dialog,
    images: &mut Images,
    content: &Content<'_>,
    actions: &mut Vec<Action>,
) {
    let shown = gerak::progress(ui.ctx(), dialog.turned, gerak::PAGE);
    let area = Rect::from_min_max(rect.min, rect.max - vec2(2.0, 6.0));
    let lifted = area.translate(vec2(0.0, (1.0 - shown) * 10.0));
    let builder = UiBuilder::new().max_rect(lifted).layout(Layout::top_down(Align::Min));
    let mut page = ui.new_child(builder.ui_stack_info(theme::on_fill(theme::panel())));
    page.set_clip_rect(area.intersect(ui.clip_rect()));
    page.multiply_opacity(shown);
    let section = dialog.section;
    ScrollArea::vertical().id_salt(("isi-pengaturan", section)).auto_shrink([false, false]).show(&mut page, |ui| {
        Frame::new().inner_margin(Margin { left: PAD, right: PAD, top: 2, bottom: PAD }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            match section {
                Section::Playback => playback(ui, dialog, content, actions),
                Section::Equalizer => equalizer_section(ui, dialog, content, actions),
                Section::Lyrics => lyrics(ui, dialog, content, actions),
                Section::Theme => themes(ui, dialog, images, content, actions),
                Section::Look => look(ui, dialog, content, actions),
                Section::Mini => mini(ui, dialog, content, actions),
                Section::Account => account(ui, dialog, images, content.account, actions),
                Section::Window => window_section(ui, dialog, content, actions),
                Section::Data => data(ui, dialog, content, actions),
                Section::Keys => shortcuts(ui, dialog),
                Section::About => about(ui, dialog, content, actions),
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

/// Baris dengan satu tombol di kanannya. Mengembalikan benar kalau tombolnya
/// diklik.
fn button_row(ui: &mut Ui, dialog: &mut Dialog, title: &'static str, detail: &str, button: &str, name: &str) -> bool {
    let width = ui.painter().layout_no_wrap(button.to_owned(), theme::semibold(14.5), Color32::PLACEHOLDER).size().x;
    let (rect, control) = widgets::control_row(ui, title, detail, vec2(width + 48.0, 42.0));
    let layout = Layout::right_to_left(Align::Center);
    let mut area = ui.new_child(UiBuilder::new().max_rect(control).layout(layout));
    let clicked = widgets::pill_button(&mut area, None, button, name, PillLook::Quiet).clicked();
    dialog.mark(ui, title, rect);
    clicked
}

/// Judul kecil di atas sekelompok pilihan.
fn heading(ui: &mut Ui, dialog: &mut Dialog, title: &'static str) {
    let rect = heading_text(ui, title);
    dialog.mark(ui, title, rect);
}

fn heading_text(ui: &mut Ui, title: &str) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    parts::text_in(ui, rect, Align::Min, RichText::new(title).font(theme::semibold(15.0)).color(theme::strong()));
    rect
}

fn note(ui: &mut Ui, text: &str, size: f32) {
    ui.add(Label::new(RichText::new(text).font(theme::regular(size)).color(theme::muted())).wrap());
}

fn playback(ui: &mut Ui, dialog: &mut Dialog, content: &Content<'_>, actions: &mut Vec<Action>) {
    let settings = content.settings;
    let detail = "Lagu serupa diambil dari radio YouTube Music untuk lagu terakhir di antrean. Tidak berlaku selama antrean diulang.";
    if switch(ui, dialog, AUTOPLAY, detail, settings.autoplay) {
        actions.push(Action::SetAutoplay(!settings.autoplay));
    }
    let detail = "Lagu yang lebih nyaring dari acuan YouTube dipelankan, jadi pindah lagu tidak tiba-tiba lebih keras.";
    if switch(ui, dialog, NORMALIZE, detail, settings.normalize) {
        actions.push(Action::SetNormalize(!settings.normalize));
    }
}

fn equalizer_section(ui: &mut Ui, dialog: &mut Dialog, content: &Content<'_>, actions: &mut Vec<Action>) {
    let settings = content.settings;
    let detail = "Mengeraskan atau memelankan nada rendah, tengah, dan tinggi.";
    if switch(ui, dialog, EQUALIZER, detail, settings.equalizer) {
        actions.push(Action::Set(Setting::Equalizer(!settings.equalizer)));
    }
    ui.add_space(8.0);
    heading(ui, dialog, PRESET);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.spacing_mut().interact_size.y = 30.0;
        ui.horizontal_wrapped(|ui| {
            for (name, gains) in equalizer::PRESETS {
                let on = settings.equalizer && settings.gains == gains;
                let state = if on { ChipState::On } else { ChipState::Off };
                if widgets::chip(ui, name, state, "").clicked() {
                    actions.push(Action::Set(Setting::Gains(gains)));
                }
            }
        });
    });
    ui.add_space(8.0);
    if let Some(gains) = faders(ui, settings.gains, settings.equalizer) {
        actions.push(Action::Set(Setting::Gains(gains)));
    }
    note(ui, "Klik dua kali sebuah pita untuk mengembalikannya ke nol.", 13.0);
}

/// Sepuluh pita equalizer. Mengembalikan setelan baru kalau salah satunya
/// digeser.
fn faders(ui: &mut Ui, gains: Gains, enabled: bool) -> Option<Gains> {
    const HEIGHT: f32 = 230.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    ui.painter().rect_filled(rect, 14, theme::veil(8));
    let inner = rect.shrink2(vec2(14.0, 12.0));
    let width = inner.width() / BANDS.len() as f32;
    let mut changed = None;
    for (band, hertz) in BANDS.iter().enumerate() {
        let column =
            Rect::from_min_size(pos2(inner.left() + band as f32 * width, inner.top()), vec2(width, inner.height()));
        let name = if *hertz >= 1000.0 { format!("{} kHz", hertz / 1000.0) } else { format!("{hertz} Hz") };
        let track = Rect::from_min_max(column.min + vec2(0.0, 22.0), column.max - vec2(0.0, 24.0));
        let fader = Fader {
            id: Id::unique(("pita", band)),
            label: &name,
            value: gains[band],
            limit: equalizer::MAX_GAIN,
            enabled,
        };
        let moved = fader.show(ui, track);
        if let Some(value) = moved {
            let mut next = gains;
            next[band] = value;
            changed = Some(next);
        }
        let ink = if enabled { theme::text() } else { theme::faint() };
        let center = egui::Align2::CENTER_CENTER;
        let painter = ui.painter();
        let value = decibels(moved.unwrap_or(gains[band]));
        painter.text(pos2(column.center().x, column.top() + 8.0), center, value, theme::mono(11.5), ink);
        let below = pos2(column.center().x, column.bottom() - 7.0);
        painter.text(below, center, name, theme::regular(11.5), theme::muted());
    }
    changed
}

/// Penguatan sebagai teks: `+3`, `-2,5`, atau `0`.
fn decibels(gain: f32) -> String {
    let tenths = (gain * 10.0).round() as i32;
    let sign = if tenths > 0 {
        "+"
    } else if tenths < 0 {
        "-"
    } else {
        ""
    };
    let (whole, part) = (tenths.abs() / 10, tenths.abs() % 10);
    if part == 0 { format!("{sign}{whole}") } else { format!("{sign}{whole},{part}") }
}

fn lyrics(ui: &mut Ui, dialog: &mut Dialog, content: &Content<'_>, actions: &mut Vec<Action>) {
    let settings = content.settings;
    let detail =
        "Terjemahan tampil di bawah tiap baris. Barisnya dikirim ke Google Terjemahan, tanpa judul lagu dan akun.";
    if switch(ui, dialog, TRANSLATE, detail, settings.translate) {
        actions.push(Action::Set(Setting::Translate(!settings.translate)));
    }

    let (rect, control) = widgets::control_row(ui, TRANSLATE_TO, "", vec2(196.0, 36.0));
    let chosen = translate::language_name(&settings.translate_to).unwrap_or("Indonesia");
    let id = Id::unique("bahasa-terjemahan");
    let button = widgets::dropdown(ui, control, id, chosen, &format!("{TRANSLATE_TO}: {chosen}"));
    Popup::menu(&button).frame(parts::menu_frame()).align(RectAlign::BOTTOM_END).show(|ui| {
        ui.set_width(parts::MENU_WIDTH);
        ScrollArea::vertical().max_height(264.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (code, name) in translate::LANGUAGES {
                let icon = (settings.translate_to == code).then_some(Icon::Check);
                if parts::menu_item(ui, icon, name).clicked() {
                    actions.push(Action::Set(Setting::TranslateTo(code)));
                }
            }
        });
    });
    dialog.mark(ui, TRANSLATE_TO, rect);

    let detail = "Lirik berhuruf Jepang, Korea, Arab, dan huruf lain diberi cara bacanya. Barisnya juga dikirim ke Google Terjemahan.";
    if switch(ui, dialog, LATIN, detail, settings.latin) {
        actions.push(Action::Set(Setting::Latin(!settings.latin)));
    }

    let (rect, control) = widgets::control_row(ui, LYRICS_SIZE, "", vec2(236.0, 36.0));
    let names = LyricsSize::ALL.map(|(_, name)| name);
    let selected = LyricsSize::ALL.iter().position(|(size, _)| *size == settings.lyrics_size).unwrap_or(1);
    let look = ChoiceLook::Setting(LYRICS_SIZE);
    let picked = widgets::choices(ui, control, Id::unique("ukuran-lirik"), look, &names, selected);
    if let Some(index) = picked {
        actions.push(Action::Set(Setting::LyricsSize(LyricsSize::ALL[index].0)));
    }
    dialog.mark(ui, LYRICS_SIZE, rect);
}

fn themes(ui: &mut Ui, dialog: &mut Dialog, images: &mut Images, content: &Content<'_>, actions: &mut Vec<Action>) {
    const GAP: f32 = 14.0;
    const NAME: f32 = 32.0;
    let settings = content.settings;
    let accent = settings.accent.as_deref();
    let width = ui.available_width();
    let columns = if width >= 480.0 { 3 } else { 2 };
    let side = (width - GAP * (columns as f32 - 1.0)) / columns as f32;
    let size = vec2(side, (side * 0.6).round() + NAME);
    let url = content.player.song.as_ref().and_then(|song| song.thumbnail.as_deref());
    let cover = url.and_then(|url| images.color(url)).map(|color| [color.r(), color.g(), color.b()]);

    accents(ui, dialog, content, cover, actions);
    ui.add_space(4.0);

    let top = ui.cursor().top();
    let chosen = palette::find(&settings.theme).id;
    for row in THEMES.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for item in row {
                let colors = palette::resolve(item.id, accent, cover);
                let picture = url.filter(|_| item.id == palette::COVER);
                if theme_card(ui, images, item.name, colors, picture, size, item.id == chosen).clicked() {
                    actions.push(Action::Set(Setting::Theme(item.id)));
                }
            }
        });
    }
    let grid = Rect::from_min_max(pos2(ui.min_rect().left(), top), ui.min_rect().right_bottom());
    dialog.mark(ui, THEME, grid);
}

/// Pilihan warna aksen dalam satu baris: aksen bawaan temanya, lalu warna
/// yang bisa menggantikannya.
fn accents(
    ui: &mut Ui,
    dialog: &mut Dialog,
    content: &Content<'_>,
    cover: Option<palette::Rgb>,
    actions: &mut Vec<Action>,
) {
    const STEP: f32 = 31.0;
    let settings = content.settings;
    let own = palette::resolve(&settings.theme, None, cover);
    let chosen = ACCENTS.iter().find(|item| Some(item.id) == settings.accent.as_deref());
    let detail = chosen.map_or("Bawaan tema", |item| item.name);
    let (row, control) = widgets::control_row(ui, ACCENT, detail, vec2(STEP * (ACCENTS.len() + 1) as f32, 34.0));
    let replacements = ACCENTS.iter().map(|item| (Some(item.id), item.name, own.with_accent(item.color).accent));
    let options = std::iter::once((None, "Bawaan tema", own.accent)).chain(replacements);
    for (index, (id, name, color)) in options.enumerate() {
        let place = Rect::from_min_size(control.min + vec2(index as f32 * STEP, 0.0), vec2(STEP, control.height()));
        if accent_dot(ui, place, name, color, id == chosen.map(|item| item.id), id.is_none()).clicked() {
            actions.push(Action::Set(Setting::Accent(id)));
        }
    }
    dialog.mark(ui, ACCENT, row);
}

/// Satu tema: contoh kecil jendelanya dengan warna tema itu, dan namanya.
/// `picture` sampul yang ikut tampil di contoh tema yang mengikuti sampul.
fn theme_card(
    ui: &mut Ui,
    images: &mut Images,
    name: &str,
    colors: Palette,
    picture: Option<&str>,
    size: Vec2,
    selected: bool,
) -> Response {
    let about = About { kind: "Tema", name, detail: "" };
    picture_card(ui, about, size, selected, |ui, sample| {
        let _inks = theme::preview(colors);
        theme_sample(ui, images, sample, picture, CARD_ROUND);
    })
}

/// Sudut gambar di kartu pilihan.
const CARD_ROUND: u8 = 12;

/// Tulisan di bawah gambar sebuah kartu pilihan. `kind` jenis pilihannya,
/// dibacakan pembaca layar sebelum namanya.
struct About<'a> {
    kind: &'a str,
    name: &'a str,
    /// Boleh kosong.
    detail: &'a str,
}

/// Pilihan berupa gambar dari `paint`, dengan namanya di bawahnya.
fn picture_card(ui: &mut Ui, about: About<'_>, size: Vec2, selected: bool, paint: impl FnOnce(&Ui, Rect)) -> Response {
    const ROUND: u8 = CARD_ROUND;
    let About { kind, name, detail } = about;
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, format!("{kind} {name}")));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let below = if detail.is_empty() { 32.0 } else { 32.0 + DETAIL };
    let sample = rect.with_max_y(rect.bottom() - below);
    paint(ui, sample);
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter();
    if selected {
        painter.rect_stroke(sample, ROUND, Stroke::new(2.5, theme::accent()), StrokeKind::Outside);
        let badge = sample.right_top() + vec2(-15.0, 15.0);
        painter.circle_filled(badge, 10.0, theme::accent());
        let check = Rect::from_center_size(badge, Vec2::splat(11.0));
        widgets::paint_icon(painter, check, Icon::Check, theme::on_accent());
    } else {
        let edge = if lit { theme::veil(110) } else { theme::line() };
        painter.rect_stroke(sample, ROUND, Stroke::new(1.0, edge), StrokeKind::Outside);
    }
    let label = Rect::from_min_size(sample.left_bottom() + vec2(2.0, 2.0), vec2(rect.width() - 4.0, 30.0));
    let (font, ink) = if selected {
        (theme::semibold(13.5), theme::strong())
    } else {
        (theme::regular(13.5), if lit { theme::strong() } else { theme::text() })
    };
    parts::text_in(ui, label, Align::Min, RichText::new(name).font(font).color(ink));
    if !detail.is_empty() {
        let area = Rect::from_min_max(pos2(label.left(), label.bottom() - 2.0), rect.max);
        let text = parts::clamped_label(detail, theme::regular(12.5), theme::muted(), 2);
        parts::column(ui, area, Align::Min).add(text);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Tinggi dua baris keterangan di bawah nama sebuah kartu pilihan.
const DETAIL: f32 = 34.0;

/// Contoh jendela di `rect`, digambar dengan warna yang sedang dipakai:
/// sisi kiri, lembar isi dengan spanduk dan sampul, dan bilah pemutar.
fn theme_sample(ui: &Ui, images: &mut Images, rect: Rect, picture: Option<&str>, radius: u8) {
    let painter = ui.painter();
    let unit = rect.width() / 180.0;
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * unit;
    let bar = |from: egui::Pos2, width: f32, height: f32, color: Color32| {
        let line = Rect::from_min_size(from, vec2(width, height) * unit);
        painter.rect_filled(line, height * unit / 2.0, color);
    };
    painter.rect_filled(rect, radius, theme::bg());

    // Sisi kiri: logo dan tiga baris menu, yang pertama terpilih.
    painter.rect_filled(Rect::from_min_size(at(9.0, 9.0), Vec2::splat(8.0 * unit)), 2.5 * unit, theme::accent());
    painter.rect_filled(
        Rect::from_min_size(at(6.0, 23.0), vec2(36.0, 10.0) * unit),
        3.0 * unit,
        theme::accent().gamma_multiply(0.22),
    );
    bar(at(11.0, 26.5), 22.0, 3.0, theme::strong());
    bar(at(11.0, 38.5), 26.0, 3.0, theme::muted().gamma_multiply(0.7));
    bar(at(11.0, 48.5), 18.0, 3.0, theme::muted().gamma_multiply(0.7));
    bar(at(11.0, 58.5), 24.0, 3.0, theme::muted().gamma_multiply(0.7));

    // Lembar isi.
    let bottom = rect.height() / unit;
    let sheet = Rect::from_min_max(at(48.0, 7.0), at(174.0, bottom - 23.0));
    painter.rect_filled(sheet, 6.0 * unit, theme::panel());
    let hero = Rect::from_min_size(sheet.min + vec2(6.0, 6.0) * unit, vec2(114.0, 32.0) * unit);
    painter.rect_filled(hero, 5.0 * unit, theme::mix(theme::panel(), theme::accent(), 0.28));
    let title = hero.min + vec2(7.0, 8.0) * unit;
    bar(title, 40.0, 4.5, theme::strong());
    bar(title + vec2(0.0, 8.0) * unit, 26.0, 3.0, theme::muted());
    bar(title + vec2(0.0, 15.0) * unit, 18.0, 6.0, theme::accent());
    let art = Rect::from_min_size(hero.right_top() + vec2(-28.0, 5.0) * unit, Vec2::splat(22.0 * unit));
    match picture {
        Some(url) => widgets::cover(ui, images, art, Some(url), CoverShape::Square),
        None => {
            painter.rect_filled(art, 3.0 * unit, theme::mix(theme::surface_high(), theme::accent(), 0.6));
        }
    }
    for index in 0..4 {
        let left = sheet.left() + (6.0 + index as f32 * 29.0) * unit;
        let tile = Rect::from_min_size(pos2(left, hero.bottom() + 6.0 * unit), Vec2::splat(25.0 * unit));
        let tile = tile.with_max_y(tile.bottom().min(sheet.bottom() - 4.0 * unit));
        painter.rect_filled(tile, 3.0 * unit, if index == 1 { theme::surface_high() } else { theme::surface() });
    }

    // Bilah pemutar.
    let middle = bottom - 11.5;
    painter.rect_filled(
        Rect::from_min_size(at(9.0, middle - 6.0), Vec2::splat(12.0 * unit)),
        2.5 * unit,
        theme::surface_high(),
    );
    bar(at(25.0, middle - 4.0), 22.0, 3.0, theme::text());
    bar(at(25.0, middle + 1.5), 14.0, 2.5, theme::muted());
    painter.circle_filled(at(70.0, middle), 5.0 * unit, theme::accent());
    bar(at(82.0, middle - 1.25), 88.0, 2.5, theme::veil(40));
    bar(at(82.0, middle - 1.25), 34.0, 2.5, theme::accent());
}

/// Satu pilihan warna aksen: bulatan warnanya. Aksen bawaan tema (`own`)
/// berlubang di tengah.
fn accent_dot(ui: &mut Ui, rect: Rect, name: &str, color: palette::Rgb, selected: bool, own: bool) -> Response {
    let response = ui.interact(rect, Id::unique(("aksen", name)), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, format!("Aksen {name}")));
    let painter = ui.painter();
    let center = rect.center();
    let size = if response.hovered() && !selected { 9.5 } else { 8.5 };
    if own {
        painter.circle_stroke(center, size - 2.0, Stroke::new(4.0, theme::rgb(color)));
    } else {
        painter.circle_filled(center, size, theme::rgb(color));
    }
    if selected {
        painter.circle_stroke(center, 12.5, Stroke::new(2.0, theme::strong()));
    } else if response.has_focus() {
        painter.circle_stroke(center, 12.5, Stroke::new(1.5, theme::accent_text()));
    }
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name)
}

fn look(ui: &mut Ui, dialog: &mut Dialog, content: &Content<'_>, actions: &mut Vec<Action>) {
    let settings = content.settings;
    let detail = "Halaman Sedang diputar dan mini player memakai sampul lagu yang dikaburkan sebagai latar.";
    if switch(ui, dialog, BACKDROP, detail, settings.blurred_backdrop) {
        actions.push(Action::Set(Setting::BlurredBackdrop(!settings.blurred_backdrop)));
    }
    let detail = "Sampul lagu yang diputar tampil besar di bawah daftar menu.";
    if switch(ui, dialog, SIDE_COVER, detail, settings.side_cover) {
        actions.push(Action::Set(Setting::SideCover(!settings.side_cover)));
    }

    let detail =
        "Yang tampil lebih dulu selama belum masuk dengan akun Google. Setelah masuk, isinya mengikuti akun Anda.";
    let (rect, control) = widgets::control_row(ui, HOME_MUSIC, detail, vec2(214.0, 36.0));
    let options = [HomeMusic::World, HomeMusic::Local];
    let selected = options.iter().position(|music| *music == settings.home_music).unwrap_or(0);
    let (id, look) = (Id::unique("musik-beranda"), ChoiceLook::Setting(HOME_MUSIC));
    if let Some(index) = widgets::choices(ui, control, id, look, &["Internasional", "Lokal"], selected) {
        actions.push(Action::Set(Setting::HomeMusic(options[index])));
    }
    dialog.mark(ui, HOME_MUSIC, rect);
}

fn mini(ui: &mut Ui, dialog: &mut Dialog, content: &Content<'_>, actions: &mut Vec<Action>) {
    let settings = content.settings;
    let look = settings.mini_look;
    mini_looks(ui, dialog, look, actions);
    let detail = match look {
        MiniLook::Card => "Tombolnya juga ada di bilah pemutar, dan pintasannya Ctrl+M.",
        MiniLook::Top => {
            "Tombolnya juga ada di bilah pemutar, dan pintasannya Ctrl+M. Klik dua kali panelnya untuk kembali ke jendela ini."
        }
    };
    if button_row(ui, dialog, OPEN_MINI, detail, "Buka", "Buka mini player") {
        actions.push(Action::ToggleMini);
    }
    let detail = match look {
        MiniLook::Card => "Mini player tidak tertutup jendela aplikasi lain.",
        MiniLook::Top => "Hanya untuk bentuk Kartu. Panel atas selalu di atas jendela lain.",
    };
    if switch(ui, dialog, MINI_ON_TOP, detail, settings.mini_on_top) {
        actions.push(Action::Set(Setting::MiniOnTop(!settings.mini_on_top)));
    }
    let detail = match look {
        MiniLook::Card => "Baris yang sedang dinyanyikan tampil di bawah judul lagu.",
        MiniLook::Top => "Baris yang sedang dinyanyikan tampil menggantikan judul lagu.",
    };
    if switch(ui, dialog, MINI_LYRICS, detail, settings.mini_lyrics) {
        actions.push(Action::Set(Setting::MiniLyrics(!settings.mini_lyrics)));
    }
}

/// Pilihan bentuk mini player, masing-masing dengan gambar tempatnya di layar.
fn mini_looks(ui: &mut Ui, dialog: &mut Dialog, chosen: MiniLook, actions: &mut Vec<Action>) {
    const GAP: f32 = 16.0;
    const COLUMNS: usize = 2;
    let side = (ui.available_width() - GAP) / COLUMNS as f32;
    let size = vec2(side, (side * 0.44).round() + 32.0 + DETAIL);
    let top = heading_text(ui, MINI_LOOK).top();
    ui.add_space(2.0);
    for row in MiniLook::ALL.chunks(COLUMNS) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (look, name) in row {
                let detail = match look {
                    MiniLook::Card => "Kotak kecil yang bisa ditaruh di mana saja di layar.",
                    MiniLook::Top => "Menempel di tepi atas layar dan membesar saat ditunjuk. Bisa digeser ke samping.",
                };
                let about = About { kind: "Bentuk", name, detail };
                let paint = |ui: &Ui, rect: Rect| look_sample(ui, rect, *look);
                if picture_card(ui, about, size, *look == chosen, paint).clicked() && *look != chosen {
                    actions.push(Action::Set(Setting::MiniLook(*look)));
                }
            }
        });
    }
    let area = Rect::from_min_max(pos2(ui.min_rect().left(), top), ui.min_rect().right_bottom());
    dialog.mark(ui, MINI_LOOK, area);
}

/// Layar kecil di `rect` dengan satu jendela aplikasi lain dan bilah tugas, dan
/// mini player berbentuk `look` di tempatnya.
fn look_sample(ui: &Ui, rect: Rect, look: MiniLook) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let unit = rect.width() / 280.0;
    let bottom = rect.height() / unit;
    let area = |left: f32, top: f32, right: f32, bottom: f32| {
        Rect::from_min_max(rect.min + vec2(left, top) * unit, rect.min + vec2(right, bottom) * unit)
    };
    let bar = |left: f32, top: f32, width: f32, height: f32, color: Color32| {
        painter.rect_filled(area(left, top, left + width, top + height), height * unit / 2.0, color);
    };
    painter.rect_filled(rect, CARD_ROUND, theme::mix(theme::surface(), theme::accent(), 0.16));
    // Jendela aplikasi lain.
    painter.rect_filled(area(38.0, 12.0, 242.0, bottom - 24.0), 6.0 * unit, theme::panel());
    painter.rect_filled(area(38.0, 24.0, 242.0, 25.0), 0, theme::line());
    for (row, width) in [92.0, 128.0, 74.0, 110.0].into_iter().enumerate() {
        bar(52.0, 38.0 + 13.0 * row as f32, width, 4.0, theme::surface_high());
    }
    // Bilah tugas.
    let corners = CornerRadius { sw: CARD_ROUND, se: CARD_ROUND, ..CornerRadius::ZERO };
    painter.rect_filled(area(0.0, bottom - 14.0, 280.0, bottom), corners, theme::bg());
    for icon in 0..5 {
        bar(116.0 + 11.0 * icon as f32, bottom - 9.5, 5.0, 5.0, theme::faint().gamma_multiply(0.6));
    }

    // Mini playernya gelap seperti aslinya, juga di tema terang.
    let _inks = theme::over_cover();
    let fill = theme::mix(theme::bg(), theme::accent(), 0.10);
    let outline = Stroke::new(1.0, theme::veil(44));
    let art = theme::mix(theme::surface_high(), theme::accent(), 0.6);
    match look {
        MiniLook::Card => {
            let (left, top) = (164.0, bottom - 74.0);
            let card = area(left, top, 272.0, top + 54.0);
            painter.rect_filled(card, 7.0 * unit, fill);
            painter.rect_stroke(card, 7.0 * unit, outline, StrokeKind::Inside);
            painter.rect_filled(area(left + 7.0, top + 7.0, left + 35.0, top + 35.0), 4.0 * unit, art);
            bar(left + 42.0, top + 9.0, 42.0, 4.0, theme::strong());
            bar(left + 42.0, top + 16.0, 26.0, 3.0, theme::muted());
            for (index, side) in [(0.0, 4.0), (1.0, 9.0), (2.0, 4.0)] {
                let center = rect.min + vec2(left + 50.0 + 17.0 * index, top + 29.0) * unit;
                let ink = if index == 1.0 { theme::accent() } else { theme::strong() };
                painter.circle_filled(center, side / 2.0 * unit, ink);
            }
            bar(left + 7.0, top + 43.0, 94.0, 3.0, theme::veil(46));
            bar(left + 7.0, top + 43.0, 38.0, 3.0, theme::accent());
        }
        MiniLook::Top => {
            let round = (8.0 * unit) as u8;
            let corners = CornerRadius { sw: round, se: round, ..CornerRadius::ZERO };
            let panel = area(78.0, -4.0, 202.0, 34.0);
            painter.rect_filled(panel, corners, fill);
            painter.rect_stroke(panel, corners, outline, StrokeKind::Inside);
            painter.rect_filled(area(86.0, 6.0, 108.0, 28.0), 4.0 * unit, art);
            bar(115.0, 10.0, 48.0, 5.0, theme::strong());
            bar(115.0, 19.0, 30.0, 3.5, theme::muted());
            for (index, height) in [6.0, 12.0, 9.0, 5.0].into_iter().enumerate() {
                bar(180.0 + 4.0 * index as f32, 23.0 - height, 2.2, height, theme::accent());
            }
        }
    }
}

/// Siapa yang sedang masuk dan tombol Keluar, atau penjelasan dan tombol
/// masuk.
fn account(ui: &mut Ui, dialog: &mut Dialog, images: &mut Images, account: &AccountState, actions: &mut Vec<Action>) {
    let top = ui.cursor().top();
    match account {
        AccountState::SignedIn { account, .. } => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let (photo, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
                widgets::cover(ui, images, photo, account.photo.as_deref(), CoverShape::Round);
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    let name = format!("Masuk sebagai {}", account.name);
                    ui.add(parts::plain_label(RichText::new(name).font(theme::semibold(16.0)).color(theme::text())));
                    if let Some(handle) = &account.handle {
                        let text = RichText::new(handle).font(theme::regular(13.5)).color(theme::muted());
                        ui.add(parts::plain_label(text));
                    }
                });
            });
            ui.add_space(4.0);
            let text = "Playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music akun ini tampil di Koleksi. Keluar menghapus sesinya dari komputer ini.";
            note(ui, text, 14.0);
            ui.add_space(4.0);
            if widgets::pill_button(ui, None, "Keluar", SIGN_OUT, PillLook::Outline).clicked() {
                actions.push(Action::SignOut);
            }
        }
        AccountState::SigningIn | AccountState::Checking => {
            ui.horizontal(|ui| {
                widgets::spinner(ui, 16.0);
                note(ui, if *account == AccountState::Checking { CHECKING } else { SIGNING_IN }, 14.0);
            });
        }
        other => {
            match other {
                AccountState::Expired => note(ui, SESSION_EXPIRED, 14.0),
                AccountState::Failed(detail) => note(ui, &format!("Masuk belum berhasil. {detail}"), 14.0),
                _ => {}
            }
            note(ui, SIGN_IN_ABOUT, 14.0);
            note(ui, SIGN_IN_RISK, 14.0);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let label = "Masuk dengan Google";
                if widgets::pill_button(ui, None, label, label, PillLook::Primary).clicked() {
                    actions.push(Action::SignIn);
                }
                if other.can_sign_out()
                    && widgets::pill_button(ui, None, "Keluar", SIGN_OUT, PillLook::Outline).clicked()
                {
                    actions.push(Action::SignOut);
                }
            });
        }
    }
    let area = Rect::from_min_max(pos2(ui.min_rect().left(), top), ui.min_rect().right_bottom());
    dialog.mark(ui, GOOGLE, area.expand(8.0));
}

fn window_section(ui: &mut Ui, dialog: &mut Dialog, content: &Content<'_>, actions: &mut Vec<Action>) {
    let settings = content.settings;
    let detail = "Tombol tutup menyembunyikan jendela dan musik tetap berjalan. Ikonnya ada di baki dekat jam: klik untuk membuka jendela, klik kanan untuk keluar.";
    if switch(ui, dialog, TRAY, detail, settings.close_to_tray) {
        actions.push(Action::SetCloseToTray(!settings.close_to_tray));
    }
    let detail = "Dari pintasan ini Windows mengenali nama BFTX Musik, jadi kontrol media tidak menulis Unknown app. Berlaku setelah aplikasi dibuka lagi.";
    if switch(ui, dialog, START_MENU, detail, content.start_menu) {
        actions.push(Action::SetStartMenu(!content.start_menu));
    }
}

fn data(ui: &mut Ui, dialog: &mut Dialog, content: &Content<'_>, actions: &mut Vec<Action>) {
    match content.data_folder {
        Some(folder) => {
            let detail = format!("Koleksi dan pengaturan tersimpan di {}.", folder.display());
            if button_row(ui, dialog, DATA_FOLDER, &detail, "Buka folder", "Buka folder data") {
                actions.push(Action::OpenDataFolder);
            }
        }
        None => note(ui, "Koleksi dan pengaturan tidak disimpan di komputer ini.", 14.0),
    }
    let library = content.library;
    let count = library.history.len();
    let detail = format!("{count} lagu terakhir, tampil di Koleksi.");
    let clear = (count > 0).then_some((detail.as_str(), "Hapus riwayat putar"));
    if history_row(ui, dialog, PLAY_HISTORY, clear, "Belum ada lagu di riwayat putar.") {
        actions.push(Action::ClearHistory);
    }
    let count = library.searches.len();
    let detail = format!("{count} kata kunci terakhir, tampil di bawah kolom cari.");
    let clear = (count > 0).then_some((detail.as_str(), "Hapus riwayat pencarian"));
    if history_row(ui, dialog, SEARCH_HISTORY, clear, "Belum ada kata kunci yang diingat.") {
        actions.push(Action::ClearSearches);
    }
}

/// Baris sebuah riwayat. `clear` keterangan isinya dan nama tombol
/// hapusnya, atau kosong kalau riwayatnya belum berisi.
fn history_row(
    ui: &mut Ui,
    dialog: &mut Dialog,
    title: &'static str,
    clear: Option<(&str, &str)>,
    empty: &str,
) -> bool {
    match clear {
        Some((detail, name)) => button_row(ui, dialog, title, detail, "Hapus", name),
        None => {
            let (rect, _) = widgets::control_row(ui, title, empty, Vec2::ZERO);
            dialog.mark(ui, title, rect);
            false
        }
    }
}

/// Tombol papan ketik yang berlaku di jendela, dan gunanya.
const KEYS: [(&str, &[&str]); 11] = [
    ("Putar atau jeda", &["Spasi"]),
    ("Lagu berikutnya", &["Ctrl", "Kanan"]),
    ("Lagu sebelumnya", &["Ctrl", "Kiri"]),
    ("Pindah ke kolom cari", &["Ctrl", "F"]),
    ("Halaman sebelumnya", &["Alt", "Kiri"]),
    ("Halaman berikutnya", &["Alt", "Kanan"]),
    ("Buka atau tutup menu samping", &["Ctrl", "B"]),
    ("Besarkan atau kecilkan lirik", &["Ctrl", "L"]),
    ("Buka atau tutup mini player", &["Ctrl", "M"]),
    ("Buka pengaturan", &["Ctrl", "Koma"]),
    ("Cari pengaturan", &["/"]),
];

fn shortcuts(ui: &mut Ui, dialog: &mut Dialog) {
    let top = ui.cursor().top();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (index, (title, keys)) in KEYS.iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
            response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{title}: {}", keys.join("+"))));
            let painter = ui.painter();
            if index > 0 {
                painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, theme::line()));
            }
            let left = egui::Align2::LEFT_CENTER;
            let at = pos2(rect.left() + 4.0, rect.center().y);
            painter.text(at, left, title, theme::regular(14.0), theme::text());
            let mut right = rect.right() - 4.0;
            for key in keys.iter().rev() {
                let text = painter.layout_no_wrap((*key).to_owned(), theme::semibold(12.5), theme::text());
                let width = (text.size().x + 18.0).max(28.0);
                let cap = Rect::from_center_size(pos2(right - width / 2.0, rect.center().y), vec2(width, 26.0));
                painter.rect_filled(cap, 7, theme::surface());
                painter.rect_stroke(cap, 7, Stroke::new(1.0, theme::line()), StrokeKind::Inside);
                painter.galley(cap.center() - text.size() / 2.0, text, theme::text());
                right = cap.left() - 6.0;
            }
        }
    });
    let area = Rect::from_min_max(pos2(ui.min_rect().left(), top), ui.min_rect().right_bottom());
    dialog.mark(ui, "Tombol papan ketik", area);
}

fn about(ui: &mut Ui, dialog: &mut Dialog, content: &Content<'_>, actions: &mut Vec<Action>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
    let logo = Rect::from_min_size(pos2(rect.left(), rect.center().y - 28.0), Vec2::splat(56.0));
    paint::logo(ui.painter(), logo);
    let texts = Rect::from_min_max(pos2(logo.right() + 14.0, logo.top() + 4.0), pos2(rect.right(), logo.bottom()));
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 2.0;
    lines.add(parts::plain_label(RichText::new("BFTX Musik").font(theme::bold(20.0)).color(theme::strong())));
    let text = "Pemutar YouTube Music untuk Windows dan Android.";
    lines.add(parts::plain_label(RichText::new(text).font(theme::regular(13.5)).color(theme::muted())));

    let (detail, button, name) = match content.update {
        UpdateState::Unknown => (String::new(), "Cek versi baru", "Cek versi baru"),
        UpdateState::Checking => ("Mencari versi baru di GitHub.".to_owned(), "Cek versi baru", "Cek versi baru"),
        UpdateState::Latest => ("Ini versi terbaru.".to_owned(), "Cek lagi", "Cek versi baru"),
        UpdateState::Failed => {
            ("Versi baru tidak bisa dicek. Periksa sambungan internet.".to_owned(), "Cek lagi", "Cek versi baru")
        }
        UpdateState::Newer(version) => {
            (format!("Versi {version} sudah bisa diunduh."), "Buka halaman unduhan", "Buka halaman unduhan")
        }
    };
    let title = format!("{VERSION} {}", update::RUNNING);
    let width = ui.painter().layout_no_wrap(button.to_owned(), theme::semibold(14.5), Color32::PLACEHOLDER).size().x;
    let (row, control) = widgets::control_row(ui, &title, &detail, vec2(width + 48.0, 42.0));
    let newer = matches!(content.update, UpdateState::Newer(_));
    let look = if newer { PillLook::Primary } else { PillLook::Quiet };
    let mut area = ui.new_child(UiBuilder::new().max_rect(control).layout(Layout::right_to_left(Align::Center)));
    if widgets::pill_button(&mut area, None, button, name, look).clicked() {
        if newer {
            ui.ctx().open_url(OpenUrl::new_tab(update::WEBSITE));
        } else if *content.update != UpdateState::Checking {
            actions.push(Action::CheckUpdate);
        }
    }
    dialog.mark(ui, VERSION, row);
    if let Some(news) = news::latest() {
        let titles: Vec<&str> = news.changes.iter().map(|change| change.title).collect();
        if button_row(ui, dialog, NEWS, &titles.join(", "), "Lihat", "Lihat yang baru di versi ini") {
            actions.push(Action::ShowNews);
        }
    }

    let settings = content.settings;
    let detail = "Sekali sehari aplikasi melihat nomor versi terbaru di GitHub.";
    if switch(ui, dialog, CHECK_UPDATES, detail, settings.check_updates) {
        actions.push(Action::Set(Setting::CheckUpdates(!settings.check_updates)));
    }

    ui.add_space(8.0);
    heading(ui, dialog, SOURCE);
    note(
        ui,
        "Kode sumbernya terbuka dengan lisensi GNU GPL versi 3 atau yang lebih baru. Liriknya dari LRCLIB dan YouTube Music, terjemahannya dari Google Terjemahan.",
        14.0,
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let buttons = [
            ("Buka GitHub", "Buka halaman BFTX Musik di GitHub", REPOSITORY),
            ("Buka situs", "Buka situs BFTX Musik", update::WEBSITE),
        ];
        for (label, name, address) in buttons {
            if widgets::pill_button(ui, None, label, name, PillLook::Outline).clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(address));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_is_listed_once_and_can_be_searched() {
        let listed: Vec<Section> = GROUPS.iter().flat_map(|(_, sections)| sections.iter().copied()).collect();
        assert_eq!(listed.len(), 11);
        for section in &listed {
            assert_eq!(listed.iter().filter(|other| *other == section).count(), 1, "{section:?}");
            assert!(ENTRIES.iter().any(|(of, ..)| of == section), "{section:?} tidak bisa dicari");
        }
    }

    #[test]
    fn settings_are_found_by_title_or_other_words() {
        assert_eq!(matching("romaji"), [(Section::Lyrics, LATIN)]);
        assert_eq!(matching("  Dark  MODE "), [(Section::Theme, THEME)]);
        assert!(matching("riwayat hapus").contains(&(Section::Data, PLAY_HISTORY)));
        assert!(matching("lirik").iter().all(|(section, _)| matches!(section, Section::Lyrics | Section::Mini)));
        assert_eq!(matching("kulkas"), []);
        assert_eq!(matching("   "), []);
    }

    #[test]
    fn gains_read_with_a_sign() {
        assert_eq!(decibels(0.0), "0");
        assert_eq!(decibels(3.0), "+3");
        assert_eq!(decibels(-2.5), "-2,5");
        assert_eq!(decibels(-0.04), "0");
    }
}
