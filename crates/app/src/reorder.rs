//! Daftar lagu yang barisnya bisa digeser ke urutan lain: playlist buatan
//! sendiri dan antrean.

use bftx_musik_core::model::Song;
use egui::{
    self, CursorIcon, Frame, Id, Key, Margin, PointerButton, Pos2, Rect, Response, RichText, Sense, Shadow, Stroke, Ui,
    vec2,
};

use crate::parts::{self, ROW_HEIGHT, ROW_PITCH};
use crate::theme;

/// Baris lagu yang sedang ditekan atau digeser ke urutan lain.
#[derive(Debug, Clone)]
pub struct Moving {
    /// Daftar tempat barisnya, lalu urutan dan ID lagunya di sana.
    list: Id,
    from: usize,
    song: String,
    /// Penunjuknya sudah bergerak, jadi ini bukan klik.
    lifted: bool,
}

/// Menyusun baris untuk `songs` di daftar bernama `list`. `row` menggambar satu
/// baris dan menjawab apakah lagunya sedang diputar. Mengembalikan urutan lama
/// dan urutan baru baris yang baru saja dilepas di tempat lain.
pub fn rows(
    ui: &mut Ui,
    moving: &mut Option<Moving>,
    list: Id,
    songs: &[Song],
    mut row: impl FnMut(&mut Ui, usize) -> (Response, bool),
) -> Option<(usize, usize)> {
    let top = ui.cursor().top();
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
    // Isi antrean bisa berganti selagi barisnya digeser.
    let mut held = moving.take().filter(|held| {
        held.list == list && !cancelled && songs.get(held.from).is_some_and(|song| song.video_id == held.song)
    });
    if let Some(held) = &mut held {
        held.lifted |= dragging;
    }
    let lifted = held.as_ref().filter(|held| held.lifted).map(|held| held.from);
    let movable = songs.len() > 1 && !touched;

    parts::rows(ui, songs.len(), |ui, index| {
        // Bidang geser di bawah barisnya, jadi kliknya tetap sampai ke baris.
        // Dengan sentuhan, menggeser berarti menggulung halaman.
        let area = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), ROW_HEIGHT));
        if movable && ui.interact(area, list.with(index), Sense::drag()).drag_started_by(PointerButton::Primary) {
            held = Some(Moving { list, from: index, song: songs[index].video_id.clone(), lifted: false });
        }
        if lifted == Some(index) {
            ui.set_opacity(0.35);
        }
        let (response, current) = row(ui, index);
        if lifted.is_none() && movable && response.contains_pointer() {
            grip_dots(ui, response.rect, current);
        }
    });

    let mut moved = None;
    if let (Some(from), Some(at)) = (lifted, pointer) {
        let gap = gap_at(at.y - top, songs.len());
        let to = landing(from, gap);
        if released {
            moved = (to != from).then_some((from, to));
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
    *moving = held.filter(|_| down && !released);
    moved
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

/// Dua lajur titik di tepi kiri baris yang ditunjuk: baris ini bisa digeser.
fn grip_dots(ui: &Ui, row: Rect, current: bool) {
    let ink = if current { theme::on_accent() } else { theme::strong() }.gamma_multiply(0.55);
    for (column, line) in (0..2).flat_map(|column| (0..3).map(move |line| (column, line))) {
        let offset = vec2(5.0 + column as f32 * 4.0, (line as f32 - 1.0) * 4.5);
        ui.painter().circle_filled(row.left_center() + offset, 1.1, ink);
    }
}

/// Judul lagu yang sedang digeser, di dekat penunjuk.
fn carried(ui: &Ui, at: Pos2, title: &str) {
    // Melayang di atas halaman, jadi memakai warna tema.
    let _inks = theme::floating();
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

/// Menggulung daftar selama baris yang digeser berada di dekat tepi atas atau
/// bawah.
fn follow_pointer(ui: &Ui, at: Pos2) {
    const EDGE: f32 = 64.0;
    /// Kecepatan di tepi daftar, dalam titik per detik.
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
}
