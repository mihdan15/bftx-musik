//! Playlist buatan sendiri di layar: halamannya, dialog untuk memilih, memberi
//! nama, dan menghapusnya, dan baris lagu yang bisa digeser ke urutan lain.
//!
//! Dialognya bisa diminta dari menu lagu di mana saja lewat
//! [`Action::AskPlaylist`]. Permintaan itu diambil [`crate::view::draw`] dan
//! tidak sampai ke aplikasinya.

use bftx_musik_core::model::Song;
use egui::text::{CCursor, CCursorRange};
use egui::{
    self, Align, Align2, Color32, Context, CursorIcon, Frame, Id, Key, Label, Layout, Margin, Modal, PointerButton,
    Popup, PopupCloseBehavior, Rect, RectAlign, RichText, Role, ScrollArea, Sense, Shadow, Stroke, StrokeKind,
    TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::parts::{self, Cx, Lead, Place, ROW_PITCH};
use crate::playlists::{NAME_LENGTH, Playlist, PlaylistId, Playlists, clean_name};
use crate::view::{Action, Route, ViewState};
use crate::widgets::{self, ButtonLook, Icon, PillLook};
use crate::{gerak, pages, theme};

/// Pilihan di menu lagu, dan judul dialognya.
pub const ADD: &str = "Tambah ke playlist";
pub const NEW: &str = "Playlist baru";

/// Yang ditanyakan dialog playlist.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// Playlist mana yang menerima lagu-lagu ini.
    Choose(Vec<Song>),
    /// Nama playlist baru yang berisi lagu-lagu ini.
    Create(Vec<Song>),
    /// Nama baru untuk playlist ini.
    Rename(PlaylistId),
    /// Yakin menghapus playlist ini.
    Delete(PlaylistId),
}

/// Dialog yang sedang terbuka.
pub struct Dialog {
    ask: Ask,
    /// Isi kolom nama.
    name: String,
    /// Kolom namanya minta fokus pada bingkai berikutnya.
    focus: bool,
    /// Kapan dialognya dibuka.
    opened: Option<f64>,
}

impl Dialog {
    pub fn new(ask: Ask, playlists: &Playlists) -> Dialog {
        // Belum ada playlist yang bisa dipilih, jadi langsung dibuat.
        let ask = match ask {
            Ask::Choose(songs) if playlists.list.is_empty() => Ask::Create(songs),
            ask => ask,
        };
        let name = match &ask {
            Ask::Rename(id) => playlists.get(*id).map(|playlist| playlist.name.clone()).unwrap_or_default(),
            _ => String::new(),
        };
        Dialog { ask, name, focus: true, opened: None }
    }
}

const WIDTH: f32 = 400.0;
const RADIUS: u8 = 20;

/// Menggambar dialognya, kalau sedang terbuka.
pub fn show_dialog(
    ctx: &Context,
    state: &mut ViewState,
    images: &mut Images,
    playlists: &Playlists,
    actions: &mut Vec<Action>,
) {
    let Some(mut dialog) = state.playlist.take() else { return };
    let now = ctx.input(|input| input.time);
    let shown = gerak::progress(ctx, *dialog.opened.get_or_insert(now), gerak::PAGE);
    let id = Id::unique("dialog-playlist");
    let title = match &dialog.ask {
        Ask::Choose(_) => ADD,
        Ask::Create(_) => NEW,
        Ask::Rename(_) => "Ganti nama playlist",
        Ask::Delete(_) => "Hapus playlist",
    };
    let frame = Frame::new()
        .fill(theme::panel())
        .stroke(Stroke::new(1.0, theme::line()))
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(22))
        .shadow(Shadow { offset: [0, 12], blur: 48, spread: 0, color: theme::shadow(140) });
    let response = Modal::new(id)
        .area(Modal::default_area(id).anchor(Align2::CENTER_CENTER, vec2(0.0, (1.0 - shown) * 12.0)))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha((150.0 * shown) as u8))
        .show(ctx, |ui| {
            ui.set_opacity(shown);
            ui.set_width(WIDTH);
            ui.spacing_mut().item_spacing.y = 0.0;
            let closed = heading(ui, title);
            closed | contents(ui, &mut dialog, images, playlists, actions)
        });
    // Mini player menggantikan jendela besar, jadi dialognya ikut tertutup.
    let left = actions.contains(&Action::ToggleMini);
    if !(response.inner || response.should_close() || left) {
        state.playlist = Some(dialog);
    }
}

/// Judul dialog dan tombol tutupnya. Mengembalikan benar kalau diminta tutup.
fn heading(ui: &mut Ui, title: &str) -> bool {
    let (row, response) = ui.allocate_exact_size(vec2(WIDTH, 30.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Dialog, true, title));
    let close = Rect::from_center_size(pos2(row.right() - 14.0, row.center().y), Vec2::splat(28.0));
    let text = RichText::new(title).font(theme::bold(20.0)).color(theme::strong());
    parts::text_in(ui, row.with_max_x(close.left() - 12.0), Align::Min, text);
    let id = Id::unique("tutup-dialog-playlist");
    widgets::icon_button(ui, close, id, Icon::Close, "Tutup dialog", ButtonLook::Ghost, true).clicked()
}

/// Isi dialog di bawah judulnya. Mengembalikan benar kalau sudah selesai.
fn contents(
    ui: &mut Ui,
    dialog: &mut Dialog,
    images: &mut Images,
    playlists: &Playlists,
    actions: &mut Vec<Action>,
) -> bool {
    let Dialog { ask, name, focus, .. } = dialog;
    match ask {
        Ask::Choose(songs) => {
            note(ui, &described(songs));
            match choose(ui, songs, images, playlists) {
                Some(Chosen::New) => {
                    *ask = Ask::Create(std::mem::take(songs));
                    false
                }
                Some(Chosen::Existing(id)) => {
                    actions.push(Action::AddToPlaylist { id, songs: std::mem::take(songs) });
                    true
                }
                None => false,
            }
        }
        Ask::Create(songs) => {
            if !songs.is_empty() {
                note(ui, &format!("{} langsung masuk ke playlist ini.", described(songs)));
            }
            match name_field(ui, name, focus, "Buat") {
                Naming::Going => false,
                Naming::Cancelled => true,
                Naming::Done(name) => {
                    actions.push(Action::CreatePlaylist { name, songs: std::mem::take(songs) });
                    true
                }
            }
        }
        Ask::Rename(id) => match name_field(ui, name, focus, "Simpan") {
            Naming::Going => false,
            Naming::Cancelled => true,
            Naming::Done(name) => {
                actions.push(Action::RenamePlaylist { id: *id, name });
                true
            }
        },
        Ask::Delete(id) => {
            let Some(playlist) = playlists.get(*id) else { return true };
            let text = format!("Hapus {}? Susunan lagunya ikut hilang dan tidak bisa dikembalikan.", playlist.name);
            note(ui, &text);
            ui.add_space(20.0);
            let answer = buttons(ui, "Hapus", PillLook::Danger, true);
            if answer == Some(true) {
                actions.push(Action::DeletePlaylist(*id));
            }
            answer.is_some()
        }
    }
}

/// Judul lagu kalau hanya satu, atau jumlahnya.
fn described(songs: &[Song]) -> String {
    match songs {
        [song] => song.title.clone(),
        songs => format!("{} lagu", songs.len()),
    }
}

fn note(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.add(Label::new(RichText::new(text).font(theme::regular(14.0)).color(theme::muted())).wrap());
}

/// Yang dipilih di daftar playlist.
enum Chosen {
    New,
    Existing(PlaylistId),
}

/// Daftar playlist yang bisa dipilih untuk `songs`, dengan playlist baru di
/// atasnya.
fn choose(ui: &mut Ui, songs: &[Song], images: &mut Images, playlists: &Playlists) -> Option<Chosen> {
    ui.add_space(14.0);
    let mut chosen = None;
    let most = (ui.ctx().content_rect().height() - 260.0).clamp(160.0, 380.0);
    ScrollArea::vertical().id_salt("pilih-playlist").max_height(most).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if choice(ui, images, None, NEW, "", true) {
            chosen = Some(Chosen::New);
        }
        for playlist in &playlists.list {
            let new = !playlist.contains_all(songs);
            let detail = if new { playlist.summary() } else { "Sudah ada di sini".to_owned() };
            if choice(ui, images, Some(playlist), &playlist.name, &detail, new) {
                chosen = Some(Chosen::Existing(playlist.id));
            }
        }
    });
    chosen
}

/// Satu baris pilihan: gambar playlist atau tanda tambah, nama, dan
/// keterangannya. Mengembalikan benar kalau diklik.
fn choice(
    ui: &mut Ui,
    images: &mut Images,
    playlist: Option<&Playlist>,
    name: &str,
    detail: &str,
    enabled: bool,
) -> bool {
    const HEIGHT: f32 = 58.0;
    const PICTURE: f32 = 42.0;
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), sense);
    let label = if detail.is_empty() { name.to_owned() } else { format!("{name}, {detail}") };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, &label));
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let lit = enabled && (response.hovered() || response.has_focus());
    if lit {
        ui.painter().rect_filled(rect, 12, theme::veil(14));
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 12, Stroke::new(1.5, theme::accent_text()), StrokeKind::Inside);
    }
    let picture = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - PICTURE / 2.0), Vec2::splat(PICTURE));
    match playlist {
        Some(playlist) => widgets::mosaic(ui, images, picture, &playlist.covers()),
        None => {
            ui.painter().rect_filled(picture, widgets::cover_radius(PICTURE), theme::accent().gamma_multiply(0.2));
            let icon = Rect::from_center_size(picture.center(), Vec2::splat(18.0));
            widgets::paint_icon(ui.painter(), icon, Icon::Plus, theme::accent_text());
        }
    }
    let texts = Rect::from_min_max(pos2(picture.right() + 14.0, rect.top()), pos2(rect.right() - 10.0, rect.bottom()));
    let ink = if enabled { theme::text() } else { theme::muted() };
    let title = RichText::new(name).font(theme::semibold(14.5)).color(ink);
    if detail.is_empty() {
        parts::text_in(ui, texts, Align::Min, title);
    } else {
        let mut lines =
            parts::column(ui, Rect::from_center_size(texts.center(), vec2(texts.width(), 38.0)), Align::Min);
        lines.spacing_mut().item_spacing.y = 1.0;
        lines.add(parts::plain_label(title));
        lines.add(parts::plain_label(RichText::new(detail).font(theme::regular(12.5)).color(theme::muted())));
    }
    enabled && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Keadaan pengisian nama.
enum Naming {
    Going,
    Cancelled,
    Done(String),
}

/// Kolom nama dan tombolnya. `focus` benar kalau kolomnya minta fokus.
fn name_field(ui: &mut Ui, name: &mut String, focus: &mut bool, confirm: &str) -> Naming {
    ui.add_space(16.0);
    let id = Id::unique("nama-playlist");
    let focused = ui.memory(|memory| memory.has_focus(id));
    let fill = if focused { theme::surface_high() } else { theme::surface() };
    let frame = Frame::new().fill(fill).corner_radius(12).inner_margin(Margin::symmetric(14, 11));
    let output = TextEdit::singleline(name)
        .id(id)
        .char_limit(NAME_LENGTH)
        .hint_text(RichText::new("Nama playlist").color(theme::faint()))
        .font(theme::regular(15.0))
        .desired_width(WIDTH)
        .frame(frame)
        .show(ui);
    let field = output.response.response;
    ui.ctx().accesskit_node_builder(id, |node| node.set_label("Nama playlist"));
    if std::mem::take(focus) {
        field.request_focus();
        // Nama lama terpilih semua, jadi bisa langsung diketik ulang.
        let mut edit = output.state;
        let all = CCursorRange::two(CCursor::new(0), CCursor::new(name.chars().count()));
        edit.cursor.set_char_range(Some(all));
        edit.store(ui.ctx(), id);
    }
    if focused {
        let stroke = Stroke::new(1.5, theme::accent_text().gamma_multiply(0.8));
        ui.painter().rect_stroke(field.rect, 12, stroke, StrokeKind::Inside);
    }
    let name = clean_name(name);
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    // Enter tanpa nama tidak menutup dialognya.
    *focus = entered && name.is_none();
    ui.add_space(20.0);
    match (buttons(ui, confirm, PillLook::Primary, name.is_some()), name) {
        (Some(false), _) => Naming::Cancelled,
        (Some(true), Some(name)) => Naming::Done(name),
        (None, Some(name)) if entered => Naming::Done(name),
        _ => Naming::Going,
    }
}

/// Tombol Batal dan tombol `confirm` di kanan bawah dialog. Benar kalau
/// `confirm` diklik, salah kalau dibatalkan.
fn buttons(ui: &mut Ui, confirm: &str, look: PillLook, enabled: bool) -> Option<bool> {
    ui.allocate_ui_with_layout(vec2(WIDTH, 42.0), Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let confirmed =
            ui.add_enabled_ui(enabled, |ui| widgets::pill_button(ui, None, confirm, confirm, look).clicked()).inner;
        let cancelled = widgets::pill_button(ui, None, "Batal", "Batal", PillLook::Quiet).clicked();
        if confirmed { Some(true) } else { cancelled.then_some(false) }
    })
    .inner
}

/// Menu sebuah playlist: ganti nama dan hapus.
pub fn menu(ui: &mut Ui, actions: &mut Vec<Action>, id: PlaylistId) {
    ui.set_width(parts::MENU_WIDTH);
    ui.spacing_mut().item_spacing.y = 0.0;
    if parts::menu_item(ui, Icon::Pen, "Ganti nama").clicked() {
        actions.push(Action::AskPlaylist(Ask::Rename(id)));
    }
    if parts::menu_item(ui, Icon::Trash, "Hapus playlist").clicked() {
        actions.push(Action::AskPlaylist(Ask::Delete(id)));
    }
}

/// Baris lagu yang sedang ditekan atau digeser ke urutan lain.
#[derive(Debug, Clone, Copy)]
pub struct Moving {
    playlist: PlaylistId,
    from: usize,
    /// Penunjuknya sudah bergerak, jadi ini bukan klik.
    lifted: bool,
}

/// Halaman sebuah playlist buatan sendiri.
pub fn show(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, id: PlaylistId) {
    let Some(playlist) = cx.playlists.get(id) else {
        return parts::notice(ui, "Playlist ini sudah dihapus.", None, false);
    };
    let salt = id.to_string();
    pages::scrolled(ui, ("playlist-sendiri", &salt), |ui| {
        let covers = playlist.covers();
        let heading = pages::Heading {
            kind: "Playlist",
            title: &playlist.name,
            details: &playlist.summary(),
            url: covers.first().copied(),
        };
        pages::heading(
            ui,
            cx,
            &heading,
            |ui, cx, rect| widgets::mosaic(ui, cx.images, rect, &covers),
            |ui, cx| header_buttons(ui, cx, playlist),
        );
        ui.add_space(pages::SHELF_GAP);
        if playlist.songs.is_empty() {
            let text = "Cari lagu yang Anda suka, lalu pilih \"Tambah ke playlist\" di menu tiga titiknya.";
            parts::section_note(ui, text, false);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add_space(parts::INSET);
                if widgets::pill_button(ui, Some(Icon::Search), "Cari lagu", "Cari lagu", PillLook::Quiet).clicked() {
                    cx.actions.push(Action::Go(Route::Search));
                }
            });
            return;
        }
        if playlist.songs.len() > 1 {
            parts::section_note(ui, "Geser lagu ke atas atau ke bawah untuk mengubah urutannya.", false);
            ui.add_space(6.0);
        }
        songs(ui, state, cx, playlist);
    });
}

/// Putar, Acak, dan menu playlist di kepala halamannya.
fn header_buttons(ui: &mut Ui, cx: &mut Cx<'_>, playlist: &Playlist) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if !playlist.songs.is_empty() {
            let name = format!("Putar {}", playlist.name);
            if widgets::pill_button(ui, Some(Icon::Play), "Putar", &name, PillLook::Primary).clicked() {
                cx.actions.push(Action::Play { songs: playlist.songs.clone(), index: 0 });
            }
            let name = format!("Acak {}", playlist.name);
            if widgets::pill_button(ui, Some(Icon::Shuffle), "Acak", &name, PillLook::Outline).clicked() {
                cx.actions.push(Action::PlayShuffled(playlist.songs.clone()));
            }
        }
        let (area, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
        let id = Id::unique("menu-playlist");
        let look = ButtonLook::Soft;
        let button = widgets::icon_button(ui, area, id, Icon::More, "Ganti nama atau hapus playlist", look, true);
        // Menunya melayang di atas halaman, jadi memakai warna tema.
        let _inks = theme::floating();
        Popup::menu(&button)
            .frame(parts::menu_frame())
            .align(RectAlign::BOTTOM_START)
            .close_behavior(PopupCloseBehavior::CloseOnClick)
            .show(|ui| menu(ui, cx.actions, playlist.id));
    });
}

/// Celah tempat baris yang digeser akan masuk, dihitung dari 0 di atas baris
/// pertama, kalau penunjuknya `below` titik di bawah atas daftar.
fn gap_at(below: f32, count: usize) -> usize {
    ((below / ROW_PITCH).round().max(0.0) as usize).min(count)
}

/// Urutan baru baris `from` kalau dimasukkan ke celah `gap`.
fn landing(from: usize, gap: usize) -> usize {
    if gap > from { gap - 1 } else { gap }
}

/// Lagu-lagu playlist. Barisnya bisa digeser ke urutan lain.
fn songs(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, playlist: &Playlist) {
    let songs = &playlist.songs;
    let top = ui.cursor().top();
    let base = Id::unique(("geser-lagu", playlist.id));
    let (pointer, touched, dragging, released, down, cancelled) = ui.input(|input| {
        (
            input.pointer.latest_pos(),
            input.any_touches(),
            input.pointer.is_decidedly_dragging(),
            input.pointer.primary_released(),
            input.pointer.primary_down(),
            input.key_pressed(Key::Escape),
        )
    });
    let mut moving = state.moving.take().filter(|moving| moving.playlist == playlist.id && !cancelled);
    if let Some(moving) = &mut moving {
        moving.lifted |= dragging;
    }
    let lifted = moving.filter(|moving| moving.lifted).map(|moving| moving.from);

    parts::rows(ui, songs.len(), |ui, index| {
        let song = &songs[index];
        let row = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), parts::ROW_HEIGHT));
        // Bidang geser di bawah barisnya, jadi kliknya tetap sampai ke baris.
        // Dengan sentuhan, menggeser berarti menggulung halaman.
        if songs.len() > 1 && !touched {
            let grip = ui.interact(row, base.with(index), Sense::drag());
            if grip.drag_started_by(PointerButton::Primary) {
                moving = Some(Moving { playlist: playlist.id, from: index, lifted: false });
            }
        }
        if lifted == Some(index) {
            ui.set_opacity(0.35);
        }
        let current = cx.playing().is_some_and(|playing| playing.video_id == song.video_id);
        let place = Place::Own(playlist.id, index);
        let response = parts::song_row(ui, cx, index, song, Lead::Cover, current, place);
        if lifted.is_none() && songs.len() > 1 && !touched && response.contains_pointer() {
            grip_dots(ui, response.rect, current);
        }
        if response.clicked() {
            cx.actions.push(Action::Play { songs: songs.clone(), index });
        }
    });

    if let (Some(from), Some(at)) = (lifted, pointer) {
        let gap = gap_at(at.y - top, songs.len());
        let to = landing(from, gap);
        if released {
            if to != from {
                cx.actions.push(Action::MoveInPlaylist { id: playlist.id, from, to });
            }
        } else {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            follow_pointer(ui, at);
            if to != from {
                let y = top + gap as f32 * ROW_PITCH - 1.0;
                let line = ui.max_rect().x_range().shrink(parts::INSET);
                ui.painter().hline(line, y, Stroke::new(3.0, theme::accent()));
            }
            carried(ui, at, &songs[from].title);
        }
    }
    state.moving = moving.filter(|_| down && !released);
}

/// Dua lajur titik di tepi kiri baris yang ditunjuk: baris ini bisa digeser.
fn grip_dots(ui: &Ui, row: Rect, current: bool) {
    let ink = if current { theme::on_accent() } else { theme::strong() }.gamma_multiply(0.55);
    for (column, line) in (0..2).flat_map(|column| (0..3).map(move |line| (column, line))) {
        let offset = vec2(5.0 + column as f32 * 4.0, (line as f32 - 1.0) * 4.5);
        ui.painter().circle_filled(row.left_center() + offset, 1.1, ink);
    }
}

/// Judul lagu yang sedang digeser, di dekat penunjuk.
fn carried(ui: &Ui, at: egui::Pos2, title: &str) {
    egui::Area::new(Id::unique("lagu-digeser"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(at + vec2(14.0, 12.0))
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(theme::surface_high())
                .stroke(Stroke::new(1.0, theme::line()))
                .corner_radius(12)
                .inner_margin(Margin::symmetric(14, 9))
                .shadow(Shadow { offset: [0, 6], blur: 18, spread: 0, color: theme::shadow(110) })
                .show(ui, |ui| {
                    ui.set_max_width(260.0);
                    let text = RichText::new(title).font(theme::semibold(13.5)).color(theme::strong());
                    ui.add(parts::plain_label(text));
                });
        });
}

/// Menggulung halaman selama baris yang digeser berada di dekat tepi atas atau
/// bawah.
fn follow_pointer(ui: &Ui, at: egui::Pos2) {
    const EDGE: f32 = 64.0;
    /// Kecepatan di tepi halaman, dalam titik per detik.
    const SPEED: f32 = 900.0;
    let view = ui.clip_rect();
    let above = (view.top() + EDGE - at.y).max(0.0);
    let below = (at.y - (view.bottom() - EDGE)).max(0.0);
    let pull = ((above - below) / EDGE).clamp(-1.0, 1.0);
    if pull != 0.0 {
        let step = pull * SPEED * ui.input(|input| input.stable_dt.min(0.05));
        ui.scroll_with_delta_animation(vec2(0.0, step), egui::style::ScrollAnimation::none());
        ui.ctx().request_repaint();
    }
}

/// Keterangan setelah lagu dimasukkan ke playlist `name`: `added` dari `total`
/// lagu yang benar-benar masuk.
pub fn added_text(name: &str, added: usize, total: usize) -> String {
    match (added, total) {
        (0, 1) => format!("Lagu ini sudah ada di {name}."),
        (0, _) => format!("Semua lagunya sudah ada di {name}."),
        (_, 1) => format!("Lagu ditambahkan ke {name}."),
        (added, total) if added == total => format!("{total} lagu ditambahkan ke {name}."),
        (added, total) => format!("{added} lagu ditambahkan ke {name}, {} sudah ada.", total - added),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_rows_land_where_the_line_is() {
        // Penunjuk di tengah baris kelima dari sepuluh: celah di atas atau di
        // bawah baris itu, dan barisnya sendiri tidak berpindah.
        assert_eq!(landing(4, gap_at(4.2 * ROW_PITCH, 10)), 4);
        assert_eq!(landing(4, gap_at(4.8 * ROW_PITCH, 10)), 4);
        // Di bawah baris ketujuh dan di atas baris kedua.
        assert_eq!(landing(4, gap_at(6.9 * ROW_PITCH, 10)), 6);
        assert_eq!(landing(4, gap_at(1.1 * ROW_PITCH, 10)), 1);
        // Jauh di luar daftar: paling atas atau paling bawah.
        assert_eq!(landing(4, gap_at(-300.0, 10)), 0);
        assert_eq!(landing(4, gap_at(5000.0, 10)), 9);
    }

    #[test]
    fn notices_say_what_went_in() {
        assert_eq!(added_text("Pagi", 1, 1), "Lagu ditambahkan ke Pagi.");
        assert_eq!(added_text("Pagi", 0, 1), "Lagu ini sudah ada di Pagi.");
        assert_eq!(added_text("Pagi", 12, 12), "12 lagu ditambahkan ke Pagi.");
        assert_eq!(added_text("Pagi", 5, 12), "5 lagu ditambahkan ke Pagi, 7 sudah ada.");
        assert_eq!(added_text("Pagi", 0, 12), "Semua lagunya sudah ada di Pagi.");
    }
}
