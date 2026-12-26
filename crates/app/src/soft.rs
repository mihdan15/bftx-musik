//! Tulisan yang dikaburkan, untuk baris lirik yang tidak sedang dinyanyikan.
//!
//! Tiap baris dikaburkan sekali dalam beberapa tingkat, dari bentuk huruf yang
//! sudah dibuat egui. Sesudah itu kekaburannya diatur dengan mencampur dua
//! tingkat yang berdekatan. Jadi baris yang menajam atau mengabur murah
//! digambar: satu atau dua gambar kecil tiap bingkai, berapa pun kaburnya.

use std::sync::Arc;

use egui::emath::{GuiRounding as _, TSTransform};
use egui::epaint::{Mesh, TextShape, Vertex};
use egui::{Color32, ColorImage, Context, Galley, Painter, Pos2, Rect, Shape, TextureHandle, TextureOptions, pos2};

use crate::sing::Singing;

/// Lebar kabur tiap tingkat, dihitung dari ukuran huruf barisnya. Sebelum
/// tingkat pertama ada tingkat nol, yaitu tulisannya sendiri.
const LEVELS: [f32; 3] = [0.045, 0.095, 0.17];
/// Kekaburan paling besar yang bisa diminta.
pub const MOST: f32 = LEVELS.len() as f32;
/// Gambar kaburnya tidak dibuat lebih besar dari ini, dalam piksel.
const LARGEST: usize = 2048;
/// Tinggi tiap potongan gambar kabur yang memudar di tepi bidangnya, dan lebar
/// tiap potongan cahaya yang mengikuti nyanyiannya.
const STRIP: f32 = 8.0;
const COLUMN: f32 = 8.0;

/// Letak satu baris di layar. Barisnya dikecilkan ke arah `pivot`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placing {
    /// Sudut kiri atas tulisannya sebelum dikecilkan.
    pub origin: Pos2,
    pub pivot: Pos2,
    pub scale: f32,
}

impl Placing {
    /// Tempat titik `at` di layar, dihitung dari sudut kiri atas tulisannya.
    fn at(self, at: Pos2) -> Pos2 {
        self.pivot + (self.origin + at.to_vec2() - self.pivot) * self.scale
    }
}

/// Seberapa pekat satu baris digambar.
#[derive(Clone, Copy)]
pub struct Strength<'a> {
    pub ink: Color32,
    pub opacity: f32,
    /// Pengali kepekatan menurut ketinggiannya di layar, untuk baris yang
    /// memudar di tepi bidangnya.
    pub edge: Option<&'a dyn Fn(f32) -> f32>,
    /// Sejauh mana barisnya sudah dinyanyikan, kalau hurufnya menyala satu per
    /// satu.
    pub singing: Option<&'a Singing>,
}

/// Satu baris dalam semua tingkat kaburnya, di satu tekstur.
pub struct Soft {
    texture: TextureHandle,
    /// Bagian tekstur untuk tiap tingkat.
    parts: [Rect; LEVELS.len()],
    /// Bidang gambarnya, dihitung dari sudut kiri atas tulisannya.
    area: Rect,
}

impl Soft {
    /// Mengaburkan `galley`, yang hurufnya berukuran `points`. `atlas` gambar
    /// huruf egui. Kosong kalau barisnya terlalu besar.
    pub fn new(ctx: &Context, atlas: &ColorImage, galley: &Galley, points: f32) -> Option<Soft> {
        let scale = galley.pixels_per_point;
        // Semua hitungan di bawah ini dalam dua piksel layar: kaburnya
        // menghapus rincian yang lebih kecil dari itu.
        let widths = LEVELS.map(|level| level * points * scale / 2.0);
        let margin = (widths[LEVELS.len() - 1] * 2.6).ceil() as usize + 1;
        let mask = Mask::of(galley, atlas, margin);
        let quarter = mask.halved();
        if mask.width > LARGEST || 2 * mask.height + quarter.height > LARGEST {
            return None;
        }
        let levels = [mask.blurred(widths[0]), mask.blurred(widths[1]), quarter.blurred(widths[2] / 2.0)];

        // Ketiganya ditumpuk dari atas ke bawah.
        let (wide, tall) = (mask.width, levels.iter().map(|level| level.height).sum::<usize>());
        let mut picture = ColorImage::filled([wide, tall], Color32::TRANSPARENT);
        let mut parts = [Rect::NOTHING; LEVELS.len()];
        let mut top = 0;
        for (level, part) in levels.iter().zip(&mut parts) {
            for (row, line) in level.alpha.chunks(level.width).enumerate() {
                let start = (top + row) * wide;
                let pixels = &mut picture.pixels_mut()[start..start + level.width];
                for (pixel, alpha) in pixels.iter_mut().zip(line) {
                    *pixel = Color32::from_white_alpha(alpha.round().clamp(0.0, 255.0) as u8);
                }
            }
            let uv = |x: usize, y: usize| pos2(x as f32 / wide as f32, y as f32 / tall as f32);
            *part = Rect::from_min_max(uv(0, top), uv(level.width, top + level.height));
            top += level.height;
        }
        let points = |half: usize| half as f32 * 2.0 / scale;
        let corner = pos2(-points(margin), -points(margin));
        let size = egui::vec2(points(mask.width), points(mask.height));
        let texture = ctx.load_texture("lirik-kabur", picture, TextureOptions::LINEAR);
        Some(Soft { texture, parts, area: Rect::from_min_size(corner, size) })
    }

    /// Menggambar tingkat kabur ke-`level`, mulai dari 1.
    fn paint(&self, painter: &Painter, level: usize, place: Placing, strength: &Strength<'_>) {
        let Some(uv) = level.checked_sub(1).and_then(|index| self.parts.get(index)) else { return };
        let area = Rect::from_min_max(place.at(self.area.min), place.at(self.area.max));
        let steps = match strength.edge {
            Some(_) => ((area.height() / STRIP).ceil() as u32).clamp(1, 48),
            None => 1,
        };
        let opacity = strength.opacity * strength.singing.map_or(1.0, Singing::average);
        let mut mesh = Mesh::with_texture(self.texture.id());
        for step in 0..=steps {
            let t = step as f32 / steps as f32;
            let y = egui::lerp(area.y_range(), t);
            let edge = strength.edge.map_or(1.0, |edge| edge(y));
            let color = strength.ink.gamma_multiply(opacity * edge);
            for (x, u) in [(area.left(), uv.left()), (area.right(), uv.right())] {
                mesh.vertices.push(Vertex { pos: pos2(x, y), uv: pos2(u, egui::lerp(uv.y_range(), t)), color });
            }
            if step > 0 {
                let first = 2 * (step - 1);
                mesh.add_triangle(first, first + 1, first + 2);
                mesh.add_triangle(first + 1, first + 2, first + 3);
            }
        }
        painter.add(Shape::mesh(mesh));
    }

    /// Menggambar cahaya di sekitar huruf-huruf yang dinyanyikan, paling terang
    /// di huruf yang sedang dilewati.
    pub fn glow(&self, painter: &Painter, galley: &Galley, place: Placing, strength: &Strength<'_>) {
        let Some(singing) = strength.singing.filter(|_| strength.opacity > 0.004) else { return };
        let (area, uv) = (self.area, self.parts[LEVELS.len() - 1]);
        let steps = ((area.width() / COLUMN).ceil() as u32).clamp(1, 160);
        let mut mesh = Mesh::with_texture(self.texture.id());
        for (row, placed) in galley.rows.iter().enumerate().take(singing.rows()) {
            // Baris pertama dan terakhir sampai ke tepi gambarnya.
            let top = if row == 0 { area.top() } else { placed.pos.y };
            let last = row + 1 == galley.rows.len();
            let bottom = if last { area.bottom() } else { placed.pos.y + placed.row.size.y };
            let middle = placed.pos.y + placed.row.size.y / 2.0;
            let first = mesh.vertices.len() as u32;
            for step in 0..=steps {
                let across = step as f32 / steps as f32;
                let x = egui::lerp(area.x_range(), across);
                let light = singing.halo(row, x);
                // Di batas dengan baris lain cahayanya di antara keduanya,
                // supaya tidak terlihat terpotong. Terjemahan di bawahnya
                // tidak bercahaya.
                let above = if row == 0 { light } else { (light + singing.halo(row - 1, x)) / 2.0 };
                let below = match row + 1 {
                    _ if last => light,
                    next if next < singing.rows() => (light + singing.halo(next, x)) / 2.0,
                    _ => 0.0,
                };
                for (y, light) in [(top, above), (middle, light), (bottom, below)] {
                    let pos = place.at(pos2(x, y));
                    let edge = strength.edge.map_or(1.0, |edge| edge(pos.y));
                    let down = (y - area.top()) / area.height();
                    let uv = pos2(egui::lerp(uv.x_range(), across), egui::lerp(uv.y_range(), down));
                    let color = strength.ink.gamma_multiply(strength.opacity * light * edge);
                    mesh.vertices.push(Vertex { pos, uv, color });
                }
                if step > 0 {
                    let left = first + 3 * (step - 1);
                    for upper in [left, left + 1] {
                        mesh.add_triangle(upper, upper + 1, upper + 3);
                        mesh.add_triangle(upper + 1, upper + 3, upper + 4);
                    }
                }
            }
        }
        painter.add(Shape::mesh(mesh));
    }
}

/// Menggambar `galley` dengan kekaburan `blur`, dari 0 (tajam) sampai
/// [`MOST`]. Tanpa `soft`, tulisannya selalu tajam.
pub fn paint(
    painter: &Painter,
    galley: &Arc<Galley>,
    soft: Option<&Soft>,
    blur: f32,
    place: Placing,
    strength: &Strength<'_>,
) {
    let Some(soft) = soft else { return sharp(painter, galley, place, strength) };
    let blur = blur.clamp(0.0, MOST);
    let (level, between) = (blur.floor() as usize, blur.fract());
    // Lapisan yang lebih kabur digambar dulu. Kepekatannya dihitung supaya
    // keduanya bersama-sama tetap sepekat satu lapisan.
    let upper = strength.opacity * (1.0 - between);
    let lower = if between > 0.0 { strength.opacity * between / (1.0 - upper).max(0.001) } else { 0.0 };
    let with = |opacity: f32| Strength { opacity: opacity.min(1.0), ..*strength };
    if lower > 0.004 {
        soft.paint(painter, level + 1, place, &with(lower));
    }
    if upper > 0.004 {
        match level {
            0 => sharp(painter, galley, place, &with(upper)),
            level => soft.paint(painter, level, place, &with(upper)),
        }
    }
}

/// Tulisannya sendiri. Letaknya tidak dibulatkan ke piksel selama bergerak
/// atau dikecilkan, supaya gerakannya mulus.
fn sharp(painter: &Painter, galley: &Arc<Galley>, place: Placing, strength: &Strength<'_>) {
    let scale = painter.pixels_per_point();
    let mut shape =
        TextShape::new(place.origin, Arc::clone(galley), strength.ink).with_opacity_factor(strength.opacity);
    let snapped = place.origin.round_to_pixels(scale);
    let plain = strength.edge.is_none() && strength.singing.is_none();
    if place.scale == 1.0 && plain && (snapped - place.origin).length() < 0.01 {
        painter.add(shape);
        return;
    }
    if let Some(singing) = strength.singing {
        for (index, placed) in Arc::make_mut(&mut shape.galley).rows.iter_mut().enumerate().take(singing.rows()) {
            let left = placed.pos.x;
            for vertex in &mut Arc::make_mut(&mut placed.row).visuals.mesh.vertices {
                vertex.color = vertex.color.gamma_multiply(singing.light(index, left + vertex.pos.x));
            }
        }
    }
    shape.transform(TSTransform::new(place.pivot.to_vec2() * (1.0 - place.scale), place.scale));
    let snapped = shape.pos.round_to_pixels(scale);
    let rest = shape.pos - snapped;
    shape.pos = snapped;
    for placed in &mut Arc::make_mut(&mut shape.galley).rows {
        placed.pos += rest;
        let Some(edge) = strength.edge else { continue };
        let top = snapped.y + placed.pos.y;
        for vertex in &mut Arc::make_mut(&mut placed.row).visuals.mesh.vertices {
            vertex.color = vertex.color.gamma_multiply(edge(top + vertex.pos.y));
        }
    }
    painter.add(shape);
}

/// Kepekatan tulisan, dari 0 sampai 255.
#[derive(Debug, Clone, PartialEq)]
struct Mask {
    width: usize,
    height: usize,
    alpha: Vec<f32>,
}

impl Mask {
    /// Tulisan `galley` dengan setengah kerapatan layar, dikelilingi tepi
    /// kosong selebar `margin`. Lebar dan tingginya genap.
    fn of(galley: &Galley, atlas: &ColorImage, margin: usize) -> Mask {
        let scale = galley.pixels_per_point;
        let side = |points: f32| ((points * scale).ceil() as usize).div_ceil(2).next_multiple_of(2) + 2 * margin;
        let (width, height) = (side(galley.size().x).max(2), side(galley.size().y).max(2));
        let mut mask = Mask { width, height, alpha: vec![0.0; width * height] };
        let [atlas_width, atlas_height] = atlas.resolution();
        for placed in &galley.rows {
            let visuals = &placed.row.visuals;
            let Some(glyphs) = visuals.mesh.vertices.get(visuals.glyph_vertex_range.clone()) else { continue };
            // Tiap huruf empat titik, dari kiri atas sampai kanan bawah.
            for [first, _, _, last] in glyphs.as_chunks::<4>().0 {
                let at = (placed.pos + first.pos.to_vec2()) * scale;
                let (left, top) = (at.x.round() as i64 + 2 * margin as i64, at.y.round() as i64 + 2 * margin as i64);
                let (u, v) = (first.uv.x as usize, first.uv.y as usize);
                let (wide, tall) = ((last.uv.x - first.uv.x) as usize, (last.uv.y - first.uv.y) as usize);
                if u + wide > atlas_width || v + tall > atlas_height {
                    continue;
                }
                // Satu titik di sini rata-rata empat piksel layar.
                let share = f32::from(first.color.a()) / 255.0 / 4.0;
                for y in 0..tall {
                    let row = (top + y as i64).div_euclid(2);
                    if row < 0 || row >= height as i64 {
                        continue;
                    }
                    let source = &atlas.pixels()[(v + y) * atlas_width + u..][..wide];
                    for (x, pixel) in source.iter().enumerate() {
                        let column = (left + x as i64).div_euclid(2);
                        if pixel.a() > 0 && column >= 0 && column < width as i64 {
                            mask.alpha[row as usize * width + column as usize] += f32::from(pixel.a()) * share;
                        }
                    }
                }
            }
        }
        mask
    }

    /// Gambar yang sama dengan setengah lebar dan tinggi.
    fn halved(&self) -> Mask {
        let (width, height) = (self.width / 2, self.height / 2);
        let mut alpha = Vec::with_capacity(width * height);
        for y in 0..height {
            let (upper, lower) = self.alpha[2 * y * self.width..].split_at(self.width);
            let pairs = upper.as_chunks::<2>().0.iter().zip(lower.as_chunks::<2>().0);
            alpha.extend(pairs.map(|([a, b], [c, d])| (a + b + c + d) / 4.0));
        }
        Mask { width, height, alpha }
    }

    /// Dikaburkan dengan kurva Gauss selebar `width` titik.
    fn blurred(&self, width: f32) -> Mask {
        let reach = (width * 3.0).ceil().max(1.0) as usize;
        let weight = |away: usize| (-((away * away) as f32) / (2.0 * width * width)).exp();
        let total = weight(0) + 2.0 * (1..=reach).map(weight).sum::<f32>();
        let weights: Vec<f32> = (0..=2 * reach).map(|index| weight(index.abs_diff(reach)) / total).collect();

        // Mendatar, lalu menurun. Tiap baris diperpanjang dengan tepi kosong
        // supaya tidak ada titik di luar gambarnya.
        let mut across = Vec::with_capacity(self.alpha.len());
        let mut padded = vec![0.0; self.width + 2 * reach];
        for line in self.alpha.chunks_exact(self.width) {
            padded[reach..reach + self.width].copy_from_slice(line);
            across.extend(padded.windows(weights.len()).map(|near| {
                let products = near.iter().zip(&weights).map(|(alpha, weight)| alpha * weight);
                products.sum::<f32>()
            }));
        }
        let mut alpha = vec![0.0; self.alpha.len()];
        for (row, line) in alpha.chunks_exact_mut(self.width).enumerate() {
            for (index, weight) in weights.iter().enumerate() {
                let Some(source) = (row + index).checked_sub(reach).filter(|source| *source < self.height) else {
                    continue;
                };
                let source = &across[source * self.width..][..self.width];
                for (sum, alpha) in line.iter_mut().zip(source) {
                    *sum += alpha * weight;
                }
            }
        }
        Mask { alpha, ..*self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(width: usize, height: usize) -> Mask {
        let mut alpha = vec![0.0; width * height];
        alpha[height / 2 * width + width / 2] = 100.0;
        Mask { width, height, alpha }
    }

    #[test]
    fn blurring_spreads_the_light_without_losing_it() {
        for width in [0.6, 1.4, 3.0] {
            let blurred = dot(41, 41).blurred(width);
            let total: f32 = blurred.alpha.iter().sum();
            assert!((total - 100.0).abs() < 0.5, "terangnya tetap: {total}");
            let at = |x: usize, y: usize| blurred.alpha[y * 41 + x];
            assert!(at(20, 20) > at(21, 20) && at(21, 20) > at(23, 20), "paling terang di tengah");
            assert!((at(17, 20) - at(23, 20)).abs() < 1e-4 && (at(20, 17) - at(17, 20)).abs() < 1e-4, "sama rata");
        }
        // Yang lebih kabur lebih redup di tengahnya.
        let middle = |width: f32| dot(41, 41).blurred(width).alpha[20 * 41 + 20];
        assert!(middle(0.6) > middle(1.4) && middle(1.4) > middle(3.0));
    }

    #[test]
    fn halving_keeps_the_average() {
        let mask = Mask { width: 4, height: 2, alpha: vec![4.0, 0.0, 8.0, 8.0, 0.0, 0.0, 8.0, 8.0] };
        assert_eq!(mask.halved(), Mask { width: 2, height: 1, alpha: vec![1.0, 8.0] });
    }

    /// Menjalankan satu bingkai dengan tulisan `text` sudah disusun.
    fn with_text(text: &str, check: impl Fn(&Context, &Arc<Galley>, &ColorImage)) {
        let ctx = Context::default();
        let mut input = egui::RawInput::default();
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.25);
        let mut output = ctx.run_ui(input, |ui| {
            let font = egui::FontId::proportional(32.0);
            let galley = ui.painter().layout_no_wrap(text.to_owned(), font, Color32::WHITE);
            let atlas = ui.ctx().fonts(|fonts| fonts.image());
            check(ui.ctx(), &galley, &atlas);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn the_picture_lies_exactly_over_the_letters() {
        with_text("Il", |_, galley, atlas| {
            let margin = 6;
            let mask = Mask::of(galley, atlas, margin);
            // Letak tengah tulisan di gambarnya sama dengan di tata letaknya.
            let total: f32 = mask.alpha.iter().sum();
            assert!(total > 0.0, "hurufnya tergambar");
            let middle = |along: &dyn Fn(usize) -> usize| {
                let sum: f32 = mask.alpha.iter().enumerate().map(|(index, alpha)| along(index) as f32 * alpha).sum();
                (sum / total + 0.5 - margin as f32) * 2.0 / galley.pixels_per_point
            };
            let (x, y) = (middle(&|index| index % mask.width), middle(&|index| index / mask.width));
            let bounds = galley.mesh_bounds;
            assert!(bounds.shrink(1.0).contains(pos2(x, y)), "{x},{y} di luar {bounds:?}");
            assert!((x - bounds.center().x).abs() < 3.0 && (y - bounds.center().y).abs() < 4.0, "{x},{y} {bounds:?}");
        });
    }

    #[test]
    fn a_line_is_blurred_in_every_level() {
        with_text("Lampu kota", |ctx, galley, atlas| {
            let soft = Soft::new(ctx, atlas, galley, 32.0).expect("barisnya cukup kecil");
            assert!(soft.area.contains_rect(galley.mesh_bounds), "{:?} {:?}", soft.area, galley.mesh_bounds);
            assert!(soft.parts.windows(2).all(|pair| pair[0].bottom() <= pair[1].top() + 1e-6), "{:?}", soft.parts);
            assert!((soft.parts[2].bottom() - 1.0).abs() < 1e-6);
        });
        // Baris kosong tetap aman, dan yang raksasa ditolak.
        with_text("", |ctx, galley, atlas| {
            let _ = Soft::new(ctx, atlas, galley, 32.0);
        });
        with_text(&"lebar ".repeat(80), |ctx, galley, atlas| {
            assert!(Soft::new(ctx, atlas, galley, 32.0).is_none());
        });
    }

    #[test]
    fn a_smaller_line_stays_at_its_left_edge() {
        let place = Placing { origin: pos2(100.0, 40.0), pivot: pos2(100.0, 60.0), scale: 0.5 };
        assert_eq!(place.at(pos2(0.0, 20.0)), pos2(100.0, 60.0), "titik tumpunya diam");
        assert_eq!(place.at(pos2(0.0, 0.0)), pos2(100.0, 50.0));
        assert_eq!(place.at(pos2(80.0, 40.0)), pos2(140.0, 70.0));
    }
}
