//! Kendali yang digambar sendiri: ikon, tombol, batang geser, dan sampul.

use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::time::Duration;

use egui::emath::GuiRounding as _;
use egui::epaint::Mesh;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, EventFilter, Id, Key, Painter, Pos2, Rect, RectAlign, Response, Role,
    Sense, Shape, Stroke, StrokeKind, Tooltip, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::offline::Kept;
use crate::paint;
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
    /// Piringan hitam, untuk halaman lagu yang sedang diputar.
    Disc,
    /// Deretan buku, untuk halaman Koleksi.
    Library,
    /// Hati bergaris, untuk lagu yang belum disukai.
    Heart,
    /// Hati penuh, untuk lagu yang disukai.
    HeartFilled,
    /// Tanda centang, untuk halaman yang sudah tersimpan.
    Check,
    /// Tanda tambah, untuk menyimpan halaman.
    Plus,
    /// Dua panah bersilang, untuk mengacak antrean.
    Shuffle,
    /// Dua panah melingkar, untuk mengulang antrean.
    Repeat,
    /// Panah melingkar dengan angka satu, untuk mengulang satu lagu.
    RepeatOne,
    /// Roda gigi, untuk halaman Pengaturan.
    Settings,
    /// Siku ke kiri dan ke kanan: kembali, maju, dan menggeser deretan kartu.
    Left,
    Right,
    /// Pengganti sampul yang belum ada.
    Note,
    /// Pengganti foto penyanyi yang belum ada.
    Person,
    /// Tiga titik, untuk membuka menu lagu.
    More,
    /// Jam, untuk pencarian yang pernah dilakukan.
    Clock,
    /// Bulan sabit, untuk timer tidur.
    Moon,
    /// Titik dengan gelombang di kiri dan kanannya, untuk radio lagu.
    Radio,
    /// Dua lembar bertumpuk, untuk menyalin tautan.
    Copy,
    /// Kompas, untuk halaman Jelajahi.
    Compass,
    /// Tiga batang geser, untuk equalizer.
    Sliders,
    /// Baris-baris teks, untuk lirik.
    Lines,
    /// Palet warna, untuk tema.
    Palette,
    /// Layar, untuk pengaturan tampilan.
    Screen,
    /// Jendela kecil di dalam jendela besar, untuk mini player.
    Mini,
    /// Panah ke dua sudut, untuk kembali ke jendela besar.
    Expand,
    /// Tiga garis mendatar, untuk membuka dan menutup menu samping.
    Menu,
    /// Empat sudut yang membuka keluar, untuk membesarkan lirik, dan yang
    /// menutup ke dalam, untuk mengecilkannya lagi.
    Fill,
    Unfill,
    /// Jendela dengan bilah judulnya.
    Window,
    Folder,
    Keyboard,
    Info,
    /// Panah ke bawah di atas garis, untuk versi baru yang bisa diunduh.
    Download,
    /// Panah ke bawah di dalam lingkaran, untuk menyimpan lagu offline.
    Keep,
    /// Siku ke bawah, untuk tombol yang membuka daftar pilihan.
    Down,
    /// Baris-baris dengan tanda tambah, untuk memasukkan lagu ke playlist.
    AddTo,
    /// Pensil, untuk mengganti nama.
    Pen,
    /// Tempat sampah, untuk menghapus.
    Trash,
    /// Panah keluar dari pintu, untuk keluar dari akun.
    Leave,
    /// Tombol jendela.
    Minimize,
    Maximize,
    Restore,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonLook {
    /// Lingkaran aksen yang bercahaya, untuk tombol utama.
    Primary,
    /// Tanpa latar, berwarna aksen dengan titik di bawahnya kalau menyala. Untuk tombol
    /// acak dan ulang.
    Switch(bool),
    /// Tanpa latar, untuk tombol pendamping di bilah pemutar.
    Ghost,
    /// Lingkaran tipis tembus pandang, untuk tombol di atas isi halaman.
    Soft,
    /// Tombol jendela: persegi tanpa latar sampai ditunjuk.
    Window,
    /// Tombol tutup jendela: merah saat ditunjuk.
    Close,
}

thread_local! {
    /// Nama tombol tidak muncul saat ditunjuk, lihat [`without_hints`].
    static NO_HINTS: Cell<bool> = const { Cell::new(false) };
}

/// Selama nilai ini dipegang, nama tombol tidak muncul saat tombolnya
/// ditunjuk. Untuk jendela yang terlalu kecil untuk memuatnya.
#[must_use = "keterangannya langsung kembali kalau nilai ini tidak dipegang"]
pub struct NoHints(bool);

pub fn without_hints() -> NoHints {
    NoHints(NO_HINTS.replace(true))
}

impl Drop for NoHints {
    fn drop(&mut self) {
        NO_HINTS.set(self.0);
    }
}

/// Memunculkan nama tombolnya selama ditunjuk.
fn hint(response: Response, label: &str) -> Response {
    if NO_HINTS.get() { response } else { response.on_hover_text(label) }
}

/// Tombol berisi ikon. `label` dibacakan pembaca layar dan muncul saat tombol
/// ditunjuk.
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
    let pressed = enabled && response.is_pointer_button_down_on();
    let hovered = enabled && response.hovered();
    let window = matches!(look, ButtonLook::Window | ButtonLook::Close);

    let ink = match look {
        ButtonLook::Primary => {
            let size = if pressed { radius - 1.5 } else { radius };
            let circle = Rect::from_center_size(center, Vec2::splat(2.0 * size));
            if enabled {
                let glow = if hovered { 0.6 } else { 0.4 };
                paint::glow(painter, circle, size, theme::accent().gamma_multiply(glow), 22);
            }
            paint::disc(painter, circle, theme::accent().gamma_multiply(if enabled { 1.0 } else { 0.4 }));
            if hovered {
                painter.circle_filled(center, size, theme::on_accent().gamma_multiply(0.1));
            }
            theme::on_accent()
        }
        ButtonLook::Ghost => {
            if hovered || pressed {
                painter.circle_filled(center, radius, theme::veil(if pressed { 30 } else { 18 }));
            }
            if enabled { theme::strong() } else { theme::muted().gamma_multiply(0.4) }
        }
        ButtonLook::Switch(on) => {
            if hovered || pressed {
                painter.circle_filled(center, radius, theme::veil(if pressed { 30 } else { 18 }));
            }
            if on {
                painter.circle_filled(pos2(center.x, rect.bottom() - 1.0), 2.0, theme::accent());
                theme::accent()
            } else if hovered {
                theme::strong()
            } else {
                theme::muted()
            }
        }
        ButtonLook::Soft => {
            let alpha = match (enabled, hovered || pressed) {
                (false, _) => 6,
                (true, false) => 16,
                (true, true) => 34,
            };
            painter.circle_filled(center, radius, theme::veil(alpha));
            if enabled { theme::text() } else { theme::faint().gamma_multiply(0.6) }
        }
        ButtonLook::Window | ButtonLook::Close => {
            let fill = match (look, hovered || pressed) {
                (ButtonLook::Close, true) => theme::danger(),
                (_, true) => theme::veil(if pressed { 26 } else { 16 }),
                (_, false) => Color32::TRANSPARENT,
            };
            painter.rect_filled(rect, 0, fill);
            if look == ButtonLook::Close && hovered { theme::WHITE } else { theme::text() }
        }
    };
    if response.has_focus() {
        let ring = Stroke::new(2.0, theme::strong());
        if window {
            painter.rect_stroke(rect.shrink(2.0), 4, ring, StrokeKind::Inside);
        } else {
            painter.circle_stroke(center, radius + 2.5, ring);
        }
    }

    let size = match look {
        ButtonLook::Window | ButtonLook::Close => 10.0,
        ButtonLook::Primary => radius,
        ButtonLook::Ghost | ButtonLook::Soft => radius * 1.05,
        ButtonLook::Switch(_) => radius * 1.05,
    };
    let area = Rect::from_center_size(center, Vec2::splat(size));
    if icon == Icon::Loading {
        spin(ui, center, size * 0.38, ink);
    } else {
        paint_icon(painter, area, icon, ink);
    }

    if enabled { hint(response.on_hover_cursor(CursorIcon::PointingHand), label) } else { response }
}

/// Menggambar ikon di dalam `area`. Titik-titiknya ditulis dalam satuan 0
/// sampai 1 dari sisi `area`.
pub fn paint_icon(painter: &Painter, area: Rect, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| pos2(area.left() + x * area.width(), area.top() + y * area.height());
    let bar = |left: f32, right: f32| Rect::from_min_max(at(left, 0.22), at(right, 0.78));
    let filled = |points: Vec<Pos2>| Shape::convex_polygon(points, color, Stroke::NONE);
    let corner = area.width() * 0.06;
    let stroke = Stroke::new((area.width() * 0.095).clamp(1.5, 2.4), color);
    // Tombol jendela bergaris tipis, seperti tombol jendela Windows.
    let thin = Stroke::new(1.0, color);

    match icon {
        Icon::Play => {
            painter.add(filled(vec![at(0.32, 0.18), at(0.84, 0.50), at(0.32, 0.82)]));
        }
        Icon::Pause => {
            painter.rect_filled(bar(0.26, 0.42), corner, color);
            painter.rect_filled(bar(0.58, 0.74), corner, color);
        }
        Icon::Next => {
            painter.add(filled(vec![at(0.20, 0.22), at(0.64, 0.50), at(0.20, 0.78)]));
            painter.rect_filled(bar(0.68, 0.80), corner, color);
        }
        Icon::Previous => {
            painter.add(filled(vec![at(0.80, 0.22), at(0.80, 0.78), at(0.36, 0.50)]));
            painter.rect_filled(bar(0.20, 0.32), corner, color);
        }
        Icon::Loading => {}
        Icon::Home => {
            let house = vec![at(0.20, 0.84), at(0.20, 0.44), at(0.50, 0.16), at(0.80, 0.44), at(0.80, 0.84)];
            painter.add(Shape::closed_line(house, stroke));
            painter.line_segment([at(0.42, 0.84), at(0.42, 0.62)], stroke);
            painter.line_segment([at(0.42, 0.62), at(0.58, 0.62)], stroke);
            painter.line_segment([at(0.58, 0.62), at(0.58, 0.84)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(at(0.44, 0.44), 0.27 * area.width(), stroke);
            painter.line_segment([at(0.64, 0.64), at(0.87, 0.87)], stroke);
        }
        Icon::Disc => {
            painter.circle_stroke(at(0.5, 0.5), 0.36 * area.width(), stroke);
            painter.circle_filled(at(0.5, 0.5), 0.1 * area.width(), color);
            let groove = (0..=8)
                .map(|step| {
                    let angle = (-0.15 + 0.22 * step as f32 / 8.0) * TAU;
                    at(0.5, 0.5) + 0.22 * area.width() * vec2(angle.cos(), angle.sin())
                })
                .collect();
            painter.add(Shape::line(groove, Stroke::new(stroke.width * 0.8, color)));
        }
        Icon::Library => {
            painter.line_segment([at(0.22, 0.18), at(0.22, 0.84)], stroke);
            painter.line_segment([at(0.45, 0.18), at(0.45, 0.84)], stroke);
            painter.line_segment([at(0.62, 0.22), at(0.84, 0.82)], stroke);
        }
        Icon::Heart => heart_outline(painter, &heart_points(area), stroke),
        Icon::HeartFilled => {
            // Kipas segitiga dari tengah hati, lalu garis tepinya supaya halus.
            let points = heart_points(area);
            let mut mesh = Mesh::default();
            mesh.colored_vertex(at(0.5, 0.52), color);
            for point in &points {
                mesh.colored_vertex(*point, color);
            }
            let count = points.len() as u32;
            for index in 0..count {
                mesh.add_triangle(0, 1 + index, 1 + (index + 1) % count);
            }
            painter.add(Shape::mesh(mesh));
            heart_outline(painter, &points, Stroke::new(1.0, color));
        }
        Icon::Check => {
            painter.add(Shape::line(vec![at(0.18, 0.52), at(0.42, 0.76), at(0.84, 0.28)], stroke));
        }
        Icon::Plus => {
            painter.line_segment([at(0.5, 0.18), at(0.5, 0.82)], stroke);
            painter.line_segment([at(0.18, 0.5), at(0.82, 0.5)], stroke);
        }
        Icon::Shuffle => {
            // Dua jalur bersilang dengan ujung panah di kanan.
            painter.add(Shape::line(vec![at(0.12, 0.30), at(0.34, 0.30), at(0.62, 0.70), at(0.86, 0.70)], stroke));
            painter.add(Shape::line(vec![at(0.12, 0.70), at(0.34, 0.70), at(0.62, 0.30), at(0.86, 0.30)], stroke));
            painter.add(Shape::line(vec![at(0.74, 0.18), at(0.86, 0.30), at(0.74, 0.42)], stroke));
            painter.add(Shape::line(vec![at(0.74, 0.58), at(0.86, 0.70), at(0.74, 0.82)], stroke));
        }
        Icon::Repeat | Icon::RepeatOne => {
            // Persegi panjang bersudut bulat yang terbuka di dua tempat, dengan
            // ujung panah ke kanan di atas dan ke kiri di bawah.
            painter.add(Shape::line(vec![at(0.18, 0.60), at(0.18, 0.40), at(0.28, 0.28), at(0.82, 0.28)], stroke));
            painter.add(Shape::line(vec![at(0.70, 0.16), at(0.82, 0.28), at(0.70, 0.40)], stroke));
            painter.add(Shape::line(vec![at(0.82, 0.40), at(0.82, 0.60), at(0.72, 0.72), at(0.18, 0.72)], stroke));
            painter.add(Shape::line(vec![at(0.30, 0.60), at(0.18, 0.72), at(0.30, 0.84)], stroke));
            if icon == Icon::RepeatOne {
                let font = theme::bold(area.height() * 0.34);
                painter.text(at(0.5, 0.5), Align2::CENTER_CENTER, "1", font, color);
            }
        }
        Icon::Settings => {
            // Lingkaran dengan delapan gigi.
            let center = at(0.5, 0.5);
            painter.circle_stroke(center, 0.24 * area.width(), stroke);
            painter.circle_stroke(center, 0.08 * area.width(), Stroke::new(stroke.width * 0.9, color));
            for tooth in 0..8 {
                let angle = tooth as f32 / 8.0 * TAU;
                let direction = vec2(angle.cos(), angle.sin());
                let inner = center + direction * 0.26 * area.width();
                let outer = center + direction * 0.40 * area.width();
                painter.line_segment([inner, outer], Stroke::new(stroke.width * 1.3, color));
            }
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
        Icon::More => {
            for x in [0.2, 0.5, 0.8] {
                painter.circle_filled(at(x, 0.5), 0.085 * area.width(), color);
            }
        }
        Icon::Clock => {
            painter.circle_stroke(at(0.5, 0.5), 0.36 * area.width(), stroke);
            painter.add(Shape::line(vec![at(0.5, 0.27), at(0.5, 0.5), at(0.66, 0.6)], stroke));
        }
        Icon::Moon => {
            // Busur luar lewat kiri dari ujung atas ke ujung bawah, lalu busur
            // dalam kembali ke ujung atas.
            let (outer, outer_radius) = (pos2(0.50, 0.52), 0.34);
            let tip = |degrees: f32| {
                let angle = degrees.to_radians();
                pos2(outer.x + outer_radius * angle.cos(), outer.y + outer_radius * angle.sin())
            };
            let (top, bottom) = (tip(-60.0), tip(60.0));
            let inner = pos2(top.x - 0.05, outer.y);
            let inner_radius = inner.distance(top);
            let start = (bottom.y - inner.y).atan2(bottom.x - inner.x);
            let end = TAU - start;
            let mut points: Vec<Pos2> = (0..=16)
                .map(|step| {
                    let angle = (-60.0 - 240.0 * step as f32 / 16.0_f32).to_radians();
                    pos2(outer.x + outer_radius * angle.cos(), outer.y + outer_radius * angle.sin())
                })
                .collect();
            points.extend((1..16).map(|step| {
                let angle = start + (end - start) * step as f32 / 16.0;
                pos2(inner.x + inner_radius * angle.cos(), inner.y + inner_radius * angle.sin())
            }));
            let points = points.into_iter().map(|point| at(point.x, point.y)).collect();
            painter.add(Shape::closed_line(points, stroke));
        }
        Icon::Radio => {
            painter.circle_filled(at(0.5, 0.5), 0.08 * area.width(), color);
            for (radius, sweep) in [(0.22_f32, 42.0_f32), (0.38, 38.0)] {
                for middle in [0.0_f32, 180.0] {
                    let arc = (0..=8)
                        .map(|step| {
                            let angle = (middle - sweep + 2.0 * sweep * step as f32 / 8.0).to_radians();
                            at(0.5 + radius * angle.cos(), 0.5 + radius * angle.sin())
                        })
                        .collect();
                    painter.add(Shape::line(arc, stroke));
                }
            }
        }
        Icon::Copy => {
            let front = Rect::from_min_max(at(0.16, 0.32), at(0.68, 0.84));
            painter.rect_stroke(front, corner * 1.5, stroke, StrokeKind::Middle);
            painter.add(Shape::line(
                vec![at(0.32, 0.32), at(0.32, 0.16), at(0.84, 0.16), at(0.84, 0.68), at(0.68, 0.68)],
                stroke,
            ));
        }
        Icon::Compass => {
            painter.circle_stroke(at(0.5, 0.5), 0.38 * area.width(), stroke);
            painter.add(filled(vec![at(0.68, 0.32), at(0.56, 0.56), at(0.44, 0.44)]));
            painter.add(filled(vec![at(0.32, 0.68), at(0.44, 0.44), at(0.56, 0.56)]));
        }
        Icon::Sliders => {
            for (x, knob) in [(0.22, 0.62), (0.5, 0.34), (0.78, 0.56)] {
                painter.line_segment([at(x, 0.14), at(x, 0.86)], stroke);
                painter.circle_filled(at(x, knob), 0.11 * area.width(), color);
            }
        }
        Icon::Lines => {
            for (y, right) in [(0.24, 0.82), (0.5, 0.64), (0.76, 0.74)] {
                painter.line_segment([at(0.18, y), at(right, y)], stroke);
            }
        }
        Icon::Palette => {
            painter.circle_stroke(at(0.5, 0.5), 0.38 * area.width(), stroke);
            for (x, y) in [(0.36, 0.40), (0.52, 0.30), (0.67, 0.42)] {
                painter.circle_filled(at(x, y), 0.065 * area.width(), color);
            }
            painter.circle_filled(at(0.60, 0.66), 0.10 * area.width(), color);
        }
        Icon::Screen => {
            let screen = Rect::from_min_max(at(0.12, 0.18), at(0.88, 0.68));
            painter.rect_stroke(screen, corner * 1.5, stroke, StrokeKind::Middle);
            painter.line_segment([at(0.34, 0.85), at(0.66, 0.85)], stroke);
        }
        Icon::Mini => {
            let outer = Rect::from_min_max(at(0.12, 0.20), at(0.88, 0.80));
            painter.rect_stroke(outer, corner * 1.5, stroke, StrokeKind::Middle);
            painter.rect_filled(Rect::from_min_max(at(0.50, 0.50), at(0.76, 0.68)), corner * 0.8, color);
        }
        Icon::Expand => {
            painter.add(Shape::line(vec![at(0.56, 0.16), at(0.84, 0.16), at(0.84, 0.44)], stroke));
            painter.add(Shape::line(vec![at(0.44, 0.84), at(0.16, 0.84), at(0.16, 0.56)], stroke));
            painter.line_segment([at(0.84, 0.16), at(0.58, 0.42)], stroke);
            painter.line_segment([at(0.16, 0.84), at(0.42, 0.58)], stroke);
        }
        Icon::Menu => {
            for y in [0.24, 0.50, 0.76] {
                painter.line_segment([at(0.12, y), at(0.88, y)], stroke);
            }
        }
        Icon::Fill | Icon::Unfill => {
            // Ujung siku tiap sudut di tepi kotak kalau membuka, dan di dalam
            // kalau menutup.
            let (tip, end) = if icon == Icon::Fill { (0.14, 0.38) } else { (0.38, 0.14) };
            for (right, bottom) in [(false, false), (true, false), (true, true), (false, true)] {
                let corner = |x: f32, y: f32| at(if right { 1.0 - x } else { x }, if bottom { 1.0 - y } else { y });
                painter.add(Shape::line(vec![corner(end, tip), corner(tip, tip), corner(tip, end)], stroke));
            }
        }
        Icon::Window => {
            let outer = Rect::from_min_max(at(0.12, 0.20), at(0.88, 0.80));
            painter.rect_stroke(outer, corner * 1.5, stroke, StrokeKind::Middle);
            painter.line_segment([at(0.12, 0.38), at(0.88, 0.38)], stroke);
        }
        Icon::Folder => {
            let points = [(0.12, 0.78), (0.12, 0.24), (0.40, 0.24), (0.50, 0.36), (0.88, 0.36), (0.88, 0.78)];
            painter.add(Shape::closed_line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
        }
        Icon::Keyboard => {
            let outer = Rect::from_min_max(at(0.08, 0.26), at(0.92, 0.76));
            painter.rect_stroke(outer, corner * 1.5, stroke, StrokeKind::Middle);
            for x in [0.26, 0.42, 0.58, 0.74] {
                painter.circle_filled(at(x, 0.43), 0.045 * area.width(), color);
            }
            painter.line_segment([at(0.32, 0.61), at(0.68, 0.61)], stroke);
        }
        Icon::Info => {
            painter.circle_stroke(at(0.5, 0.5), 0.38 * area.width(), stroke);
            painter.line_segment([at(0.5, 0.47), at(0.5, 0.70)], stroke);
            painter.circle_filled(at(0.5, 0.32), 0.06 * area.width(), color);
        }
        Icon::Download => {
            painter.line_segment([at(0.5, 0.14), at(0.5, 0.62)], stroke);
            painter.add(Shape::line(vec![at(0.29, 0.42), at(0.5, 0.63), at(0.71, 0.42)], stroke));
            painter.line_segment([at(0.18, 0.84), at(0.82, 0.84)], stroke);
        }
        Icon::Keep => {
            painter.circle_stroke(at(0.5, 0.5), 0.5 * (area.width() - stroke.width), stroke);
            down_arrow(painter, area, stroke);
        }
        Icon::Down => {
            painter.add(Shape::line(vec![at(0.22, 0.38), at(0.50, 0.66), at(0.78, 0.38)], stroke));
        }
        Icon::AddTo => {
            for (y, right) in [(0.22, 0.86), (0.48, 0.86), (0.74, 0.46)] {
                painter.line_segment([at(0.12, y), at(right, y)], stroke);
            }
            painter.line_segment([at(0.74, 0.60), at(0.74, 0.92)], stroke);
            painter.line_segment([at(0.58, 0.76), at(0.90, 0.76)], stroke);
        }
        Icon::Pen => {
            let body = vec![at(0.16, 0.84), at(0.21, 0.63), at(0.67, 0.17), at(0.83, 0.33), at(0.37, 0.79)];
            painter.add(Shape::closed_line(body, stroke));
            painter.line_segment([at(0.56, 0.28), at(0.72, 0.44)], stroke);
        }
        Icon::Trash => {
            painter.line_segment([at(0.16, 0.26), at(0.84, 0.26)], stroke);
            painter.add(Shape::line(vec![at(0.38, 0.26), at(0.38, 0.14), at(0.62, 0.14), at(0.62, 0.26)], stroke));
            painter.add(Shape::line(vec![at(0.25, 0.26), at(0.29, 0.86), at(0.71, 0.86), at(0.75, 0.26)], stroke));
            painter.line_segment([at(0.43, 0.42), at(0.44, 0.70)], stroke);
            painter.line_segment([at(0.57, 0.42), at(0.56, 0.70)], stroke);
        }
        Icon::Leave => {
            let door = [(0.40, 0.84), (0.24, 0.84), (0.16, 0.76), (0.16, 0.24), (0.24, 0.16), (0.40, 0.16)];
            painter.add(Shape::line(door.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
            painter.line_segment([at(0.40, 0.50), at(0.84, 0.50)], stroke);
            painter.add(Shape::line(vec![at(0.66, 0.32), at(0.84, 0.50), at(0.66, 0.68)], stroke));
        }
        Icon::Minimize => {
            painter.line_segment([at(0.0, 0.5), at(1.0, 0.5)], thin);
        }
        Icon::Maximize => {
            painter.rect_stroke(Rect::from_min_max(at(0.0, 0.0), at(1.0, 1.0)), 1.0, thin, StrokeKind::Inside);
        }
        Icon::Restore => {
            painter.rect_stroke(Rect::from_min_max(at(0.0, 0.22), at(0.78, 1.0)), 1.0, thin, StrokeKind::Inside);
            painter.add(Shape::line(
                vec![at(0.22, 0.22), at(0.22, 0.0), at(1.0, 0.0), at(1.0, 0.78), at(0.78, 0.78)],
                thin,
            ));
        }
        Icon::Close => {
            painter.line_segment([at(0.0, 0.0), at(1.0, 1.0)], thin);
            painter.line_segment([at(1.0, 0.0), at(0.0, 1.0)], thin);
        }
    }
}

/// Panah ke bawah di dalam lingkaran selebar `area`.
fn down_arrow(painter: &Painter, area: Rect, stroke: Stroke) {
    let at = |x: f32, y: f32| pos2(area.left() + x * area.width(), area.top() + y * area.height());
    painter.line_segment([at(0.5, 0.27), at(0.5, 0.70)], stroke);
    painter.add(Shape::line(vec![at(0.32, 0.54), at(0.5, 0.72), at(0.68, 0.54)], stroke));
}

/// Titik-titik tepi hati di dalam `area`, dari rumus hati yang biasa.
fn heart_points(area: Rect) -> Vec<Pos2> {
    const STEPS: usize = 48;
    (0..STEPS)
        .map(|step| {
            let angle = step as f32 / STEPS as f32 * TAU;
            let x = 16.0 * angle.sin().powi(3);
            let y = 13.0 * angle.cos() - 5.0 * (2.0 * angle).cos() - 2.0 * (3.0 * angle).cos() - (4.0 * angle).cos();
            // x dari -16 sampai 16, y dari -17 sampai sekitar 12.
            let left = 0.5 + x / 16.0 * 0.42;
            let top = 0.13 + (12.0 - y) / 29.0 * 0.76;
            pos2(area.left() + left * area.width(), area.top() + top * area.height())
        })
        .collect()
}

/// Garis tepi hati, digambar sebagai dua belahan dari lekuk atas ke ujung
/// bawah. Satu garis tertutup akan memberi taji panjang di lekuk dan ujungnya.
fn heart_outline(painter: &Painter, points: &[Pos2], stroke: Stroke) {
    let half = points.len() / 2;
    painter.add(Shape::line(points[..=half].to_vec(), stroke));
    let mut left = points[half..].to_vec();
    left.push(points[0]);
    painter.add(Shape::line(left, stroke));
}

/// Tombol hati untuk menyukai lagu. Penuh dan berwarna aksen kalau lagunya
/// disukai.
pub fn heart_button(ui: &mut Ui, rect: Rect, id: Id, liked: bool, label: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    // Hati yang diklik membesar sesaat lalu kembali.
    let now = ui.input(|input| input.time);
    if response.clicked() {
        ui.ctx().data_mut(|data| data.insert_temp(id.with("klik"), now));
    }
    let clicked_at = ui.ctx().data(|data| data.get_temp::<f64>(id.with("klik")));
    let pop = clicked_at.map_or(1.0, |at| crate::gerak::linear(ui.ctx(), at, crate::gerak::POP));
    let swell = 1.0 + 0.32 * (pop * PI).sin();
    let lit = halo(ui.painter(), rect, &response);
    let area = Rect::from_center_size(rect.center(), Vec2::splat(rect.width().min(rect.height()) * 0.52 * swell));
    let (icon, color) = match (liked, lit) {
        (true, _) => (Icon::HeartFilled, theme::accent()),
        (false, true) => (Icon::Heart, theme::strong()),
        (false, false) => (Icon::Heart, theme::muted()),
    };
    paint_icon(ui.painter(), area, icon, color);
    hint(response.on_hover_cursor(CursorIcon::PointingHand), label)
}

/// Lingkaran samar di belakang tombol yang ditunjuk atau sedang dipakai.
/// Benar kalau tombolnya begitu.
fn halo(painter: &Painter, rect: Rect, response: &Response) -> bool {
    let radius = rect.width().min(rect.height()) / 2.0;
    let lit = response.hovered() || response.has_focus();
    if lit {
        painter.circle_filled(rect.center(), radius, theme::veil(18));
    }
    if response.has_focus() {
        painter.circle_stroke(rect.center(), radius + 1.5, Stroke::new(1.5, theme::strong()));
    }
    lit
}

/// Nama tombol untuk menyimpan lagu offline.
pub const KEEP: &str = "Simpan offline";

/// Tombol untuk menyimpan lagu offline, membatalkannya, atau membuka menunya
/// kalau lagunya sudah tersimpan.
pub fn keep_button(ui: &mut Ui, rect: Rect, id: Id, kept: Kept) -> Response {
    let label = match kept {
        Kept::No => KEEP,
        Kept::Waiting | Kept::Saving(_) => "Batal simpan offline",
        Kept::Yes => "Tersimpan offline",
    };
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let lit = halo(ui.painter(), rect, &response);
    // Lingkarannya terisi halus walaupun lagunya datang sepotong demi sepotong.
    let kept = match kept {
        Kept::Saving(part) => Kept::Saving(ui.ctx().animate_value_with_time(id.with("isi"), part, 0.3)),
        kept => kept,
    };
    let area = Rect::from_center_size(rect.center(), Vec2::splat(rect.width().min(rect.height()) * 0.52));
    paint_kept(ui, area, kept, if lit { theme::strong() } else { theme::muted() });
    hint(response.on_hover_cursor(CursorIcon::PointingHand), label)
}

/// Tanda kecil di depan nama penyanyi untuk lagu yang tersimpan offline atau
/// yang sedang disimpan.
pub fn keep_mark(ui: &mut Ui, kept: Kept) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(13.0), Sense::hover());
    let label = if kept == Kept::Yes { "Tersimpan offline" } else { "Sedang disimpan offline" };
    response.widget_info(|| WidgetInfo::labeled(Role::Image, true, label));
    paint_kept(ui, rect, kept, theme::muted());
}

/// Panah ke bawah di dalam lingkaran. Selama lagunya disimpan, tepi
/// lingkarannya terisi searah jarum jam. Setelah tersimpan, seluruh
/// lingkarannya berwarna aksen. `ink` warnanya sebelum itu.
fn paint_kept(ui: &Ui, area: Rect, kept: Kept, ink: Color32) {
    let painter = ui.painter();
    let width = (area.width() * 0.095).clamp(1.4, 2.4);
    let part = match kept {
        Kept::No => return paint_icon(painter, area, Icon::Keep, ink),
        Kept::Yes => {
            painter.circle_filled(area.center(), area.width() / 2.0, theme::accent());
            return down_arrow(painter, area, Stroke::new(width, theme::on_accent()));
        }
        Kept::Waiting => 0.0,
        Kept::Saving(part) => part.clamp(0.0, 1.0),
    };
    let radius = (area.width() - width) / 2.0;
    painter.circle_stroke(area.center(), radius, Stroke::new(width, theme::veil(56)));
    down_arrow(painter, area, Stroke::new(width, ink));
    if let Kept::Saving(_) = kept {
        let steps = (part * 40.0).ceil() as usize;
        let points = (0..=steps)
            .map(|step| {
                let angle = (part * step as f32 / steps.max(1) as f32 - 0.25) * TAU;
                area.center() + radius * vec2(angle.cos(), angle.sin())
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(width, theme::accent_text())));
        ui.ctx().request_repaint_after(Duration::from_millis(120));
    }
}

/// Tiga perempat lingkaran yang berputar, tanda sesuatu sedang dimuat. Digambar
/// sekitar 30 kali sedetik.
pub fn spin(ui: &Ui, center: Pos2, radius: f32, color: Color32) {
    let turn = (ui.input(|input| input.time) * 0.9).fract() as f32;
    let points = (0..=24)
        .map(|step| {
            let angle = (turn + 0.75 * step as f32 / 24.0) * TAU;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    ui.painter().add(Shape::line(points, Stroke::new(2.2, color)));
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

/// Lingkaran berputar selebar `size`, di sebelah atau di atas tulisannya.
pub fn spinner(ui: &mut Ui, size: f32) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    response.widget_info(|| WidgetInfo::new(Role::ProgressIndicator));
    if ui.is_rect_visible(rect) {
        spin(ui, rect.center(), size / 2.0 - 2.0, theme::accent_text());
    }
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
    /// Bidang aksen yang bercahaya, untuk tindakan utama di sebuah halaman.
    Primary,
    /// Tembus pandang, untuk tindakan pendamping.
    Quiet,
    /// Bergaris tepi saja, untuk tindakan pendamping di atas gambar.
    Outline,
    /// Merah, untuk menghapus sesuatu yang tidak bisa dikembalikan.
    Danger,
}

pub const PILL_HEIGHT: f32 = 42.0;
/// Jarak dari tepi tombol lonjong ke isinya, sisi ikonnya, dan jarak ikon itu
/// ke tulisannya.
const PILL_SIDE: f32 = 22.0;
const PILL_ICON: f32 = 15.0;
const PILL_ICON_GAP: f32 = 9.0;

/// Lebar [`pill_button`] dengan ikon dan tulisan ini.
pub fn pill_width(ui: &Ui, icon: Option<Icon>, label: &str) -> f32 {
    let text = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(14.5), theme::strong()).size().x;
    let icon = if icon.is_some() { PILL_ICON + PILL_ICON_GAP } else { 0.0 };
    (text + icon + 2.0 * PILL_SIDE).ceil()
}

/// Tombol lonjong bertulisan, dengan ikon di depannya kalau ada. `name`
/// dibacakan pembaca layar, dan harus memuat tulisan tombolnya.
pub fn pill_button(ui: &mut Ui, icon: Option<Icon>, label: &str, name: &str, look: PillLook) -> Response {
    let ink = match look {
        PillLook::Primary => theme::on_accent(),
        PillLook::Danger => theme::WHITE,
        PillLook::Quiet | PillLook::Outline => theme::strong(),
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(14.5), ink);
    let size = vec2(pill_width(ui, icon, label), PILL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), name));

    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.is_pointer_button_down_on();
        let painter = ui.painter();
        let radius = PILL_HEIGHT / 2.0;
        match look {
            PillLook::Primary => {
                paint::glow(painter, rect, radius, theme::accent().gamma_multiply(if lit { 0.55 } else { 0.35 }), 24);
                paint::accent(painter, rect, radius, 1.0);
                if lit {
                    painter.rect_filled(rect, radius, theme::on_accent().gamma_multiply(0.09));
                }
            }
            PillLook::Quiet => {
                painter.rect_filled(rect, radius, theme::veil(if lit { 34 } else { 18 }));
            }
            PillLook::Outline => {
                if lit {
                    painter.rect_filled(rect, radius, theme::veil(20));
                }
                let edge = Stroke::new(1.5, theme::veil(if lit { 200 } else { 120 }));
                painter.rect_stroke(rect, radius, edge, StrokeKind::Inside);
            }
            PillLook::Danger => {
                painter.rect_filled(rect, radius, theme::danger());
                if lit {
                    painter.rect_filled(rect, radius, Color32::from_white_alpha(26));
                }
            }
        }
        if response.has_focus() {
            let ring = Stroke::new(2.0, theme::strong());
            painter.rect_stroke(rect.expand(2.5), radius + 2.5, ring, StrokeKind::Middle);
        }
        let mut left = rect.left() + PILL_SIDE;
        if let Some(icon) = icon {
            let area = Rect::from_min_size(pos2(left, rect.center().y - PILL_ICON / 2.0), Vec2::splat(PILL_ICON));
            paint_icon(painter, area, icon, ink);
            left += PILL_ICON + PILL_ICON_GAP;
        }
        painter.galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, ink);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu tujuan di menu samping. `active` benar untuk halaman yang sedang
/// dibuka.
///
/// `named` seberapa tampak namanya, dari 0 sampai 1. Tanpa nama, yang tersisa
/// ikonnya, dan namanya muncul saat ditunjuk.
pub fn nav_item(ui: &mut Ui, icon: Icon, label: &str, active: bool, named: f32) -> Response {
    const HEIGHT: f32 = 42.0;
    const ICON: f32 = 19.0;

    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));

    let painter = ui.painter();
    let lit = response.hovered() || response.has_focus();
    // Sorotan halaman yang terbuka digambar pemanggil, supaya bisa bergeser
    // antar tombol. Di sini hanya latar saat ditunjuk.
    let lighting = ui.ctx().animate_bool_with_time(response.id.with("sorot"), lit && !active, crate::gerak::SHIFT);
    if lighting > 0.0 {
        painter.rect_filled(rect, 12, theme::veil((12.0 * lighting) as u8));
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 12, Stroke::new(1.5, theme::accent_text()), StrokeKind::Inside);
    }

    let color = match (active, lit) {
        (true, _) | (false, true) => theme::strong(),
        (false, false) => theme::muted(),
    };
    let area = Rect::from_min_size(pos2(rect.left() + 16.0, rect.center().y - ICON / 2.0), Vec2::splat(ICON));
    paint_icon(painter, area, icon, color);
    if named > 0.0 {
        let font = if active { theme::semibold(14.5) } else { theme::regular(14.5) };
        let ink = color.gamma_multiply(named);
        painter.text(pos2(area.right() + 14.0, rect.center().y), Align2::LEFT_CENTER, label, font, ink);
    }

    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if named < 1.0 { named_beside(response, label) } else { response }
}

/// Nama tombol yang hanya berupa ikon, muncul di kanannya saat ditunjuk.
pub fn named_beside(response: Response, label: &str) -> Response {
    let mut tooltip = Tooltip::for_enabled(&response).gap(10.0);
    tooltip.popup = tooltip.popup.align(RectAlign::RIGHT);
    tooltip.show(|ui| ui.label(label));
    response
}

/// Jarak isi baris pengaturan dari tepi kiri dan kanannya.
const ROW_SIDE: f32 = 20.0;

/// Latar, judul, dan keterangan satu baris pengaturan, dengan ruang selebar
/// `control` di kanannya.
fn setting_base(ui: &mut Ui, title: &str, detail: &str, control: f32, sense: Sense) -> (Rect, Response) {
    let width = ui.available_width();
    let text_width = (width - control - 3.0 * ROW_SIDE).max(120.0);
    let painter = ui.painter().clone();
    let heading = painter.layout(title.to_owned(), theme::semibold(15.0), theme::strong(), text_width);
    let note = painter.layout(detail.to_owned(), theme::regular(13.0), theme::muted(), text_width);
    let note_height = if detail.is_empty() { 0.0 } else { 4.0 + note.size().y };
    let height = (heading.size().y + note_height + 2.0 * 16.0).max(64.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    if !ui.is_rect_visible(rect) {
        return (rect, response);
    }
    let lit = sense.senses_click() && (response.hovered() || response.has_focus());
    painter.rect_filled(rect, 14, theme::veil(if lit { 14 } else { 8 }));
    if response.has_focus() {
        painter.rect_stroke(rect, 14, Stroke::new(1.5, theme::accent_text()), StrokeKind::Inside);
    }
    let texts_top = rect.center().y - (heading.size().y + note_height) / 2.0;
    let note_top = texts_top + heading.size().y + 4.0;
    painter.galley(pos2(rect.left() + ROW_SIDE, texts_top), heading, theme::strong());
    painter.galley(pos2(rect.left() + ROW_SIDE, note_top), note, theme::muted());
    (rect, response)
}

/// Satu pilihan nyala atau mati: judul dan keterangannya di kiri, sakelar di
/// kanan. Seluruh barisnya bisa diklik.
pub fn switch_row(ui: &mut Ui, title: &str, detail: &str, on: bool) -> Response {
    const SWITCH: Vec2 = vec2(44.0, 24.0);

    let (rect, response) = setting_base(ui, title, detail, SWITCH.x, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, title));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(detail));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    let switch = Rect::from_center_size(pos2(rect.right() - ROW_SIDE - SWITCH.x / 2.0, rect.center().y), SWITCH);
    let radius = SWITCH.y / 2.0;
    if on {
        painter.rect_filled(switch, radius, theme::accent());
    } else {
        painter.rect_filled(switch, radius, theme::veil(46));
    }
    let knob_x = if on { switch.right() - radius } else { switch.left() + radius };
    let knob = if on { theme::on_accent() } else { theme::WHITE };
    painter.circle_filled(pos2(knob_x, switch.center().y), radius - 3.0, knob);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Baris pengaturan dengan kendali lain di kanannya. Mengembalikan letak
/// barisnya dan ruang untuk kendali berukuran `control`.
pub fn control_row(ui: &mut Ui, title: &str, detail: &str, control: Vec2) -> (Rect, Rect) {
    let (rect, response) = setting_base(ui, title, detail, control.x, Sense::hover());
    response.widget_info(|| {
        let text = if detail.is_empty() { title.to_owned() } else { format!("{title}. {detail}") };
        WidgetInfo::labeled(Role::Label, true, text)
    });
    let center = pos2(rect.right() - ROW_SIDE - control.x / 2.0, rect.center().y);
    (rect, Rect::from_center_size(center, control))
}

/// Tombol yang menampilkan pilihan sekarang dan membuka daftar pilihan lain.
/// `name` dibacakan pembaca layar.
pub fn dropdown(ui: &mut Ui, rect: Rect, id: Id, value: &str, name: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter();
    painter.rect_filled(rect, 12, theme::veil(if lit { 30 } else { 18 }));
    if response.has_focus() {
        painter.rect_stroke(rect, 12, Stroke::new(1.5, theme::accent_text()), StrokeKind::Inside);
    }
    let arrow = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(12.0));
    paint_icon(painter, arrow, Icon::Down, theme::muted());
    let at = pos2(rect.left() + 14.0, rect.center().y);
    let clipped = painter.with_clip_rect(rect.with_max_x(arrow.left() - 4.0).intersect(painter.clip_rect()));
    clipped.text(at, Align2::LEFT_CENTER, value, theme::semibold(13.5), theme::text());
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Keadaan sebuah [`chip`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChipState {
    Off,
    On,
    /// Menyala, dan isinya masih dimuat.
    Busy,
    /// Menyala, tetapi isinya gagal dimuat.
    Failed,
}

/// Lebar [`chip`] bertulisan `label`.
pub fn chip_width(ui: &Ui, label: &str) -> f32 {
    ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(13.0), Color32::PLACEHOLDER).size().x + 28.0
}

/// Sakelar kecil berbentuk lonjong bertulisan `label`. `hint` muncul saat
/// ditunjuk, kalau tidak kosong.
pub fn chip(ui: &mut Ui, label: &str, state: ChipState, hint: &str) -> Response {
    const HEIGHT: f32 = 30.0;
    let (rect, response) = ui.allocate_exact_size(vec2(chip_width(ui, label), HEIGHT), Sense::click());
    let on = state != ChipState::Off;
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, label));
    let lit = response.hovered() || response.has_focus();
    let radius = HEIGHT / 2.0;
    let painter = ui.painter();
    let ink = match state {
        ChipState::On | ChipState::Busy => {
            painter.rect_filled(rect, radius, theme::accent());
            if lit {
                painter.rect_filled(rect, radius, theme::on_accent().gamma_multiply(0.1));
            }
            theme::on_accent()
        }
        ChipState::Off | ChipState::Failed => {
            let ink = if state == ChipState::Off { theme::strong().gamma_multiply(0.8) } else { theme::warn() };
            painter.rect_filled(rect, radius, theme::veil(if lit { 30 } else { 14 }));
            if state == ChipState::Failed {
                painter.rect_stroke(rect, radius, Stroke::new(1.0, ink.gamma_multiply(0.7)), StrokeKind::Inside);
            }
            ink
        }
    };
    if response.has_focus() {
        painter.rect_stroke(rect.expand(2.0), radius + 2.0, Stroke::new(1.5, theme::strong()), StrokeKind::Middle);
    }
    if state == ChipState::Busy {
        // Tulisannya tetap di tempat, jadi lebar tombolnya tidak berubah.
        painter.text(rect.center(), Align2::CENTER_CENTER, label, theme::semibold(13.0), ink.gamma_multiply(0.45));
        spin(ui, rect.center(), 7.0, ink);
    } else {
        painter.text(rect.center(), Align2::CENTER_CENTER, label, theme::semibold(13.0), ink);
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if hint.is_empty() { response } else { response.on_hover_text(hint) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChoiceLook<'a> {
    /// Nilai sebuah pengaturan, yang disorot warna utama. Isinya nama
    /// pengaturan itu, untuk pembaca layar.
    Setting(&'a str),
    /// Tab di atas isinya, yang disorot tembus pandang.
    Tabs,
}

/// Pilihan berjajar di satu lonjong, untuk dua atau tiga kemungkinan.
/// Mengembalikan urutan pilihan yang diklik.
pub fn choices(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    look: ChoiceLook<'_>,
    options: &[&str],
    selected: usize,
) -> Option<usize> {
    let (fill, chosen, other, points) = match look {
        ChoiceLook::Setting(_) => (theme::accent(), theme::on_accent(), theme::muted(), 13.0),
        ChoiceLook::Tabs => (theme::veil(40), theme::strong(), theme::strong().gamma_multiply(0.6), 14.0),
    };
    let radius = rect.height() / 2.0;
    ui.painter().rect_filled(rect, radius, theme::veil(16));
    let width = rect.width() / options.len().max(1) as f32;
    let mut clicked = None;
    let place =
        |index: f32| Rect::from_min_size(pos2(rect.left() + index * width, rect.top()), vec2(width, rect.height()));
    // Sorotan pilihan bergeser ke pilihan yang baru.
    let mark = ui.ctx().animate_value_with_time(id.with("sorot"), selected as f32, crate::gerak::SHIFT);
    ui.painter().rect_filled(place(mark).shrink(3.0), radius - 3.0, fill);
    for (index, option) in options.iter().enumerate() {
        let area = place(index as f32);
        let active = index == selected;
        let response = ui.interact(area, id.with(index), Sense::click());
        response.widget_info(|| match look {
            ChoiceLook::Setting(title) => {
                WidgetInfo::selected(Role::RadioButton, true, active, format!("{title}: {option}"))
            }
            ChoiceLook::Tabs => WidgetInfo::selected(Role::Button, true, active, *option),
        });
        let lit = response.hovered() || response.has_focus();
        let ink = match (active, lit) {
            (true, _) => chosen,
            (false, true) => theme::strong(),
            (false, false) => other,
        };
        if response.has_focus() {
            ui.painter().rect_stroke(
                area.shrink(2.0),
                radius - 2.0,
                Stroke::new(1.5, theme::strong()),
                StrokeKind::Inside,
            );
        }
        ui.painter().text(area.center(), Align2::CENTER_CENTER, option, theme::semibold(points), ink);
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !active {
            clicked = Some(index);
        }
    }
    clicked
}

/// Batang geser tegak untuk satu pita equalizer. Nilainya dalam dB, dari
/// `-limit` sampai `limit`, dengan nol di tengah.
pub struct Fader<'a> {
    pub id: Id,
    /// Nama yang dibacakan pembaca layar.
    pub label: &'a str,
    pub value: f32,
    pub limit: f32,
    pub enabled: bool,
}

impl Fader<'_> {
    /// Menggambar batangnya di `rect`. Mengembalikan nilai baru kalau
    /// digeser, diklik, atau diubah dengan tombol panah. Klik dua kali
    /// mengembalikannya ke nol.
    pub fn show(self, ui: &mut Ui, rect: Rect) -> Option<f32> {
        let sense = if self.enabled { Sense::click_and_drag() } else { Sense::hover() };
        let response = ui.interact(rect, self.id, sense);
        let value = self.value.clamp(-self.limit, self.limit);
        response.widget_info(|| WidgetInfo::slider(self.enabled, f64::from(value), self.label));
        let track = Rect::from_center_size(rect.center(), vec2(TRACK, (rect.height() - 2.0 * KNOB).max(1.0)));
        let half = track.height() / 2.0;
        let y_of = |value: f32| track.center().y - value / self.limit * half;

        let mut changed = None;
        if self.enabled {
            if response.double_clicked() {
                changed = Some(0.0);
            } else if (response.is_pointer_button_down_on() || response.drag_stopped())
                && let Some(at) = response.interact_pointer_pos()
            {
                // Dibulatkan ke setengah dB, supaya nol mudah dicapai.
                let raw = (track.center().y - at.y) / half * self.limit;
                changed = Some((raw * 2.0).round() / 2.0);
            }
            if response.has_focus() {
                let filter = EventFilter { vertical_arrows: true, ..Default::default() };
                ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
                let (up, down) = ui.input(|input| (input.key_pressed(Key::ArrowUp), input.key_pressed(Key::ArrowDown)));
                if up != down {
                    changed = Some(value + if up { 0.5 } else { -0.5 });
                }
            }
        }
        let changed = changed.map(|value| value.clamp(-self.limit, self.limit)).filter(|next| *next != value);

        let shown = changed.unwrap_or(value);
        let active = self.enabled && (response.hovered() || response.has_focus());
        let painter = ui.painter();
        painter.rect_filled(track, TRACK / 2.0, theme::veil(30));
        painter.hline(
            track.center().x - 7.0..=track.center().x + 7.0,
            track.center().y,
            Stroke::new(1.0, theme::veil(60)),
        );
        let (ink, knob_ink) = if self.enabled {
            (theme::accent(), if theme::current().dark { theme::WHITE } else { theme::accent() })
        } else {
            (theme::veil(70), theme::muted().gamma_multiply(0.6))
        };
        let (from, to) = (y_of(0.0).min(y_of(shown)), y_of(0.0).max(y_of(shown)));
        painter.rect_filled(Rect::from_min_max(pos2(track.left(), from), pos2(track.right(), to)), TRACK / 2.0, ink);
        let knob = pos2(track.center().x, y_of(shown));
        if active {
            paint::glow(painter, Rect::from_center_size(knob, Vec2::splat(2.0 * KNOB)), KNOB, theme::accent(), 12);
        }
        painter.circle_filled(knob, KNOB, knob_ink);
        if response.has_focus() {
            painter.circle_stroke(knob, KNOB + 3.5, Stroke::new(2.0, theme::strong()));
        }
        if self.enabled {
            response.on_hover_cursor(CursorIcon::ResizeVertical);
        }
        changed
    }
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
    (side * 0.06).clamp(6.0, 18.0)
}

/// Jari-jari sudut sampul berbentuk `shape` di `rect`.
pub fn radius_of(rect: Rect, shape: CoverShape) -> f32 {
    let side = rect.width().min(rect.height());
    match shape {
        CoverShape::Square => cover_radius(side),
        CoverShape::Round => side / 2.0,
    }
}

/// Bidang polos dengan ikon, selama gambar belum ada.
fn placeholder(painter: &Painter, rect: Rect, radius: f32, shape: CoverShape) {
    painter.rect_filled(rect, radius, theme::surface());
    let glyph = if shape == CoverShape::Round { Icon::Person } else { Icon::Note };
    let side = rect.width().min(rect.height());
    let area = Rect::from_center_size(rect.center(), Vec2::splat(side * 0.4));
    paint_icon(painter, area, glyph, theme::surface_high());
}

/// Menggambar sampul atau foto persegi di `rect`. Selama gambarnya belum ada,
/// yang tampil bidang polos dengan ikon.
pub fn cover(ui: &Ui, images: &mut Images, rect: Rect, url: Option<&str>, shape: CoverShape) {
    rounded_cover(ui, images, rect, url, shape, radius_of(rect, shape));
}

/// Seperti [`cover`], dengan sudut sebesar `radius`.
pub fn rounded_cover(ui: &Ui, images: &mut Images, rect: Rect, url: Option<&str>, shape: CoverShape, radius: f32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    // Sampul diletakkan pas di piksel layar, dan gambarnya dibuat seukuran
    // itu, jadi tiap titik gambar jatuh tepat di satu piksel.
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    let shown = url.and_then(|url| images.shown(url, rect.width().max(rect.height())));
    if shown.is_none_or(|shown| shown.opacity < 1.0) {
        placeholder(ui.painter(), rect, radius, shape);
    }
    if let Some(shown) = shown {
        let uv = paint::covering_uv(shown.size, rect.size());
        paint::texture(ui.painter(), rect, radius, shown.id, uv, Color32::WHITE.gamma_multiply(shown.opacity));
    }
}

/// Gambar playlist dari sampul lagu-lagunya: empat sampul dalam kotak dua kali
/// dua, atau satu sampul kalau hanya itu yang ada.
pub fn mosaic(ui: &Ui, images: &mut Images, rect: Rect, covers: &[&str]) {
    let &[top_left, top_right, bottom_left, bottom_right] = covers else {
        return cover(ui, images, rect, covers.first().copied(), CoverShape::Square);
    };
    if !ui.is_rect_visible(rect) {
        return;
    }
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    // Hanya sudut luarnya yang membulat, dan pertemuannya pas di piksel.
    let radius = radius_of(rect, CoverShape::Square).round() as u8;
    let none = CornerRadius::ZERO;
    let middle = rect.center().round_to_pixels(ui.pixels_per_point());
    let quarters = [
        (top_left, Rect::from_min_max(rect.min, middle), CornerRadius { nw: radius, ..none }),
        (
            top_right,
            Rect::from_min_max(pos2(middle.x, rect.top()), pos2(rect.right(), middle.y)),
            CornerRadius { ne: radius, ..none },
        ),
        (
            bottom_left,
            Rect::from_min_max(pos2(rect.left(), middle.y), pos2(middle.x, rect.bottom())),
            CornerRadius { sw: radius, ..none },
        ),
        (bottom_right, Rect::from_min_max(middle, rect.max), CornerRadius { se: radius, ..none }),
    ];
    ui.painter().rect_filled(rect, radius, theme::surface());
    for (url, area, corners) in quarters {
        if let Some(shown) = images.shown(url, area.width().max(area.height())) {
            let uv = paint::covering_uv(shown.size, area.size());
            paint::texture(ui.painter(), area, corners, shown.id, uv, Color32::WHITE.gamma_multiply(shown.opacity));
        }
    }
}

/// Foto akun yang bulat. Tanpa foto, yang tampil huruf pertama namanya.
pub fn avatar(ui: &Ui, images: &mut Images, rect: Rect, url: Option<&str>, name: &str) {
    if url.is_some() {
        return cover(ui, images, rect, url, CoverShape::Round);
    }
    let painter = ui.painter();
    painter.circle_filled(rect.center(), rect.width() / 2.0, theme::surface_high());
    match name.trim().chars().next() {
        Some(letter) => {
            let font = theme::semibold(rect.height() * 0.42);
            let text = letter.to_uppercase().to_string();
            painter.text(rect.center(), Align2::CENTER_CENTER, text, font, theme::text());
        }
        None => {
            let area = Rect::from_center_size(rect.center(), rect.size() * 0.5);
            paint_icon(painter, area, Icon::Person, theme::text());
        }
    }
}

/// Seperti [`cover`], untuk gambar yang tidak dipotong persegi: gambar video
/// dan foto lebar penyanyi. Gambar mengisi `rect` dan kelebihannya dipotong.
pub fn wide_cover(ui: &Ui, images: &mut Images, rect: Rect, url: Option<&str>, radius: f32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let rect = rect.round_to_pixels(ui.pixels_per_point());
    // Gambarnya dibuat tepat cukup untuk menutupi bidang ini.
    let shown = url.and_then(|url| images.whole(url, rect.size()));
    if shown.is_none_or(|shown| shown.opacity < 1.0) {
        placeholder(ui.painter(), rect, radius, CoverShape::Square);
    }
    if let Some(shown) = shown {
        let uv = paint::covering_uv(shown.size, rect.size());
        paint::texture(ui.painter(), rect, radius, shown.id, uv, Color32::WHITE.gamma_multiply(shown.opacity));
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

const KNOB: f32 = 6.5;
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
        let active = held.is_some() || response.hovered() || response.has_focus();
        let painter = ui.painter();
        let track = if active { track.expand2(vec2(0.0, 1.0)) } else { track };
        let radius = track.height() / 2.0;
        let x_at = |value: f32| track.left() + value * track.width();
        let part = |upto: f32| Rect::from_min_max(track.min, pos2(x_at(upto).max(track.left() + 0.01), track.bottom()));

        painter.rect_filled(track, radius, theme::veil(30));
        if let Some(buffered) = self.buffered {
            painter.rect_filled(part(buffered.clamp(0.0, 1.0)), radius, theme::veil(28));
        }
        if !self.enabled {
            // Batang yang tidak bisa digeser tetap menunjukkan nilainya, redup
            // dan tanpa pegangan.
            painter.rect_filled(part(shown), radius, theme::veil(90));
        } else if shown > 0.0 {
            paint::accent(painter, part(shown), radius, 1.0);
        }
        if self.enabled && active {
            let knob = pos2(x_at(shown), track.center().y);
            paint::glow(painter, Rect::from_center_size(knob, Vec2::splat(2.0 * KNOB)), KNOB, theme::accent(), 12);
            painter.circle_filled(knob, KNOB, if theme::current().dark { theme::WHITE } else { theme::accent() });
            if response.has_focus() {
                painter.circle_stroke(knob, KNOB + 3.5, Stroke::new(2.0, theme::strong()));
            }
        }

        if self.enabled {
            response.on_hover_cursor(CursorIcon::PointingHand);
        }
        BarOutput { held, chosen }
    }
}
