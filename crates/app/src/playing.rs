//! Halaman Sedang diputar: sampul besar, lirik, antrean, dan yang terkait
//! dengan lagunya.
//!
//! Di bawah tiap baris lirik bisa tampil bacaan Latin dan terjemahannya.
//! Keduanya diminta saat pertama kali perlu ditampilkan. Kalau gagal,
//! liriknya tetap tampil seperti biasa.

use std::time::Duration;

use bftx_musik_core::lyrics::{Found, Line, Lyrics};
use bftx_musik_core::model::{Shelf, Song, Target};
use bftx_musik_core::player::{Snapshot, Status};
use bftx_musik_core::translate::{self, Translation};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CursorIcon, FontId, Id, Label, Layout, Rect, RichText, Role, ScrollArea, Sense, Ui, UiBuilder,
    Vec2, WidgetInfo, pos2, vec2,
};

use crate::paint::{self, Side};
use crate::parts::{self, CardRef, Cx, Fit, Place, Row};
use crate::roll::{INSET, Lane, Roll};
use crate::view::{Action, Content, Load, Route, Setting, ViewState};
use crate::widgets::{self, ButtonLook, ChipState, ChoiceLook, CoverShape, Icon, PillLook};
use crate::{gerak, reorder, stage, theme};

const NOTHING_PLAYING: &str = "Belum ada lagu yang diputar. Pilih lagu dari Beranda atau dari hasil pencarian.";
const TRANSLATE_OFFLINE: &str =
    "Tidak bisa terhubung ke Google Terjemahan. Periksa sambungan internet, lalu coba lagi.";
pub(crate) const SEARCHING: &str = "Mencari lirik";
pub(crate) const NO_LYRICS: &str = "LRCLIB dan YouTube Music belum punya lirik lagu ini.";
pub(crate) const INSTRUMENTAL: &str = "Lagu ini instrumental, tanpa lirik.";
pub(crate) const UNTIMED: &str = "Lirik ini tanpa waktu, jadi tidak mengikuti lagu.";
const FINDING_RELATED: &str = "Mencari lagu terkait";
const NO_RELATED: &str = "YouTube Music belum punya lagu terkait untuk lagu ini.";
const RELATED_FAILED: &str = "Lagu terkait tidak bisa dimuat.";

/// Yang tampil di samping sampul besar, seurut tabnya.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Beside {
    #[default]
    Lyrics,
    Queue,
    Related,
}

impl Beside {
    const ALL: [Beside; 3] = [Beside::Lyrics, Beside::Queue, Beside::Related];

    fn label(self) -> &'static str {
        match self {
            Beside::Lyrics => "Lirik",
            Beside::Queue => "Antrean",
            Beside::Related => "Terkait",
        }
    }
}

/// Lagu yang sedang diputar: sampul besar di atas latar warna sampulnya, dan
/// di sampingnya liriknya, antreannya, atau yang terkait dengannya.
pub fn show(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    let Some(song) = cx.playing().cloned() else {
        return parts::notice(ui, NOTHING_PLAYING, None, false);
    };
    let area = ui.max_rect();
    let url = content.cover;
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::accent());

    // Latar: sampul kabur memenuhi lembar isi, atau warna tema saja.
    let blurred = content.settings.blurred_backdrop;
    let _inks = blurred.then(theme::over_picture);
    if blurred {
        let painter = ui.painter();
        painter.rect_filled(area, 18, theme::mix(theme::panel(), color, 0.4));
        if let Some(blurred) = url.and_then(|url| cx.images.blurred(url)) {
            let tint = Color32::WHITE.gamma_multiply(0.6 * blurred.opacity);
            paint::texture(painter, area, 18, blurred.id, paint::WHOLE, tint);
        }
        painter.rect_filled(area, 18, Color32::from_black_alpha(70));
        paint::fade(painter, area, 18, theme::bg().gamma_multiply(0.7), Side::Bottom);
    }

    let inner = area.shrink2(vec2(36.0, 30.0));
    let wide = inner.width() >= 680.0;
    let side = if wide {
        (inner.height() - 150.0).min(inner.width() * 0.42).clamp(170.0, 420.0)
    } else {
        (inner.width() * 0.32).clamp(120.0, 180.0)
    };
    let cover = Rect::from_min_size(inner.min + vec2(0.0, 4.0), Vec2::splat(side));
    paint::glow(ui.painter(), cover, widgets::radius_of(cover, CoverShape::Square), color.gamma_multiply(0.55), 60);
    widgets::cover(ui, cx.images, cover, url, CoverShape::Square);

    let texts = if wide {
        Rect::from_min_max(pos2(cover.left(), cover.bottom() + 22.0), pos2(cover.right(), inner.bottom()))
    } else {
        Rect::from_min_max(pos2(cover.right() + 24.0, cover.top()), pos2(inner.right(), cover.bottom()))
    };
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 6.0;
    lines.add(parts::clamped_label(&song.title, theme::bold(28.0), theme::strong(), 2));
    // Nama penyanyi dan album membuka halamannya.
    parts::artist_links(&mut lines, cx.actions, &song, theme::semibold(16.0), theme::strong().gamma_multiply(0.82));
    if let Some(album) = &song.album {
        let (font, color) = (theme::regular(14.0), theme::strong().gamma_multiply(0.6));
        match &album.browse_id {
            Some(id) => {
                let link = parts::link_label(&mut lines, &album.name, font, color);
                link.widget_info(|| WidgetInfo::labeled(Role::Link, true, format!("Buka album {}", album.name)));
                if link.clicked() {
                    cx.actions.push(Action::Go(Route::Page(Target::Album(id.clone()))));
                }
            }
            None => {
                lines.add(parts::clamped_label(&album.name, font, color, 1));
            }
        }
    }

    // Isi tabnya di panel tembus pandang.
    let panel = if wide {
        Rect::from_min_max(pos2(cover.right() + 36.0, inner.top()), inner.max)
    } else {
        Rect::from_min_max(pos2(inner.left(), cover.bottom() + 24.0), inner.max)
    };
    if panel.width() < 200.0 || panel.height() < 120.0 {
        return;
    }
    let fill = if blurred { Color32::from_black_alpha(80) } else { theme::veil(10) };
    ui.painter().rect_filled(panel, 20, fill);
    let inside = panel.shrink2(vec2(14.0, 12.0));
    let row = Rect::from_min_size(inside.min, vec2(inside.width(), 38.0));
    // Pilihannya di tengah panel, sama jauhnya dari kedua tepinya.
    let tabs = Rect::from_center_size(row.center(), vec2((row.width() - 80.0).min(330.0), 36.0));
    let selected = state.beside as usize;
    let id = Id::unique("samping-sampul");
    if let Some(index) = widgets::choices(ui, tabs, id, ChoiceLook::Tabs, &Beside::ALL.map(Beside::label), selected) {
        state.beside = Beside::ALL[index];
        state.beside_from_right = index > selected;
        state.beside_since = ui.input(|input| input.time);
    }
    if state.beside == Beside::Lyrics {
        let enlarge = Rect::from_center_size(pos2(row.right() - 16.0, row.center().y), Vec2::splat(32.0));
        let (id, look) = (Id::unique("besarkan-lirik"), ButtonLook::Switch(false));
        if widgets::icon_button(ui, enlarge, id, Icon::Fill, "Besarkan lirik", look, true).clicked() {
            stage::toggle(state, ui);
        }
    }

    // Isi tab yang baru dipilih memudar masuk dari sisi tabnya.
    let shown = gerak::progress(ui.ctx(), state.beside_since, gerak::PAGE);
    let body = inside.with_min_y(row.bottom() + 10.0);
    let side = if state.beside_from_right { 28.0 } else { -28.0 };
    let moved = body.translate(vec2((1.0 - shown) * side, 0.0));
    let builder = UiBuilder::new().max_rect(moved).layout(Layout::top_down(Align::Min));
    let mut body_ui = ui.new_child(builder.ui_stack_info(theme::on_fill(fill)));
    if blurred {
        // Di atas gambar tidak ada satu warna latar untuk tepi yang memudar.
        body_ui.spacing_mut().scroll.fade.strength = 0.0;
    }
    body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
    body_ui.set_opacity(shown);
    if state.beside != Beside::Lyrics {
        state.roll = Roll::default();
    }
    match state.beside {
        Beside::Lyrics => lyrics_view(&mut body_ui, state, cx, &song, content),
        Beside::Queue => queue_view(&mut body_ui, state, cx, &song, content.queue),
        Beside::Related => related_view(&mut body_ui, cx, &song, content.related),
    }
}

/// Yang terkait dengan `song`: lagu-lagunya sebagai daftar, dan penyanyi,
/// album, dan playlistnya sebagai deretan kartu. Diminta saat pertama kali
/// ditampilkan.
fn related_view(ui: &mut Ui, cx: &mut Cx<'_>, song: &Song, related: Option<&Load<Vec<Shelf>>>) {
    let shelves = match related {
        None => {
            cx.actions.push(Action::NeedRelated(song.clone()));
            return parts::notice(ui, FINDING_RELATED, None, true);
        }
        Some(Load::Loading) => return parts::notice(ui, FINDING_RELATED, None, true),
        Some(Load::Failed { offline, detail }) => {
            let text = if *offline { parts::OFFLINE } else { RELATED_FAILED };
            return try_again(ui, cx, text, detail, Action::RetryRelated);
        }
        Some(Load::Ready(shelves)) if shelves.is_empty() => return parts::notice(ui, NO_RELATED, None, false),
        Some(Load::Ready(shelves)) => shelves,
    };
    let scroll = ScrollArea::vertical().id_salt(("terkait", song.video_id.as_str())).auto_shrink([false, false]);
    scroll.show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (index, shelf) in shelves.iter().enumerate() {
            if index > 0 {
                ui.add_space(16.0);
            }
            let Some(songs) = shelf.songs() else {
                parts::shelf(
                    ui,
                    cx,
                    ("terkait", index),
                    &shelf.title,
                    shelf.cards.iter().map(CardRef::from),
                    Fit::Panel,
                );
                continue;
            };
            parts::panel_title(ui, &shelf.title);
            let lengths = songs.iter().any(|song| song.duration_secs.is_some());
            // Nama baris tiap bagiannya berbeda.
            ui.push_id(index, |ui| {
                parts::rows(ui, songs.len(), |ui, row| {
                    let is_current = cx.playing().is_some_and(|now| now.video_id == songs[row].video_id);
                    let place = Row { lengths, ..Row::covered(row, is_current) };
                    if parts::song_row(ui, cx, songs[row], place).clicked() {
                        let songs = songs.iter().map(|&song| song.clone()).collect();
                        cx.actions.push(Action::Play { songs, index: row });
                    }
                });
            });
        }
        ui.add_space(12.0);
    });
}

/// Isi tab yang gagal dimuat, dengan tombol untuk memintanya lagi.
fn try_again(ui: &mut Ui, cx: &mut Cx<'_>, text: &str, detail: &str, retry: Action) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.3).max(16.0));
        ui.add(Label::new(RichText::new(text).font(theme::regular(15.0)).color(theme::muted())).wrap());
        ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::faint()));
        ui.add_space(12.0);
        if widgets::pill_button(ui, None, "Coba lagi", "Coba lagi", PillLook::Quiet).clicked() {
            cx.actions.push(retry);
        }
    });
}

/// Antrean pemutar dalam urutan putar. Barisnya bisa digeser ke urutan lain.
fn queue_view(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, song: &Song, queue: &[Song]) {
    // Baris yang ditandai: urutan dari pemutar, selama lagunya memang cocok
    // dengan antrean yang kita pegang.
    let current =
        Some(cx.player.index).filter(|&index| queue.get(index).is_some_and(|queued| queued.video_id == song.video_id));
    ScrollArea::vertical().id_salt("antrean").auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        // Lagu sesudah lagu yang diputar bisa dihapus sekaligus.
        let upcoming = current.map_or(0, |current| queue.len().saturating_sub(current + 1));
        if upcoming > 0 {
            ui.horizontal(|ui| {
                ui.add_space(parts::INSET);
                let text = format!("{upcoming} lagu lagi");
                ui.add(parts::plain_label(RichText::new(text).font(theme::regular(13.0)).color(theme::muted())));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let clear = widgets::pill_button(
                        ui,
                        None,
                        "Hapus lagu berikutnya",
                        "Hapus lagu berikutnya dari antrean",
                        PillLook::Quiet,
                    );
                    if clear.clicked() {
                        cx.actions.push(Action::ClearUpcoming);
                    }
                });
            });
            ui.add_space(4.0);
        }
        // Klik sebuah lagu pindah ke lagu itu tanpa mengganti antrean.
        let moved = reorder::rows(ui, &mut state.moving, Id::unique("geser-antrean"), queue, |ui, index| {
            let is_current = current == Some(index);
            let place = Place::Queue(index);
            let response = parts::song_row(ui, cx, &queue[index], Row { place, ..Row::covered(index, is_current) });
            if response.clicked() {
                cx.actions.push(Action::JumpTo(index));
            }
            (response, is_current)
        });
        if let Some((from, to)) = moved {
            cx.actions.push(Action::MoveInQueue { from, to });
        }
    });
}

/// Lirik lagu yang diputar, kalau sudah ada dan punya kata-kata.
pub(crate) fn words<'a>(content: &Content<'a>) -> Option<&'a Found> {
    content.lyrics?.ready()?.as_ref().filter(|found| found.lyrics != Lyrics::Instrumental)
}

/// Lirik ini punya baris yang bisa diberi bacaan Latin.
fn has_foreign_script(lyrics: &Lyrics) -> bool {
    match lyrics {
        Lyrics::Synced(lines) => lines.iter().any(|line| translate::needs_latin(&line.text)),
        Lyrics::Plain(lines) => lines.iter().any(|line| translate::needs_latin(line)),
        Lyrics::Instrumental => false,
    }
}

/// Keadaan sakelar untuk isi `load` yang sedang diminta tampil atau tidak.
fn chip_state<T>(on: bool, load: Option<&Load<T>>) -> ChipState {
    match (on, load) {
        (false, _) => ChipState::Off,
        (true, None | Some(Load::Loading)) => ChipState::Busy,
        (true, Some(Load::Ready(_))) => ChipState::On,
        (true, Some(Load::Failed { .. })) => ChipState::Failed,
    }
}

/// Sakelar bacaan Latin dan terjemahan yang bisa dipakai untuk satu lirik.
pub(crate) struct Switches(Vec<(&'static str, ChipState, String, Setting)>);

impl Switches {
    const GAP: f32 = 8.0;

    pub fn of(content: &Content<'_>) -> Switches {
        let Some(found) = words(content) else { return Switches(Vec::new()) };
        let settings = content.settings;
        let mut switches = Vec::with_capacity(2);
        if has_foreign_script(&found.lyrics) {
            let hint =
                if settings.latin { "Sembunyikan bacaan Latin" } else { "Tampilkan cara baca dalam huruf Latin" };
            let state = chip_state(settings.latin, content.latin);
            switches.push(("Latin", state, hint.to_owned(), Setting::Latin(!settings.latin)));
        }
        let hint = if settings.translate {
            "Sembunyikan terjemahan".to_owned()
        } else {
            let language = translate::language_name(&settings.translate_to).unwrap_or("Indonesia");
            format!("Terjemahkan lirik ke bahasa {language}")
        };
        let state = chip_state(settings.translate, content.translation);
        switches.push(("Terjemahan", state, hint, Setting::Translate(!settings.translate)));
        Switches(switches)
    }

    fn width(&self, ui: &Ui) -> f32 {
        let widths: f32 = self.0.iter().map(|(label, ..)| widgets::chip_width(ui, label)).sum();
        widths + Switches::GAP * self.0.len().saturating_sub(1) as f32
    }

    /// Menggambar sakelarnya berjajar di `row`, di ujung kiri atau kanannya.
    pub fn show(self, ui: &mut Ui, cx: &mut Cx<'_>, row: Rect, side: Align) {
        let place = side.align_size_within_range(self.width(ui), row.x_range());
        let area = Rect::from_x_y_ranges(place, row.y_range());
        let mut line = ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::left_to_right(Align::Center)));
        line.spacing_mut().item_spacing.x = Switches::GAP;
        for (label, state, hint, setting) in self.0 {
            if widgets::chip(&mut line, label, state, &hint).clicked() {
                cx.actions.push(Action::Set(setting));
            }
        }
    }
}

/// Lirik lagu yang sedang diputar. Liriknya diminta saat pertama kali
/// ditampilkan.
fn lyrics_view(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, song: &Song, content: &Content<'_>) {
    let Some(lyrics) = content.lyrics else {
        cx.actions.push(Action::NeedLyrics { song: song.clone(), length: cx.player.duration });
        return parts::notice(ui, SEARCHING, None, true);
    };
    match lyrics {
        Load::Loading => parts::notice(ui, SEARCHING, None, true),
        Load::Failed { offline, detail } => {
            try_again(ui, cx, failure_text(*offline), detail, Action::RetryLyrics);
        }
        Load::Ready(None) => parts::notice(ui, NO_LYRICS, None, false),
        Load::Ready(Some(Found { lyrics: Lyrics::Instrumental, .. })) => parts::notice(ui, INSTRUMENTAL, None, false),
        Load::Ready(Some(found)) => {
            let extras = Extras::of(cx, song, found, content);
            // Barisnya mulai di garis yang sama dengan sakelar di bawahnya.
            let rest = tools(ui, state, cx, song, found, content).shrink2(vec2(INSET, 0.0));
            let mut above = ui.new_child(UiBuilder::new().max_rect(rest));
            match &found.lyrics {
                Lyrics::Plain(lines) => plain_lyrics(&mut above, cx, song, lines, &extras),
                Lyrics::Synced(lines) => synced_lyrics(&mut above, state, cx, song, found, lines, &extras),
                Lyrics::Instrumental => {}
            }
        }
    }
}

/// Alat di bawah lirik: sakelar bacaan Latin dan terjemahan di kiri, dan
/// penggeser waktunya di kanan. Kalau tidak muat sebaris, sakelarnya naik ke
/// baris di atasnya. Mengembalikan tempat yang tersisa untuk liriknya.
fn tools(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    song: &Song,
    found: &Found,
    content: &Content<'_>,
) -> Rect {
    const ROW: f32 = 30.0;
    let whole = ui.max_rect();
    // Panah penggesernya lurus dengan tombol untuk membesarkan lirik.
    let mut row =
        whole.with_min_y(whole.bottom() - ROW).with_min_x(whole.left() + INSET).with_max_x(whole.right() - 2.0);
    let switches = Switches::of(content);
    if let Lyrics::Synced(_) = found.lyrics {
        let shift = Clock::read(state, cx.player, song).shift;
        let shifter = small_shifter(ui, state, song, shift, row);
        if row.left() + switches.width(ui) + 16.0 > shifter {
            row = row.translate(vec2(0.0, -ROW - 6.0));
        }
    }
    switches.show(ui, cx, row, Align::Min);
    whole.with_max_y((row.top() - 8.0).max(whole.top()))
}

/// Kenapa liriknya tidak bisa dimuat.
pub(crate) fn failure_text(offline: bool) -> &'static str {
    if offline {
        "Tidak bisa terhubung ke LRCLIB. Periksa sambungan internet, lalu coba lagi."
    } else {
        "Lirik tidak bisa dimuat."
    }
}

/// Isi tambahan di bawah tiap baris lirik, dan ukuran tulisannya.
pub(crate) struct Extras<'a> {
    pub translation: Option<&'a Translation>,
    pub latin: Option<&'a [Option<String>]>,
    /// Ukuran huruf baris liriknya.
    pub points: f32,
    /// Keterangan di atas lirik: kenapa terjemahannya tidak ada. Isi keduanya
    /// benar kalau bisa dicoba lagi.
    pub note: Option<(String, bool)>,
}

impl<'a> Extras<'a> {
    /// Isi tambahan yang sedang dinyalakan. Yang belum ada diminta.
    pub fn of(cx: &mut Cx<'_>, song: &Song, found: &Found, content: &Content<'a>) -> Extras<'a> {
        let settings = content.settings;
        let mut extras = Extras { translation: None, latin: None, points: settings.lyrics_size.points(), note: None };
        let failure = |(offline, detail): (bool, &str)| {
            (if offline { TRANSLATE_OFFLINE.to_owned() } else { detail.to_owned() }, true)
        };
        if settings.latin && has_foreign_script(&found.lyrics) {
            match content.latin {
                None => cx.actions.push(Action::NeedLatin(song.clone())),
                Some(latin) => {
                    extras.latin = latin.ready().map(Vec::as_slice);
                    extras.note = latin.failure().map(failure);
                }
            }
        }
        if settings.translate {
            match content.translation {
                None => cx.actions.push(Action::NeedTranslation(song.clone())),
                Some(Load::Ready(translation)) if translation.is_empty() => {
                    let language = translate::language_name(&settings.translate_to).unwrap_or("Indonesia");
                    let text = format!("Lirik ini sudah berbahasa {language}.");
                    extras.note = extras.note.take().or(Some((text, false)));
                }
                Some(translation) => {
                    extras.translation = translation.ready();
                    extras.note = translation.failure().map(failure).or(extras.note.take());
                }
            }
        }
        extras
    }

    /// Teks baris ke-`index`: liriknya, lalu bacaan Latin dan terjemahannya
    /// dengan huruf yang lebih kecil.
    pub fn job(&self, index: usize, line: &str, font: FontId, ink: Color32) -> LayoutJob {
        let small = (font.size * 0.62).round().max(13.0);
        let mut job = LayoutJob::default();
        job.append(line, 0.0, TextFormat::simple(font, ink));
        let latin = self.latin.and_then(|lines| lines.get(index)?.as_deref());
        let translation = self.translation.and_then(|found| found.lines.get(index)?.as_deref());
        let below = [(latin, theme::regular(small), 0.72), (translation, theme::semibold(small), 0.84)];
        for (text, font, strength) in below {
            if let Some(text) = text {
                let line_height = Some(font.size * 1.5);
                let format = TextFormat {
                    font_id: font,
                    color: ink.gamma_multiply(strength),
                    line_height,
                    ..Default::default()
                };
                job.append("\n", 0.0, format.clone());
                job.append(text, 0.0, format);
            }
        }
        job
    }

    /// Keterangan di atas lirik, dengan tombol coba lagi kalau perlu.
    fn show_note(&self, ui: &mut Ui, cx: &mut Cx<'_>) {
        let Some((text, retry)) = &self.note else { return };
        let text = RichText::new(text).font(theme::regular(13.0)).color(theme::strong().gamma_multiply(0.66));
        ui.add(Label::new(text).wrap());
        if *retry && widgets::pill_button(ui, None, "Coba lagi", "Coba terjemahkan lagi", PillLook::Quiet).clicked() {
            cx.actions.push(Action::RetryTranslation);
        }
        ui.add_space(6.0);
    }
}

/// Lirik tanpa waktu, baris demi baris.
fn plain_lyrics(ui: &mut Ui, cx: &mut Cx<'_>, song: &Song, lines: &[String], extras: &Extras<'_>) {
    ScrollArea::vertical().id_salt(("lirik", song.video_id.as_str())).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(UNTIMED).font(theme::regular(13.0)).color(theme::strong().gamma_multiply(0.55)));
        ui.add_space(10.0);
        extras.show_note(ui, cx);
        let ink = theme::strong().gamma_multiply(0.85);
        for (index, line) in lines.iter().enumerate() {
            if line.is_empty() {
                ui.add_space(12.0);
                continue;
            }
            let job = extras.job(index, line, theme::semibold(extras.points - 4.0), ink);
            ui.add(Label::new(job).wrap().selectable(false));
        }
        ui.add_space(24.0);
    });
}

/// Langkah tombol geser lirik, dalam sepersepuluh detik.
const SHIFT_STEP: i32 = 5;
const EARLIER: &str = "Tampilkan lirik setengah detik lebih cepat";
const LATER: &str = "Tampilkan lirik setengah detik lebih lambat";
const UNSHIFTED: &str = "Kembalikan waktu lirik";

/// Posisi lagu menurut liriknya: posisi dari pemutar, dengan geseran waktu
/// pilihan pengguna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Clock {
    /// Geseran dalam sepersepuluh detik: positif berarti baris tampil lebih
    /// cepat.
    pub shift: i32,
    pub position: Duration,
}

impl Clock {
    pub fn read(state: &ViewState, player: &Snapshot, song: &Song) -> Clock {
        let shift = match &state.lyrics_shift {
            Some((id, tenths)) if *id == song.video_id => *tenths,
            _ => 0,
        };
        let moved = Clock::length(shift);
        // Baris tampil lebih cepat: anggap lagunya sudah lebih jauh.
        let position = if shift >= 0 { player.position + moved } else { player.position.saturating_sub(moved) };
        Clock { shift, position }
    }

    fn length(shift: i32) -> Duration {
        Duration::from_millis(u64::from(shift.unsigned_abs()) * 100)
    }

    /// Posisi lagu saat baris berwaktu `at` tampil.
    pub fn song_time(self, at: Duration) -> Duration {
        let moved = Clock::length(self.shift);
        if self.shift >= 0 { at.saturating_sub(moved) } else { at + moved }
    }
}

/// Baris yang ditampilkan sendirian, dan posisi lagu menurut liriknya. Baris
/// berikutnya sudah tampil sesaat sebelum gilirannya, asal yang sekarang sudah
/// selesai dinyanyikan. Bingkai berikutnya diminta saat barisnya berganti.
pub fn sung(ui: &Ui, state: &ViewState, player: &Snapshot, song: &Song, lines: &[Line]) -> (Option<usize>, Duration) {
    const EARLY: Duration = Duration::from_millis(400);
    let position = Clock::read(state, player, song).position;
    let mut current = lines.iter().rposition(|line| line.at <= position);
    let next = lines.get(current.map_or(0, |index| index + 1));
    if let Some(next) = next {
        let busy = current.and_then(|index| lines[index].until).unwrap_or_default();
        let turn = next.at.saturating_sub(EARLY).max(busy).min(next.at);
        let wait = if position >= turn {
            current = Some(current.map_or(0, |index| index + 1));
            next.at.saturating_sub(position)
        } else {
            turn - position
        };
        if player.status == Status::Playing {
            ui.ctx().request_repaint_after(wait.max(Duration::from_millis(40)));
        }
    }
    (current, position)
}

/// Lirik ini dibuat untuk versi lagu yang lebih panjang: baris terakhirnya
/// sesudah lagu selesai.
pub(crate) fn made_for_longer(player: &Snapshot, lines: &[Line]) -> bool {
    player.duration.zip(lines.last()).is_some_and(|(length, last)| last.at > length + Duration::from_secs(2))
}

/// Lirik tersinkron, yang barisnya meluncur mengikuti lagu.
fn synced_lyrics(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    song: &Song,
    found: &Found,
    lines: &[Line],
    extras: &Extras<'_>,
) {
    if made_for_longer(cx.player, lines) {
        let note = "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas. Geser waktunya dengan tombol di bawah lirik.";
        let text = RichText::new(note).font(theme::regular(13.0)).color(theme::strong().gamma_multiply(0.6));
        ui.add(Label::new(text).wrap());
    }
    extras.show_note(ui, cx);
    let area = ui.available_rect_before_wrap();
    let lane = Lane {
        song,
        lyrics: &found.lyrics,
        extras,
        clock: Clock::read(state, cx.player, song),
        area,
        playing: cx.player.status == Status::Playing,
        pointing: ui.rect_contains_pointer(area.expand2(vec2(INSET, 0.0))),
    };
    let mut roll = std::mem::take(&mut state.roll);
    roll.show(ui, cx.actions, &lane);
    state.roll = roll;
}

/// Panjang geseran lirik untuk dibaca, misalnya "0,5".
fn seconds(tenths: i32) -> String {
    format!("{},{}", tenths.abs() / 10, tenths.abs() % 10)
}

/// Menggeser lirik lagu ini menjadi `tenths` sepersepuluh detik, paling jauh
/// sepuluh detik.
fn set_shift(state: &mut ViewState, song: &Song, tenths: i32) {
    state.lyrics_shift = Some((song.video_id.clone(), tenths.clamp(-100, 100)));
}

/// Tombol untuk menggeser waktu lirik, rata kanan di `rect`: dua siku yang
/// mengapit geseran yang sedang dipakai. Mengembalikan tepi kirinya.
pub(crate) fn small_shifter(ui: &mut Ui, state: &mut ViewState, song: &Song, shift: i32, rect: Rect) -> f32 {
    const BUTTON: f32 = 28.0;
    let text = match shift {
        0 => "Waktu lirik".to_owned(),
        shift if shift > 0 => format!("{} detik lebih cepat", seconds(shift)),
        shift => format!("{} detik lebih lambat", seconds(shift)),
    };
    let galley = ui.painter().layout_no_wrap(text, theme::semibold(12.5), Color32::PLACEHOLDER);
    let button =
        |right: f32| Rect::from_min_size(pos2(right - BUTTON, rect.center().y - BUTTON / 2.0), Vec2::splat(BUTTON));
    let id = |salt: &str| Id::unique(("geser-lirik", salt));
    let look = ButtonLook::Switch(false);
    let mut changed = None;
    let earlier = button(rect.right());
    if widgets::icon_button(ui, earlier, id("cepat"), Icon::Right, EARLIER, look, true).clicked() {
        changed = Some(shift + SHIFT_STEP);
    }
    // Mengeklik geserannya mengembalikannya.
    let label = Rect::from_min_max(
        pos2(earlier.left() - 6.0 - galley.size().x, rect.top()),
        pos2(earlier.left() - 6.0, rect.bottom()),
    );
    let sense = if shift == 0 { Sense::hover() } else { Sense::click() };
    let response = ui.interact(label, id("sekarang"), sense);
    let (role, name) = if shift == 0 { (Role::Label, "Waktu lirik") } else { (Role::Button, UNSHIFTED) };
    response.widget_info(|| WidgetInfo::labeled(role, true, name));
    let ink = theme::strong().gamma_multiply(if shift != 0 && response.hovered() { 1.0 } else { 0.6 });
    let at = pos2(label.left(), label.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, ink);
    if shift != 0 && response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(UNSHIFTED).clicked() {
        changed = Some(0);
    }
    let later = button(label.left() - 6.0);
    if widgets::icon_button(ui, later, id("lambat"), Icon::Left, LATER, look, true).clicked() {
        changed = Some(shift - SHIFT_STEP);
    }
    if let Some(tenths) = changed {
        set_shift(state, song, tenths);
    }
    later.left()
}
