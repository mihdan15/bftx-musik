//! Isi jendela. Menggambar dari keadaan yang diberikan dan mengembalikan apa
//! yang diminta pengguna. Tidak menyentuh jaringan atau perangkat suara, jadi
//! bisa digambar dan diuji tanpa keduanya.

use std::time::Duration;

use bftx_musik_core::model::Song;
use bftx_musik_core::player::{Snapshot, Status, TroubleKind};
use eframe::egui::{
    self, Align, Button, CursorIcon, Frame, Key, Label, Layout, Margin, Rect, Response, RichText, Role, ScrollArea,
    Sense, Shape, Spinner, Stroke, TextEdit, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};

use crate::theme;
use crate::widgets::{self, Bar, ButtonLook, Icon};

/// Yang diminta pengguna pada satu bingkai.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Search(String),
    /// Putar hasil pencarian ke sekian, dihitung dari 0.
    Play(usize),
    TogglePause,
    Next,
    Previous,
    Seek(Duration),
    SetVolume(f32),
}

/// Keadaan daftar hasil pencarian.
#[derive(Debug, Clone, PartialEq)]
pub enum Results {
    /// Belum ada pencarian.
    None,
    Searching { query: String },
    Found { query: String, songs: Vec<Song> },
    /// `offline` benar kalau gagalnya karena tidak bisa terhubung.
    Failed { offline: bool, detail: String },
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
}

impl Default for ViewState {
    fn default() -> ViewState {
        ViewState { query: String::new(), focus_search: true, seek_sent: None, volume_sent: None }
    }
}

/// Berapa lama posisi pilihan pengguna ditampilkan sambil menunggu pemutar.
const SEEK_GRACE: f64 = 0.4;
/// Langkah tombol panah di batang posisi.
const SEEK_STEP: Duration = Duration::from_secs(5);

const SEARCH_HINT: &str = "Cari lagu atau penyanyi";
const EMPTY_HINT: &str = "Ketik judul lagu atau nama penyanyi, lalu tekan Enter.";

/// Menggambar seluruh jendela.
pub fn draw(ui: &mut Ui, state: &mut ViewState, results: &Results, player: &Snapshot) -> Vec<Action> {
    let mut actions = Vec::new();
    let plain = |margin: Margin| Frame::new().fill(theme::OFF_WHITE).inner_margin(margin);

    egui::Panel::top("atas")
        .show_separator_line(false)
        .frame(plain(Margin { left: 24, right: 24, top: 18, bottom: 12 }))
        .show(ui, |ui| top_bar(ui, state, &mut actions));

    if player.song.is_some() {
        egui::Panel::bottom("pemutar")
            .show_separator_line(false)
            .frame(plain(Margin { left: 16, right: 16, top: 8, bottom: 16 }))
            .show(ui, |ui| player_bar(ui, state, player, &mut actions));
    }

    egui::CentralPanel::default()
        .frame(plain(Margin::symmetric(16, 0)))
        .show(ui, |ui| results_area(ui, results, player, &mut actions));

    actions
}

fn top_bar(ui: &mut Ui, state: &mut ViewState, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("BFTX Musik").font(theme::bold(19.0)));
        ui.add_space(12.0);

        let button_width = 86.0;
        let field_width = (ui.available_width() - button_width - ui.spacing().item_spacing.x).clamp(120.0, 440.0);
        let field = ui.add(
            TextEdit::singleline(&mut state.query)
                .hint_text(SEARCH_HINT)
                .desired_width(field_width)
                .margin(Margin::symmetric(16, 10)),
        );
        if state.focus_search {
            field.request_focus();
            state.focus_search = false;
        }
        let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));

        let button = Button::new(RichText::new("Cari").font(theme::semibold(15.0)).color(theme::WHITE))
            .fill(theme::CORAL)
            .stroke(Stroke::NONE)
            .corner_radius(20)
            .min_size(vec2(button_width, 40.0));
        let clicked = ui.add(button).on_hover_cursor(CursorIcon::PointingHand).clicked();

        let query = state.query.trim();
        if (entered || clicked) && !query.is_empty() {
            actions.push(Action::Search(query.to_owned()));
        }
    });
}

fn results_area(ui: &mut Ui, results: &Results, player: &Snapshot, actions: &mut Vec<Action>) {
    match results {
        Results::None => notice(ui, EMPTY_HINT, None, false),
        Results::Searching { query } => notice(ui, &format!("Mencari \"{query}\""), None, true),
        Results::Found { query, songs } if songs.is_empty() => {
            notice(ui, &format!("Tidak ada lagu untuk \"{query}\"."), None, false);
        }
        Results::Found { songs, .. } => {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, song) in songs.iter().enumerate() {
                    let current = player.song.as_ref().is_some_and(|playing| playing.video_id == song.video_id);
                    if song_row(ui, index, song, current).clicked() {
                        actions.push(Action::Play(index));
                    }
                }
                ui.add_space(8.0);
            });
        }
        Results::Failed { offline: true, detail } => notice(
            ui,
            "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu cari lagi.",
            Some(detail),
            false,
        ),
        Results::Failed { offline: false, detail } => notice(ui, "Pencarian gagal.", Some(detail), false),
    }
}

/// Satu atau dua baris keterangan di tengah area hasil.
fn notice(ui: &mut Ui, text: &str, detail: Option<&str>, busy: bool) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.36).max(24.0));
        if busy {
            ui.add(Spinner::new().size(22.0).color(theme::BLUE));
            ui.add_space(6.0);
        }
        ui.label(RichText::new(text).color(theme::MUTED));
        if let Some(detail) = detail {
            ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::MUTED));
        }
    });
}

const ROW_HEIGHT: f32 = 58.0;

/// Satu baris hasil pencarian. Seluruh barisnya bisa diklik.
fn song_row(ui: &mut Ui, index: usize, song: &Song, current: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let artists = song.artist_line();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}, {artists}", song.title)));
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter();
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 14, theme::ROW_HOVER);
    } else if index > 0 {
        painter.hline(rect.x_range().shrink(14.0), rect.top(), Stroke::new(1.0, theme::LINE));
    }

    let inner = rect.shrink2(vec2(14.0, 0.0));
    let (number, rest) = inner.split_left_right_at_x(inner.left() + 34.0);
    let (texts, length) = rest.split_left_right_at_x(rest.right() - 64.0);

    if current {
        // Segitiga kecil menandai lagu yang sedang dipilih di pemutar.
        let center = pos2(number.left() + 9.0, number.center().y);
        let points = vec![center + vec2(-4.0, -6.0), center + vec2(6.0, 0.0), center + vec2(-4.0, 6.0)];
        painter.add(Shape::convex_polygon(points, theme::BLUE, Stroke::NONE));
    } else {
        let text = RichText::new((index + 1).to_string()).font(theme::mono(13.0)).color(theme::MUTED);
        text_in(ui, number, Align::Min, text);
    }

    let details = match &song.album {
        Some(album) if !artists.is_empty() => format!("{artists} \u{00B7} {}", album.name),
        Some(album) => album.name.clone(),
        None => artists,
    };
    let title_color = if current { theme::BLUE } else { theme::NAVY };
    let mut lines = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_center_size(texts.center(), vec2(texts.width() - 12.0, 40.0)))
            .layout(Layout::top_down(Align::Min)),
    );
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(plain_label(RichText::new(&song.title).font(theme::semibold(15.0)).color(title_color)));
    lines.add(plain_label(RichText::new(details).font(theme::regular(13.0)).color(theme::MUTED)));

    if let Some(seconds) = song.duration_secs {
        let text = RichText::new(clock(u64::from(seconds))).font(theme::mono(13.0)).color(theme::MUTED);
        text_in(ui, length, Align::Max, text);
    }

    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu baris teks di dalam `rect`, rata kiri atau kanan, di tengah tingginya.
fn text_in(ui: &mut Ui, rect: Rect, side: Align, text: RichText) -> Response {
    let layout = if side == Align::Max { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
    ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)).add(plain_label(text))
}

/// Teks satu baris yang dipotong kalau tidak muat. Tidak bisa diblok, supaya
/// klik padanya sampai ke kendali di bawahnya.
fn plain_label(text: RichText) -> Label {
    Label::new(text).truncate().selectable(false)
}

const BAR_HEIGHT: f32 = 72.0;

/// Panel pemutar di bawah jendela.
fn player_bar(ui: &mut Ui, state: &mut ViewState, player: &Snapshot, actions: &mut Vec<Action>) {
    let Some(song) = &player.song else { return };
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), BAR_HEIGHT), Sense::hover());
    ui.painter().rect_filled(outer, 26, theme::NAVY);

    // Dari kiri: keterangan lagu, tiga tombol, waktu, batang posisi, panjang
    // lagu, volume. Keterangan lagu dan batang posisi berbagi sisa lebar.
    const GAP: f32 = 16.0;
    const SIDE: f32 = 36.0;
    const MAIN: f32 = 44.0;
    const SPEAKER: f32 = 22.0;
    const VOLUME: f32 = 84.0;
    let length = player.duration.filter(|length| !length.is_zero());
    // Lagu sejam atau lebih butuh tempat untuk angka jamnya.
    let hours = length.is_some_and(|length| length.as_secs() >= 3600) || player.position.as_secs() >= 3600;
    let time_width = if hours { 62.0 } else { 44.0 };
    let inner = outer.shrink2(vec2(22.0, 0.0));
    let buttons = 2.0 * SIDE + MAIN + 2.0 * 6.0;
    let fixed = buttons + 2.0 * time_width + SPEAKER + 4.0 + VOLUME + 5.0 * GAP;
    let shared = (inner.width() - fixed).max(0.0);
    // Kalimat galat harus terbaca utuh, jadi ia didahulukan dari batang posisi.
    let info_wanted = if player.trouble.is_some() { 236.0 } else { (shared * 0.36).clamp(110.0, 300.0) };
    let info_width = info_wanted.min(shared);
    let bar_width = shared - info_width;

    let mut left = inner.left();
    let mut take = |width: f32, gap: f32| {
        let rect = Rect::from_min_max(pos2(left, inner.top()), pos2(left + width, inner.bottom()));
        left += width + gap;
        rect
    };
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

    // Keterangan lagu. Baris kedua berisi penyanyi, atau keadaan pemutar kalau
    // ada yang perlu diketahui pengguna.
    let (second, second_color, detail) = match (&player.trouble, player.status) {
        (Some(trouble), _) => {
            let headline = match trouble.kind {
                TroubleKind::Load => "Lagu ini tidak bisa diputar.",
                TroubleKind::Cut => "Lagu berhenti sebelum selesai.",
                TroubleKind::Device => "Perangkat suara tidak bisa dibuka.",
            };
            (headline.to_owned(), theme::ON_NAVY_WARN, Some(trouble.detail.as_str()))
        }
        (None, Status::Loading) => ("Memuat lagu".to_owned(), theme::ON_NAVY_MUTED, None),
        (None, _) => (song.artist_line(), theme::ON_NAVY_MUTED, None),
    };
    let mut lines = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_center_size(info.center(), vec2(info.width(), 40.0)))
            .layout(Layout::top_down(Align::Min)),
    );
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(plain_label(RichText::new(&song.title).font(theme::semibold(15.0)).color(theme::WHITE)));
    let second = lines.add(plain_label(RichText::new(second).font(theme::regular(13.0)).color(second_color)));
    if let Some(detail) = detail {
        second.on_hover_text(detail);
    }

    // Tombol.
    let active = matches!(player.status, Status::Playing | Status::Paused);
    let can_go_back = player.has_previous() || active;
    if widgets::icon_button(ui, square(previous, SIDE), "sebelumnya", Icon::Previous, "Lagu sebelumnya", ButtonLook::Ghost, can_go_back)
        .clicked()
    {
        actions.push(Action::Previous);
    }
    let (icon, label, enabled) = match player.status {
        Status::Loading => (Icon::Loading, "Memuat lagu", false),
        Status::Playing => (Icon::Pause, "Jeda", true),
        Status::Paused | Status::Idle => (Icon::Play, "Putar", true),
    };
    if widgets::icon_button(ui, square(main, MAIN), "putar", icon, label, ButtonLook::Primary, enabled).clicked() {
        actions.push(Action::TogglePause);
    }
    if widgets::icon_button(ui, square(next, SIDE), "berikutnya", Icon::Next, "Lagu berikutnya", ButtonLook::Ghost, player.has_next())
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
        id_salt: "posisi",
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
    let time = |text: String| RichText::new(text).font(theme::mono(12.5)).color(theme::ON_NAVY_MUTED);
    text_in(ui, elapsed, Align::Max, time(clock(position.as_secs())));
    if let Some(length) = length {
        text_in(ui, total, Align::Min, time(clock(length.as_secs_f64().round() as u64)));
    }

    // Volume. Berubah selagi digeser, bukan hanya saat dilepas.
    widgets::paint_speaker(ui.painter(), square(speaker, SPEAKER), player.volume, theme::ON_NAVY_MUTED);
    let bar = Bar { id_salt: "volume", label: "Volume", value: player.volume, buffered: None, step: 0.05, enabled: true }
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
