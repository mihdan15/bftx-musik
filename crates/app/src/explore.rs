//! Halaman Jelajahi: suasana dan jenis musik, rilis baru, dan tangga lagu,
//! lalu halaman untuk satu suasana.

use bftx_musik_core::model::{Explore, Mood, Shelf};
use eframe::egui::{
    CornerRadius, CursorIcon, Rect, Response, RichText, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2,
    vec2,
};

use crate::pages::{SHELF_GAP, scrolled, shelves_below};
use crate::parts::{self, Cx};
use crate::theme;
use crate::view::{Action, Load, Route, ViewState};
use crate::widgets::{self, PillLook};

/// Baris suasana yang tampil sebelum diminta tampil semua.
const ROWS_SHOWN: usize = 2;
const TILE_SMALLEST: f32 = 148.0;
const TILE_HEIGHT: f32 = 52.0;
const TILE_GAP: f32 = 10.0;

pub fn show(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, explore: Option<&Load<Explore>>) {
    let explore = match explore {
        None | Some(Load::Loading) => return parts::notice(ui, "Memuat Jelajahi", None, true),
        Some(Load::Failed { offline, detail }) => {
            return parts::failure(ui, cx, "Halaman Jelajahi tidak bisa dimuat.", *offline, detail);
        }
        Some(Load::Ready(explore)) => explore,
    };
    scrolled(ui, ("jelajahi", ""), |ui| {
        if !explore.moods.is_empty() {
            parts::section_title(ui, "Suasana dan jenis musik");
            moods(ui, state, cx, &explore.moods);
        }
        shelves_below(ui, cx, "jelajahi", &explore.shelves, !explore.moods.is_empty());
    });
}

/// Ubin semua suasana, dua baris pertama dulu.
fn moods(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, moods: &[Mood]) {
    ui.add_space(2.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 0.0), Sense::hover());
    let width = rect.width() - 2.0 * parts::INSET;
    let columns = (((width + TILE_GAP) / (TILE_SMALLEST + TILE_GAP)).floor() as usize).max(1);
    let side = (width - TILE_GAP * (columns - 1) as f32) / columns as f32;
    // Satu baris yang tersisa langsung ditampilkan saja.
    let all = state.all_moods || moods.len() <= columns * (ROWS_SHOWN + 1);
    let shown = if all { moods.len() } else { columns * ROWS_SHOWN };
    let rows = shown.div_ceil(columns);
    let height = rows as f32 * (TILE_HEIGHT + TILE_GAP) - TILE_GAP;
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    for (index, mood) in moods.iter().enumerate().take(shown) {
        let (row, column) = (index / columns, index % columns);
        let at = vec2(column as f32 * (side + TILE_GAP), row as f32 * (TILE_HEIGHT + TILE_GAP));
        let tile = Rect::from_min_size(area.min + vec2(parts::INSET, 0.0) + at, vec2(side, TILE_HEIGHT));
        if mood_tile(ui, tile, mood).clicked() {
            cx.actions.push(Action::Go(Route::Mood(mood.clone())));
        }
    }
    if !all {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(parts::INSET);
            let label = format!("Tampilkan {} pilihan", moods.len());
            if widgets::pill_button(ui, None, &label, &label, PillLook::Quiet).clicked() {
                state.all_moods = true;
            }
        });
    }
}

/// Satu suasana: bidang bernada warnanya, dengan garis warna itu di kirinya.
fn mood_tile(ui: &Ui, rect: Rect, mood: &Mood) -> Response {
    const RADIUS: u8 = 12;
    let response = ui.interact(rect, ui.scope_id().with(("suasana", &mood.params, &mood.title)), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &mood.title));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let lit = response.hovered() || response.has_focus();
    let lit = ui.ctx().animate_bool_with_time(response.id.with("sorot"), lit, crate::gerak::SHIFT);
    let color = theme::rgb(mood.color);
    let painter = ui.painter();
    painter.rect_filled(rect, RADIUS, theme::mix(theme::surface(), color, 0.2 + 0.14 * lit));
    let edge = CornerRadius { nw: RADIUS, sw: RADIUS, ne: 0, se: 0 };
    let strip = painter.with_clip_rect(rect.with_max_x(rect.left() + 5.0).intersect(painter.clip_rect()));
    strip.rect_filled(rect.with_max_x(rect.left() + 24.0), edge, color);
    if response.has_focus() {
        painter.rect_stroke(rect, RADIUS, Stroke::new(1.5, theme::accent_text()), StrokeKind::Inside);
    }
    // Nama panjang turun ke baris kedua.
    let texts = Rect::from_min_max(rect.min + vec2(18.0, 0.0), rect.max - vec2(10.0, 0.0));
    let mut job = eframe::egui::text::LayoutJob::simple(
        mood.title.clone(),
        theme::semibold(14.0),
        theme::strong(),
        texts.width(),
    );
    job.wrap.max_rows = 2;
    job.wrap.overflow_character = Some('\u{2026}');
    let text = ui.fonts_mut(|fonts| fonts.layout_job(job));
    painter.galley(pos2(texts.left(), rect.center().y - text.size().y / 2.0), text, theme::strong());
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Halaman satu suasana atau jenis musik.
pub fn mood(ui: &mut Ui, cx: &mut Cx<'_>, mood: &Mood, shelves: Option<&Load<Vec<Shelf>>>) {
    let shelves = match shelves {
        None | Some(Load::Loading) => return parts::notice(ui, &format!("Memuat {}", mood.title), None, true),
        Some(Load::Failed { offline, detail }) => {
            return parts::failure(ui, cx, &format!("Halaman {} tidak bisa dimuat.", mood.title), *offline, detail);
        }
        Some(Load::Ready(shelves)) => shelves,
    };
    scrolled(ui, ("suasana", &mood.params), |ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 128.0), Sense::hover());
        let color = theme::rgb(mood.color);
        let painter = ui.painter();
        painter.rect_filled(rect, 22, theme::mix(theme::surface(), color, 0.24));
        let mark = Rect::from_min_size(pos2(rect.left() + 32.0, rect.center().y - 24.0), Vec2::new(6.0, 48.0));
        painter.rect_filled(mark, 3, color);
        let texts = Rect::from_min_max(pos2(mark.right() + 20.0, rect.top()), rect.max - vec2(24.0, 0.0));
        let title = RichText::new(&mood.title).font(theme::bold(38.0)).color(theme::strong());
        parts::text_in(ui, texts, eframe::egui::Align::Min, title);
        if shelves.is_empty() {
            ui.add_space(SHELF_GAP);
            parts::section_note(ui, "YouTube belum punya playlist untuk pilihan ini.", false);
        }
        shelves_below(ui, cx, &mood.params, shelves, true);
    });
}
