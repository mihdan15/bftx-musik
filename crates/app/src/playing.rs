//! Halaman Sedang diputar: sampul besar, lirik, dan antrean.
//!
//! Di bawah tiap baris lirik bisa tampil bacaan Latin dan terjemahannya.
//! Keduanya diminta saat pertama kali perlu ditampilkan. Kalau gagal,
//! liriknya tetap tampil seperti biasa.

use std::time::Duration;

use bftx_musik_core::lyrics::{Found, Line, Lyrics, Source};
use bftx_musik_core::model::{Song, Target};
use bftx_musik_core::player::{Snapshot, Status};
use bftx_musik_core::translate::{self, Translation};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CursorIcon, FontId, Id, Label, Layout, Rect, Response, RichText, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::paint::{self, Side};
use crate::parts::{self, Cx, Lead, Place};
use crate::view::{Action, Content, Load, Route, Setting, ViewState};
use crate::widgets::{self, ButtonLook, ChipState, CoverShape, Icon, PillLook};
use crate::{gerak, stage, theme};

const NOTHING_PLAYING: &str = "Belum ada lagu yang diputar. Pilih lagu dari Beranda atau dari hasil pencarian.";
const TRANSLATE_OFFLINE: &str =
    "Tidak bisa terhubung ke Google Terjemahan. Periksa sambungan internet, lalu coba lagi.";
pub(crate) const SEARCHING: &str = "Mencari lirik";
pub(crate) const NO_LYRICS: &str = "LRCLIB dan YouTube Music belum punya lirik lagu ini.";
pub(crate) const INSTRUMENTAL: &str = "Lagu ini instrumental, tanpa lirik.";
pub(crate) const UNTIMED: &str = "Lirik ini tanpa waktu, jadi tidak mengikuti lagu.";

/// Yang tampil di samping sampul besar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Beside {
    #[default]
    Lyrics,
    Queue,
}

/// Lagu yang sedang diputar: sampul besar di atas latar warna sampulnya, dan
/// di sampingnya liriknya atau antreannya.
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

    // Lirik atau antrean di panel tembus pandang.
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
    let mut tabs = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
    tabs.spacing_mut().item_spacing.x = 8.0;
    for (beside, label) in [(Beside::Lyrics, "Lirik"), (Beside::Queue, "Antrean")] {
        if tab(&mut tabs, label, state.beside == beside).clicked() && state.beside != beside {
            state.beside = beside;
            state.beside_since = ui.input(|input| input.time);
        }
    }
    let used = tabs.min_rect().right();
    let mut top = row.bottom() + 10.0;
    if state.beside == Beside::Lyrics {
        let enlarge = Rect::from_center_size(pos2(row.right() - 16.0, row.center().y), Vec2::splat(32.0));
        let (id, look) = (Id::unique("besarkan-lirik"), ButtonLook::Switch(false));
        if widgets::icon_button(ui, enlarge, id, Icon::Fill, "Besarkan lirik", look, true).clicked() {
            stage::toggle(state, ui, cx.actions);
        }
        let row = row.with_max_x(enlarge.left() - 8.0);
        top = lyrics_switches(ui, cx, content, row, used, top);
    }

    // Isi tab yang baru dipilih memudar masuk sambil naik sedikit.
    let shown = gerak::progress(ui.ctx(), state.beside_since, gerak::PAGE);
    let body = Rect::from_min_max(pos2(inside.left(), top), inside.max);
    let lifted = body.translate(vec2(0.0, (1.0 - shown) * 10.0));
    let builder = UiBuilder::new().max_rect(lifted).layout(Layout::top_down(Align::Min));
    let mut body_ui = ui.new_child(builder.ui_stack_info(theme::on_fill(fill)));
    if blurred {
        // Di atas gambar tidak ada satu warna latar untuk tepi yang memudar.
        body_ui.spacing_mut().scroll.fade.strength = 0.0;
    }
    body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
    body_ui.set_opacity(shown);
    match state.beside {
        Beside::Lyrics => lyrics_view(&mut body_ui, state, cx, &song, content),
        Beside::Queue => queue_view(&mut body_ui, cx, &song, content.queue),
    }
}

/// Antrean pemutar dalam urutan putar.
fn queue_view(ui: &mut Ui, cx: &mut Cx<'_>, song: &Song, queue: &[Song]) {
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
        parts::rows(ui, queue.len(), |ui, index| {
            let is_current = current == Some(index);
            let place = Place::Queue(index);
            if parts::song_row(ui, cx, index, &queue[index], Lead::Cover, is_current, place).clicked() {
                cx.actions.push(Action::JumpTo(index));
            }
        });
    });
}

/// Satu pilihan di atas panel samping halaman Sedang diputar.
fn tab(ui: &mut Ui, label: &str, active: bool) -> Response {
    const HEIGHT: f32 = 34.0;
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(14.0), theme::strong());
    let width = galley.size().x + 32.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter();
    let fill = match (active, lit) {
        (true, _) => theme::veil(40),
        (false, true) => theme::veil(18),
        (false, false) => Color32::TRANSPARENT,
    };
    painter.rect_filled(rect, HEIGHT / 2.0, fill);
    if response.has_focus() {
        painter.rect_stroke(rect, HEIGHT / 2.0, Stroke::new(1.5, theme::strong()), StrokeKind::Inside);
    }
    let color = if active || lit { theme::strong() } else { theme::strong().gamma_multiply(0.6) };
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response.on_hover_cursor(CursorIcon::PointingHand)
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

/// Sakelar terjemahan dan bacaan Latin, di kanan baris tab atau di baris
/// sendiri kalau tidak muat. `used` tepi kanan tabnya, dan `top` tempat isi
/// panel kalau sakelarnya tidak ada. Mengembalikan tempat isi panel mulai.
pub(crate) fn lyrics_switches(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    row: Rect,
    used: f32,
    top: f32,
) -> f32 {
    const GAP: f32 = 8.0;
    let Some(found) = words(content) else { return top };
    let settings = content.settings;
    let language = translate::language_name(&settings.translate_to).unwrap_or("Indonesia");
    let translation = if settings.translate {
        "Sembunyikan terjemahan".to_owned()
    } else {
        format!("Terjemahkan lirik ke bahasa {language}")
    };
    let mut switches = Vec::with_capacity(2);
    if has_foreign_script(&found.lyrics) {
        let hint = if settings.latin { "Sembunyikan bacaan Latin" } else { "Tampilkan cara baca dalam huruf Latin" };
        let state = chip_state(settings.latin, content.latin);
        switches.push(("Latin", state, hint.to_owned(), Setting::Latin(!settings.latin)));
    }
    let state = chip_state(settings.translate, content.translation);
    switches.push(("Terjemahan", state, translation, Setting::Translate(!settings.translate)));

    let widths: f32 = switches.iter().map(|(label, ..)| widgets::chip_width(ui, label)).sum();
    let needed = widths + GAP * (switches.len() - 1) as f32;
    let beside = row.right() - used - 12.0 >= needed;
    let (area, layout, top) = if beside {
        switches.reverse();
        (row, Layout::right_to_left(Align::Center), top)
    } else {
        let below = Rect::from_min_size(pos2(row.left(), top - 2.0), vec2(row.width(), 30.0));
        (below, Layout::left_to_right(Align::Center), below.bottom() + 10.0)
    };
    let mut line = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
    line.spacing_mut().item_spacing.x = GAP;
    for (label, state, hint, setting) in switches {
        if widgets::chip(&mut line, label, state, &hint).clicked() {
            cx.actions.push(Action::Set(setting));
        }
    }
    top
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
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.3).max(16.0));
                let text = failure_text(*offline);
                ui.add(Label::new(RichText::new(text).font(theme::regular(15.0)).color(theme::muted())).wrap());
                ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::faint()));
                ui.add_space(12.0);
                if widgets::pill_button(ui, None, "Coba lagi", "Coba lagi", PillLook::Quiet).clicked() {
                    cx.actions.push(Action::RetryLyrics);
                }
            });
        }
        Load::Ready(None) => parts::notice(ui, NO_LYRICS, None, false),
        Load::Ready(Some(Found { lyrics: Lyrics::Instrumental, .. })) => parts::notice(ui, INSTRUMENTAL, None, false),
        Load::Ready(Some(found)) => {
            let extras = Extras::of(cx, song, found, content);
            match &found.lyrics {
                Lyrics::Plain(lines) => plain_lyrics(ui, cx, song, lines, &found.source, &extras),
                Lyrics::Synced(lines) => synced_lyrics(ui, state, cx, song, lines, &found.source, &extras),
                Lyrics::Instrumental => {}
            }
        }
    }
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

    /// Bahasa asli lirik yang diterjemahkan, untuk keterangan sumbernya.
    fn credit(&self) -> Option<String> {
        if self.translation.is_none() && self.latin.is_none() {
            return None;
        }
        let from = self.translation.and_then(|found| translate::language_name(&found.from));
        Some(match (from, self.translation.is_some()) {
            (Some(language), _) => format!("Diterjemahkan dari bahasa {language} oleh Google Terjemahan"),
            (None, true) => "Diterjemahkan oleh Google Terjemahan".to_owned(),
            (None, false) => "Bacaan Latin dari Google Terjemahan".to_owned(),
        })
    }
}

/// Lirik tanpa waktu, baris demi baris.
fn plain_lyrics(ui: &mut Ui, cx: &mut Cx<'_>, song: &Song, lines: &[String], source: &Source, extras: &Extras<'_>) {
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
        lyrics_source(ui, source, extras);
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

/// Letak lagu di lirik bertimer.
pub struct Timing {
    clock: Clock,
    /// Baris yang sedang dinyanyikan.
    pub current: Option<usize>,
}

/// Mencari baris yang sedang dinyanyikan, dan meminta bingkai berikutnya saat
/// baris sesudahnya mulai.
pub fn timing(ui: &Ui, state: &ViewState, player: &Snapshot, song: &Song, lines: &[Line]) -> Timing {
    let clock = Clock::read(state, player, song);
    let current = lines.iter().rposition(|line| line.at <= clock.position);
    if player.status == Status::Playing
        && let Some(next) = lines.get(current.map_or(0, |index| index + 1))
    {
        let wait = next.at.saturating_sub(clock.position).max(Duration::from_millis(40));
        ui.ctx().request_repaint_after(wait);
    }
    Timing { clock, current }
}

/// Lirik ini dibuat untuk versi lagu yang lebih panjang: baris terakhirnya
/// sesudah lagu selesai.
pub(crate) fn made_for_longer(player: &Snapshot, lines: &[Line]) -> bool {
    player.duration.zip(lines.last()).is_some_and(|(length, last)| last.at > length + Duration::from_secs(2))
}

/// Lirik tersinkron: baris yang sedang dinyanyikan terang, dan daftarnya
/// bergulir mengikutinya. Mengeklik sebuah baris melompat ke sana. Kalau
/// liriknya tidak pas dengan lagu, tombol di bawahnya menggeser semua baris
/// setengah detik lebih cepat atau lebih lambat.
fn synced_lyrics(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    song: &Song,
    lines: &[Line],
    source: &Source,
    extras: &Extras<'_>,
) {
    let Timing { clock, current } = timing(ui, state, cx.player, song, lines);
    let other_version = made_for_longer(cx.player, lines);

    ScrollArea::vertical().id_salt(("lirik", song.video_id.as_str())).auto_shrink([false, false]).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.add_space(8.0);
        if other_version {
            let note = "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas. Geser waktunya dengan tombol di bawah lirik.";
            let text = RichText::new(note).font(theme::regular(13.0)).color(theme::strong().gamma_multiply(0.6));
            ui.add(Label::new(text).wrap());
        }
        extras.show_note(ui, cx);
        for (index, line) in lines.iter().enumerate() {
            if line.text.is_empty() {
                ui.add_space(14.0);
                continue;
            }
            let color = match current {
                Some(now) if now == index => theme::strong(),
                Some(now) if index < now => theme::strong().gamma_multiply(0.5),
                _ => theme::strong().gamma_multiply(0.32),
            };
            let job = extras.job(index, &line.text, theme::bold(extras.points), color);
            let response = ui.add(Label::new(job).wrap().selectable(false).sense(Sense::click()));
            if response.hovered() && Some(index) != current {
                let edge = Stroke::new(1.0, theme::veil(40));
                ui.painter().rect_stroke(response.rect.expand(4.0), 8, edge, StrokeKind::Outside);
            }
            if Some(index) == current {
                let seen = state.lyrics_line.as_ref().is_some_and(|(id, at)| *id == song.video_id && *at == index);
                if !seen {
                    response.scroll_to_me(Some(Align::Center));
                    state.lyrics_line = Some((song.video_id.clone(), index));
                }
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                cx.actions.push(Action::Seek(clock.song_time(line.at)));
            }
        }
        lyrics_source(ui, source, extras);
        lyrics_shifter(ui, state, song, clock.shift);
    });
}

/// Panjang geseran lirik untuk dibaca, misalnya "0,5".
fn seconds(tenths: i32) -> String {
    format!("{},{}", tenths.abs() / 10, tenths.abs() % 10)
}

/// Menggeser lirik lagu ini menjadi `tenths` sepersepuluh detik, paling jauh
/// sepuluh detik.
fn set_shift(state: &mut ViewState, song: &Song, tenths: i32) {
    state.lyrics_shift = Some((song.video_id.clone(), tenths.clamp(-100, 100)));
    state.lyrics_line = None;
}

/// Tombol untuk menggeser waktu lirik, dan geseran yang sedang dipakai.
fn lyrics_shifter(ui: &mut Ui, state: &mut ViewState, song: &Song, shift: i32) {
    let note = match shift {
        0 => "Kalau lirik tidak pas dengan lagu, geser waktunya:".to_owned(),
        shift if shift > 0 => format!("Lirik digeser {} detik lebih cepat.", seconds(shift)),
        shift => format!("Lirik digeser {} detik lebih lambat.", seconds(shift)),
    };
    ui.label(RichText::new(note).font(theme::regular(12.5)).color(theme::strong().gamma_multiply(0.45)));
    ui.add_space(6.0);
    let mut changed = None;
    ui.horizontal(|ui| {
        if widgets::pill_button(ui, None, "Lebih cepat", EARLIER, PillLook::Quiet).clicked() {
            changed = Some(shift + SHIFT_STEP);
        }
        if widgets::pill_button(ui, None, "Lebih lambat", LATER, PillLook::Quiet).clicked() {
            changed = Some(shift - SHIFT_STEP);
        }
        if shift != 0 && widgets::pill_button(ui, None, "Kembalikan", UNSHIFTED, PillLook::Quiet).clicked() {
            changed = Some(0);
        }
    });
    if let Some(tenths) = changed {
        set_shift(state, song, tenths);
    }
    ui.add_space(12.0);
}

/// Seperti [`lyrics_shifter`] dalam satu baris rata kanan di `rect`: dua siku
/// yang mengapit geseran yang sedang dipakai. Mengembalikan tepi kirinya.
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

/// Sumber lirik dan terjemahannya, di bawah lirik.
fn lyrics_source(ui: &mut Ui, source: &Source, extras: &Extras<'_>) {
    ui.add_space(24.0);
    let text = source_text(source, extras);
    let text = RichText::new(text).font(theme::regular(12.5)).color(theme::strong().gamma_multiply(0.45));
    ui.add(Label::new(text).wrap());
    ui.add_space(12.0);
}

/// Dari mana lirik dan terjemahannya.
pub(crate) fn source_text(source: &Source, extras: &Extras<'_>) -> String {
    let mut text = match source {
        Source::Lrclib => "Lirik dari LRCLIB".to_owned(),
        Source::YouTube { credit: Some(credit) } => format!("Lirik dari YouTube Music. {credit}"),
        Source::YouTube { credit: None } => "Lirik dari YouTube Music".to_owned(),
    };
    if let Some(credit) = extras.credit() {
        text = format!("{}. {credit}.", text.trim_end_matches('.'));
    }
    text
}
