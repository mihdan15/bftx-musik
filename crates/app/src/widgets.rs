//! Kendali yang digambar sendiri: tombol ikon dan batang geser.

use std::f32::consts::TAU;

use eframe::egui::{
    Color32, CursorIcon, EventFilter, Key, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};

use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Previous,
    /// Lingkaran berputar selagi lagu dimuat.
    Loading,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonLook {
    /// Lingkaran coral, untuk tombol utama.
    Primary,
    /// Tanpa latar, untuk tombol pendamping di atas panel navy.
    Ghost,
}

/// Tombol bundar berisi ikon. `label` dibacakan pembaca layar dan muncul saat
/// tombol ditunjuk.
pub fn icon_button(
    ui: &mut Ui,
    rect: Rect,
    id_salt: &str,
    icon: Icon,
    label: &str,
    look: ButtonLook,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, ui.make_persistent_id(id_salt), sense);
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
            if enabled { theme::WHITE } else { theme::ON_NAVY_MUTED.gamma_multiply(0.45) }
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
fn paint_icon(painter: &Painter, area: Rect, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| pos2(area.left() + x * area.width(), area.top() + y * area.height());
    let bar = |left: f32, right: f32| Rect::from_min_max(at(left, 0.24), at(right, 0.76));
    let triangle = |points: [Pos2; 3]| Shape::convex_polygon(points.to_vec(), color, Stroke::NONE);
    let corner = area.width() * 0.05;

    match icon {
        Icon::Play => {
            painter.add(triangle([at(0.33, 0.20), at(0.82, 0.50), at(0.33, 0.80)]));
        }
        Icon::Pause => {
            painter.rect_filled(bar(0.27, 0.43), corner, color);
            painter.rect_filled(bar(0.57, 0.73), corner, color);
        }
        Icon::Next => {
            painter.add(triangle([at(0.22, 0.24), at(0.64, 0.50), at(0.22, 0.76)]));
            painter.rect_filled(bar(0.67, 0.79), corner, color);
        }
        Icon::Previous => {
            painter.add(triangle([at(0.78, 0.24), at(0.78, 0.76), at(0.36, 0.50)]));
            painter.rect_filled(bar(0.21, 0.33), corner, color);
        }
        Icon::Loading => {}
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

/// Batang geser mendatar: posisi lagu atau volume.
pub struct Bar<'a> {
    pub id_salt: &'a str,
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
        let response = ui.interact(rect, ui.make_persistent_id(self.id_salt), sense);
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
