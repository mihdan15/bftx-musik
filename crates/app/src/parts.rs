//! Potongan tampilan yang dipakai lebih dari satu halaman: baris lagu, kartu,
//! rak, dan keterangan di tengah halaman.
//!
//! Rak digambar menurut isinya: lagu bersampul persegi menjadi kolom baris
//! lagu, video menjadi kartu lebar, sedikit playlist menjadi ubin lebar, dan
//! sisanya kartu bersampul.

use bftx_musik_core::images::is_video_picture;
use bftx_musik_core::model::{Card, Link, Song, Target};
use bftx_musik_core::player::{Snapshot, Status};
use egui::text::LayoutJob;
use egui::{
    Align, Align2, Color32, Context, CursorIcon, FontId, Frame, Id, Label, Layout, Margin, Modal, Popup, Rect,
    RectAlign, Response, RichText, Role, ScrollArea, Sense, Shadow, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};

use crate::images::Images;
use crate::offline::{Kept, Offline};
use crate::paint::{self, Side};
use crate::playlists::{Playlist, PlaylistId, Playlists};
use crate::store::Library;
use crate::view::{Action, Route, clock};
use crate::widgets::{self, ButtonLook, CoverShape, Icon, PillLook};
use crate::{gerak, own, theme};

/// Yang dibawa tiap potongan tampilan selagi menggambar.
pub struct Cx<'a> {
    pub images: &'a mut Images,
    pub player: &'a Snapshot,
    /// Untuk menandai lagu yang disukai dan halaman yang tersimpan.
    pub library: &'a Library,
    /// Playlist buatan sendiri.
    pub playlists: &'a Playlists,
    /// Untuk menandai lagu yang disimpan offline.
    pub offline: &'a Offline,
    pub actions: &'a mut Vec<Action>,
}

impl Cx<'_> {
    /// Lagu yang sedang dimuat atau diputar.
    pub fn playing(&self) -> Option<&Song> {
        self.player.song.as_ref()
    }
}

/// Jarak dari tepi latar baris atau kartu ke isinya. Judul bagian dimasukkan
/// sejauh ini juga, supaya sejajar dengan sampul.
pub const INSET: f32 = 10.0;

pub(crate) const OFFLINE: &str = "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi.";

/// Ruang gambar di dalam `rect` yang menyusun isinya dari atas ke bawah.
pub fn column(ui: &mut Ui, rect: Rect, align: Align) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(align)))
}

/// Teks satu baris yang dipotong kalau tidak muat. Tidak bisa diblok, supaya
/// klik padanya sampai ke kendali di bawahnya.
pub fn plain_label(text: RichText) -> Label {
    Label::new(text).truncate().selectable(false)
}

/// Teks yang boleh turun baris sampai `rows` baris, lalu dipotong.
pub fn clamped_label(text: &str, font: FontId, color: Color32, rows: usize) -> Label {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, f32::INFINITY);
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('\u{2026}');
    Label::new(job).wrap().selectable(false)
}

/// Satu baris teks di dalam `rect`, rata kiri atau kanan, di tengah tingginya.
pub fn text_in(ui: &mut Ui, rect: Rect, side: Align, text: RichText) -> Response {
    let layout =
        if side == Align::Max { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
    ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)).add(plain_label(text))
}

/// Satu atau dua baris keterangan di tengah halaman.
pub fn notice(ui: &mut Ui, text: &str, detail: Option<&str>, busy: bool) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.34).max(24.0));
        if busy {
            widgets::spinner(ui, 24.0);
            ui.add_space(8.0);
        }
        ui.label(RichText::new(text).font(theme::regular(15.0)).color(theme::muted()));
        if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
            ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::faint()));
        }
    });
}

/// Keterangan bahwa isi halaman gagal dimuat, dengan tombol untuk mencoba
/// lagi. Kalau gagalnya karena tidak bisa terhubung, itu yang dikatakan.
pub fn failure(ui: &mut Ui, cx: &mut Cx<'_>, text: &str, offline: bool, detail: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.30).max(24.0));
        ui.label(RichText::new(if offline { OFFLINE } else { text }).font(theme::regular(15.0)).color(theme::muted()));
        if !detail.is_empty() {
            ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::faint()));
        }
        ui.add_space(12.0);
        let mut buttons = vec![("Coba lagi", Action::Retry)];
        if offline && cx.offline.has_songs() {
            buttons.push(("Lagu offline", Action::Go(Route::Library)));
        }
        const GAP: f32 = 10.0;
        let widths: f32 = buttons.iter().map(|(label, _)| widgets::pill_width(ui, None, label)).sum();
        let row = vec2(widths + GAP * (buttons.len() - 1) as f32, widgets::PILL_HEIGHT);
        ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (label, action) in buttons {
                if widgets::pill_button(ui, None, label, label, PillLook::Quiet).clicked() {
                    cx.actions.push(action);
                }
            }
        });
    });
}

/// Judul sebuah bagian di dalam halaman.
pub fn section_title(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        ui.add(plain_label(RichText::new(text).font(theme::bold(22.0)).color(theme::text())));
    });
    ui.add_space(4.0);
}

/// Satu baris keterangan di bawah judul bagian: sedang dimuat, atau gagal.
pub fn section_note(ui: &mut Ui, text: &str, busy: bool) {
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        if busy {
            widgets::spinner(ui, 16.0);
        }
        ui.label(RichText::new(text).font(theme::regular(13.5)).color(theme::muted()));
    });
}

/// Meminta bingkai berikutnya sebentar lagi, untuk batang yang naik turun.
/// Cukup sekitar 15 kali sedetik supaya tetap ringan.
pub fn keep_moving(ui: &Ui) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(66));
}

/// Apa yang tampil di depan judul pada baris lagu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lead {
    /// Nomor urut, untuk album: semua lagunya bersampul sama.
    Number,
    /// Sampul lagu.
    Cover,
}

/// Daftar tempat sebuah lagu ditampilkan, kalau lagunya bisa dikeluarkan dari
/// sana lewat menunya.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// Daftar biasa.
    List,
    /// Antrean, dengan urutan lagunya di sana.
    Queue(usize),
    /// Playlist buatan sendiri, dengan urutan lagunya di sana.
    Own(PlaylistId, usize),
}

/// Keterangan sebuah baris lagu di daftarnya.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Row {
    /// Urutannya, dihitung dari 0.
    pub index: usize,
    pub lead: Lead,
    /// Lagunya sedang diputar.
    pub current: bool,
    pub place: Place,
    /// Ada kolom untuk panjang lagunya. Rak dari YouTube Music tidak membawa
    /// panjang lagu, jadi tempatnya dipakai judulnya.
    pub lengths: bool,
}

impl Row {
    /// Baris bersampul di daftar biasa.
    pub fn covered(index: usize, current: bool) -> Row {
        Row { index, lead: Lead::Cover, current, place: Place::List, lengths: true }
    }
}

pub const ROW_HEIGHT: f32 = 60.0;
const ROW_COVER: f32 = 44.0;
/// Jarak antar baris lagu.
const ROW_GAP: f32 = 2.0;
/// Jarak dari atas satu baris lagu ke baris berikutnya.
pub const ROW_PITCH: f32 = ROW_HEIGHT + ROW_GAP;
/// Baris di luar layar yang tetap digambar di tiap sisi, supaya tombol Tab
/// bisa sampai ke sana.
const ROW_MARGIN: usize = 3;

/// Baris yang terlihat dari `count` baris kalau baris pertamanya di `top` dan
/// yang tampil antara `from` dan `to`, ditambah beberapa baris di luarnya.
fn rows_in_view(top: f32, from: f32, to: f32, count: usize) -> std::ops::Range<usize> {
    let first = ((from - top) / ROW_PITCH).floor().max(0.0) as usize;
    let last = ((to - top) / ROW_PITCH).ceil().max(0.0) as usize;
    let start = first.saturating_sub(ROW_MARGIN).min(count);
    start..(last + ROW_MARGIN).clamp(start, count)
}

/// Menyusun `count` baris setinggi [`ROW_HEIGHT`]. Yang digambar hanya baris
/// yang terlihat. Baris lain cukup diberi tempat, jadi daftar berisi ratusan
/// lagu tetap ringan.
pub fn rows(ui: &mut Ui, count: usize, mut row: impl FnMut(&mut Ui, usize)) {
    let spacing = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, ROW_GAP);
    ui.scope(|ui| {
        let view = ui.clip_rect();
        let shown = rows_in_view(ui.cursor().top(), view.top(), view.bottom(), count);
        ui.add_space(shown.start as f32 * ROW_PITCH);
        for index in shown.clone() {
            // Nama barisnya tetap, berapa pun baris yang tidak digambar di atasnya.
            ui.push_id(index, |ui| row(ui, index));
        }
        let below = count - shown.end;
        if below > 0 {
            ui.add_space((below - 1) as f32 * ROW_PITCH);
            ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
        }
    });
    ui.spacing_mut().item_spacing.y = spacing;
}

/// Daftar lagu. `shown` lagu pertama digambar. Mengeklik sebuah baris memutar
/// lagu itu dengan seluruh `songs` sebagai antrean.
///
/// `current` menunjuk baris lagu yang sedang diputar. Kalau kosong, baris
/// yang lagunya sama dengan lagu di pemutar yang ditandai.
pub fn song_list(ui: &mut Ui, cx: &mut Cx<'_>, songs: &[Song], shown: usize, lead: Lead, current: Option<usize>) {
    rows(ui, songs.len().min(shown), |ui, index| {
        let song = &songs[index];
        let is_current = match current {
            Some(current) => current == index,
            None => cx.playing().is_some_and(|playing| playing.video_id == song.video_id),
        };
        if song_row(ui, cx, song, Row { lead, ..Row::covered(index, is_current) }).clicked() {
            cx.actions.push(Action::Play { songs: songs.to_vec(), index });
        }
    });
}

/// Mulai memuat `song` begitu tombol tetikus ditekan di atasnya. Kliknya baru
/// jadi saat tombol dilepas, sekitar sepersepuluh detik kemudian.
fn prepare_when_pressed(ui: &Ui, cx: &mut Cx<'_>, response: &Response, song: &Song) {
    if response.is_pointer_button_down_on() && ui.input(|input| input.pointer.primary_pressed()) {
        cx.actions.push(Action::Prepare(song.clone()));
    }
}

/// Satu baris lagu selebar ruang yang tersisa. Seluruh barisnya bisa diklik.
/// Klik kanan, atau tombol tiga titik yang muncul saat baris ditunjuk, membuka
/// menu lagu.
///
/// Baris lagu yang sedang diputar diberi latar aksen dan batang yang naik
/// turun.
pub fn song_row(ui: &mut Ui, cx: &mut Cx<'_>, song: &Song, row: Row) -> Response {
    let Row { index, lead, current, place, lengths } = row;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let artists = song.artist_line();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}, {artists}", song.title)));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if !ui.is_rect_visible(rect) {
        return response;
    }
    prepare_when_pressed(ui, cx, &response, song);

    let lit = response.hovered() || response.has_focus();
    // Latar baris yang ditunjuk muncul dan hilang perlahan.
    let lighting = ui.ctx().animate_bool_with_time(response.id.with("sorot"), lit, crate::gerak::SHIFT);
    let painter = ui.painter();
    if current {
        paint::glow(painter, rect, 14, theme::accent().gamma_multiply(0.35), 22);
        paint::accent(painter, rect, 14, 0.92);
    } else if lighting > 0.0 {
        painter.rect_filled(rect, 14, theme::veil((14.0 * lighting) as u8));
    }

    let inner = rect.shrink2(vec2(INSET, 0.0));
    let lead_width = if lead == Lead::Number { 36.0 } else { ROW_COVER + 16.0 };
    let (lead_rect, rest) = inner.split_left_right_at_x(inner.left() + lead_width);
    let (rest, more_column) = rest.split_left_right_at_x(rest.right() - 38.0);
    let (rest, length) = rest.split_left_right_at_x(rest.right() - if lengths { 54.0 } else { 0.0 });
    let (rest, heart_column) = rest.split_left_right_at_x(rest.right() - 40.0);
    // Di halaman album semua lagunya dari album itu, jadi namanya tidak
    // diulang di tiap baris.
    let named = song.album.as_ref().filter(|_| lead == Lead::Cover);
    // Di ruang yang lebar, nama album mendapat kolom sendiri.
    let album = named.filter(|_| rest.width() >= 470.0);
    let (texts, album_rect) = match album {
        Some(_) => rest.split_left_right_at_x(rest.left() + rest.width() * 0.56),
        None => (rest, Rect::NOTHING),
    };

    let moving = current && cx.player.status == Status::Playing;
    let time = ui.input(|input| input.time);
    // Isi baris lagu yang diputar memakai warna yang terbaca di atas aksen.
    let inks = current.then(theme::over_accent);
    match lead {
        Lead::Number if current => {
            let bars = Rect::from_center_size(pos2(lead_rect.left() + 9.0, lead_rect.center().y), vec2(16.0, 15.0));
            paint::equalizer(ui.painter(), bars, theme::strong(), time, moving);
        }
        Lead::Number if lit => {
            let area = Rect::from_center_size(pos2(lead_rect.left() + 9.0, lead_rect.center().y), Vec2::splat(18.0));
            widgets::paint_icon(ui.painter(), area, Icon::Play, theme::strong());
        }
        Lead::Number => {
            let text = RichText::new((index + 1).to_string()).font(theme::mono(13.0)).color(theme::faint());
            text_in(ui, lead_rect, Align::Min, text);
        }
        Lead::Cover => {
            let area =
                Rect::from_min_size(pos2(lead_rect.left(), rect.center().y - ROW_COVER / 2.0), Vec2::splat(ROW_COVER));
            widgets::cover(ui, cx.images, area, song.thumbnail.as_deref(), CoverShape::Square);
            if current || lit {
                let painter = ui.painter();
                painter.rect_filled(area, widgets::cover_radius(ROW_COVER), Color32::from_black_alpha(130));
                if current {
                    let bars = Rect::from_center_size(area.center(), vec2(18.0, 16.0));
                    paint::equalizer(painter, bars, theme::WHITE, time, moving);
                } else {
                    let icon = Rect::from_center_size(area.center(), Vec2::splat(20.0));
                    widgets::paint_icon(painter, icon, Icon::Play, theme::WHITE);
                }
            }
        }
    }
    if moving {
        keep_moving(ui);
    }

    let details = match (named, album) {
        (Some(named), None) if !artists.is_empty() => format!("{artists} \u{00B7} {}", named.name),
        (Some(named), None) => named.name.clone(),
        _ => artists,
    };
    let (title_color, quiet) = (theme::text(), theme::muted());
    let mut lines = column(ui, Rect::from_center_size(texts.center(), vec2(texts.width() - 12.0, 40.0)), Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(plain_label(RichText::new(&song.title).font(theme::semibold(14.5)).color(title_color)));
    let kept = cx.offline.of(&song.video_id);
    let details = plain_label(RichText::new(details).font(theme::regular(13.0)).color(quiet));
    if kept == Kept::No {
        lines.add(details);
    } else {
        // Setinggi teksnya saja, supaya jaraknya sama dengan baris lain.
        let height = lines.text_style_height(&egui::TextStyle::Body);
        let line = vec2(lines.available_width(), height);
        lines.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            widgets::keep_mark(ui, kept);
            ui.add(details);
        });
    }

    if let Some(album) = album {
        let text = RichText::new(&album.name).font(theme::regular(13.0)).color(quiet);
        text_in(ui, album_rect.shrink2(vec2(8.0, 0.0)), Align::Min, text);
    }
    if let Some(seconds) = song.duration_secs {
        let text = RichText::new(clock(u64::from(seconds))).font(theme::mono(12.5)).color(quiet);
        text_in(ui, length, Align::Max, text);
    }

    // Tanda hati: selalu tampil untuk lagu yang disukai, dan muncul saat
    // barisnya ditunjuk untuk lagu lain.
    let liked = cx.library.is_liked(&song.video_id);
    let pointed = response.contains_pointer() || response.has_focus();
    if liked || pointed {
        let heart = Rect::from_center_size(heart_column.center(), Vec2::splat(32.0));
        let label = if liked { format!("Batal menyukai {}", song.title) } else { format!("Sukai {}", song.title) };
        if widgets::heart_button(ui, heart, response.id.with("suka"), liked, &label).clicked() {
            cx.actions.push(Action::ToggleLike(song.clone()));
        }
    }

    // Lagu yang sedang diputar tidak bisa dihapus dari antrean.
    let place = if current && matches!(place, Place::Queue(_)) { Place::List } else { place };
    let menu_id = response.id.with("menu");
    let button = (pointed || Popup::is_id_open(ui.ctx(), menu_id)).then(|| {
        let more = Rect::from_center_size(more_column.center(), Vec2::splat(32.0));
        let label = format!("Menu {}", song.title);
        widgets::icon_button(ui, more, response.id.with("lainnya"), Icon::More, &label, ButtonLook::Ghost, true)
    });
    drop(inks);
    // Menunya melayang di atas halaman, jadi memakai warna tema.
    let _inks = theme::floating();
    if let Some(button) = button {
        Popup::menu(&button)
            .id(menu_id)
            .frame(menu_frame())
            .align(RectAlign::BOTTOM_END)
            .show(|ui| song_menu(ui, cx.actions, song, place, kept));
    }
    Popup::context_menu(&response).frame(menu_frame()).show(|ui| song_menu(ui, cx.actions, song, place, kept));

    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Lebar menu lagu dan menu lain yang isinya pendek.
pub const MENU_WIDTH: f32 = 240.0;

/// Bingkai menu yang melayang di atas halaman.
pub fn menu_frame() -> Frame {
    Frame::new()
        .fill(theme::surface())
        .stroke(Stroke::new(1.0, theme::line()))
        .corner_radius(14)
        .inner_margin(Margin::same(6))
        .shadow(Shadow { offset: [0, 10], blur: 28, spread: 0, color: theme::shadow(120) })
}

/// Dialog kecil selebar `width` di tengah jendela: judulnya, tombol tutup, lalu
/// `contents`, yang mengembalikan benar kalau sudah selesai. `opened` kapan
/// dialognya dibuka, dan diisi di bingkai pertamanya. Mengembalikan benar kalau
/// dialognya ditutup.
pub fn dialog(
    ctx: &Context,
    name: &str,
    title: &str,
    width: f32,
    opened: &mut Option<f64>,
    contents: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    let now = ctx.input(|input| input.time);
    let shown = gerak::progress(ctx, *opened.get_or_insert(now), gerak::PAGE);
    let id = Id::unique(("dialog", name));
    let frame = Frame::new()
        .fill(theme::panel())
        .stroke(Stroke::new(1.0, theme::line()))
        .corner_radius(20)
        .inner_margin(Margin::same(22))
        .shadow(Shadow { offset: [0, 12], blur: 48, spread: 0, color: theme::shadow(140) });
    let response = Modal::new(id)
        .area(Modal::default_area(id).anchor(Align2::CENTER_CENTER, vec2(0.0, (1.0 - shown) * 12.0)))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha((150.0 * shown) as u8))
        .show(ctx, |ui| {
            ui.set_opacity(shown);
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            let (row, response) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
            response.widget_info(|| WidgetInfo::labeled(Role::Dialog, true, title));
            let close = Rect::from_center_size(pos2(row.right() - 14.0, row.center().y), Vec2::splat(28.0));
            let text = RichText::new(title).font(theme::bold(20.0)).color(theme::strong());
            text_in(ui, row.with_max_x(close.left() - 12.0), Align::Min, text);
            let (id, look) = (Id::unique(("tutup-dialog", name)), ButtonLook::Ghost);
            let closed = widgets::icon_button(ui, close, id, Icon::Close, "Tutup dialog", look, true).clicked();
            closed | contents(ui)
        });
    response.inner || response.should_close()
}

/// Pilihan di menu untuk menyimpan `song` offline, membatalkannya, atau
/// menghapusnya.
pub fn keep_item(ui: &mut Ui, actions: &mut Vec<Action>, song: &Song, kept: Kept) {
    let (icon, text) = match kept {
        Kept::No => (Icon::Keep, widgets::KEEP),
        Kept::Waiting | Kept::Saving(_) => (Icon::Close, "Batal simpan offline"),
        Kept::Yes => (Icon::Trash, "Hapus dari offline"),
    };
    if menu_item(ui, icon, text).clicked() {
        actions.push(match kept {
            Kept::No => Action::KeepOffline(song.clone()),
            _ => Action::DropOffline(song.video_id.clone()),
        });
    }
}

/// Isi menu sebuah lagu: putar berikutnya, tambah ke antrean dan playlist,
/// simpan offline, radio, album, penyanyi, dan tautannya. `place` tempat lagu
/// itu, kalau lagunya bisa dihapus dari sana.
pub fn song_menu(ui: &mut Ui, actions: &mut Vec<Action>, song: &Song, place: Place, kept: Kept) {
    ui.set_width(MENU_WIDTH);
    ui.spacing_mut().item_spacing.y = 0.0;
    if menu_item(ui, Icon::Next, "Putar berikutnya").clicked() {
        actions.push(Action::PlayNext(song.clone()));
    }
    if menu_item(ui, Icon::Plus, "Tambah ke antrean").clicked() {
        actions.push(Action::Enqueue(song.clone()));
    }
    if menu_item(ui, Icon::AddTo, own::ADD).clicked() {
        actions.push(Action::AskPlaylist(own::Ask::Choose(vec![song.clone()])));
    }
    keep_item(ui, actions, song, kept);
    match place {
        Place::List => {}
        Place::Queue(position) => {
            if menu_item(ui, Icon::Close, "Hapus dari antrean").clicked() {
                actions.push(Action::RemoveFromQueue(position));
            }
        }
        Place::Own(id, index) => {
            if menu_item(ui, Icon::Close, "Hapus dari playlist").clicked() {
                actions.push(Action::RemoveFromPlaylist { id, index, video_id: song.video_id.clone() });
            }
        }
    }
    if menu_item(ui, Icon::Radio, "Putar radio lagu ini").clicked() {
        actions.push(Action::StartRadio(song.clone()));
    }

    let album = song.album.as_ref().and_then(|album| album.browse_id.as_ref());
    let artists: Vec<_> = song
        .artists
        .iter()
        .filter_map(|artist| artist.browse_id.as_ref().map(|id| (artist.name.as_str(), id)))
        .take(3)
        .collect();
    if album.is_some() || !artists.is_empty() {
        menu_line(ui);
    }
    if let Some(id) = album
        && menu_item(ui, Icon::Disc, "Buka album").clicked()
    {
        actions.push(Action::Go(Route::Page(Target::Album(id.clone()))));
    }
    for (name, id) in artists {
        if menu_item(ui, Icon::Person, &format!("Buka {name}")).clicked() {
            actions.push(Action::Go(Route::Page(Target::Artist(id.clone()))));
        }
    }

    menu_line(ui);
    if menu_item(ui, Icon::Copy, "Salin tautan").clicked() {
        ui.ctx().copy_text(song_link(&song.video_id));
        actions.push(Action::Notify("Tautan lagu disalin.".to_owned()));
    }
}

/// Teks yang bisa diklik seperti tautan: bergaris bawah saat ditunjuk.
pub fn link_label(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    let label =
        Label::new(RichText::new(text).font(font).color(color)).truncate().sense(Sense::click()).selectable(false);
    let response = ui.add(label);
    if response.hovered() || response.has_focus() {
        let rect = response.rect;
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(1.0, color));
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Nama penyanyi sebuah lagu dalam satu baris. Nama yang punya halaman bisa
/// diklik untuk membukanya.
pub fn artist_links(ui: &mut Ui, actions: &mut Vec<Action>, song: &Song, font: FontId, color: Color32) {
    ui.horizontal(|ui| {
        ui.set_clip_rect(ui.max_rect().intersect(ui.clip_rect()));
        ui.spacing_mut().item_spacing.x = 0.0;
        for (number, artist) in song.artists.iter().enumerate() {
            if number > 0 {
                ui.add(plain_label(RichText::new(", ").font(font.clone()).color(color)));
            }
            match &artist.browse_id {
                Some(id) => {
                    let response = link_label(ui, &artist.name, font.clone(), color);
                    response.widget_info(|| WidgetInfo::labeled(Role::Link, true, format!("Buka {}", artist.name)));
                    if response.clicked() {
                        actions.push(Action::Go(Route::Page(Target::Artist(id.clone()))));
                    }
                }
                None => {
                    ui.add(plain_label(RichText::new(&artist.name).font(font.clone()).color(color)));
                }
            }
        }
    });
}

/// Alamat lagu di YouTube Music.
pub fn song_link(video_id: &str) -> String {
    format!("https://music.youtube.com/watch?v={video_id}")
}

/// Satu pilihan selebar menunya: ikon dan teksnya.
pub fn menu_item(ui: &mut Ui, icon: impl Into<Option<Icon>>, text: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::MenuItem, true, text));
    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter().rect_filled(rect, 9, theme::veil(18));
    }
    if let Some(icon) = icon.into() {
        // Silang digambar sampai ke tepi kotaknya, jadi kotaknya diperkecil
        // supaya sama besar dengan ikon lain.
        let side = if icon == Icon::Close { 10.0 } else { 16.0 };
        let mark = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(side));
        widgets::paint_icon(ui.painter(), mark, icon, if lit { theme::strong() } else { theme::muted() });
    }
    let label = Rect::from_min_max(pos2(rect.left() + 42.0, rect.top()), pos2(rect.right() - 10.0, rect.bottom()));
    text_in(ui, label, Align::Min, RichText::new(text).font(theme::regular(14.0)).color(theme::text()));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Keterangan di menu yang tidak bisa diklik, misalnya judulnya.
pub fn menu_note(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
    let label = rect.shrink2(vec2(12.0, 0.0));
    text_in(ui, label, Align::Min, RichText::new(text).font(theme::semibold(12.5)).color(theme::muted()));
}

/// Garis pemisah di menu.
pub fn menu_line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 9.0), Sense::hover());
    ui.painter().hline(rect.x_range().shrink(8.0), rect.center().y, Stroke::new(1.0, theme::line()));
}

/// Kartu yang digambar, tanpa menyalin isinya.
#[derive(Clone, Copy)]
pub enum CardRef<'a> {
    Song(&'a Song),
    Link(&'a Link),
    /// Playlist buatan sendiri.
    Own(&'a Playlist),
}

impl<'a> From<&'a Card> for CardRef<'a> {
    fn from(card: &'a Card) -> CardRef<'a> {
        match card {
            Card::Song(song) => CardRef::Song(song),
            Card::Link(link) => CardRef::Link(link),
        }
    }
}

impl<'a> CardRef<'a> {
    pub fn title(self) -> &'a str {
        match self {
            CardRef::Song(song) => &song.title,
            CardRef::Link(link) => &link.title,
            CardRef::Own(playlist) => &playlist.name,
        }
    }

    /// Penyanyi untuk lagu, isi untuk playlist sendiri, dan keterangan dari
    /// YouTube untuk yang lain.
    pub fn subtitle(self) -> String {
        match self {
            CardRef::Song(song) => song.artist_line(),
            CardRef::Link(link) => link.subtitle.clone(),
            CardRef::Own(playlist) => playlist.summary(),
        }
    }

    pub fn thumbnail(self) -> Option<&'a str> {
        match self {
            CardRef::Song(song) => song.thumbnail.as_deref(),
            CardRef::Link(link) => link.thumbnail.as_deref(),
            CardRef::Own(playlist) => playlist.covers().first().copied(),
        }
    }

    pub fn shape(self) -> CoverShape {
        match self {
            CardRef::Link(link) if matches!(link.target, Target::Artist(_)) => CoverShape::Round,
            _ => CoverShape::Square,
        }
    }

    /// Nama yang dibacakan pembaca layar: judul dan keterangannya.
    pub fn name(self) -> String {
        let subtitle = self.subtitle();
        if subtitle.is_empty() { self.title().to_owned() } else { format!("{}, {subtitle}", self.title()) }
    }
}

/// Cara menggambar sebuah rak.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    /// Kartu bersampul persegi atau foto bundar, digeser ke samping.
    Cards,
    /// Lagu bersampul persegi: kolom berisi empat baris lagu.
    Rows,
    /// Video: kartu lebar 16:9.
    Videos,
    /// Sedikit playlist: ubin lebar yang memenuhi baris.
    Tiles,
}

/// Cara menggambar rak berisi `cards`. Panelnya terlalu sempit untuk ubin
/// lebar.
pub fn look_of<'a>(cards: impl Iterator<Item = CardRef<'a>> + Clone, fit: Fit) -> Look {
    let total = cards.clone().count();
    let songs = cards.clone().filter(|card| matches!(card, CardRef::Song(_))).count();
    let videos = cards.clone().filter(|card| card.thumbnail().is_some_and(is_video_picture)).count();
    let playlists =
        cards.clone().filter(|card| matches!(card, CardRef::Link(link) if matches!(link.target, Target::Playlist(_))));
    if total > 0 && songs == total {
        if videos * 2 > total { Look::Videos } else { Look::Rows }
    } else if fit == Fit::Page && (2..=4).contains(&total) && playlists.count() == total {
        Look::Tiles
    } else {
        Look::Cards
    }
}

/// Lebar tiap kartu supaya `fits` kartu tepat memenuhi `width`, dengan kartu
/// paling sempit `smallest`.
fn spread(width: f32, smallest: f32, gap: f32) -> (usize, f32) {
    let fits = ((width + gap) / (smallest + gap)).floor().max(1.0);
    (fits as usize, (width - (fits - 1.0) * gap) / fits)
}

const CARD_GAP: f32 = 4.0;
const ROWS_PER_COLUMN: usize = 4;
const COLUMN_GAP: f32 = 12.0;
const COLUMN_SMALLEST: f32 = 320.0;
const VIDEO_GAP: f32 = 4.0;
const VIDEO_SMALLEST: f32 = 264.0;
const TILE_GAP: f32 = 16.0;

/// Ukuran sebuah rak menurut tempatnya.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    /// Selebar halaman.
    Page,
    /// Panel di samping sampul di halaman Sedang diputar.
    Panel,
}

impl Fit {
    /// Kartu paling sempit.
    fn card(self) -> f32 {
        match self {
            Fit::Page => 176.0,
            Fit::Panel => 122.0,
        }
    }

    /// Tinggi baris judulnya, besar hurufnya, dan sisi tombol gesernya.
    fn header(self) -> [f32; 3] {
        match self {
            Fit::Page => [40.0, 22.0, 32.0],
            Fit::Panel => [34.0, 16.0, 28.0],
        }
    }
}

/// Tombol putar bulat di pojok kanan bawah `cover`, yang muncul saat kartunya
/// ditunjuk. `shown` 0 sampai 1 mengikuti munculnya. Mengembalikan benar kalau
/// diklik.
fn play_badge(ui: &mut Ui, cover: Rect, id: Id, shown: f32, label: &str) -> bool {
    if shown <= 0.01 {
        return false;
    }
    let size = (cover.width() * 0.32).clamp(34.0, 44.0);
    let edge = size * 0.23;
    let lift = (1.0 - shown) * 10.0;
    let center = cover.right_bottom() - vec2(size / 2.0 + edge, size / 2.0 + edge - lift);
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    let mut clicked = false;
    let mut hovered = false;
    if shown > 0.5 {
        let response = ui.interact(rect, id, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        hovered = response.hovered();
        clicked = response.on_hover_cursor(CursorIcon::PointingHand).clicked();
    }
    let painter = ui.painter();
    let radius = if hovered { size / 2.0 + 1.5 } else { size / 2.0 };
    let circle = Rect::from_center_size(center, Vec2::splat(2.0 * radius));
    paint::glow(painter, circle, radius, Color32::from_black_alpha(160).gamma_multiply(shown), 16);
    paint::disc(painter, circle, theme::accent().gamma_multiply(shown));
    let icon = Rect::from_center_size(center + vec2(1.0, 0.0), Vec2::splat(size * 0.42));
    widgets::paint_icon(painter, icon, Icon::Play, theme::on_accent().gamma_multiply(shown));
    clicked
}

/// Yang diminta dari sebuah kartu.
enum Picked {
    Nothing,
    /// Kartunya diklik: lagu diputar, yang lain dibuka halamannya.
    Card,
    /// Tombol putarnya diklik.
    Play,
}

/// Latar kartu yang ditunjuk dan cahaya warna sampulnya. `lit` 0 sampai 1.
fn card_backdrop(ui: &Ui, cx: &Cx<'_>, rect: Rect, cover: Rect, shape: CoverShape, url: Option<&str>, lit: f32) {
    if lit <= 0.01 {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 16, theme::veil((18.0 * lit) as u8));
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::accent());
    paint::glow(painter, cover, widgets::radius_of(cover, shape), color.gamma_multiply(0.45 * lit), 30);
}

/// Satu kartu bersampul selebar `width`: sampul persegi atau foto bundar,
/// judul, dan keterangan.
fn card(ui: &mut Ui, cx: &mut Cx<'_>, card: CardRef<'_>, width: f32) -> Picked {
    let side = width - 2.0 * INSET;
    let height = INSET + side + 12.0 + 20.0 + 3.0 + 18.0 + INSET;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, card.name()));
    if !ui.is_rect_visible(rect) {
        return Picked::Nothing;
    }

    if let CardRef::Song(song) = card {
        prepare_when_pressed(ui, cx, &response, song);
    }

    let shape = card.shape();
    let cover = Rect::from_min_size(rect.min + Vec2::splat(INSET), Vec2::splat(side));
    let hovered = response.contains_pointer() || response.has_focus();
    let lit = ui.ctx().animate_bool_with_time(response.id.with("terang"), hovered, 0.15);
    card_backdrop(ui, cx, rect, cover, shape, card.thumbnail(), lit);
    match card {
        CardRef::Own(playlist) => widgets::mosaic(ui, cx.images, cover, &playlist.covers()),
        _ => widgets::cover(ui, cx.images, cover, card.thumbnail(), shape),
    }
    let playing = matches!(card, CardRef::Song(song) if cx.playing().is_some_and(|now| now.video_id == song.video_id));
    if playing {
        playing_mark(ui, cx, cover, shape);
    }
    // Playlist sendiri yang masih kosong tidak punya apa-apa untuk diputar.
    let playable = !playing && !matches!(card, CardRef::Own(playlist) if playlist.songs.is_empty());
    let badge = playable && play_badge(ui, cover, response.id.with("putar"), lit, &format!("Putar {}", card.title()));

    let texts = Rect::from_min_max(pos2(cover.left(), cover.bottom() + 12.0), pos2(cover.right(), rect.bottom()));
    let align = if shape == CoverShape::Round { Align::Center } else { Align::Min };
    let mut lines = column(ui, texts, align);
    lines.spacing_mut().item_spacing.y = 3.0;
    let title_color = if playing { theme::accent_text() } else { theme::text() };
    lines.add(plain_label(RichText::new(card.title()).font(theme::semibold(14.5)).color(title_color)));
    let subtitle = card.subtitle();
    if !subtitle.is_empty() {
        lines.add(plain_label(RichText::new(subtitle).font(theme::regular(12.5)).color(theme::muted())));
    }

    match card {
        CardRef::Song(song) => {
            let kept = cx.offline.of(&song.video_id);
            Popup::context_menu(&response)
                .frame(menu_frame())
                .show(|ui| song_menu(ui, cx.actions, song, Place::List, kept));
        }
        CardRef::Own(playlist) => {
            Popup::context_menu(&response).frame(menu_frame()).show(|ui| own::menu(ui, cx.actions, playlist.id));
        }
        CardRef::Link(_) => {}
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if badge {
        Picked::Play
    } else if response.clicked() {
        Picked::Card
    } else {
        Picked::Nothing
    }
}

/// Tanda di atas sampul lagu yang sedang diputar: sampul diredupkan dan diberi
/// batang yang naik turun.
fn playing_mark(ui: &Ui, cx: &Cx<'_>, cover: Rect, shape: CoverShape) {
    let painter = ui.painter();
    painter.rect_filled(cover, widgets::radius_of(cover, shape), Color32::from_black_alpha(120));
    let size = (cover.width() * 0.22).clamp(18.0, 40.0);
    let bars = Rect::from_center_size(cover.center(), vec2(size, size * 0.9));
    let moving = cx.player.status == Status::Playing;
    paint::equalizer(painter, bars, theme::WHITE, ui.input(|input| input.time), moving);
    if moving {
        keep_moving(ui);
    }
}

/// Kartu video selebar `width`: gambar 16:9, judul, dan penyanyi.
fn video_card(ui: &mut Ui, cx: &mut Cx<'_>, song: &Song, width: f32) -> Picked {
    let picture_width = width - 2.0 * INSET;
    let picture_height = picture_width * 9.0 / 16.0;
    let height = INSET + picture_height + 12.0 + 20.0 + 3.0 + 18.0 + INSET;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let card = CardRef::Song(song);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, card.name()));
    if !ui.is_rect_visible(rect) {
        return Picked::Nothing;
    }

    prepare_when_pressed(ui, cx, &response, song);

    let picture = Rect::from_min_size(rect.min + Vec2::splat(INSET), vec2(picture_width, picture_height));
    let hovered = response.contains_pointer() || response.has_focus();
    let lit = ui.ctx().animate_bool_with_time(response.id.with("terang"), hovered, 0.15);
    card_backdrop(ui, cx, rect, picture, CoverShape::Square, song.thumbnail.as_deref(), lit);
    widgets::wide_cover(ui, cx.images, picture, song.thumbnail.as_deref(), 12.0);
    let playing = cx.playing().is_some_and(|now| now.video_id == song.video_id);
    if playing {
        playing_mark(ui, cx, picture, CoverShape::Square);
    } else if let Some(seconds) = song.duration_secs {
        // Panjang video di pojok kanan bawah gambar.
        let text = clock(u64::from(seconds));
        let galley = ui.painter().layout_no_wrap(text, theme::mono(11.5), theme::WHITE);
        let size = galley.size() + vec2(12.0, 6.0);
        let chip = Rect::from_min_size(picture.right_bottom() - size - vec2(8.0, 8.0), size);
        ui.painter().rect_filled(chip, 6, Color32::from_black_alpha(190));
        ui.painter().galley(chip.min + vec2(6.0, 3.0), galley, theme::WHITE);
    }
    let badge = !playing && play_badge(ui, picture, response.id.with("putar"), lit, &format!("Putar {}", song.title));

    let texts = Rect::from_min_max(pos2(picture.left(), picture.bottom() + 12.0), pos2(picture.right(), rect.bottom()));
    let mut lines = column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 3.0;
    let title_color = if playing { theme::accent_text() } else { theme::text() };
    lines.add(plain_label(RichText::new(&song.title).font(theme::semibold(14.5)).color(title_color)));
    lines.add(plain_label(RichText::new(song.artist_line()).font(theme::regular(12.5)).color(theme::muted())));

    let kept = cx.offline.of(&song.video_id);
    Popup::context_menu(&response).frame(menu_frame()).show(|ui| song_menu(ui, cx.actions, song, Place::List, kept));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if badge || response.clicked() { Picked::Card } else { Picked::Nothing }
}

/// Ubin lebar untuk playlist: gambarnya memenuhi ubin, dengan judul di atasnya.
fn tile(ui: &mut Ui, cx: &mut Cx<'_>, link: &Link, size: Vec2) -> Picked {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let card = CardRef::Link(link);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, card.name()));
    if !ui.is_rect_visible(rect) {
        return Picked::Nothing;
    }

    let hovered = response.contains_pointer() || response.has_focus();
    let lit = ui.ctx().animate_bool_with_time(response.id.with("terang"), hovered, 0.15);
    let color = link.thumbnail.as_deref().and_then(|url| cx.images.color(url)).unwrap_or(theme::accent());
    paint::glow(ui.painter(), rect, 18, color.gamma_multiply(0.18 + 0.32 * lit), 28);
    widgets::cover(ui, cx.images, rect, link.thumbnail.as_deref(), CoverShape::Square);
    let painter = ui.painter();
    // Bawah ubin digelapkan supaya judulnya terbaca di atas gambar apa pun.
    let lower = Rect::from_min_max(pos2(rect.left(), rect.top() + rect.height() * 0.3), rect.max);
    let corners = egui::CornerRadius { nw: 0, ne: 0, sw: 18, se: 18 };
    paint::fade(painter, lower, corners, Color32::from_black_alpha(215), Side::Bottom);
    if lit > 0.0 {
        painter.rect_filled(rect, 18, Color32::from_white_alpha((14.0 * lit) as u8));
    }

    let texts = Rect::from_min_max(pos2(rect.left() + 18.0, rect.bottom() - 62.0), rect.max - vec2(18.0, 14.0));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 2.0;
    if !link.subtitle.is_empty() {
        lines.add(plain_label(
            RichText::new(&link.subtitle).font(theme::regular(12.5)).color(theme::WHITE.gamma_multiply(0.78)),
        ));
    }
    lines.add(plain_label(RichText::new(&link.title).font(theme::bold(18.0)).color(theme::WHITE)));

    let top_right = Rect::from_min_size(pos2(rect.right() - 64.0, rect.top()), Vec2::splat(64.0));
    let badge = play_badge(ui, top_right, response.id.with("putar"), lit, &format!("Putar {}", link.title));
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if badge {
        Picked::Play
    } else if response.clicked() {
        Picked::Card
    } else {
        Picked::Nothing
    }
}

/// Satu rak: judul, lalu isinya menurut [`look_of`]. Tombol geser muncul
/// kalau isinya tidak muat.
///
/// Lagu memutar lagunya, dengan semua lagu di rak itu sebagai antrean. Kartu
/// lain membuka halamannya, dan tombol putarnya memutar halaman itu.
pub fn shelf<'a>(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    salt: (&str, usize),
    title: &str,
    cards: impl Iterator<Item = CardRef<'a>> + Clone,
    fit: Fit,
) {
    let look = look_of(cards.clone(), fit);
    let songs: Vec<&Song> = cards
        .clone()
        .filter_map(|card| match card {
            CardRef::Song(song) => Some(song),
            CardRef::Link(_) | CardRef::Own(_) => None,
        })
        .collect();
    let mut picked: Option<(CardRef<'a>, Picked)> = None;

    if look == Look::Tiles {
        header(ui, title, None, fit);
        let count = cards.clone().count();
        let width = ui.available_width();
        let tile_width = (width - (count as f32 - 1.0) * TILE_GAP) / count as f32;
        let size = vec2(tile_width, (tile_width * 0.56).clamp(130.0, 180.0));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            for shown in cards.clone() {
                if let CardRef::Link(link) = shown {
                    let what = tile(ui, cx, link, size);
                    if !matches!(what, Picked::Nothing) {
                        picked = Some((shown, what));
                    }
                }
            }
        });
    } else {
        // Posisi geser dan batasnya dari bingkai lalu, untuk tombol geser.
        let metrics = ui.make_persistent_id(("rak", salt));
        let [offset, max]: [f32; 2] = ui.data(|data| data.get_temp(metrics)).unwrap_or([0.0, 0.0]);
        let turn = header(ui, title, Some((metrics, offset, max)), fit);

        let width = ui.available_width();
        let (stride, unit_gap) = match look {
            Look::Rows => {
                let (_, column) = spread(width, COLUMN_SMALLEST, COLUMN_GAP);
                (column + COLUMN_GAP, COLUMN_GAP)
            }
            Look::Videos => {
                let (_, card) = spread(width, VIDEO_SMALLEST, VIDEO_GAP);
                (card + VIDEO_GAP, VIDEO_GAP)
            }
            Look::Cards | Look::Tiles => {
                let (_, card) = spread(width, fit.card(), CARD_GAP);
                (card + CARD_GAP, CARD_GAP)
            }
        };
        let output = ScrollArea::horizontal()
            .id_salt(("rak-geser", salt))
            .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = unit_gap;
                    if turn != 0.0 {
                        // Geser sejauh isi yang muat, dibulatkan ke kartu utuh.
                        let fits = ((ui.clip_rect().width() + unit_gap) / stride).floor().max(1.0);
                        ui.scroll_with_delta(vec2(-turn * fits * stride, 0.0));
                    }
                    match look {
                        Look::Rows => {
                            let lengths = songs.iter().any(|song| song.duration_secs.is_some());
                            for (number, column) in songs.chunks(ROWS_PER_COLUMN).enumerate() {
                                let first = number * ROWS_PER_COLUMN;
                                ui.allocate_ui_with_layout(
                                    vec2(stride - unit_gap, ROWS_PER_COLUMN as f32 * ROW_PITCH),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.set_width(stride - unit_gap);
                                        ui.spacing_mut().item_spacing.y = ROW_GAP;
                                        for (row, song) in column.iter().enumerate() {
                                            let current = cx.playing().is_some_and(|now| now.video_id == song.video_id);
                                            let row = Row { lengths, ..Row::covered(first + row, current) };
                                            if song_row(ui, cx, song, row).clicked() {
                                                picked = Some((CardRef::Song(song), Picked::Card));
                                            }
                                        }
                                    },
                                );
                            }
                        }
                        Look::Videos => {
                            for song in &songs {
                                if !matches!(video_card(ui, cx, song, stride - unit_gap), Picked::Nothing) {
                                    picked = Some((CardRef::Song(song), Picked::Card));
                                }
                            }
                        }
                        Look::Cards | Look::Tiles => {
                            for shown in cards.clone() {
                                let what = card(ui, cx, shown, stride - unit_gap);
                                if !matches!(what, Picked::Nothing) {
                                    picked = Some((shown, what));
                                }
                            }
                        }
                    }
                });
            });
        let max = (output.content_size.x - output.inner_rect.width()).max(0.0);
        ui.data_mut(|data| data.insert_temp(metrics, [output.state.clamped_offset().x, max]));
    }

    match picked {
        Some((CardRef::Link(link), Picked::Card)) => cx.actions.push(Action::Go(Route::Page(link.target.clone()))),
        Some((CardRef::Link(link), Picked::Play)) => cx.actions.push(Action::PlayTarget(link.target.clone())),
        Some((CardRef::Own(playlist), Picked::Card)) => cx.actions.push(Action::Go(Route::Own(playlist.id))),
        Some((CardRef::Own(playlist), Picked::Play)) => {
            cx.actions.push(Action::Play { songs: playlist.songs.clone(), index: 0 });
        }
        Some((CardRef::Song(song), Picked::Card | Picked::Play)) => {
            let index = songs.iter().position(|shelf_song| std::ptr::eq(*shelf_song, song)).unwrap_or(0);
            cx.actions.push(Action::Play { songs: songs.iter().map(|&song| song.clone()).collect(), index });
        }
        Some((_, Picked::Nothing)) | None => {}
    }
}

/// Judul rak. Kalau `scroll` diberikan (ID, posisi geser, batas geser) dan
/// isinya tidak muat, tombol geser ikut digambar. Mengembalikan arah geser
/// yang diminta: -1, 0, atau 1.
fn header(ui: &mut Ui, title: &str, scroll: Option<(Id, f32, f32)>, fit: Fit) -> f32 {
    let [height, points, arrow] = fit.header();
    let (_, header) = ui.allocate_space(vec2(ui.available_width(), height));
    let mut title_rect = header.shrink2(vec2(INSET, 0.0));
    let mut turn = 0.0;
    if let Some((metrics, offset, max)) = scroll.filter(|(_, _, max)| *max > 0.5) {
        let right =
            Rect::from_center_size(pos2(header.right() - INSET - arrow / 2.0, header.center().y), Vec2::splat(arrow));
        let left = right.translate(vec2(-(arrow + 8.0), 0.0));
        title_rect.max.x = left.left() - 12.0;
        let (left_id, right_id) = (metrics.with("kiri"), metrics.with("kanan"));
        let label = format!("Geser {title} ke kiri");
        if widgets::icon_button(ui, left, left_id, Icon::Left, &label, ButtonLook::Soft, offset > 0.5).clicked() {
            turn = -1.0;
        }
        let label = format!("Geser {title} ke kanan");
        if widgets::icon_button(ui, right, right_id, Icon::Right, &label, ButtonLook::Soft, offset < max - 0.5)
            .clicked()
        {
            turn = 1.0;
        }
    }
    text_in(ui, title_rect, Align::Min, RichText::new(title).font(theme::bold(points)).color(theme::text()));
    turn
}

/// Judul bagian di panel samping sampul, sama dengan judul raknya.
pub fn panel_title(ui: &mut Ui, title: &str) {
    header(ui, title, None, Fit::Panel);
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::model::Named;

    use super::*;

    fn song(id: &str, thumbnail: Option<&str>) -> Card {
        Card::Song(Song {
            video_id: id.to_owned(),
            title: id.to_owned(),
            artists: vec![Named { name: "Penyanyi".to_owned(), browse_id: None }],
            album: None,
            duration_secs: None,
            thumbnail: thumbnail.map(str::to_owned),
            explicit: false,
        })
    }

    fn link(target: Target) -> Card {
        Card::Link(Link { target, title: "Judul".to_owned(), subtitle: String::new(), thumbnail: None })
    }

    fn look(cards: &[Card]) -> Look {
        look_of(cards.iter().map(CardRef::from), Fit::Page)
    }

    #[test]
    fn shelves_are_drawn_by_what_they_hold() {
        let square = Some("https://lh3.googleusercontent.com/sampul=w120-h120-l90-rj");
        let video = Some("https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg");
        assert_eq!(look(&[song("a", square), song("b", None)]), Look::Rows);
        assert_eq!(look(&[song("a", video), song("b", video), song("c", square)]), Look::Videos);
        let playlist = |id: &str| link(Target::Playlist(id.to_owned()));
        assert_eq!(look(&[playlist("VL1"), playlist("VL2"), playlist("VL3")]), Look::Tiles);
        // Satu playlist saja, atau terlalu banyak untuk satu baris: kartu biasa.
        assert_eq!(look(&[playlist("VL1")]), Look::Cards);
        let many: Vec<Card> = (0..6).map(|number| playlist(&format!("VL{number}"))).collect();
        assert_eq!(look(&many), Look::Cards);
        // Campuran, album, dan penyanyi: kartu biasa.
        assert_eq!(look(&[song("a", square), playlist("VL1")]), Look::Cards);
        assert_eq!(
            look(&[link(Target::Album("MPREb_a".to_owned())), link(Target::Album("MPREb_b".to_owned()))]),
            Look::Cards
        );
        assert_eq!(look(&[]), Look::Cards);
    }

    #[test]
    fn only_rows_in_view_are_drawn() {
        // Daftar di atas halaman, yang tampil setinggi sepuluh baris.
        assert_eq!(rows_in_view(0.0, 0.0, 10.0 * ROW_PITCH, 200), 0..13);
        // Digulung lima puluh baris.
        let top = -50.0 * ROW_PITCH;
        assert_eq!(rows_in_view(top, 0.0, 10.0 * ROW_PITCH, 200), 47..63);
        // Seluruh daftar di bawah atau di atas yang tampil.
        assert_eq!(rows_in_view(9000.0, 0.0, 600.0, 200), 0..3);
        assert_eq!(rows_in_view(-90_000.0, 0.0, 600.0, 200), 200..200);
        assert_eq!(rows_in_view(0.0, 0.0, 600.0, 0), 0..0);
    }

    #[test]
    fn cards_fill_the_row_exactly() {
        let (fits, width) = spread(892.0, 176.0, 4.0);
        assert_eq!(fits, 4);
        assert!((fits as f32 * width + (fits as f32 - 1.0) * 4.0 - 892.0).abs() < 0.01);
        assert!(width >= 176.0);
        // Ruang yang terlalu sempit tetap memuat satu kartu.
        assert_eq!(spread(100.0, 176.0, 4.0), (1, 100.0));
    }
}
