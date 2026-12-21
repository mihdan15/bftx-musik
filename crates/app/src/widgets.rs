//! Kendali yang digambar sendiri: ikon, tombol, batang geser, dan sampul.

use std::f32::consts::{PI, TAU};

use eframe::egui::load::SizedTexture;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, EventFilter, Id, Key, Painter, Pos2, Rect, Response, Role, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Previous,
    /// Lingkaran berputar selagi lagu dimuat.
    Loading,
    Home,
    Search,
    Queue,
    /// Panah ke kiri, untuk kembali ke halaman sebelumnya.
    Back,
    /// Siku ke kiri dan ke kanan, untuk menggeser deretan kartu.
    Left,
    Right,
    /// Pengganti sampul yang belum ada.
    Note,
    /// Pengganti foto penyanyi yang belum ada.
    Person,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonLook {
    /// Lingkaran coral, untuk tombol utama.
    Primary,
    /// Tanpa latar, untuk tombol pendamping di panel pemutar.
    Ghost,
    /// Lingkaran redup, untuk tombol di atas latar isi jendela.
    Raised,
}

/// Tombol bundar berisi ikon. `label` dibacakan pembaca layar dan muncul saat
/// tombol ditunjuk.
pub fn icon_button(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    icon: Icon,
    label: &str,
    look: ButtonLook,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

    let painter = ui.painter();
    let center = rect.center();
    let radius = rect.width().min(rect.height()) / 2.0;
    let pressed = response.is_pointer_button_down_on();
    let hovered = enabled && response.hovered();

    let ink = match look {
        ButtonLook::Primary => {
            let fill = if pressed || hovered { theme::CORAL_HOVER } else { theme::CORAL };
            painter.circle_filled(center, if pressed { radius - 1.0 } else { radius }, fill);
            theme::WHITE
        }
        ButtonLook::Ghost => {
            if hovered {
                painter.circle_filled(center, radius, theme::WHITE.gamma_multiply(0.14));
            }
            if enabled { theme::WHITE } else { theme::MUTED.gamma_multiply(0.45) }
        }
        ButtonLook::Raised => {
            let fill = match (enabled, hovered || pressed) {
                (false, _) => theme::RAISED.gamma_multiply(0.5),
                (true, false) => theme::RAISED,
                (true, true) => theme::RAISED_HIGH,
            };
            painter.circle_filled(center, radius, fill);
            if enabled { theme::TEXT } else { theme::FAINT.gamma_multiply(0.6) }
        }
    };
    if response.has_focus() {
        painter.circle_stroke(center, radius + 2.5, Stroke::new(2.0, theme::WHITE));
    }

    let size = radius * if look == ButtonLook::Primary { 1.05 } else { 1.1 };
    let area = Rect::from_center_size(center, Vec2::splat(size));
    if icon == Icon::Loading {
        let turn = ui.input(|input| input.time) as f32 * 0.9;
        paint_spinner(painter, center, size * 0.38, turn, ink);
        ui.ctx().request_repaint();
    } else {
        paint_icon(painter, area, icon, ink);
    }

    if enabled { response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label) } else { response }
}

/// Menggambar ikon di dalam `area`. Titik-titiknya ditulis dalam satuan 0
/// sampai 1 dari sisi `area`.
pub fn paint_icon(painter: &Painter, area: Rect, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| pos2(area.left() + x * area.width(), area.top() + y * area.height());
    let bar = |left: f32, right: f32| Rect::from_min_max(at(left, 0.24), at(right, 0.76));
    let filled = |points: Vec<Pos2>| Shape::convex_polygon(points, color, Stroke::NONE);
    let corner = area.width() * 0.05;
    let stroke = Stroke::new((area.width() * 0.095).clamp(1.5, 2.4), color);

    match icon {
        Icon::Play => {
            painter.add(filled(vec![at(0.33, 0.20), at(0.82, 0.50), at(0.33, 0.80)]));
        }
        Icon::Pause => {
            painter.rect_filled(bar(0.27, 0.43), corner, color);
            painter.rect_filled(bar(0.57, 0.73), corner, color);
        }
        Icon::Next => {
            painter.add(filled(vec![at(0.22, 0.24), at(0.64, 0.50), at(0.22, 0.76)]));
            painter.rect_filled(bar(0.67, 0.79), corner, color);
        }
        Icon::Previous => {
            painter.add(filled(vec![at(0.78, 0.24), at(0.78, 0.76), at(0.36, 0.50)]));
            painter.rect_filled(bar(0.21, 0.33), corner, color);
        }
        Icon::Loading => {}
        Icon::Home => {
            let house = vec![at(0.21, 0.84), at(0.21, 0.45), at(0.50, 0.17), at(0.79, 0.45), at(0.79, 0.84)];
            painter.add(Shape::closed_line(house, stroke));
        }
        Icon::Search => {
            painter.circle_stroke(at(0.44, 0.44), 0.27 * area.width(), stroke);
            painter.line_segment([at(0.64, 0.64), at(0.87, 0.87)], stroke);
        }
        Icon::Queue => {
            painter.line_segment([at(0.14, 0.27), at(0.86, 0.27)], stroke);
            painter.line_segment([at(0.14, 0.50), at(0.86, 0.50)], stroke);
            painter.line_segment([at(0.14, 0.73), at(0.50, 0.73)], stroke);
            painter.add(filled(vec![at(0.64, 0.61), at(0.89, 0.74), at(0.64, 0.87)]));
        }
        Icon::Back => {
            painter.line_segment([at(0.80, 0.50), at(0.22, 0.50)], stroke);
            painter.add(Shape::line(vec![at(0.46, 0.26), at(0.22, 0.50), at(0.46, 0.74)], stroke));
        }
        Icon::Left => {
            painter.add(Shape::line(vec![at(0.60, 0.22), at(0.34, 0.50), at(0.60, 0.78)], stroke));
        }
        Icon::Right => {
            painter.add(Shape::line(vec![at(0.40, 0.22), at(0.66, 0.50), at(0.40, 0.78)], stroke));
        }
        Icon::Note => {
            painter.circle_filled(at(0.37, 0.72), 0.14 * area.width(), color);
            painter.rect_filled(Rect::from_min_max(at(0.44, 0.22), at(0.51, 0.72)), 0.0, color);
            painter.add(filled(vec![at(0.51, 0.22), at(0.75, 0.31), at(0.75, 0.46), at(0.51, 0.37)]));
        }
        Icon::Person => {
            painter.circle_filled(at(0.50, 0.36), 0.17 * area.width(), color);
            // Bahu: setengah lonjong di bawah kepala.
            let shoulders = (0..=16)
                .map(|step| {
                    let angle = PI + PI * step as f32 / 16.0;
                    at(0.50 + 0.32 * angle.cos(), 0.92 + 0.32 * angle.sin())
                })
                .collect();
            painter.add(filled(shoulders));
        }
    }
}

/// Tiga perempat lingkaran yang berputar. `turn` dalam putaran penuh.
fn paint_spinner(painter: &Painter, center: Pos2, radius: f32, turn: f32, color: Color32) {
    let points = (0..=24)
        .map(|step| {
            let angle = (turn + 0.75 * step as f32 / 24.0) * TAU;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    painter.add(Shape::line(points, Stroke::new(2.2, color)));
}

/// Ikon pengeras suara dengan gelombang sesuai `volume` (0 sampai 1).
pub fn paint_speaker(painter: &Painter, area: Rect, volume: f32, color: Color32) {
    let at = |x: f32, y: f32| pos2(area.left() + x * area.width(), area.top() + y * area.height());
    let stroke = Stroke::new(1.6, color);

    painter.rect_filled(Rect::from_min_max(at(0.10, 0.38), at(0.28, 0.62)), 1.0, color);
    painter.add(Shape::convex_polygon(
        vec![at(0.26, 0.38), at(0.50, 0.20), at(0.50, 0.80), at(0.26, 0.62)],
        color,
        Stroke::NONE,
    ));

    if volume <= 0.0 {
        painter.line_segment([at(0.64, 0.38), at(0.88, 0.62)], stroke);
        painter.line_segment([at(0.88, 0.38), at(0.64, 0.62)], stroke);
        return;
    }
    let wave = |radius: f32| {
        let points = (0..=10)
            .map(|step| {
                let angle = (-0.14 + 0.28 * step as f32 / 10.0) * TAU;
                at(0.50, 0.50) + radius * area.width() * vec2(angle.cos(), angle.sin())
            })
            .collect();
        Shape::line(points, stroke)
    };
    painter.add(wave(0.17));
    if volume > 0.5 {
        painter.add(wave(0.33));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PillLook {
    /// Coral, untuk tindakan utama di sebuah halaman.
    Primary,
    /// Redup, untuk tindakan pendamping.
    Quiet,
}

/// Tombol lonjong bertulisan, dengan ikon di depannya kalau ada. `name`
/// dibacakan pembaca layar, dan harus memuat tulisan tombolnya.
pub fn pill_button(ui: &mut Ui, icon: Option<Icon>, label: &str, name: &str, look: PillLook) -> Response {
    const HEIGHT: f32 = 40.0;
    const SIDE: f32 = 20.0;
    const ICON: f32 = 16.0;
    const ICON_GAP: f32 = 8.0;

    let ink = if look == PillLook::Primary { theme::WHITE } else { theme::TEXT };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(14.5), ink);
    let icon_width = if icon.is_some() { ICON + ICON_GAP } else { 0.0 };
    let width = (galley.size().x + icon_width + 2.0 * SIDE).ceil();
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));

    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.is_pointer_button_down_on();
        let fill = match (look, lit) {
            (PillLook::Primary, false) => theme::CORAL,
            (PillLook::Primary, true) => theme::CORAL_HOVER,
            (PillLook::Quiet, false) => theme::RAISED,
            (PillLook::Quiet, true) => theme::RAISED_HIGH,
        };
        let painter = ui.painter();
        painter.rect_filled(rect, HEIGHT / 2.0, fill);
        if response.has_focus() {
            let ring = Stroke::new(2.0, theme::WHITE);
            painter.rect_stroke(rect.expand(2.5), HEIGHT / 2.0 + 2.5, ring, StrokeKind::Middle);
        }
        let mut left = rect.left() + SIDE;
        if let Some(icon) = icon {
            let area = Rect::from_min_size(pos2(left, rect.center().y - ICON / 2.0), Vec2::splat(ICON));
            paint_icon(painter, area, icon, ink);
            left += ICON + ICON_GAP;
        }
        painter.galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, ink);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu tujuan di sisi kiri. `active` benar untuk halaman yang sedang dibuka.
pub fn nav_item(ui: &mut Ui, icon: Icon, label: &str, active: bool) -> Response {
    const HEIGHT: f32 = 42.0;
    const ICON: f32 = 18.0;

    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));

    let painter = ui.painter();
    let lit = response.hovered() || response.has_focus();
    if active {
        painter.rect_filled(rect, 10, theme::RAISED);
    } else if lit {
        painter.rect_filled(rect, 10, theme::RAISED.gamma_multiply(0.6));
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 10, Stroke::new(1.5, theme::BLUE_LIGHT), StrokeKind::Inside);
    }

    let icon_color = match (active, lit) {
        (true, _) => theme::BLUE_LIGHT,
        (false, true) => theme::TEXT,
        (false, false) => theme::MUTED,
    };
    let area = Rect::from_min_size(pos2(rect.left() + 14.0, rect.center().y - ICON / 2.0), Vec2::splat(ICON));
    paint_icon(painter, area, icon, icon_color);

    let (font, color) = match (active, lit) {
        (true, _) => (theme::semibold(14.5), theme::TEXT),
        (false, true) => (theme::regular(14.5), theme::TEXT),
        (false, false) => (theme::regular(14.5), theme::MUTED),
    };
    painter.text(pos2(area.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, label, font, color);

    response.on_hover_cursor(CursorIcon::PointingHand)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CoverShape {
    /// Sampul lagu, album, dan playlist.
    Square,
    /// Foto penyanyi.
    Round,
}

/// Sudut sampul persegi selebar `side`.
pub fn cover_radius(side: f32) -> f32 {
    (side * 0.07).clamp(4.0, 12.0)
}

/// Menggambar sampul atau foto di `rect`. Selama gambarnya belum ada, yang
/// tampil bidang polos dengan ikon.
pub fn cover(ui: &Ui, images: &mut Images, rect: Rect, url: Option<&str>, shape: CoverShape) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let side = rect.width().min(rect.height());
    let radius = match shape {
        CoverShape::Square => cover_radius(side),
        CoverShape::Round => side / 2.0,
    };
    let shown = url.and_then(|url| images.shown(url, side));

    if shown.is_none_or(|shown| shown.opacity < 1.0) {
        let painter = ui.painter();
        painter.rect_filled(rect, radius, theme::RAISED);
        let glyph = if shape == CoverShape::Round { Icon::Person } else { Icon::Note };
        let area = Rect::from_center_size(rect.center(), Vec2::splat(side * 0.44));
        paint_icon(painter, area, glyph, theme::RAISED_HIGH);
    }
    if let Some(shown) = shown {
        egui::Image::from_texture(SizedTexture::new(shown.id, rect.size()))
            .corner_radius(radius)
            .tint(Color32::WHITE.gamma_multiply(shown.opacity))
            .paint_at(ui, rect);
    }
}

/// Batang geser mendatar: posisi lagu atau volume.
pub struct Bar<'a> {
    pub id: Id,
    /// Nama yang dibacakan pembaca layar.
    pub label: &'a str,
    /// Nilai yang ditampilkan, 0 sampai 1.
    pub value: f32,
    /// Bagian yang sudah terunduh, kalau perlu ditampilkan.
    pub buffered: Option<f32>,
    /// Besar langkah untuk tombol panah kiri dan kanan.
    pub step: f32,
    pub enabled: bool,
}

pub struct BarOutput {
    /// Nilai di bawah penunjuk selagi batang ditekan atau digeser.
    pub held: Option<f32>,
    /// Nilai yang dipilih: penunjuk dilepas, atau tombol panah ditekan.
    pub chosen: Option<f32>,
}

const KNOB: f32 = 6.0;
const TRACK: f32 = 4.0;

impl Bar<'_> {
    /// Menggambar batang di tengah `rect` dan mengembalikan apa yang dilakukan
    /// pengguna padanya.
    pub fn show(self, ui: &mut Ui, rect: Rect) -> BarOutput {
        let sense = if self.enabled { Sense::click_and_drag() } else { Sense::hover() };
        let response = ui.interact(rect, self.id, sense);
        let value = self.value.clamp(0.0, 1.0);
        response.widget_info(|| WidgetInfo::slider(self.enabled, f64::from(value), self.label));

        let track = Rect::from_center_size(rect.center(), vec2((rect.width() - 2.0 * KNOB).max(1.0), TRACK));
        let value_at = |pos: Pos2| ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);

        let mut held = None;
        let mut chosen = None;
        if self.enabled {
            let pointer = response.interact_pointer_pos().map(value_at);
            if response.is_pointer_button_down_on() {
                held = pointer;
            }
            if response.drag_stopped() || response.clicked() {
                chosen = pointer;
            }
            if response.has_focus() {
                // Panah kiri dan kanan dipakai batang ini, bukan untuk pindah
                // fokus ke kendali lain.
                let filter = EventFilter { horizontal_arrows: true, ..Default::default() };
                ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
                let (left, right) =
                    ui.input(|input| (input.key_pressed(Key::ArrowLeft), input.key_pressed(Key::ArrowRight)));
                if left != right {
                    let step = if right { self.step } else { -self.step };
                    chosen = Some((value + step).clamp(0.0, 1.0));
                }
            }
        }

        let shown = held.unwrap_or(value);
        let painter = ui.painter();
        let x_at = |value: f32| track.left() + value * track.width();
        let part = |upto: f32| Rect::from_min_max(track.min, pos2(x_at(upto), track.bottom()));
        let white = theme::WHITE;

        painter.rect_filled(track, TRACK / 2.0, white.gamma_multiply(0.2));
        if let Some(buffered) = self.buffered {
            painter.rect_filled(part(buffered.clamp(0.0, 1.0)), TRACK / 2.0, white.gamma_multiply(0.22));
        }
        if !self.enabled {
            // Batang yang tidak bisa digeser tetap menunjukkan nilainya, redup
            // dan tanpa pegangan.
            painter.rect_filled(part(shown), TRACK / 2.0, white.gamma_multiply(0.45));
        } else {
            painter.rect_filled(part(shown), TRACK / 2.0, white);
            let knob = pos2(x_at(shown), track.center().y);
            let grown = held.is_some() || response.hovered();
            painter.circle_filled(knob, if grown { KNOB + 1.0 } else { KNOB }, white);
            if response.has_focus() {
                painter.circle_stroke(knob, KNOB + 4.0, Stroke::new(2.0, white));
            }
        }

        if self.enabled {
            response.on_hover_cursor(CursorIcon::PointingHand);
        }
        BarOutput { held, chosen }
    }
}
