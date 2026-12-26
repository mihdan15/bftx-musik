//! Antrean pemutar: lagu-lagu dalam urutan putar, lagu yang sedang diputar,
//! dan urutan aslinya selama antrean diacak.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::model::Song;

/// Cara antrean diulang.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Repeat {
    /// Berhenti setelah lagu terakhir, atau lanjut ke lagu serupa kalau putar
    /// otomatis menyala.
    #[default]
    Off,
    /// Kembali ke lagu pertama setelah lagu terakhir.
    All,
    /// Mengulang lagu yang sedang diputar.
    One,
}

impl Repeat {
    /// Pilihan sesudahnya saat tombol ulang ditekan: mati, semua, satu lagu,
    /// lalu mati lagi.
    pub fn next(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

/// Antrean lagu dalam urutan putar.
#[derive(Debug, Clone)]
pub struct Queue {
    songs: Vec<Song>,
    index: usize,
    /// Urutan sebelum diacak. Kosong selama antrean tidak diacak.
    original: Option<Vec<Song>>,
    /// Keadaan pengacak xorshift. Tidak pernah nol.
    seed: u64,
}

impl Queue {
    /// Antrean kosong. `seed` menentukan hasil pengacakan.
    pub fn new(seed: u64) -> Queue {
        Queue { songs: Vec::new(), index: 0, original: None, seed: seed | 1 }
    }

    /// Lagu-lagu dalam urutan putar.
    pub fn songs(&self) -> &[Song] {
        &self.songs
    }

    /// Urutan lagu yang sedang diputar, dihitung dari 0.
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn len(&self) -> usize {
        self.songs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }

    pub fn current(&self) -> Option<&Song> {
        self.songs.get(self.index)
    }

    pub fn is_shuffled(&self) -> bool {
        self.original.is_some()
    }

    /// Benar kalau tidak ada lagu sesudah lagu yang sedang diputar.
    pub fn is_last(&self) -> bool {
        self.index + 1 >= self.songs.len()
    }

    /// Lagu yang diputar sesudah lagu sekarang. Sesudah lagu terakhir, itu
    /// lagu pertama kalau `wrap`.
    pub fn upcoming(&self, wrap: bool) -> Option<&Song> {
        self.songs.get(self.index + 1).or_else(|| self.songs.first().filter(|_| wrap))
    }

    /// Mengganti isi antrean dan menjadikan lagu ke-`index` lagu yang sedang
    /// diputar. Selama antrean diacak, lagu itu ditaruh paling depan dan
    /// sisanya diacak. Kalau `index` di luar daftar, tidak ada yang berubah.
    pub fn replace(&mut self, songs: Vec<Song>, index: usize) -> bool {
        if index >= songs.len() {
            return false;
        }
        if self.original.is_some() {
            self.original = Some(songs.clone());
            self.songs = self.shuffled_from(songs, index);
            self.index = 0;
        } else {
            self.songs = songs;
            self.index = index;
        }
        true
    }

    /// Mengacak antrean, atau mengembalikan urutan aslinya. Lagu yang sedang
    /// diputar tidak berganti. Saat diacak, lagu itu menjadi lagu pertama dan
    /// semua lagu lain menyusul dalam urutan acak.
    pub fn set_shuffle(&mut self, on: bool) {
        match (on, self.original.take()) {
            (true, None) => {
                let original = self.songs.clone();
                if !self.songs.is_empty() {
                    let songs = std::mem::take(&mut self.songs);
                    let index = self.index.min(songs.len() - 1);
                    self.songs = self.shuffled_from(songs, index);
                    self.index = 0;
                }
                self.original = Some(original);
            }
            (false, Some(original)) => {
                let current = self.current().map(|song| song.video_id.clone());
                self.index = current.and_then(|id| original.iter().position(|song| song.video_id == id)).unwrap_or(0);
                self.songs = original;
            }
            (_, unchanged) => self.original = unchanged,
        }
    }

    /// Pindah ke lagu berikutnya. Setelah lagu terakhir, kembali ke lagu
    /// pertama kalau `wrap`. Benar kalau pindah.
    pub fn advance(&mut self, wrap: bool) -> bool {
        if self.index + 1 < self.songs.len() {
            self.index += 1;
            true
        } else if wrap && !self.songs.is_empty() {
            self.index = 0;
            true
        } else {
            false
        }
    }

    /// Mundur satu lagu. Benar kalau mundur.
    pub fn retreat(&mut self) -> bool {
        if self.index > 0 {
            self.index -= 1;
            true
        } else {
            false
        }
    }

    /// Pindah ke lagu ke-`position` dalam urutan putar. Benar kalau pindah.
    pub fn jump(&mut self, position: usize) -> bool {
        if position < self.songs.len() {
            self.index = position;
            true
        } else {
            false
        }
    }

    /// Menambahkan lagu di belakang antrean, kecuali lagu yang sudah ada di
    /// antrean. Mengembalikan jumlah lagu yang ditambahkan.
    pub fn append(&mut self, songs: Vec<Song>) -> usize {
        let mut known: HashSet<String> = self.songs.iter().map(|song| song.video_id.clone()).collect();
        let fresh: Vec<Song> = songs.into_iter().filter(|song| known.insert(song.video_id.clone())).collect();
        if let Some(original) = &mut self.original {
            original.extend(fresh.iter().cloned());
        }
        let added = fresh.len();
        self.songs.extend(fresh);
        added
    }

    /// Menaruh `song` tepat sesudah lagu yang sedang diputar. Lagu yang sudah
    /// ada di antrean dipindah ke sana. Selama antrean diacak, lagu itu juga
    /// ditaruh sesudah lagu yang sedang diputar di urutan aslinya. Salah kalau
    /// `song` adalah lagu yang sedang diputar, atau antreannya kosong.
    pub fn insert_next(&mut self, song: Song) -> bool {
        let Some(current) = self.current().map(|playing| playing.video_id.clone()) else { return false };
        if current == song.video_id {
            return false;
        }
        if let Some(at) = self.songs.iter().position(|queued| queued.video_id == song.video_id) {
            self.songs.remove(at);
            if at < self.index {
                self.index -= 1;
            }
        }
        self.songs.insert(self.index + 1, song.clone());
        if let Some(original) = &mut self.original {
            original.retain(|queued| queued.video_id != song.video_id);
            let after =
                original.iter().position(|queued| queued.video_id == current).map_or(original.len(), |at| at + 1);
            original.insert(after, song);
        }
        true
    }

    /// Memindahkan lagu ke-`from` ke urutan ke-`to` dalam urutan putar. Lagu
    /// yang sedang diputar tidak berganti. Selama antrean diacak, urutan aslinya
    /// tidak berubah. Benar kalau ada yang pindah.
    pub fn move_song(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.songs.len() || to >= self.songs.len() {
            return false;
        }
        let song = self.songs.remove(from);
        self.songs.insert(to, song);
        self.index = match self.index {
            index if index == from => to,
            index if from < index && index <= to => index - 1,
            index if to <= index && index < from => index + 1,
            index => index,
        };
        true
    }

    /// Menghapus lagu ke-`position` dalam urutan putar. Lagu yang sedang
    /// diputar tidak bisa dihapus. Benar kalau terhapus.
    pub fn remove(&mut self, position: usize) -> bool {
        if position == self.index || position >= self.songs.len() {
            return false;
        }
        let removed = self.songs.remove(position);
        if position < self.index {
            self.index -= 1;
        }
        if let Some(original) = &mut self.original {
            original.retain(|queued| queued.video_id != removed.video_id);
        }
        true
    }

    /// Menghapus semua lagu sesudah lagu yang sedang diputar. Mengembalikan
    /// jumlah lagu yang terhapus.
    pub fn clear_upcoming(&mut self) -> usize {
        let keep = (self.index + 1).min(self.songs.len());
        let removed: Vec<Song> = self.songs.split_off(keep);
        if let Some(original) = &mut self.original {
            original.retain(|queued| !removed.iter().any(|gone| gone.video_id == queued.video_id));
        }
        removed.len()
    }

    /// `songs` dengan lagu ke-`first` di depan dan sisanya diacak.
    fn shuffled_from(&mut self, mut songs: Vec<Song>, first: usize) -> Vec<Song> {
        let chosen = songs.remove(first);
        // Fisher-Yates.
        for last in (1..songs.len()).rev() {
            let other = self.random(last + 1);
            songs.swap(last, other);
        }
        songs.insert(0, chosen);
        songs
    }

    /// Bilangan acak dari 0 sampai sebelum `bound`, dengan xorshift64*.
    fn random(&mut self, bound: usize) -> usize {
        let mut x = self.seed;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.seed = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) % bound as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(number: usize) -> Song {
        Song {
            video_id: format!("lagu{number:07}"),
            title: format!("Lagu {number}"),
            artists: Vec::new(),
            album: None,
            duration_secs: Some(180),
            thumbnail: None,
            explicit: false,
        }
    }

    fn songs(count: usize) -> Vec<Song> {
        (0..count).map(song).collect()
    }

    fn ids(queue: &Queue) -> Vec<String> {
        queue.songs().iter().map(|song| song.video_id.clone()).collect()
    }

    #[test]
    fn plays_in_order_and_wraps_only_when_asked() {
        let mut queue = Queue::new(7);
        assert!(!queue.replace(songs(3), 3), "urutan di luar daftar ditolak");
        assert!(queue.is_empty());
        assert!(queue.replace(songs(3), 1));
        assert_eq!(queue.current(), Some(&song(1)));
        assert!(queue.advance(false));
        assert!(queue.is_last());
        assert!(!queue.advance(false), "tanpa ulang, antrean berhenti di lagu terakhir");
        assert!(queue.advance(true), "dengan ulang semua, kembali ke lagu pertama");
        assert_eq!(queue.index(), 0);
        assert!(!queue.retreat());
        assert!(queue.jump(2) && !queue.jump(3));
        assert_eq!(queue.current(), Some(&song(2)));
    }

    #[test]
    fn shuffle_keeps_the_current_song_first_and_can_be_undone() {
        let mut queue = Queue::new(42);
        queue.replace(songs(12), 4);
        queue.set_shuffle(true);
        assert!(queue.is_shuffled());
        assert_eq!((queue.index(), queue.current()), (0, Some(&song(4))));
        let mut shuffled = ids(&queue);
        assert_ne!(
            shuffled,
            ids(&{
                let mut plain = Queue::new(1);
                plain.replace(songs(12), 0);
                plain
            })
        );
        shuffled.sort();
        assert_eq!(shuffled, songs(12).iter().map(|song| song.video_id.clone()).collect::<Vec<_>>());

        // Menyalakan lagi tidak mengacak ulang.
        let before = ids(&queue);
        queue.set_shuffle(true);
        assert_eq!(ids(&queue), before);

        // Setelah dua lagu, urutan asli kembali dari lagu yang sedang diputar.
        queue.advance(false);
        queue.advance(false);
        let playing = queue.current().cloned().expect("ada lagu");
        queue.set_shuffle(false);
        assert!(!queue.is_shuffled());
        assert_eq!(queue.songs(), songs(12).as_slice());
        assert_eq!(queue.current(), Some(&playing));
    }

    #[test]
    fn replacing_a_shuffled_queue_starts_from_the_chosen_song() {
        let mut queue = Queue::new(9);
        queue.set_shuffle(true);
        assert!(queue.is_shuffled() && queue.is_empty());
        queue.replace(songs(6), 3);
        assert_eq!((queue.index(), queue.current()), (0, Some(&song(3))));
        assert_eq!(queue.len(), 6);
        queue.set_shuffle(false);
        assert_eq!((queue.index(), queue.songs()), (3, songs(6).as_slice()));
    }

    #[test]
    fn appending_skips_songs_already_queued() {
        let mut queue = Queue::new(3);
        queue.replace(songs(3), 2);
        let added = queue.append(vec![song(2), song(5), song(5), song(6)]);
        assert_eq!(added, 2);
        assert_eq!(queue.len(), 5);
        assert!(!queue.is_last());

        // Lagu tambahan ikut masuk urutan asli saat antrean diacak.
        queue.set_shuffle(true);
        queue.append(vec![song(9)]);
        queue.set_shuffle(false);
        assert_eq!(queue.songs().last(), Some(&song(9)));
        assert_eq!(queue.len(), 6);
    }

    #[test]
    fn songs_go_next_or_away() {
        let mut queue = Queue::new(5);
        assert!(!queue.insert_next(song(1)), "antrean kosong");
        queue.replace(songs(5), 1);
        assert!(!queue.insert_next(song(1)), "lagu yang sedang diputar tetap di tempatnya");

        // Lagu baru masuk sesudah lagu yang sedang diputar.
        assert!(queue.insert_next(song(9)));
        assert_eq!(ids(&queue)[1..4], [song(1), song(9), song(2)].map(|s| s.video_id));

        // Lagu yang sudah ada dipindah, termasuk dari depan lagu yang diputar.
        assert!(queue.insert_next(song(0)));
        assert_eq!(queue.current(), Some(&song(1)));
        assert_eq!(queue.index(), 0);
        assert_eq!(queue.songs()[1], song(0));
        assert_eq!(queue.len(), 6);

        // Hapus: yang sedang diputar tidak bisa, yang lain bisa.
        assert!(!queue.remove(queue.index()));
        assert!(!queue.remove(99));
        assert!(queue.remove(1));
        assert_eq!(queue.songs()[1], song(9));
        let before = queue.index();
        queue.jump(3);
        assert!(queue.remove(0), "lagu di depan lagu yang diputar");
        assert_eq!(queue.index(), 2);
        assert_ne!(before, queue.index());

        // Kosongkan lagu berikutnya.
        let upcoming = queue.len() - queue.index() - 1;
        assert_eq!(upcoming, 1);
        assert_eq!(queue.clear_upcoming(), upcoming);
        assert!(queue.is_last());
        assert_eq!(queue.clear_upcoming(), 0);
    }

    #[test]
    fn songs_are_moved_around_the_one_that_plays() {
        // Semua pasangan urutan: lagu yang diputar tidak pernah berganti, dan
        // lagu yang dipindah sampai di tempatnya.
        for playing in 0..5 {
            for from in 0..5 {
                for to in 0..5 {
                    let mut queue = Queue::new(5);
                    queue.replace(songs(5), playing);
                    assert_eq!(queue.move_song(from, to), from != to);
                    assert_eq!(queue.current(), Some(&song(playing)), "{playing}: {from} ke {to}");
                    assert_eq!(queue.songs()[to], song(from));
                    let others: Vec<_> = queue.songs().iter().filter(|other| **other != song(from)).cloned().collect();
                    let expected: Vec<_> = (0..5).filter(|number| *number != from).map(song).collect();
                    assert_eq!(others, expected, "lagu lain tetap berurutan");
                }
            }
        }
        let mut queue = Queue::new(5);
        queue.replace(songs(3), 0);
        assert!(!queue.move_song(0, 3) && !queue.move_song(3, 0), "di luar antrean");

        // Yang dipindah selama diacak hanya urutan acaknya.
        queue.set_shuffle(true);
        let last = queue.songs()[2].clone();
        assert!(queue.move_song(2, 0));
        assert_eq!((queue.index(), &queue.songs()[0]), (1, &last));
        queue.set_shuffle(false);
        assert_eq!((queue.index(), queue.songs()), (0, songs(3).as_slice()));
    }

    #[test]
    fn queue_edits_follow_the_original_order_while_shuffled() {
        let mut queue = Queue::new(11);
        queue.replace(songs(6), 2);
        queue.set_shuffle(true);
        let playing = queue.current().cloned().expect("ada lagu");
        assert!(queue.insert_next(song(20)));
        assert_eq!(queue.songs()[1], song(20));
        let upcoming = queue.songs()[2].clone();
        assert!(queue.remove(2));
        queue.set_shuffle(false);
        // Di urutan asli, lagu baru ada tepat sesudah lagu yang sedang diputar,
        // dan lagu yang dihapus hilang.
        let at = queue.songs().iter().position(|s| *s == playing).expect("lagu yang diputar");
        assert_eq!(queue.songs()[at + 1], song(20));
        assert!(!queue.songs().contains(&upcoming));
        assert_eq!(queue.len(), 6);
    }

    #[test]
    fn repeat_button_cycles() {
        assert_eq!(Repeat::Off.next(), Repeat::All);
        assert_eq!(Repeat::All.next(), Repeat::One);
        assert_eq!(Repeat::One.next(), Repeat::Off);
        assert_eq!(Repeat::default(), Repeat::Off);
    }
}
