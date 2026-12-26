//! Warna tampilan BFTX Musik. Aplikasi Windows dan Android membaca tema dari
//! sini, jadi keduanya selalu sama.
//!
//! Satu tema satu [`Palette`]. Tema "Ikut sampul" tidak punya warna tetap:
//! warnanya dihitung dari warna utama sampul lagu yang diputar. Terang,
//! pekat, dan rona warna dihitung di ruang warna OKLCH, supaya warna dengan
//! angka terang yang sama memang tampak sama terangnya.

use std::f32::consts::TAU;

/// Warna sRGB: merah, hijau, biru.
pub type Rgb = [u8; 3];

const WHITE: Rgb = [255; 3];

/// Warna dari bilangan heksadesimal `0xRRGGBB`.
const fn hex(value: u32) -> Rgb {
    [(value >> 16) as u8, (value >> 8) as u8, value as u8]
}

/// Semua warna yang dipakai tampilan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Latarnya gelap dan tulisannya terang.
    pub dark: bool,
    /// Tombol utama, lagu yang sedang diputar, batang posisi, dan tanda hati.
    pub accent: Rgb,
    /// Tulisan dan ikon di atas `accent`.
    pub on_accent: Rgb,
    /// Warna aksen yang terbaca sebagai tulisan di atas `panel`.
    pub accent_text: Rgb,
    /// Latar jendela: bilah atas, sisi kiri, dan bilah pemutar.
    pub bg: Rgb,
    /// Lembar isi di tengah jendela.
    pub panel: Rgb,
    /// Permukaan yang terangkat: kolom cari, menu, dan sampul yang belum
    /// dimuat.
    pub surface: Rgb,
    /// Permukaan terangkat saat ditunjuk.
    pub surface_high: Rgb,
    /// Garis tipis pemisah.
    pub line: Rgb,
    /// Tulisan paling jelas: judul halaman dan tombol.
    pub strong: Rgb,
    /// Teks utama.
    pub text: Rgb,
    /// Teks sekunder: penyanyi, keterangan, waktu.
    pub muted: Rgb,
    /// Teks paling redup: petunjuk di kolom cari dan nomor urut.
    pub faint: Rgb,
    /// Teks peringatan.
    pub warn: Rgb,
    /// Tombol tutup jendela saat ditunjuk.
    pub danger: Rgb,
    /// Warna gelap untuk meredupkan gambar supaya tulisan putih di atasnya
    /// terbaca. Gelap juga di tema terang.
    pub shade: Rgb,
}

/// Satu tema yang bisa dipilih.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Nama yang disimpan di pengaturan.
    pub id: &'static str,
    /// Nama yang tampil.
    pub name: &'static str,
    /// Kosong untuk tema yang mengikuti warna sampul.
    pub palette: Option<Palette>,
}

/// Tema bawaan.
pub const DEFAULT: &str = "malam";
/// Tema yang mengikuti warna sampul lagu yang diputar.
pub const COVER: &str = "sampul";

/// Pengenal tema, nama tampil, lalu warnanya.
const fn theme(id: &'static str, name: &'static str, palette: Palette) -> Theme {
    Theme { id, name, palette: Some(palette) }
}

/// Tema gelap. Urutannya: latar, lembar, permukaan, permukaan ditunjuk,
/// garis; teks, teks sekunder, teks redup; aksen, tulisan di atasnya, aksen
/// sebagai tulisan.
const fn night(grounds: [u32; 5], texts: [u32; 3], accents: [u32; 3]) -> Palette {
    Palette {
        dark: true,
        accent: hex(accents[0]),
        on_accent: hex(accents[1]),
        accent_text: hex(accents[2]),
        bg: hex(grounds[0]),
        panel: hex(grounds[1]),
        surface: hex(grounds[2]),
        surface_high: hex(grounds[3]),
        line: hex(grounds[4]),
        strong: WHITE,
        text: hex(texts[0]),
        muted: hex(texts[1]),
        faint: hex(texts[2]),
        warn: hex(0xFFA8B8),
        danger: hex(0xE53E52),
        shade: hex(grounds[0]),
    }
}

/// Tema terang. Urutannya seperti [`night`], dengan tulisan paling jelas dan
/// warna peredup gambar di belakangnya.
const fn day(grounds: [u32; 5], texts: [u32; 3], accents: [u32; 3], strong: u32, shade: u32) -> Palette {
    Palette {
        dark: false,
        strong: hex(strong),
        warn: hex(0xB4233A),
        shade: hex(shade),
        ..night(grounds, texts, accents)
    }
}

/// Semua tema, dalam urutan tampilnya.
pub const THEMES: [Theme; 19] = [
    theme(
        DEFAULT,
        "Malam",
        night(
            [0x060817, 0x0D1027, 0x171B3B, 0x222752, 0x1C2146],
            [0xF4F6FF, 0xA3AACF, 0x676F98],
            [0xEC4899, 0xFFFFFF, 0xF9A8D4],
        ),
    ),
    Theme { id: COVER, name: "Ikut sampul", palette: None },
    // Warna yang mengingatkan pada aplikasi musik lain. Apple Music punya
    // tampilan terang dan gelap, jadi temanya dua.
    theme(
        "spotify",
        "Spotify",
        night(
            [0x000000, 0x121212, 0x1F1F1F, 0x2E2E2E, 0x292929],
            [0xFFFFFF, 0xB3B3B3, 0x7C7C7C],
            [0x1ED760, 0x000000, 0x1ED760],
        ),
    ),
    theme(
        "apple-music",
        "Apple Music",
        day(
            [0xF5F5F7, 0xFFFFFF, 0xEDEDF1, 0xE0E0E6, 0xE5E5EA],
            [0x1D1D1F, 0x636368, 0x88888D],
            [0xFA233B, 0xFFFFFF, 0xD60017],
            0x000000,
            0x161618,
        ),
    ),
    theme(
        "apple-music-gelap",
        "Apple Music gelap",
        night(
            [0x161618, 0x1F1F21, 0x2C2C2E, 0x3A3A3C, 0x323234],
            [0xF5F5F7, 0xAEAEB2, 0x7F7F85],
            [0xFA2D48, 0xFFFFFF, 0xFA6A7A],
        ),
    ),
    theme(
        "yt-music",
        "YT Music",
        night(
            [0x030303, 0x0F0F0F, 0x212121, 0x303030, 0x272727],
            [0xF1F1F1, 0xAAAAAA, 0x757575],
            [0xFF0033, 0xFFFFFF, 0xFF6B84],
        ),
    ),
    theme(
        "hitam",
        "Hitam",
        night(
            [0x000000, 0x0B0B0D, 0x18181B, 0x26262B, 0x1E1E22],
            [0xF5F5F7, 0xA8A8B0, 0x6E6E78],
            [0xEC4899, 0xFFFFFF, 0xF9A8D4],
        ),
    ),
    theme(
        "arang",
        "Arang",
        night(
            [0x121214, 0x1A1A1D, 0x26262A, 0x333338, 0x2A2A2E],
            [0xF2F2F3, 0xABABB3, 0x76767F],
            [0xE4E4E7, 0x18181B, 0xF4F4F5],
        ),
    ),
    theme(
        "laut",
        "Laut",
        night(
            [0x03131F, 0x071D2E, 0x0E2C44, 0x163D5C, 0x10314A],
            [0xEFF8FF, 0x9CBED6, 0x5F86A1],
            [0x38BDF8, 0x04202F, 0x8AD8FB],
        ),
    ),
    theme(
        "hutan",
        "Hutan",
        night(
            [0x06130D, 0x0B1D15, 0x143024, 0x1D4333, 0x173526],
            [0xF0FAF4, 0xA0C4B0, 0x638A75],
            [0x34D399, 0x04251A, 0x86E7C2],
        ),
    ),
    theme(
        "anggur",
        "Anggur",
        night(
            [0x0F0818, 0x170E26, 0x26183D, 0x352354, 0x2A1B44],
            [0xF7F2FF, 0xB9A9D4, 0x7F6E9E],
            [0xA78BFA, 0x1E0F3D, 0xCDBDFC],
        ),
    ),
    theme(
        "senja",
        "Senja",
        night(
            [0x170A08, 0x21100D, 0x371B15, 0x4B261D, 0x3B1E17],
            [0xFFF5F0, 0xD6B0A3, 0x9A7264],
            [0xFB7C3C, 0x2B0F04, 0xFDB58F],
        ),
    ),
    theme(
        "kopi",
        "Kopi",
        night(
            [0x14100C, 0x1D1712, 0x2F261D, 0x403428, 0x332A20],
            [0xFAF4EC, 0xCBB9A3, 0x8E7D69],
            [0xE0B07A, 0x2A1B0A, 0xEFCDA6],
        ),
    ),
    theme(
        "delima",
        "Delima",
        night(
            [0x16060A, 0x200B11, 0x36141D, 0x4A1D29, 0x3A1720],
            [0xFFF2F4, 0xD8A7B1, 0x9B6773],
            [0xF43F5E, 0xFFFFFF, 0xFDA4AF],
        ),
    ),
    theme(
        "limau",
        "Limau",
        night(
            [0x0A0C07, 0x12150D, 0x20251A, 0x2D3425, 0x262C1E],
            [0xF5F8EE, 0xB4BCA4, 0x767E66],
            [0xBEF264, 0x1A2307, 0xD3F78E],
        ),
    ),
    theme(
        "terang",
        "Terang",
        day(
            [0xF1F2F7, 0xFFFFFF, 0xE9EAF2, 0xDCDEEA, 0xE2E4EE],
            [0x161827, 0x565B75, 0x7F849C],
            [0xDB2777, 0xFFFFFF, 0xBE185D],
            0x0B0D1A,
            0x0B0D1A,
        ),
    ),
    theme(
        "krem",
        "Krem",
        day(
            [0xF4EEE3, 0xFBF7EF, 0xEDE4D4, 0xE0D4BF, 0xE6DCC9],
            [0x2A2118, 0x6B5D4B, 0x8C7D68],
            [0xB4532A, 0xFFFFFF, 0x9A4520],
            0x1A130B,
            0x1A130B,
        ),
    ),
    theme(
        "sakura",
        "Sakura",
        day(
            [0xFBEFF3, 0xFFFAFC, 0xF6E3EA, 0xEFD3DE, 0xF1DCE4],
            [0x33202A, 0x765A67, 0x9C7E8D],
            [0xD6336C, 0xFFFFFF, 0xB0265A],
            0x22101A,
            0x22101A,
        ),
    ),
    theme(
        "langit",
        "Langit",
        day(
            [0xE9F0F8, 0xFAFCFF, 0xDFE9F5, 0xCDDCEE, 0xD7E3F1],
            [0x14202E, 0x50627A, 0x76889F],
            [0x1D6FD8, 0xFFFFFF, 0x1557AD],
            0x0A1420,
            0x0A1420,
        ),
    ),
];

/// Satu warna aksen yang bisa dipilih untuk menggantikan aksen bawaan tema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accent {
    /// Nama yang disimpan di pengaturan.
    pub id: &'static str,
    /// Nama yang tampil.
    pub name: &'static str,
    /// Kosong untuk warna netral: hampir putih di tema gelap, hampir hitam di
    /// tema terang.
    pub color: Option<Rgb>,
}

/// Pilihan warna aksen.
pub const ACCENTS: [Accent; 8] = [
    Accent { id: "pink", name: "Pink", color: Some(hex(0xEC4899)) },
    Accent { id: "merah", name: "Merah", color: Some(hex(0xEF4444)) },
    Accent { id: "oranye", name: "Oranye", color: Some(hex(0xF97316)) },
    Accent { id: "kuning", name: "Kuning", color: Some(hex(0xFACC15)) },
    Accent { id: "hijau", name: "Hijau", color: Some(hex(0x22C55E)) },
    Accent { id: "biru", name: "Biru", color: Some(hex(0x3B82F6)) },
    Accent { id: "ungu", name: "Ungu", color: Some(hex(0x8B5CF6)) },
    Accent { id: "netral", name: "Netral", color: None },
];

/// Tema bernama `id`. Nama yang tidak dikenal memberi tema bawaan.
pub fn find(id: &str) -> &'static Theme {
    THEMES.iter().find(|theme| theme.id == id).unwrap_or(&THEMES[0])
}

/// Warna untuk tema `theme` dengan aksen `accent`, kalau ada. `cover` warna
/// utama sampul lagu yang diputar, dipakai tema yang mengikuti sampul. Selama
/// belum ada sampul, tema itu memakai warna tema bawaan.
pub fn resolve(theme: &str, accent: Option<&str>, cover: Option<Rgb>) -> Palette {
    let base = match (find(theme).palette, cover) {
        (Some(palette), _) => palette,
        (None, Some(cover)) => Palette::from_cover(cover),
        (None, None) => find(DEFAULT).palette.unwrap_or(FALLBACK),
    };
    match accent.and_then(|id| ACCENTS.iter().find(|accent| accent.id == id)) {
        Some(accent) => base.with_accent(accent.color),
        None => base,
    }
}

/// Warna tema bawaan, kalau daftar tema suatu saat tidak memuatnya.
const FALLBACK: Palette = match THEMES[0].palette {
    Some(palette) => palette,
    None => panic!("tema pertama harus punya warna tetap"),
};

impl Palette {
    /// Warna untuk lagu dengan warna sampul `cover`: latar gelap bernada
    /// sama, dan aksen dari rona yang sama. Sampul hitam putih memberi warna
    /// netral.
    pub fn from_cover(cover: Rgb) -> Palette {
        let Lch { c, h, .. } = Lch::from_rgb(cover);
        let gray = c < 0.03;
        let tint = if gray { 0.004 } else { (c * 0.35).clamp(0.018, 0.038) };
        let at = |l: f32, c: f32| Lch { l, c, h }.to_rgb();
        let (accent, on_accent, accent_text) = if gray {
            (at(0.92, 0.003), at(0.21, 0.004), at(0.96, 0.002))
        } else {
            (at(0.74, c.clamp(0.10, 0.17)), at(0.21, 0.045), at(0.86, c.clamp(0.06, 0.09)))
        };
        let bg = at(0.155, tint * 0.8);
        Palette {
            dark: true,
            accent,
            on_accent,
            accent_text,
            bg,
            panel: at(0.195, tint),
            surface: at(0.275, tint * 1.25),
            surface_high: at(0.345, tint * 1.45),
            line: at(0.295, tint * 1.25),
            strong: WHITE,
            text: at(0.975, 0.006),
            muted: at(0.79, tint),
            faint: at(0.60, tint * 1.1),
            warn: FALLBACK.warn,
            danger: FALLBACK.danger,
            shade: bg,
        }
    }

    /// Tema yang sama dengan aksen lain. Terang aksennya digeser kalau
    /// aslinya tidak cukup terlihat di atas latarnya, misalnya kuning di tema
    /// terang. `None` memberi aksen netral.
    pub fn with_accent(self, accent: Option<Rgb>) -> Palette {
        let mut color = match (accent, self.dark) {
            (Some(accent), _) => Lch::from_rgb(accent),
            (None, true) => Lch { l: 0.92, c: 0.0, h: 0.0 },
            (None, false) => Lch { l: 0.30, c: 0.0, h: 0.0 },
        };
        self.push_away(&mut color, 3.2);
        let accent = color.to_rgb();
        let ink = Lch { l: 0.21, c: color.c.min(0.045), h: color.h }.to_rgb();
        let on_accent = if contrast(WHITE, accent) >= 3.2 { WHITE } else { ink };
        Palette { accent, on_accent, accent_text: self.readable(color), ..self }
    }

    /// Warna serona `color` yang terbaca sebagai tulisan di atas lembar isi.
    fn readable(&self, color: Lch) -> Rgb {
        let mut text = if self.dark {
            Lch { l: 0.82, c: color.c.min(0.11), h: color.h }
        } else {
            Lch { l: 0.50, c: color.c.min(0.18), h: color.h }
        };
        self.push_away(&mut text, 4.8);
        text.to_rgb()
    }

    /// Menggeser terang `color` menjauhi latar sampai kontrasnya paling
    /// tidak `least`, baik di lembar isi maupun di latar jendela.
    fn push_away(&self, color: &mut Lch, least: f32) {
        let step = if self.dark { 0.01 } else { -0.01 };
        let weakest = |color: Rgb| contrast(color, self.panel).min(contrast(color, self.bg));
        while weakest(color.to_rgb()) < least && (0.05..=0.98).contains(&color.l) {
            color.l += step;
        }
    }

    /// Warna untuk isi yang digambar di atas foto atau sampul. Di sana
    /// tulisannya selalu terang di atas gambar yang diredupkan, juga di tema
    /// terang.
    pub fn over_picture(self) -> Palette {
        if self.dark {
            return self;
        }
        let ink = self.shade;
        let toward = |t: f32| mix(ink, WHITE, t);
        let night = Palette {
            dark: true,
            bg: ink,
            panel: toward(0.05),
            surface: toward(0.11),
            surface_high: toward(0.18),
            line: toward(0.14),
            strong: WHITE,
            text: toward(0.96),
            muted: toward(0.72),
            faint: toward(0.52),
            warn: FALLBACK.warn,
            ..self
        };
        Palette { accent_text: night.readable(Lch::from_rgb(self.accent)), ..night }
    }

    /// Warna untuk isi yang digambar di atas bidang aksen, seperti baris lagu
    /// yang sedang diputar.
    pub fn over_accent(self) -> Palette {
        let (ink, ground) = (self.on_accent, self.accent);
        Palette {
            // Selubung saat ditunjuk mengikuti warna tulisannya.
            dark: luminance(ink) > 0.5,
            strong: ink,
            text: ink,
            muted: mix(ink, ground, 0.16),
            faint: mix(ink, ground, 0.34),
            accent: ink,
            on_accent: ground,
            accent_text: ink,
            ..self
        }
    }

    /// Campuran dua tema, untuk berpindah perlahan. `t` 0 memberi `self`, 1
    /// memberi `to`.
    pub fn mix(self, to: Palette, t: f32) -> Palette {
        let blend = |from: Rgb, to: Rgb| mix(from, to, t);
        Palette {
            dark: if t < 0.5 { self.dark } else { to.dark },
            accent: blend(self.accent, to.accent),
            on_accent: blend(self.on_accent, to.on_accent),
            accent_text: blend(self.accent_text, to.accent_text),
            bg: blend(self.bg, to.bg),
            panel: blend(self.panel, to.panel),
            surface: blend(self.surface, to.surface),
            surface_high: blend(self.surface_high, to.surface_high),
            line: blend(self.line, to.line),
            strong: blend(self.strong, to.strong),
            text: blend(self.text, to.text),
            muted: blend(self.muted, to.muted),
            faint: blend(self.faint, to.faint),
            warn: blend(self.warn, to.warn),
            danger: blend(self.danger, to.danger),
            shade: blend(self.shade, to.shade),
        }
    }
}

/// Campuran dua warna. `t` 0 memberi `a`, 1 memberi `b`.
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|part| (f32::from(a[part]) + (f32::from(b[part]) - f32::from(a[part])) * t).round() as u8)
}

/// Sisi gambar kecil yang cukup untuk [`main_color`], dalam piksel.
pub const SAMPLE_SIDE: u32 = 24;

/// Warna yang paling menonjol dari piksel RGBA sebuah gambar, dibuat cukup
/// terang dan cukup pekat untuk dipakai sebagai cahaya di atas latar gelap.
/// Gambar yang hampir tanpa warna memberi abu-abu kebiruan. Gambarnya cukup
/// berukuran [`SAMPLE_SIDE`] kali [`SAMPLE_SIDE`].
pub fn main_color(pixels: impl IntoIterator<Item = [u8; 4]>) -> Rgb {
    let (mut vivid, mut vivid_weight) = ([0.0_f32; 3], 0.0_f32);
    let (mut plain, mut count) = ([0.0_f32; 3], 0.0_f32);
    for [red, green, blue, alpha] in pixels {
        if alpha < 128 {
            continue;
        }
        let rgb = [red, green, blue].map(|part| f32::from(part) / 255.0);
        let (value, saturation, _) = hsv(rgb);
        // Piksel yang pekat dan tidak gelap paling berpengaruh.
        let weight = saturation * saturation * value;
        for part in 0..3 {
            vivid[part] += rgb[part] * weight;
            plain[part] += rgb[part];
        }
        vivid_weight += weight;
        count += 1.0;
    }
    if count == 0.0 {
        return hex(0x6B74A8);
    }
    let base = if vivid_weight > 0.02 * count {
        vivid.map(|part| part / vivid_weight)
    } else {
        plain.map(|part| part / count)
    };
    let (value, saturation, hue) = hsv(base);
    let saturation = if saturation > 0.12 { saturation.clamp(0.45, 0.85) } else { 0.18 };
    let hue = if saturation <= 0.18 { 0.64 } else { hue };
    rgb_of(hue, saturation, value.clamp(0.55, 0.92)).map(|part| (part * 255.0).round() as u8)
}

/// Kecerahan, kepekatan, dan rona (0 sampai 1) dari warna RGB 0 sampai 1.
fn hsv([red, green, blue]: [f32; 3]) -> (f32, f32, f32) {
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let range = max - min;
    let saturation = if max > 0.0 { range / max } else { 0.0 };
    let hue = if range <= f32::EPSILON {
        0.0
    } else if max == red {
        ((green - blue) / range).rem_euclid(6.0) / 6.0
    } else if max == green {
        ((blue - red) / range + 2.0) / 6.0
    } else {
        ((red - green) / range + 4.0) / 6.0
    };
    (max, saturation, hue)
}

/// Kebalikan [`hsv`].
fn rgb_of(hue: f32, saturation: f32, value: f32) -> [f32; 3] {
    let sector = (hue.rem_euclid(1.0) * 6.0).min(5.999);
    let chroma = value * saturation;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let low = value - chroma;
    let [red, green, blue] = match sector as u8 {
        0 => [chroma, second, 0.0],
        1 => [second, chroma, 0.0],
        2 => [0.0, chroma, second],
        3 => [0.0, second, chroma],
        4 => [second, 0.0, chroma],
        _ => [chroma, 0.0, second],
    };
    [red + low, green + low, blue + low]
}

/// Satu bagian warna sRGB menjadi terang linear, 0 sampai 1.
fn linear(part: u8) -> f32 {
    let value = f32::from(part) / 255.0;
    if value <= 0.040_45 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
}

/// Kebalikan [`linear`].
fn encoded(value: f32) -> u8 {
    let value = value.clamp(0.0, 1.0);
    let value = if value <= 0.003_130_8 { value * 12.92 } else { 1.055 * value.powf(1.0 / 2.4) - 0.055 };
    (value * 255.0).round() as u8
}

/// Terang relatif menurut WCAG, 0 untuk hitam dan 1 untuk putih.
fn luminance(color: Rgb) -> f32 {
    0.2126 * linear(color[0]) + 0.7152 * linear(color[1]) + 0.0722 * linear(color[2])
}

/// Kontras dua warna menurut WCAG: 1 untuk warna yang sama, 21 untuk hitam
/// di atas putih.
pub fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Warna di ruang OKLCH: terang (0 sampai 1), pekat (0 untuk abu-abu), dan
/// rona dalam radian. Rumusnya dari Björn Ottosson,
/// <https://bottosson.github.io/posts/oklab/>.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lch {
    l: f32,
    c: f32,
    h: f32,
}

impl Lch {
    fn from_rgb(color: Rgb) -> Lch {
        let [r, g, b] = color.map(linear);
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
        Lch {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            c: a.hypot(bb),
            h: bb.atan2(a).rem_euclid(TAU),
        }
    }

    /// Tiga bagian warna linear. Bisa di luar 0 sampai 1 kalau warnanya
    /// terlalu pekat untuk layar.
    fn channels(self) -> [f32; 3] {
        let (a, b) = (self.c * self.h.cos(), self.c * self.h.sin());
        let l = (self.l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (self.l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (self.l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    }

    /// Warna terdekat yang bisa ditampilkan layar: pekatnya dikurangi sampai
    /// muat, sedangkan terang dan ronanya tetap.
    fn to_rgb(self) -> Rgb {
        let fits = |color: Lch| color.channels().iter().all(|part| (-0.000_5..=1.000_5).contains(part));
        let mut color = self;
        if !fits(color) {
            let (mut low, mut high) = (0.0, self.c);
            for _ in 0..16 {
                let middle = (low + high) / 2.0;
                if fits(Lch { c: middle, ..self }) { low = middle } else { high = middle }
            }
            color.c = low;
        }
        color.channels().map(encoded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Semua tema tetap, dan tema dari sampul untuk rona di sekeliling
    /// lingkaran warna, warna pucat, dan hitam putih.
    fn every_palette() -> Vec<(String, Palette)> {
        let mut list: Vec<(String, Palette)> =
            THEMES.iter().filter_map(|theme| theme.palette.map(|palette| (theme.name.to_owned(), palette))).collect();
        for step in 0..24 {
            let h = step as f32 / 24.0 * TAU;
            for c in [0.05, 0.12, 0.22] {
                let cover = Lch { l: 0.55, c, h }.to_rgb();
                list.push((format!("sampul rona {step} pekat {c}"), Palette::from_cover(cover)));
            }
        }
        for cover in [[0; 3], [128; 3], [255; 3]] {
            list.push((format!("sampul {cover:?}"), Palette::from_cover(cover)));
        }
        list
    }

    /// Semua yang harus terbaca di sebuah tema, dengan kontras paling kecil
    /// yang diterima. Tulisan kecil butuh 4,5, tulisan besar dan ikon 3.
    fn unreadable(name: &str, palette: &Palette) -> Vec<String> {
        let checks = [
            ("teks di lembar", palette.text, palette.panel, 7.0),
            ("teks di latar", palette.text, palette.bg, 7.0),
            ("teks di menu", palette.text, palette.surface, 7.0),
            ("judul di permukaan ditunjuk", palette.strong, palette.surface_high, 7.0),
            ("keterangan di lembar", palette.muted, palette.panel, 4.5),
            ("keterangan di latar", palette.muted, palette.bg, 4.5),
            ("keterangan di menu", palette.muted, palette.surface, 4.5),
            ("teks redup di lembar", palette.faint, palette.panel, 3.0),
            ("teks redup di latar", palette.faint, palette.bg, 3.0),
            ("aksen sebagai tulisan", palette.accent_text, palette.panel, 4.5),
            ("aksen sebagai tulisan di latar", palette.accent_text, palette.bg, 4.5),
            ("peringatan", palette.warn, palette.bg, 4.5),
            ("tulisan di atas aksen", palette.on_accent, palette.accent, 3.0),
            ("aksen di lembar", palette.accent, palette.panel, 3.0),
            ("aksen di latar", palette.accent, palette.bg, 3.0),
        ];
        checks
            .into_iter()
            .filter(|(_, ink, ground, least)| contrast(*ink, *ground) < *least)
            .map(|(what, ink, ground, least)| {
                format!("{name}: {what} {:.2}, seharusnya paling tidak {least}", contrast(ink, ground))
            })
            .collect()
    }

    #[test]
    fn every_theme_is_readable() {
        let mut problems = Vec::new();
        for (name, palette) in every_palette() {
            problems.extend(unreadable(&name, &palette));
            problems.extend(unreadable(&format!("{name}, di atas gambar"), &palette.over_picture()));
            for accent in ACCENTS {
                problems.extend(unreadable(&format!("{name}, {}", accent.name), &palette.with_accent(accent.color)));
            }
        }
        assert!(problems.is_empty(), "{} masalah:\n{}", problems.len(), problems.join("\n"));
    }

    #[test]
    fn names_are_unique_and_unknown_names_fall_back() {
        for (index, theme) in THEMES.iter().enumerate() {
            assert!(THEMES[..index].iter().all(|other| other.id != theme.id && other.name != theme.name));
            assert_eq!(find(theme.id), theme);
        }
        assert_eq!(find("tidak ada").id, DEFAULT);
        assert_eq!(THEMES.iter().filter(|theme| theme.palette.is_none()).count(), 1);

        assert_eq!(resolve("tidak ada", None, None), FALLBACK);
        assert_eq!(resolve(COVER, None, None), FALLBACK, "belum ada sampul");
        assert_eq!(resolve(DEFAULT, Some("tidak ada"), Some([9, 9, 9])), FALLBACK, "sampul tidak mengubah tema lain");
    }

    #[test]
    fn the_cover_theme_follows_the_cover() {
        let blue = resolve(COVER, None, Some([30, 80, 200]));
        let red = resolve(COVER, None, Some([200, 40, 40]));
        assert_ne!(blue, red);
        assert!(blue.accent[2] > blue.accent[0], "aksen biru untuk sampul biru: {:?}", blue.accent);
        assert!(red.accent[0] > red.accent[2], "aksen merah untuk sampul merah: {:?}", red.accent);
        // Sampul hitam putih memberi warna tanpa rona.
        let gray = resolve(COVER, None, Some([120; 3]));
        let spread = |color: Rgb| color.iter().max().unwrap() - color.iter().min().unwrap();
        assert!(spread(gray.accent) <= 6 && spread(gray.panel) <= 6, "{gray:?}");
        // Aksen yang dipilih sendiri tetap dipakai.
        assert_eq!(resolve(COVER, Some("hijau"), Some([200, 40, 40])).accent, hex(0x22C55E));
    }

    #[test]
    fn chosen_accents_stay_visible() {
        let day = find("terang").palette.unwrap();
        let yellow = day.with_accent(Some(hex(0xFACC15)));
        assert!(luminance(yellow.accent) < luminance(hex(0xFACC15)), "kuning digelapkan di tema terang");
        let night = FALLBACK.with_accent(Some(hex(0xFACC15)));
        assert_eq!(night.accent, hex(0xFACC15), "di tema gelap kuning tidak perlu diubah");
        assert_ne!(night.on_accent, WHITE, "tulisan di atas kuning gelap");
        assert_eq!(FALLBACK.with_accent(Some(hex(0xEC4899))).on_accent, WHITE);
        // Netral berlawanan dengan latarnya.
        assert!(luminance(FALLBACK.with_accent(None).accent) > 0.6);
        assert!(luminance(day.with_accent(None).accent) < 0.1);
    }

    #[test]
    fn pictures_keep_light_text_in_light_themes() {
        let day = find("krem").palette.unwrap();
        let over = day.over_picture();
        assert!(over.dark && over.strong == WHITE);
        assert_eq!(over.accent, day.accent);
        assert_eq!(FALLBACK.over_picture(), FALLBACK, "tema gelap tidak berubah");

        let row = FALLBACK.over_accent();
        assert_eq!((row.text, row.accent, row.on_accent), (WHITE, WHITE, FALLBACK.accent));
        assert!(row.dark, "selubung di atas aksen berwarna terang");
        let lime = find("limau").palette.unwrap().over_accent();
        assert!(!lime.dark, "tulisan gelap di atas aksen terang");
        assert!(contrast(lime.muted, lime.on_accent) >= 4.5);
    }

    #[test]
    fn mixing_runs_between_two_palettes() {
        let (from, to) = (FALLBACK, find("terang").palette.unwrap());
        assert_eq!(from.mix(to, 0.0), from);
        assert_eq!(from.mix(to, 1.0), to);
        assert_eq!(from.mix(to, 0.5).accent, mix(from.accent, to.accent, 0.5));
        assert_eq!(mix([0; 3], [200; 3], 0.5), [100; 3]);
    }

    #[test]
    fn the_main_color_is_vivid_and_bright() {
        assert_eq!(main_color([]), hex(0x6B74A8), "gambar tanpa piksel");
        assert_eq!(main_color([[255, 0, 0, 0]; 9]), hex(0x6B74A8), "gambar tembus pandang");
        let dark_red = main_color([[90, 10, 20, 255]; 9]);
        assert!(dark_red[0] >= 140 && dark_red[0] > dark_red[1] + 60, "{dark_red:?}");
        let gray = main_color([[30, 30, 30, 255]; 9]);
        assert!(gray[2] > gray[0] && gray[2] >= 120, "{gray:?}");
        // Sedikit warna pekat di antara abu-abu tetap terlihat.
        let mixed = main_color((0..24).map(|index| if index < 6 { [20, 200, 60, 255] } else { [90, 90, 90, 255] }));
        assert!(mixed[1] > mixed[0] + 60 && mixed[1] > mixed[2] + 60, "{mixed:?}");

        for hue in [0.0, 0.2, 0.5, 0.8] {
            let (value, saturation, again) = hsv(rgb_of(hue, 0.7, 0.8));
            assert!((value - 0.8).abs() < 1e-4 && (saturation - 0.7).abs() < 1e-4 && (again - hue).abs() < 1e-4);
        }
    }

    #[test]
    fn oklch_goes_there_and_back() {
        for color in [[236, 72, 153], [6, 8, 23], [255, 255, 255], [0, 0, 0], [52, 211, 153], [250, 204, 21]] {
            let back = Lch::from_rgb(color).to_rgb();
            let off = color.iter().zip(back).map(|(a, b)| a.abs_diff(b)).max().unwrap();
            assert!(off <= 1, "{color:?} menjadi {back:?}");
        }
        // Warna yang terlalu pekat untuk layar tetap seterang aslinya.
        let vivid = Lch { l: 0.7, c: 0.4, h: 2.5 };
        assert!((Lch::from_rgb(vivid.to_rgb()).l - 0.7).abs() < 0.01);
    }
}
