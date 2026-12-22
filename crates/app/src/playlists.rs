//! Playlist buatan pengguna: nama dan daftar lagu yang disusun sendiri.
//!
//! Isinya tersimpan di komputer ini sebagai `playlist.json` di folder data,
//! terpisah dari koleksi, supaya versi lama aplikasi tetap bisa membaca
//! koleksinya.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use bftx_musik_core::model::Song;
use serde::{Deserialize, Serialize};

/// Panjang nama playlist paling banyak, dalam huruf.
pub const NAME_LENGTH: usize = 80;

/// Pengenal playlist, tidak berubah walaupun namanya diganti.
pub type PlaylistId = u64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: PlaylistId,
    pub name: String,
    /// Lagu-lagunya, urut seperti disusun pengguna, tanpa kembar.
    #[serde(default)]
    pub songs: Vec<Song>,
}

impl Playlist {
    pub fn contains(&self, video_id: &str) -> bool {
        self.songs.iter().any(|song| song.video_id == video_id)
    }

    /// Semua `songs` sudah ada di playlist ini.
    pub fn contains_all(&self, songs: &[Song]) -> bool {
        !songs.is_empty() && songs.iter().all(|song| self.contains(&song.video_id))
    }

    /// Jumlah lagu dan lama semuanya, misalnya `12 lagu, 48 menit`.
    pub fn summary(&self) -> String {
        if self.songs.is_empty() {
            return "Belum ada lagu".to_owned();
        }
        let count = format!("{} lagu", self.songs.len());
        let seconds: u64 = self.songs.iter().filter_map(|song| song.duration_secs).map(u64::from).sum();
        match (seconds / 3600, seconds % 3600 / 60) {
            (0, 0) => count,
            (0, minutes) => format!("{count}, {minutes} menit"),
            (hours, 0) => format!("{count}, {hours} jam"),
            (hours, minutes) => format!("{count}, {hours} jam {minutes} menit"),
        }
    }

    /// Sampul untuk gambar playlist: empat sampul pertama yang berbeda, atau
    /// satu saja kalau jumlahnya kurang dari empat.
    pub fn covers(&self) -> Vec<&str> {
        let mut covers: Vec<&str> = Vec::with_capacity(4);
        for url in self.songs.iter().filter_map(|song| song.thumbnail.as_deref()) {
            if !covers.contains(&url) {
                covers.push(url);
            }
            if covers.len() == 4 {
                return covers;
            }
        }
        covers.truncate(1);
        covers
    }
}

/// Semua playlist buatan pengguna, yang terbaru dibuat lebih dulu.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Playlists {
    pub list: Vec<Playlist>,
}

/// Nama tanpa spasi di ujungnya, dipotong kalau terlalu panjang. Kosong kalau
/// tidak ada isinya.
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(NAME_LENGTH).collect();
    let name = name.trim().to_owned();
    (!name.is_empty()).then_some(name)
}

impl Playlists {
    pub fn get(&self, id: PlaylistId) -> Option<&Playlist> {
        self.list.iter().find(|playlist| playlist.id == id)
    }

    fn get_mut(&mut self, id: PlaylistId) -> Option<&mut Playlist> {
        self.list.iter_mut().find(|playlist| playlist.id == id)
    }

    /// Membuat playlist baru berisi `songs` di urutan teratas. Kosong kalau
    /// namanya kosong.
    pub fn create(&mut self, name: &str, songs: &[Song]) -> Option<PlaylistId> {
        let name = clean_name(name)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |since| since.as_millis() as PlaylistId);
        // Dua playlist yang dibuat pada milidetik yang sama tetap berbeda.
        let id = (now..).find(|id| self.get(*id).is_none())?;
        self.list.insert(0, Playlist { id, name, songs: Vec::new() });
        self.add(id, songs);
        Some(id)
    }

    /// Mengganti nama. Mengembalikan benar kalau namanya berubah.
    pub fn rename(&mut self, id: PlaylistId, name: &str) -> bool {
        let (Some(name), Some(playlist)) = (clean_name(name), self.get_mut(id)) else { return false };
        let changed = playlist.name != name;
        playlist.name = name;
        changed
    }

    pub fn delete(&mut self, id: PlaylistId) -> Option<Playlist> {
        let at = self.list.iter().position(|playlist| playlist.id == id)?;
        Some(self.list.remove(at))
    }

    /// Menambahkan `songs` di belakang. Lagu yang sudah ada dilewati.
    /// Mengembalikan jumlah lagu yang masuk.
    pub fn add(&mut self, id: PlaylistId, songs: &[Song]) -> usize {
        let Some(playlist) = self.get_mut(id) else { return 0 };
        let mut known: HashSet<String> = playlist.songs.iter().map(|song| song.video_id.clone()).collect();
        let before = playlist.songs.len();
        for song in songs {
            if known.insert(song.video_id.clone()) {
                playlist.songs.push(song.clone());
            }
        }
        playlist.songs.len() - before
    }

    /// Mengeluarkan lagu ke-`index`, kalau lagunya memang `video_id`.
    pub fn remove(&mut self, id: PlaylistId, index: usize, video_id: &str) -> bool {
        let Some(playlist) = self.get_mut(id) else { return false };
        if playlist.songs.get(index).is_none_or(|song| song.video_id != video_id) {
            return false;
        }
        playlist.songs.remove(index);
        true
    }

    /// Memindahkan lagu ke-`from` supaya menjadi lagu ke-`to`.
    pub fn move_song(&mut self, id: PlaylistId, from: usize, to: usize) -> bool {
        let Some(playlist) = self.get_mut(id) else { return false };
        if from == to || from >= playlist.songs.len() || to >= playlist.songs.len() {
            return false;
        }
        let song = playlist.songs.remove(from);
        playlist.songs.insert(to, song);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, cover: Option<&str>, seconds: Option<u32>) -> Song {
        Song {
            video_id: id.to_owned(),
            title: format!("Lagu {id}"),
            artists: Vec::new(),
            album: None,
            duration_secs: seconds,
            thumbnail: cover.map(str::to_owned),
            explicit: false,
        }
    }

    fn ids(playlists: &Playlists, id: PlaylistId) -> Vec<&str> {
        playlists.get(id).unwrap().songs.iter().map(|song| song.video_id.as_str()).collect()
    }

    #[test]
    fn new_playlists_come_first_and_have_their_own_id() {
        let mut playlists = Playlists::default();
        let first = playlists.create("  Pagi   hari ", &[]).unwrap();
        let second = playlists.create("Lari", &[]).unwrap();
        assert_ne!(first, second);
        let names: Vec<&str> = playlists.list.iter().map(|playlist| playlist.name.as_str()).collect();
        assert_eq!(names, ["Lari", "Pagi hari"]);
        assert_eq!(playlists.create("   ", &[]), None, "nama kosong tidak membuat playlist");
        assert_eq!(playlists.list.len(), 2);
    }

    #[test]
    fn long_names_are_cut() {
        assert_eq!(clean_name(&"a".repeat(200)).unwrap().len(), NAME_LENGTH);
        assert_eq!(clean_name("\t \n"), None);
    }

    #[test]
    fn songs_are_added_once() {
        let mut playlists = Playlists::default();
        let songs = [song("a", None, None), song("b", None, None), song("a", None, None)];
        let id = playlists.create("Campur", &songs).unwrap();
        assert_eq!(ids(&playlists, id), ["a", "b"]);
        assert_eq!(playlists.add(id, &[song("b", None, None), song("c", None, None)]), 1);
        assert_eq!(ids(&playlists, id), ["a", "b", "c"]);
        assert!(playlists.get(id).unwrap().contains_all(&songs));
        assert!(!playlists.get(id).unwrap().contains_all(&[song("d", None, None)]));
        assert!(!playlists.get(id).unwrap().contains_all(&[]));
        assert_eq!(playlists.add(id + 1, &songs), 0, "playlist yang tidak ada dilewati");
    }

    #[test]
    fn songs_move_and_leave() {
        let mut playlists = Playlists::default();
        let songs: Vec<Song> = ["a", "b", "c", "d"].iter().map(|id| song(id, None, None)).collect();
        let id = playlists.create("Urut", &songs).unwrap();
        assert!(playlists.move_song(id, 0, 2));
        assert_eq!(ids(&playlists, id), ["b", "c", "a", "d"]);
        assert!(playlists.move_song(id, 3, 0));
        assert_eq!(ids(&playlists, id), ["d", "b", "c", "a"]);
        assert!(!playlists.move_song(id, 1, 1));
        assert!(!playlists.move_song(id, 1, 4));
        assert!(!playlists.remove(id, 0, "a"), "urutannya sudah berubah, jadi tidak dihapus");
        assert!(playlists.remove(id, 0, "d"));
        assert_eq!(ids(&playlists, id), ["b", "c", "a"]);
    }

    #[test]
    fn names_change_and_playlists_leave() {
        let mut playlists = Playlists::default();
        let id = playlists.create("Lama", &[]).unwrap();
        assert!(playlists.rename(id, "Baru"));
        assert!(!playlists.rename(id, "Baru"));
        assert!(!playlists.rename(id, "  "));
        assert_eq!(playlists.get(id).unwrap().name, "Baru");
        assert_eq!(playlists.delete(id).unwrap().name, "Baru");
        assert_eq!(playlists.delete(id), None);
    }

    #[test]
    fn summaries_add_up_the_length() {
        let with = |songs: Vec<Song>| Playlist { id: 1, name: "Uji".to_owned(), songs };
        assert_eq!(with(vec![]).summary(), "Belum ada lagu");
        assert_eq!(with(vec![song("a", None, None)]).summary(), "1 lagu");
        assert_eq!(with(vec![song("a", None, Some(200)), song("b", None, Some(220))]).summary(), "2 lagu, 7 menit");
        assert_eq!(with(vec![song("a", None, Some(3600))]).summary(), "1 lagu, 1 jam");
        assert_eq!(with(vec![song("a", None, Some(3600 + 125))]).summary(), "1 lagu, 1 jam 2 menit");
    }

    #[test]
    fn covers_are_one_or_four() {
        let with = |covers: &[&str]| Playlist {
            id: 1,
            name: "Uji".to_owned(),
            songs: covers.iter().enumerate().map(|(index, url)| song(&index.to_string(), Some(url), None)).collect(),
        };
        assert!(with(&[]).covers().is_empty());
        assert_eq!(with(&["a", "b", "c"]).covers(), ["a"]);
        assert_eq!(with(&["a", "a", "b", "c", "d", "e"]).covers(), ["a", "b", "c", "d"]);
    }
}
