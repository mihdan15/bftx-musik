//! Isi jendela. Menggambar dari keadaan yang diberikan dan mengembalikan apa
//! yang diminta pengguna. Tidak menyentuh jaringan atau perangkat suara, jadi
//! bisa digambar dan diuji tanpa keduanya.
//!
//! Susunannya: sisi kiri untuk berpindah halaman, bilah atas untuk kembali dan
//! mencari, isi halaman di tengah, dan panel pemutar di bawah.

use std::time::Duration;

use bftx_musik_core::model::{Link, Page, Shelf, Song, Target};
use bftx_musik_core::player::{Snapshot, Status, TroubleKind};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align, Color32, CursorIcon, Frame, Id, Key, Label, Margin, Modifiers, PointerButton, Rect, RichText, Role,
    Sense, Stroke, TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::parts::{self, Cx};
use crate::widgets::{self, Bar, ButtonLook, CoverShape, Icon};
use crate::{pages, theme};

/// Halaman yang bisa dibuka.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Search,
    Queue,
    /// Halaman album, playlist, atau penyanyi.
    Page(Target),
}

/// Keadaan sesuatu yang diambil dari jaringan.
#[derive(Debug, Clone, PartialEq)]
pub enum Load<T> {
    Loading,
    Ready(T),
    /// `offline` benar kalau gagalnya karena tidak bisa terhubung.
    Failed {
        offline: bool,
        detail: String,
    },
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Load::Loading)
    }

    /// Kalau gagal: benar-tidaknya karena tidak bisa terhubung, dan pesan
    /// dari mesin.
    pub fn failure(&self) -> Option<(bool, &str)> {
        match self {
            Load::Failed { offline, detail } => Some((*offline, detail)),
            _ => None,
        }
    }
}

/// Hasil satu pencarian. Keempat bagiannya dimuat sendiri-sendiri.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchResults {
    /// Nomor urut pencarian. Berganti tiap pencarian baru.
    pub id: u64,
    pub query: String,
    pub songs: Load<Vec<Song>>,
    pub albums: Load<Vec<Link>>,
    pub artists: Load<Vec<Link>>,
    pub playlists: Load<Vec<Link>>,
}

impl SearchResults {
    /// Pencarian yang baru dikirim: semua bagiannya masih dimuat.
    pub fn started(id: u64, query: String) -> SearchResults {
        SearchResults {
            id,
            query,
            songs: Load::Loading,
            albums: Load::Loading,
            artists: Load::Loading,
            playlists: Load::Loading,
        }
    }
}

/// Semua yang dibaca tampilan pada satu bingkai.
pub struct Content<'a> {
    pub route: &'a Route,
    pub can_go_back: bool,
    pub home: &'a Load<Vec<Shelf>>,
    /// Pencarian terakhir. Kosong sebelum ada pencarian.
    pub search: Option<&'a SearchResults>,
    /// Isi halaman yang sedang dibuka, kalau `route` sebuah halaman.
    pub page: Option<&'a Load<Page>>,
    /// Antrean yang terakhir dikirim ke pemutar.
    pub queue: &'a [Song],
    pub player: &'a Snapshot,
}

/// Yang diminta pengguna pada satu bingkai.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Go(Route),
    Back,
    Search(String),
    /// Ganti antrean dengan `songs` dan putar lagu ke-`index`, dihitung dari 0.
    Play {
        songs: Vec<Song>,
        index: usize,
    },
    TogglePause,
    Next,
    Previous,
    Seek(Duration),
    SetVolume(f32),
    /// Muat ulang isi halaman yang sedang dibuka.
    Retry,
}

/// Keadaan tampilan yang bertahan antar bingkai.
pub struct ViewState {
    /// Isi kolom pencarian.
    pub query: String,
    /// Kolom pencarian minta fokus pada bingkai berikutnya.
    focus_search: bool,
    /// Posisi yang baru dipilih di batang posisi dan saat memilihnya. Dipakai
    /// sampai pemutar melaporkan posisi itu, supaya batang tidak melompat
    /// balik sesaat.
    seek_sent: Option<(f32, f64)>,
    /// Volume terakhir yang dikirim selagi batang volume digeser.
    volume_sent: Option<f32>,
    /// Pencarian yang daftar lagunya sudah diminta tampil seluruhnya.
    pub(crate) all_songs_for: Option<u64>,
}

impl Default for ViewState {
    fn default() -> ViewState {
        ViewState { query: String::new(), focus_search: true, seek_sent: None, volume_sent: None, all_songs_for: None }
    }
}

/// Berapa lama posisi pilihan pengguna ditampilkan sambil menunggu pemutar.
const SEEK_GRACE: f64 = 0.4;
/// Langkah tombol panah di batang posisi.
const SEEK_STEP: Duration = Duration::from_secs(5);

const SEARCH_HINT: &str = "Cari lagu, album, atau penyanyi";

const SIDE_WIDTH: f32 = 208.0;
const BAR_HEIGHT: f32 = 76.0;

/// Menggambar seluruh jendela.
pub fn draw(ui: &mut Ui, state: &mut ViewState, images: &mut Images, content: &Content<'_>) -> Vec<Action> {
    let mut actions = Vec::new();
    shortcuts(ui, state, content, &mut actions);

    // Panel pemutar dipasang lebih dulu supaya membentang selebar jendela.
    if content.player.song.is_some() {
        egui::Panel::bottom("pemutar")
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::BAR))
            .show(ui, |ui| player_bar(ui, state, images, content.player, &mut actions));
    }

    egui::Panel::left("sisi")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(SIDE_WIDTH)
        .frame(Frame::new().fill(theme::SIDE).inner_margin(Margin { left: 12, right: 12, top: 20, bottom: 12 }))
        .show(ui, |ui| sidebar(ui, state, content, &mut actions));

    egui::Panel::top("atas")
        .resizable(false)
        .show_separator_line(false)
        .frame(Frame::new().fill(theme::BG).inner_margin(Margin { left: 28, right: 28, top: 14, bottom: 10 }))
        .show(ui, |ui| top_bar(ui, state, content, &mut actions));

    egui::CentralPanel::default().frame(Frame::new().fill(theme::BG)).show(ui, |ui| {
        let mut cx = Cx { images, player: content.player, actions: &mut actions };
        pages::show(ui, state, &mut cx, content);
    });

    actions
}

/// Tombol papan ketik dan tetikus yang berlaku di seluruh jendela.
fn shortcuts(ui: &Ui, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    let (back, find) = ui.input_mut(|input| {
        let back =
            input.pointer.button_pressed(PointerButton::Extra1) | input.consume_key(Modifiers::ALT, Key::ArrowLeft);
        (back, input.consume_key(Modifiers::COMMAND, Key::F))
    });
    if back && content.can_go_back {
        actions.push(Action::Back);
    }
    if find {
        state.focus_search = true;
    }

    // Spasi menjeda dan melanjutkan, selama tidak ada kendali yang sedang
    // memakai papan ketik (misalnya kolom cari).
    let player = content.player;
    let free = ui.memory(|memory| memory.focused().is_none());
    if free
        && player.song.is_some()
        && player.status != Status::Loading
        && ui.input(|input| input.key_pressed(Key::Space))
    {
        actions.push(Action::TogglePause);
    }
}

fn sidebar(ui: &mut Ui, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    let mut name = LayoutJob::default();
    name.append("BFTX", 0.0, TextFormat::simple(theme::bold(20.0), theme::TEXT));
    name.append(" Musik", 0.0, TextFormat::simple(theme::bold(20.0), theme::BLUE_LIGHT));
    ui.horizontal(|ui| {
        ui.add_space(14.0);
        ui.add(Label::new(name).selectable(false));
    });
    ui.add_space(20.0);

    ui.spacing_mut().item_spacing.y = 4.0;
    let places = [
        (Icon::Home, "Beranda", Route::Home),
        (Icon::Search, "Cari", Route::Search),
        (Icon::Queue, "Antrean", Route::Queue),
    ];
    for (icon, label, route) in places {
        if widgets::nav_item(ui, icon, label, *content.route == route).clicked() {
            // Halaman cari dibuka dengan kolom carinya siap diketik.
            state.focus_search |= route == Route::Search;
            actions.push(Action::Go(route));
        }
    }
}

fn top_bar(ui: &mut Ui, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;

        let (_, rect) = ui.allocate_space(Vec2::splat(36.0));
        let id = ui.make_persistent_id("kembali");
        if widgets::icon_button(ui, rect, id, Icon::Back, "Kembali", ButtonLook::Raised, content.can_go_back).clicked()
        {
            actions.push(Action::Back);
        }

        // Kolom cari: lonjong, dengan ikon kaca pembesar di kirinya.
        let id = Id::unique("kolom-cari");
        let focused = ui.memory(|memory| memory.has_focus(id));
        let edge = if focused { theme::BLUE_LIGHT } else { Color32::TRANSPARENT };
        let frame = Frame::new()
            .fill(theme::RAISED)
            .corner_radius(20)
            .stroke(Stroke::new(1.5, edge))
            .inner_margin(Margin { left: 42, right: 16, top: 9, bottom: 9 });
        let field = ui.add(
            TextEdit::singleline(&mut state.query)
                .id(id)
                .hint_text(RichText::new(SEARCH_HINT).color(theme::FAINT))
                .desired_width(ui.available_width().min(460.0))
                .frame(frame),
        );
        let glass = Rect::from_center_size(pos2(field.rect.left() + 23.0, field.rect.center().y), Vec2::splat(16.0));
        widgets::paint_icon(ui.painter(), glass, Icon::Search, theme::MUTED);

        if state.focus_search {
            field.request_focus();
            state.focus_search = false;
        }
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let query = state.query.trim();
        if entered && !query.is_empty() {
            actions.push(Action::Search(query.to_owned()));
        }
    });
}

/// Panel pemutar di bawah jendela.
fn player_bar(ui: &mut Ui, state: &mut ViewState, images: &mut Images, player: &Snapshot, actions: &mut Vec<Action>) {
    let Some(song) = &player.song else { return };
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), BAR_HEIGHT), Sense::hover());
    ui.painter().hline(outer.x_range(), outer.top() + 0.5, Stroke::new(1.0, theme::LINE));

    // Dari kiri: sampul, keterangan lagu, tiga tombol, waktu, batang posisi,
    // panjang lagu, volume. Keterangan lagu dan batang posisi berbagi sisa
    // lebar.
    const GAP: f32 = 16.0;
    const COVER: f32 = 52.0;
    const COVER_GAP: f32 = 12.0;
    const SIDE: f32 = 36.0;
    const MAIN: f32 = 44.0;
    const SPEAKER: f32 = 22.0;
    const VOLUME: f32 = 90.0;
    let length = player.duration.filter(|length| !length.is_zero());
    // Lagu sejam atau lebih butuh tempat untuk angka jamnya.
    let hours = length.is_some_and(|length| length.as_secs() >= 3600) || player.position.as_secs() >= 3600;
    let time_width = if hours { 62.0 } else { 44.0 };
    let inner = outer.shrink2(vec2(20.0, 0.0));
    let buttons = 2.0 * SIDE + MAIN + 2.0 * 6.0;
    let fixed = COVER + COVER_GAP + buttons + 2.0 * time_width + SPEAKER + 4.0 + VOLUME + 5.0 * GAP;
    let shared = (inner.width() - fixed).max(0.0);
    // Kalimat galat harus terbaca utuh, jadi ia didahulukan dari batang posisi.
    let info_wanted = if player.trouble.is_some() { 236.0 } else { (shared * 0.34).clamp(120.0, 300.0) };
    let info_width = info_wanted.min(shared);
    let bar_width = shared - info_width;

    let mut left = inner.left();
    let mut take = |width: f32, gap: f32| {
        let rect = Rect::from_min_max(pos2(left, inner.top()), pos2(left + width, inner.bottom()));
        left += width + gap;
        rect
    };
    let cover = take(COVER, COVER_GAP);
    let info = take(info_width, GAP);
    let previous = take(SIDE, 6.0);
    let main = take(MAIN, 6.0);
    let next = take(SIDE, GAP);
    let elapsed = take(time_width, GAP);
    let seek = take(bar_width, GAP);
    let total = take(time_width, GAP);
    let speaker = take(SPEAKER, 4.0);
    let volume = take(VOLUME, 0.0);
    let square = |rect: Rect, size: f32| Rect::from_center_size(rect.center(), vec2(size, size));

    // Sampul dan keterangan lagu. Mengekliknya membuka antrean.
    let open = ui.interact(cover.union(info), ui.make_persistent_id("buka-antrean"), Sense::click());
    open.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Buka antrean"));
    if open.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        actions.push(Action::Go(Route::Queue));
    }
    widgets::cover(ui, images, square(cover, COVER), song.thumbnail.as_deref(), CoverShape::Square);

    // Baris kedua berisi penyanyi, atau keadaan pemutar kalau ada yang perlu
    // diketahui pengguna.
    let (second, second_color, detail) = match (&player.trouble, player.status) {
        (Some(trouble), _) => {
            let headline = match trouble.kind {
                TroubleKind::Load => "Lagu ini tidak bisa diputar.",
                TroubleKind::Cut => "Lagu berhenti sebelum selesai.",
                TroubleKind::Device => "Perangkat suara tidak bisa dibuka.",
            };
            (headline.to_owned(), theme::WARN, Some(trouble.detail.as_str()))
        }
        (None, Status::Loading) => ("Memuat lagu".to_owned(), theme::MUTED, None),
        (None, _) => (song.artist_line(), theme::MUTED, None),
    };
    let mut lines = parts::column(ui, Rect::from_center_size(info.center(), vec2(info.width(), 40.0)), Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(parts::plain_label(RichText::new(&song.title).font(theme::semibold(14.5)).color(theme::WHITE)));
    let second = lines.add(parts::plain_label(RichText::new(second).font(theme::regular(13.0)).color(second_color)));
    if let Some(detail) = detail {
        second.on_hover_text(detail);
    }

    // Tombol.
    let active = matches!(player.status, Status::Playing | Status::Paused);
    let can_go_back = player.has_previous() || active;
    let id = |salt: &str| ui.make_persistent_id(salt);
    let (previous_id, main_id, next_id) = (id("sebelumnya"), id("putar"), id("berikutnya"));
    let (seek_id, volume_id) = (id("posisi"), id("volume"));
    if widgets::icon_button(
        ui,
        square(previous, SIDE),
        previous_id,
        Icon::Previous,
        "Lagu sebelumnya",
        ButtonLook::Ghost,
        can_go_back,
    )
    .clicked()
    {
        actions.push(Action::Previous);
    }
    let (icon, label, enabled) = match player.status {
        Status::Loading => (Icon::Loading, "Memuat lagu", false),
        Status::Playing => (Icon::Pause, "Jeda", true),
        Status::Paused | Status::Idle => (Icon::Play, "Putar", true),
    };
    if widgets::icon_button(ui, square(main, MAIN), main_id, icon, label, ButtonLook::Primary, enabled).clicked() {
        actions.push(Action::TogglePause);
    }
    if widgets::icon_button(
        ui,
        square(next, SIDE),
        next_id,
        Icon::Next,
        "Lagu berikutnya",
        ButtonLook::Ghost,
        player.has_next(),
    )
    .clicked()
    {
        actions.push(Action::Next);
    }

    // Posisi lagu.
    let now = ui.input(|input| input.time);
    let reported = match length {
        Some(length) => (player.position.as_secs_f32() / length.as_secs_f32()).clamp(0.0, 1.0),
        None => 0.0,
    };
    // Posisi yang baru dipilih ditampilkan sampai pemutar menyusul.
    let pending = state.seek_sent.filter(|(value, sent)| now - sent < SEEK_GRACE && (value - reported).abs() > 0.01);
    state.seek_sent = pending;
    let step = length.map_or(0.0, |length| SEEK_STEP.as_secs_f32() / length.as_secs_f32());
    let bar = Bar {
        id: seek_id,
        label: "Posisi lagu",
        value: pending.map_or(reported, |(value, _)| value),
        buffered: Some(player.downloaded),
        step,
        enabled: active && length.is_some(),
    }
    .show(ui, Rect::from_center_size(seek.center(), vec2(seek.width(), 28.0)));
    if let (Some(value), Some(length)) = (bar.chosen, length) {
        state.seek_sent = Some((value, now));
        actions.push(Action::Seek(length.mul_f32(value)));
    }

    let shown = bar.held.or(state.seek_sent.map(|(value, _)| value));
    let position = match (shown, length) {
        (Some(value), Some(length)) => length.mul_f32(value),
        _ => player.position,
    };
    let time = |text: String| RichText::new(text).font(theme::mono(12.5)).color(theme::MUTED);
    parts::text_in(ui, elapsed, Align::Max, time(clock(position.as_secs())));
    if let Some(length) = length {
        parts::text_in(ui, total, Align::Min, time(clock(length.as_secs_f64().round() as u64)));
    }

    // Volume. Berubah selagi digeser, bukan hanya saat dilepas.
    widgets::paint_speaker(ui.painter(), square(speaker, SPEAKER), player.volume, theme::MUTED);
    let bar = Bar { id: volume_id, label: "Volume", value: player.volume, buffered: None, step: 0.05, enabled: true }
        .show(ui, Rect::from_center_size(volume.center(), vec2(volume.width(), 28.0)));
    match bar.chosen.or(bar.held) {
        Some(value) => {
            if state.volume_sent.is_none_or(|sent| (sent - value).abs() > 0.004) {
                state.volume_sent = Some(value);
                actions.push(Action::SetVolume(value));
            }
        }
        None => state.volume_sent = None,
    }
}

/// Detik menjadi `m:dd` atau `j:mm:dd`.
pub fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_text() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(59), "0:59");
        assert_eq!(clock(197), "3:17");
        assert_eq!(clock(3723), "1:02:03");
    }
}
