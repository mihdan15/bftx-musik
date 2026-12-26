//! Membaca `lyricsfile`, berkas YAML dari LRCLIB yang memuat waktu tiap kata.
//!
//! Berkasnya selalu ditulis program, jadi bentuknya teratur: daftar `lines`,
//! tiap barisnya punya `text`, `start_ms`, `end_ms`, dan daftar `words` dengan
//! kolom yang sama. Yang dibaca di sini hanya bentuk itu, bukan seluruh YAML.
//! Baris yang bentuknya lain dilewati.

use std::time::Duration;

/// Satu baris atau satu kata yang dinyanyikan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Sung {
    pub text: String,
    pub at: Duration,
    /// Kapan selesai dinyanyikan, kalau disebut.
    pub until: Option<Duration>,
    /// Kata-katanya, seurut barisnya. Kosong kalau waktunya tidak disebut.
    pub words: Vec<Sung>,
}

/// Butir yang sedang dibaca. Yang teks atau waktu mulainya tidak terbaca tidak
/// dipakai.
#[derive(Default)]
struct Draft {
    text: Option<String>,
    at: Option<Duration>,
    until: Option<Duration>,
    words: Vec<Draft>,
}

impl Draft {
    fn set(&mut self, key: &str, value: &str) {
        let time = || value.parse::<u64>().ok().map(Duration::from_millis);
        match key {
            "text" => self.text = scalar(value),
            "start_ms" => self.at = time(),
            "end_ms" => self.until = time(),
            _ => {}
        }
    }

    fn finish(self) -> Option<Sung> {
        let count = self.words.len();
        let words: Vec<Sung> = self.words.into_iter().filter_map(Draft::finish).collect();
        Some(Sung {
            text: self.text?,
            at: self.at?,
            until: self.until,
            // Baris yang sebagian katanya tidak terbaca dianggap tanpa kata.
            words: if words.len() == count { words } else { Vec::new() },
        })
    }
}

/// Baris-baris yang waktunya disebut di `file`, seurut lagunya.
pub(crate) fn read(file: &str) -> Vec<Sung> {
    let mut drafts: Vec<Draft> = Vec::new();
    // Lekukan tanda `-` milik baris dan milik kata.
    let (mut line_dash, mut word_dash) = (None, None);
    let mut inside = false;
    for raw in file.lines() {
        let content = raw.trim_start_matches(' ');
        let indent = raw.len() - content.len();
        let (dashed, field) = match content.strip_prefix("- ") {
            Some(field) => (true, field.trim_start()),
            None => (false, content),
        };
        let Some((key, value)) = field.split_once(':').filter(|(key, _)| is_key(key)) else { continue };
        let value = value.trim();
        if indent == 0 && !dashed {
            inside = key == "lines";
            continue;
        }
        if !inside {
            continue;
        }
        if dashed && line_dash.is_none_or(|dash| indent <= dash) {
            (line_dash, word_dash) = (Some(indent), None);
            drafts.push(Draft::default());
        } else if dashed {
            word_dash = Some(indent);
            if let Some(line) = drafts.last_mut() {
                line.words.push(Draft::default());
            }
        }
        let Some(line) = drafts.last_mut() else { continue };
        let of_word = word_dash.is_some_and(|dash| dashed || indent > dash);
        match line.words.last_mut().filter(|_| of_word) {
            Some(word) => word.set(key, value),
            None => line.set(key, value),
        }
    }
    drafts.into_iter().filter_map(Draft::finish).collect()
}

fn is_key(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_')
}

/// Isi satu nilai YAML dalam satu baris: polos, dalam kutip satu, atau dalam
/// kutip dua. `None` untuk bentuk lain, misalnya teks yang bersambung.
fn scalar(value: &str) -> Option<String> {
    if let Some(quoted) = value.strip_prefix('\'') {
        let inside = quoted.strip_suffix('\'')?;
        // Kutip satu di dalamnya ditulis dua kali.
        return (inside.replace("''", "").find('\'').is_none()).then(|| inside.replace("''", "'"));
    }
    if let Some(quoted) = value.strip_prefix('"') {
        // Isinya sama dengan tulisan JSON untuk semua lolosan yang dipakai.
        return quoted.ends_with('"').then(|| serde_json::from_str(value).ok()).flatten();
    }
    let special = value.is_empty() || value.starts_with(['|', '>', '&', '*', '!', '[', '{', '%', '@', '`']);
    (!special && value != "null" && value != "~").then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// Lirik karangan untuk uji, dengan bentuk berkas dari LRCLIB.
    const FILE: &str = "\
version: '1.0'
metadata:
  title: Kota Hujan
  artist: Rara Samudra
  duration_ms: 200000
  instrumental: false
lines:
- text: 'Hujan, ''kan turun: lagi'
  start_ms: 13140
  end_ms: 15571
  words:
  - text: 'Hujan, '
    start_ms: 13179
  - text: '''kan '
    start_ms: 13600
    end_ms: 13900
  - text: 'turun: '
    start_ms: 14000
  - text: lagi
    start_ms: 14900
- text: Tanpa waktu kata
  start_ms: 20000
  end_ms: 22000
  words: []
- text: \"Dia bilang \\\"iya\\\"\"
  start_ms: 25000
plain: |-
  Hujan, 'kan turun: lagi
  - text: bukan bagian dari daftarnya
    start_ms: 1
";

    #[test]
    fn reads_lines_and_words_with_their_times() {
        let lines = read(FILE);
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["Hujan, 'kan turun: lagi", "Tanpa waktu kata", "Dia bilang \"iya\""]);
        assert_eq!((lines[0].at, lines[0].until), (ms(13_140), Some(ms(15_571))));
        let words: Vec<(&str, u64)> =
            lines[0].words.iter().map(|word| (word.text.as_str(), word.at.as_millis() as u64)).collect();
        assert_eq!(words, [("Hujan, ", 13_179), ("'kan ", 13_600), ("turun: ", 14_000), ("lagi", 14_900)]);
        assert_eq!(lines[0].words[1].until, Some(ms(13_900)));
        assert!(lines[1].words.is_empty() && lines[1].until == Some(ms(22_000)));
        assert!(lines[2].words.is_empty() && lines[2].until.is_none());
    }

    #[test]
    fn indented_lists_are_the_same() {
        let deeper: String = FILE
            .lines()
            .map(|line| {
                let list =
                    line.starts_with(['-', ' ']) && !line.starts_with("  title") && !line.starts_with("  artist");
                if list { format!("  {line}\n") } else { format!("{line}\n") }
            })
            .collect();
        assert_eq!(read(&deeper), read(FILE));
    }

    #[test]
    fn unreadable_parts_are_left_out() {
        // Kata yang teksnya bersambung membuat barisnya tanpa kata.
        let broken = "lines:\n- text: satu dua\n  start_ms: 100\n  words:\n  - text: 'satu\n      bersambung'\n    start_ms: 100\n";
        let lines = read(broken);
        assert_eq!((lines.len(), lines[0].words.len()), (1, 0));
        // Baris tanpa waktu, dan berkas yang isinya lain.
        assert!(read("lines:\n- text: satu\n").is_empty());
        for other in ["", "lines: []\n", "lines: null\n", "<html>", "{\"lines\": []}", "plain: |\n  teks\n"] {
            assert!(read(other).is_empty(), "{other}");
        }
    }

    #[test]
    fn values_are_unquoted() {
        assert_eq!(scalar("polos saja").as_deref(), Some("polos saja"));
        assert_eq!(scalar("'It''s '").as_deref(), Some("It's "));
        assert_eq!(scalar("''").as_deref(), Some(""));
        assert_eq!(scalar("\"a\\nb \\u00e9\"").as_deref(), Some("a\nb \u{e9}"));
        for wrong in ["'putus", "\"putus", "|-", "", "null", "'a'b'"] {
            assert_eq!(scalar(wrong), None, "{wrong}");
        }
    }
}
