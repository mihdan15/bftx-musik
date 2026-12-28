//! Cat yang tidak ada di egui: bidang aksen, gambar yang memudar ke latar,
//! cahaya berwarna di bawah sampul, gambar yang mengisi bidang tanpa gepeng,
//! dan batang yang naik turun untuk lagu yang sedang diputar.
//!
//! Pudar digambar dengan tekstur kecil yang direntangkan, jadi murah: satu
//! bidang per pudar, berapa pun besarnya.

use egui::emath::GuiRounding as _;
use egui::epaint::{RectShape, Shadow};
use egui::{
    Color32, ColorImage, Context, CornerRadius, Id, Painter, Rect, TextureHandle, TextureId, TextureOptions, Vec2, pos2,
};

use crate::{logo, theme};

/// Seluruh tekstur, dari sudut kiri atas sampai sudut kanan bawah.
pub const WHOLE: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// Tekstur yang dipakai berulang. Dibuat sekali per jendela.
#[derive(Clone)]
struct Paints {
    /// Putih yang pekat di kiri dan bening di kanan.
    across: TextureHandle,
    /// Putih yang pekat di atas dan bening di bawah.
    down: TextureHandle,
}

impl Paints {
    fn new(ctx: &Context) -> Paints {
        const STEPS: usize = 256;
        let ramp = |resolution: [usize; 2], color: &dyn Fn(f32) -> Color32| {
            let pixels = (0..STEPS).map(|step| color(step as f32 / (STEPS - 1) as f32)).collect();
            ColorImage::new(resolution, pixels)
        };
        // Landai di kedua ujung, supaya batas pudarnya tidak terlihat.
        let fading = |t: f32| {
            let remaining = 1.0 - t * t * (3.0 - 2.0 * t);
            Color32::from_white_alpha((remaining * 255.0).round() as u8)
        };
        let load = |name: &str, image: ColorImage| ctx.load_texture(name, image, TextureOptions::LINEAR);
        Paints {
            across: load("bftx-pudar-mendatar", ramp([STEPS, 1], &fading)),
            down: load("bftx-pudar-menurun", ramp([1, STEPS], &fading)),
        }
    }
}

fn paints(ctx: &Context) -> Paints {
    let id = Id::unique("bftx-musik-cat");
    if let Some(paints) = ctx.data(|data| data.get_temp::<Paints>(id)) {
        return paints;
    }
    let paints = Paints::new(ctx);
    ctx.data_mut(|data| data.insert_temp(id, paints.clone()));
    paints
}

/// Bidang bertekstur bersudut bulat. `uv` bagian tekstur yang direntangkan ke
/// `rect`, dan `tint` dikalikan ke warnanya.
pub fn texture(painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, id: TextureId, uv: Rect, tint: Color32) {
    painter.add(RectShape::filled(rect, radius, tint).with_texture(id, uv));
}

/// Bidang berwarna aksen. `opacity` 1 memberi aksen pekat.
pub fn accent(painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, opacity: f32) {
    painter.rect_filled(rect, radius, theme::accent().gamma_multiply(opacity.clamp(0.0, 1.0)));
}

/// Bulatan yang mengisi `rect`. Digambar sebagai lingkaran karena bidang
/// bersudut penuh yang lebarnya sama dengan tingginya bergaris kalau warnanya
/// tembus pandang: titik-titik tepinya nyaris berimpit.
pub fn disc(painter: &Painter, rect: Rect, color: Color32) {
    let rect = rect.round_to_pixels(painter.pixels_per_point());
    painter.circle_filled(rect.center(), rect.width().min(rect.height()) / 2.0, color);
}

/// Sisi bidang tempat warna pudar paling pekat.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Left,
    Bottom,
}

/// Warna `color` yang pekat di sisi `side` dan memudar sampai bening di sisi
/// seberangnya.
pub fn fade(painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, color: Color32, side: Side) {
    let paints = paints(painter.ctx());
    let flipped_y = Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0));
    let (id, uv) = match side {
        Side::Left => (paints.across.id(), WHOLE),
        Side::Bottom => (paints.down.id(), flipped_y),
    };
    texture(painter, rect, radius, id, uv, color);
}

/// Cahaya berwarna di bawah `rect`, seperti sampul yang memancarkan warnanya.
/// `blur` dalam titik.
pub fn glow(painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, color: Color32, blur: u8) {
    let shadow = Shadow { offset: [0, (blur / 4) as i8], blur, spread: 0, color };
    let mut shape = shadow.as_shape(rect, radius).with_round_to_pixels(false);
    // Tepi kiri dan kanan bidang persegi yang sudutnya penuh tinggal satu
    // titik, dan karena selisih pembulatan kadang menjadi dua titik yang nyaris
    // berimpit. Cahayanya jadi bergaris di sana. Tepi sepanjang ini cukup untuk
    // memisahkannya sampai ke bagian dalam cahayanya, dan tidak terlihat
    // bedanya.
    let edge = 0.1 + 0.04 * f32::from(blur);
    if (shape.rect.width() - shape.rect.height()).abs() < edge {
        shape.rect.max.y = shape.rect.min.y + shape.rect.width() + edge;
    }
    painter.add(shape);
}

/// Ikon aplikasi di `rect`, digambar pas untuk ukuran pikselnya di layar.
/// Teksturnya dibuat sekali untuk tiap ukuran.
pub fn logo(painter: &Painter, rect: Rect) {
    let (ctx, scale) = (painter.ctx(), painter.pixels_per_point());
    let side = (rect.width() * scale).round() as usize;
    // Lebar dan tingginya sama persis sebanyak piksel ikonnya.
    let size = Vec2::splat(side as f32 / scale);
    let rect = Rect::from_min_size((rect.center() - size / 2.0).round_to_pixels(scale), size);
    let id = Id::unique(("bftx-logo", side));
    let texture = ctx.data(|data| data.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let icon = logo::icon(side);
        let picture = ColorImage::from_rgba_unmultiplied([side, side], &icon.rgba);
        let texture = ctx.load_texture("bftx-logo", picture, TextureOptions::LINEAR);
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    painter.image(texture.id(), rect, WHOLE, Color32::WHITE);
}

/// Bagian gambar berukuran `size` yang mengisi bidang berukuran `target` tanpa
/// gepeng. Kelebihannya dipotong sama banyak di kedua sisi.
pub fn covering_uv(size: Vec2, target: Vec2) -> Rect {
    if size.x <= 0.0 || size.y <= 0.0 || target.x <= 0.0 || target.y <= 0.0 {
        return WHOLE;
    }
    let (source, wanted) = (size.x / size.y, target.x / target.y);
    if source > wanted {
        let kept = wanted / source;
        Rect::from_min_max(pos2((1.0 - kept) / 2.0, 0.0), pos2((1.0 + kept) / 2.0, 1.0))
    } else {
        let kept = source / wanted;
        Rect::from_min_max(pos2(0.0, (1.0 - kept) / 2.0), pos2(1.0, (1.0 + kept) / 2.0))
    }
}

/// Empat batang di `rect` yang naik turun selama lagu diputar, dan diam saat
/// lagu dijeda. `time` waktu egui dalam detik.
pub fn equalizer(painter: &Painter, rect: Rect, color: Color32, time: f64, moving: bool) {
    const BARS: usize = 4;
    const RESTING: [f32; BARS] = [0.45, 0.8, 0.6, 0.35];
    const SPEEDS: [(f64, f64); BARS] = [(7.3, 3.1), (5.9, 8.3), (8.7, 4.4), (6.1, 9.7)];
    let width = rect.width() / (BARS as f32 * 2.0 - 1.0);
    for bar in 0..BARS {
        let height = if moving {
            let (fast, slow) = SPEEDS[bar];
            let phase = bar as f64 * 1.9;
            let wave = 0.5 + 0.3 * (time * fast + phase).sin() + 0.2 * (time * slow + phase * 0.7).sin();
            0.2 + 0.8 * wave.clamp(0.0, 1.0) as f32
        } else {
            RESTING[bar]
        };
        let left = rect.left() + bar as f32 * 2.0 * width;
        let top = rect.bottom() - height * rect.height();
        painter.rect_filled(Rect::from_min_max(pos2(left, top), pos2(left + width, rect.bottom())), width / 2.0, color);
    }
}

#[cfg(test)]
mod tests {
    use egui::vec2;

    use super::*;

    #[test]
    fn the_glow_of_a_round_button_has_no_stripes() {
        let ctx = Context::default();
        // Letak tombolnya jarang pas di piksel.
        for step in 0..400 {
            let step = step as f32;
            let center = pos2(30.0 + (step * 7.3137) % 1500.0, 20.0 + (step * 3.7791) % 900.0);
            let button = Rect::from_center_size(center, Vec2::splat(46.0));
            let mut input = egui::RawInput::default();
            input.viewports.entry(input.viewport_id).or_default().native_pixels_per_point = Some(1.25);
            let mut output = ctx.run_ui(input, |ui| glow(ui.painter(), button, 23.0, Color32::from_gray(90), 22));
            output.textures_delta.clear();
            // Garisnya segitiga di tepi yang memudar, yang arahnya terbalik.
            let mut turns = [0, 0];
            for clipped in ctx.tessellate(output.shapes, 1.25) {
                let egui::epaint::Primitive::Mesh(mesh) = clipped.primitive else { continue };
                for corners in mesh.indices.chunks(3) {
                    let [a, b, c] = [0, 1, 2].map(|corner| mesh.vertices[corners[corner] as usize]);
                    if a.color != b.color || b.color != c.color {
                        let (ab, ac) = (b.pos - a.pos, c.pos - a.pos);
                        turns[usize::from(ab.x * ac.y > ab.y * ac.x)] += 1;
                    }
                }
            }
            assert!(turns[0] == 0 && turns[1] > 20, "{turns:?} di {center:?}");
        }
    }

    #[test]
    fn covering_crops_the_long_side_evenly() {
        // Gambar persegi di bidang melebar: atas dan bawahnya dipotong.
        let uv = covering_uv(vec2(100.0, 100.0), vec2(200.0, 100.0));
        assert_eq!(uv, Rect::from_min_max(pos2(0.0, 0.25), pos2(1.0, 0.75)));
        // Gambar melebar di bidang persegi: kiri dan kanannya dipotong.
        let uv = covering_uv(vec2(160.0, 90.0), vec2(90.0, 90.0));
        assert!((uv.width() - 90.0 / 160.0).abs() < 1e-6);
        assert!((uv.center().x - 0.5).abs() < 1e-6 && uv.height() == 1.0);
        // Ukuran yang tidak masuk akal tidak memotong apa-apa.
        assert_eq!(covering_uv(vec2(0.0, 10.0), vec2(10.0, 10.0)), WHOLE);
    }
}
