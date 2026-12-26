//! Mengubah ukuran gambar sampul.
//!
//! Gambarnya dikerjakan baris demi baris. Yang ditahan di memori hanya beberapa
//! baris di sekitar baris yang sedang dibuat, jadi sampul yang besar tidak
//! butuh puluhan megabita sementara.
//!
//! Pengecilan memakai saringan Lanczos supaya garis dan tulisan di sampul tetap
//! tajam. Pembesaran memakai Catmull-Rom, yang lebih halus daripada saringan
//! kartu grafis.

use std::collections::VecDeque;
use std::f32::consts::PI;

use egui::Color32;

/// Gambar yang sudah dibuka, dengan tiga atau empat bita per piksel.
#[derive(Clone, Copy)]
pub struct Picture<'a> {
    pub pixels: &'a [u8],
    /// 3 untuk RGB, 4 untuk RGBA.
    pub channels: usize,
    pub width: usize,
    pub height: usize,
}

/// Bagian sebuah gambar, dalam piksel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
}

impl Picture<'_> {
    pub fn whole(&self) -> Area {
        Area { left: 0, top: 0, width: self.width, height: self.height }
    }

    /// Persegi terbesar di tengah gambarnya.
    pub fn middle(&self) -> Area {
        let side = self.width.min(self.height);
        Area { left: (self.width - side) / 2, top: (self.height - side) / 2, width: side, height: side }
    }

    fn row(&self, area: Area, row: usize) -> &[u8] {
        let start = ((area.top + row) * self.width + area.left) * self.channels;
        &self.pixels[start..start + area.width * self.channels]
    }
}

/// Bagian `area` dari `picture`, tepat seukuran `width` kali `height` piksel.
pub fn resized(picture: &Picture<'_>, area: Area, [width, height]: [usize; 2]) -> Vec<Color32> {
    if picture.channels == 3 {
        resize::<3>(picture, area, width, height)
    } else {
        resize::<4>(picture, area, width, height)
    }
}

/// Rata-rata `side` kali `side` petak sebesar-besarnya dari `area`.
pub fn averaged(picture: &Picture<'_>, area: Area, side: usize) -> Vec<[u8; 4]> {
    let part = |index: usize, length: usize| {
        let start = index * length / side;
        start..((index + 1) * length / side).max(start + 1).min(length)
    };
    let mut cells = Vec::with_capacity(side * side);
    for row in 0..side {
        let mut sums = vec![([0u32; 4], 0u32); side];
        for line in part(row, area.height) {
            let line = picture.row(area, line);
            for (column, (sum, count)) in sums.iter_mut().enumerate() {
                let columns = part(column, area.width);
                *count += columns.len() as u32;
                for pixel in line[columns.start * picture.channels..columns.end * picture.channels]
                    .chunks_exact(picture.channels)
                {
                    for (sum, value) in sum.iter_mut().zip(pixel.iter().chain(&[255])) {
                        *sum += u32::from(*value);
                    }
                }
            }
        }
        cells.extend(sums.into_iter().map(|(sum, count)| sum.map(|sum| (sum / count.max(1)) as u8)));
    }
    cells
}

/// Piksel asal yang menyusun satu piksel hasil: yang pertama, lalu bobotnya.
struct Mix {
    first: usize,
    weights: Vec<f32>,
}

/// Susunan `to` piksel hasil dari `from` piksel asal.
fn mixes(from: usize, to: usize) -> Vec<Mix> {
    let ratio = from as f32 / to as f32;
    let stretch = ratio.max(1.0);
    let (curve, reach): (fn(f32) -> f32, f32) = if ratio > 1.0 { (lanczos, 3.0) } else { (catmull_rom, 2.0) };
    let mix = |index: usize| {
        let center = (index as f32 + 0.5) * ratio;
        let first = (center - reach * stretch).floor().max(0.0) as usize;
        let last = ((center + reach * stretch).ceil() as usize).clamp(first + 1, from.max(first + 1));
        let weights: Vec<f32> = (first..last).map(|pixel| curve((pixel as f32 + 0.5 - center) / stretch)).collect();
        let total: f32 = weights.iter().sum();
        Mix { first, weights: weights.into_iter().map(|weight| weight / total).collect() }
    };
    (0..to).map(mix).collect()
}

fn lanczos(x: f32) -> f32 {
    let wave = |x: f32| if x.abs() < 1e-6 { 1.0 } else { (PI * x).sin() / (PI * x) };
    if x.abs() < 3.0 { wave(x) * wave(x / 3.0) } else { 0.0 }
}

fn catmull_rom(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        (1.5 * x - 2.5) * x * x + 1.0
    } else if x < 2.0 {
        ((-0.5 * x + 2.5) * x - 4.0) * x + 2.0
    } else {
        0.0
    }
}

fn resize<const CHANNELS: usize>(picture: &Picture<'_>, area: Area, width: usize, height: usize) -> Vec<Color32> {
    let mut result = Vec::with_capacity(width * height);
    if area.width == 0 || area.height == 0 || width == 0 || height == 0 {
        return vec![Color32::TRANSPARENT; width * height];
    }
    let pixels = |row: usize| picture.row(area, row).as_chunks::<CHANNELS>().0;
    let color = |[red, green, blue, alpha]: [u8; 4]| {
        if CHANNELS == 3 {
            Color32::from_rgb(red, green, blue)
        } else {
            Color32::from_rgba_unmultiplied(red, green, blue, alpha)
        }
    };
    if (area.width, area.height) == (width, height) {
        for row in 0..height {
            result.extend(pixels(row).iter().map(|pixel| {
                let mut whole = [255; 4];
                whole[..CHANNELS].copy_from_slice(pixel);
                color(whole)
            }));
        }
        return result;
    }

    let (across, down) = (mixes(area.width, width), mixes(area.height, height));
    // Baris-baris asal yang sudah selebar hasilnya, mulai dari baris `oldest`.
    let mut lines: VecDeque<Vec<[f32; CHANNELS]>> = VecDeque::new();
    let mut oldest = 0;
    let mut spare = Vec::new();
    let mut sums = vec![[0.0f32; CHANNELS]; width];
    for mix in &down {
        while oldest < mix.first && !lines.is_empty() {
            spare.extend(lines.pop_front());
            oldest += 1;
        }
        if lines.is_empty() {
            oldest = mix.first;
        }
        while oldest + lines.len() < mix.first + mix.weights.len() {
            let source = pixels(oldest + lines.len());
            let mut line = spare.pop().unwrap_or_else(|| vec![[0.0; CHANNELS]; width]);
            for (target, mix) in line.iter_mut().zip(&across) {
                let mut sum = [0.0f32; CHANNELS];
                for (pixel, weight) in source[mix.first..].iter().zip(&mix.weights) {
                    for (sum, value) in sum.iter_mut().zip(pixel) {
                        *sum += f32::from(*value) * weight;
                    }
                }
                *target = sum;
            }
            lines.push_back(line);
        }
        sums.fill([0.0; CHANNELS]);
        for (line, weight) in lines.iter().zip(&mix.weights) {
            for (sum, pixel) in sums.iter_mut().zip(line) {
                for (sum, value) in sum.iter_mut().zip(pixel) {
                    *sum += value * weight;
                }
            }
        }
        result.extend(sums.iter().map(|sum| {
            let mut whole = [255; 4];
            for (whole, sum) in whole.iter_mut().zip(sum) {
                *whole = sum.round().clamp(0.0, 255.0) as u8;
            }
            color(whole)
        }));
    }
    result
}

#[cfg(test)]
mod tests {
    use image::imageops::{self, FilterType};
    use image::{Rgb, RgbImage};

    use super::*;

    /// Gambar berpola dengan tepi tajam dan warna yang berubah perlahan.
    fn pattern(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| {
            let stripe = if (x / 7 + y / 11) % 2 == 0 { 40 } else { 200 };
            Rgb([stripe, (x * 255 / width) as u8, (y * 255 / height) as u8])
        })
    }

    fn picture(image: &RgbImage) -> Picture<'_> {
        let (width, height) = image.dimensions();
        Picture { pixels: image.as_raw(), channels: 3, width: width as usize, height: height as usize }
    }

    #[test]
    fn looks_the_same_as_the_image_library() {
        let image = pattern(97, 71);
        for (width, height, filter) in
            [(40, 30, FilterType::Lanczos3), (96, 70, FilterType::Lanczos3), (150, 111, FilterType::CatmullRom)]
        {
            let source = picture(&image);
            let mine = resized(&source, source.whole(), [width, height]);
            let theirs = imageops::resize(&image, width as u32, height as u32, filter);
            assert_eq!(mine.len(), width * height);
            for (mine, theirs) in mine.iter().zip(theirs.pixels()) {
                let theirs = theirs.0;
                for (mine, theirs) in [mine.r(), mine.g(), mine.b()].into_iter().zip(theirs) {
                    assert!(mine.abs_diff(theirs) <= 2, "{width}x{height}: {mine} dan {theirs}");
                }
                assert_eq!(mine.a(), 255);
            }
        }
    }

    #[test]
    fn a_part_is_the_same_as_the_part_cut_out() {
        let image = pattern(120, 60);
        let source = picture(&image);
        assert_eq!(source.middle(), Area { left: 30, top: 0, width: 60, height: 60 });
        let cut = imageops::crop_imm(&image, 30, 0, 60, 60).to_image();
        let alone = picture(&cut);
        for side in [20, 60, 90] {
            assert_eq!(
                resized(&source, source.middle(), [side, side]),
                resized(&alone, alone.whole(), [side, side]),
                "sisi {side}"
            );
        }
        // Ukuran yang sama disalin apa adanya.
        let copied = resized(&source, source.whole(), [120, 60]);
        assert!(copied.iter().zip(image.pixels()).all(|(mine, theirs)| mine.to_array()[..3] == theirs.0));
    }

    #[test]
    fn transparent_pictures_keep_their_alpha() {
        let pixels = [255, 0, 0, 128].repeat(16 * 16);
        let source = Picture { pixels: &pixels, channels: 4, width: 16, height: 16 };
        let half = Color32::from_rgba_unmultiplied(255, 0, 0, 128);
        assert!(resized(&source, source.whole(), [5, 9]).iter().all(|color| *color == half));
        assert!(averaged(&source, source.whole(), 4).iter().all(|color| *color == [255, 0, 0, 128]));
        assert!(resized(&source, source.whole(), [0, 9]).is_empty());
    }

    #[test]
    fn averages_every_cell() {
        // Kiri hitam, kanan putih.
        let image = RgbImage::from_fn(10, 6, |x, _| if x < 5 { Rgb([0; 3]) } else { Rgb([255; 3]) });
        let source = picture(&image);
        assert_eq!(averaged(&source, source.whole(), 2), [[0, 0, 0, 255], [255; 4], [0, 0, 0, 255], [255; 4]]);
        // Petak yang lebih banyak daripada pikselnya tetap terisi.
        assert_eq!(averaged(&source, source.whole(), 24).len(), 24 * 24);
        let single = RgbImage::from_pixel(1, 1, Rgb([9, 8, 7]));
        assert!(averaged(&picture(&single), picture(&single).whole(), 3).iter().all(|cell| *cell == [9, 8, 7, 255]));
    }
}
