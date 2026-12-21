//! Isi tiap halaman: beranda, hasil cari, halaman album, playlist, dan
//! penyanyi, serta antrean.

use std::cell::Cell;

use bftx_musik_core::model::{Page, Shelf, Song, Target};
use eframe::egui::{Align, Frame, Layout, Margin, Rect, ScrollArea, Ui, UiBuilder, Vec2, pos2, vec2};

use crate::parts::{self, CardRef, Cx, INSET, Lead};
use crate::theme;
use crate::view::{Action, Content, Load, Route, SearchResults, ViewState};
use crate::widgets::{self, CoverShape, Icon, PillLook};

const EMPTY_SEARCH: &str = "Ketik judul lagu, album, atau nama penyanyi di kolom cari, lalu tekan Enter.";
const EMPTY_QUEUE: &str = "Antrean masih kosong. Pilih lagu dari Beranda atau dari hasil pencarian.";

/// Jumlah lagu yang tampil di hasil cari sebelum diminta tampil semua.
const SONGS_SHOWN: usize = 5;

/// Menggambar halaman yang sedang dibuka.
pub fn show(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    match content.route {
        Route::Home => home(ui, cx, content.home),
        Route::Search => search(ui, state, cx, content.search),
        Route::Queue => queue(ui, cx, content.queue),
        Route::Page(target) => page(ui, cx, target, content.page),
    }
}

/// Isi halaman yang bisa digulung. Tiap halaman punya posisi gulungnya
/// sendiri, jadi kembali ke halaman sebelumnya kembali ke tempat yang sama.
fn scrolled(ui: &mut Ui, salt: (&str, &str), add_contents: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(ui, |ui| {
        Frame::new().inner_margin(Margin { left: 18, right: 18, top: 6, bottom: 28 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
    });
}

fn home(ui: &mut Ui, cx: &mut Cx<'_>, home: &Load<Vec<Shelf>>) {
    match home {
        Load::Loading => parts::notice(ui, "Memuat beranda", None, true),
        Load::Failed { offline, detail } => parts::failure(ui, cx, "Beranda tidak bisa dimuat.", *offline, detail),
        Load::Ready(shelves) if shelves.is_empty() => {
            parts::failure(ui, cx, "YouTube tidak mengirim isi beranda.", false, "");
        }
        Load::Ready(shelves) => scrolled(ui, ("beranda", ""), |ui| shelves_below(ui, cx, "beranda", shelves, false)),
    }
}

/// Deretan rak, masing-masing dengan jarak di atasnya kecuali yang pertama
/// kalau `gap_first` salah.
fn shelves_below(ui: &mut Ui, cx: &mut Cx<'_>, salt: &str, shelves: &[Shelf], gap_first: bool) {
    for (index, shelf) in shelves.iter().enumerate() {
        if index > 0 || gap_first {
            ui.add_space(18.0);
        }
        parts::shelf(ui, cx, (salt, index), &shelf.title, shelf.cards.iter().map(CardRef::from));
    }
}

fn search(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, search: Option<&SearchResults>) {
    let Some(search) = search else {
        return parts::notice(ui, EMPTY_SEARCH, None, false);
    };
    let SearchResults { id, query, songs, albums, artists, playlists } = search;
    let links = [("Album", albums), ("Penyanyi", artists), ("Playlist", playlists)];

    let loading = songs.is_loading() as usize + links.iter().filter(|(_, load)| load.is_loading()).count();
    let found = songs.ready().is_some_and(|songs| !songs.is_empty())
        || links.iter().any(|(_, load)| load.ready().is_some_and(|links| !links.is_empty()));
    if !found {
        // Belum ada yang bisa ditampilkan: masih mencari, gagal, atau kosong.
        let failed =
            [songs.failure(), albums.failure(), artists.failure(), playlists.failure()].into_iter().flatten().next();
        return match (loading > 0, failed) {
            (true, _) => parts::notice(ui, &format!("Mencari \"{query}\""), None, true),
            (false, Some((offline, detail))) => parts::failure(ui, cx, "Pencarian gagal.", offline, detail),
            (false, None) => parts::notice(ui, &format!("Tidak ada hasil untuk \"{query}\"."), None, false),
        };
    }

    let salt = id.to_string();
    scrolled(ui, ("cari", &salt), |ui| {
        // Jarak di atas tiap bagian, kecuali bagian pertama.
        let first = Cell::new(true);
        let gap = |ui: &mut Ui| {
            if !first.replace(false) {
                ui.add_space(18.0);
            }
        };
        let section = |ui: &mut Ui, title: &str| {
            gap(ui);
            parts::section_title(ui, title);
        };

        match songs {
            Load::Ready(songs) if songs.is_empty() => {}
            Load::Ready(songs) => {
                section(ui, "Lagu");
                let all = state.all_songs_for == Some(*id) || songs.len() <= SONGS_SHOWN + 1;
                let shown = if all { songs.len() } else { SONGS_SHOWN };
                parts::song_list(ui, cx, songs, shown, Lead::Cover, None);
                if !all {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(INSET);
                        let label = "Tampilkan semua lagu";
                        if widgets::pill_button(ui, None, label, label, PillLook::Quiet).clicked() {
                            state.all_songs_for = Some(*id);
                        }
                    });
                }
            }
            Load::Loading => {
                section(ui, "Lagu");
                parts::section_note(ui, "Mencari lagu", true);
            }
            Load::Failed { .. } => {
                section(ui, "Lagu");
                parts::section_note(ui, "Lagu tidak bisa dimuat.", false);
            }
        }

        for (index, (title, load)) in links.into_iter().enumerate() {
            match load {
                Load::Ready(links) if links.is_empty() => {}
                Load::Ready(links) => {
                    gap(ui);
                    parts::shelf(ui, cx, ("cari", index), title, links.iter().map(CardRef::Link));
                }
                Load::Loading => {
                    section(ui, title);
                    parts::section_note(ui, &format!("Mencari {}", title.to_lowercase()), true);
                }
                Load::Failed { .. } => {
                    section(ui, title);
                    parts::section_note(ui, &format!("{title} tidak bisa dimuat."), false);
                }
            }
        }
    });
}

fn page(ui: &mut Ui, cx: &mut Cx<'_>, target: &Target, page: Option<&Load<Page>>) {
    let page = match page {
        Some(Load::Ready(page)) => page,
        Some(Load::Failed { offline, detail }) => {
            return parts::failure(ui, cx, "Halaman ini tidak bisa dimuat.", *offline, detail);
        }
        Some(Load::Loading) | None => {
            let text = match target {
                Target::Album(_) => "Memuat album",
                Target::Playlist(_) => "Memuat playlist",
                Target::Artist(_) => "Memuat halaman penyanyi",
            };
            return parts::notice(ui, text, None, true);
        }
    };

    scrolled(ui, ("halaman", target.browse_id()), |ui| {
        page_header(ui, cx, page);
        ui.add_space(22.0);

        let artist = matches!(page.target, Target::Artist(_));
        if !page.songs.is_empty() {
            if artist {
                parts::section_title(ui, "Lagu teratas");
            }
            let lead = if matches!(page.target, Target::Album(_)) { Lead::Number } else { Lead::Cover };
            parts::song_list(ui, cx, &page.songs, page.songs.len(), lead, None);
        } else if page.shelves.is_empty() {
            parts::section_note(ui, "Halaman ini tidak punya lagu yang bisa diputar.", false);
        }
        shelves_below(ui, cx, target.browse_id(), &page.shelves, !page.songs.is_empty());
    });
}

/// Kepala halaman: sampul besar, judul, keterangan, dan tombol putar.
fn page_header(ui: &mut Ui, cx: &mut Cx<'_>, page: &Page) {
    const COVER: f32 = 200.0;
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), COVER));
    let cover = Rect::from_min_size(area.min + vec2(INSET, 0.0), Vec2::splat(COVER));
    let shape = if matches!(page.target, Target::Artist(_)) { CoverShape::Round } else { CoverShape::Square };
    widgets::cover(ui, cx.images, cover, page.thumbnail.as_deref(), shape);

    // Teksnya disusun dari bawah, supaya tombol putar sejajar dengan dasar
    // sampul berapa pun panjang judulnya.
    let texts = Rect::from_min_max(pos2(cover.right() + 24.0, area.top()), pos2(area.right() - INSET, area.bottom()));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 6.0;
    if !page.songs.is_empty() {
        let name = format!("Putar {}", page.title);
        if widgets::pill_button(&mut lines, Some(Icon::Play), "Putar", &name, PillLook::Primary).clicked() {
            cx.actions.push(Action::Play { songs: page.songs.clone(), index: 0 });
        }
        lines.add_space(8.0);
    }
    if !page.subtitle.is_empty() {
        lines.add(parts::clamped_label(&page.subtitle, theme::regular(14.0), theme::MUTED, 2));
    }
    lines.add(parts::clamped_label(&page.title, theme::bold(30.0), theme::TEXT, 2));
}

/// Antrean: sampul besar lagu yang sedang diputar di kiri, daftar lagunya di
/// kanan.
fn queue(ui: &mut Ui, cx: &mut Cx<'_>, queue: &[Song]) {
    if queue.is_empty() {
        return parts::notice(ui, EMPTY_QUEUE, None, false);
    }
    let area = ui.available_rect_before_wrap();
    let playing = cx.player.song.as_ref();
    // Baris yang ditandai: urutan dari pemutar, selama lagunya memang cocok
    // dengan antrean yang kita pegang.
    let current = Some(cx.player.index)
        .filter(|&index| queue.get(index).map(|song| &song.video_id) == playing.map(|song| &song.video_id));

    // Di jendela yang sempit sampul besarnya dilewati, daftarnya saja.
    let side = (area.width() * 0.34).clamp(200.0, 320.0).min(area.height() - 110.0);
    let wide = area.width() >= 620.0 && side >= 160.0;
    let mut list_area = area;
    if let (true, Some(song)) = (wide, playing) {
        let left = Rect::from_min_size(area.min + vec2(28.0, 6.0), vec2(side, area.height() - 6.0));
        list_area.min.x = left.right() + 14.0;
        let cover = Rect::from_min_size(left.min, Vec2::splat(side));
        widgets::cover(ui, cx.images, cover, song.thumbnail.as_deref(), CoverShape::Square);
        let texts = Rect::from_min_max(pos2(left.left(), cover.bottom() + 16.0), left.max);
        let mut lines = parts::column(ui, texts, Align::Min);
        lines.spacing_mut().item_spacing.y = 4.0;
        lines.add(parts::clamped_label(&song.title, theme::bold(20.0), theme::TEXT, 2));
        lines.add(parts::clamped_label(&song.artist_line(), theme::regular(14.0), theme::MUTED, 2));
    }

    let mut list = ui.new_child(UiBuilder::new().max_rect(list_area).layout(Layout::top_down(Align::Min)));
    scrolled(&mut list, ("antrean", ""), |ui| {
        parts::section_title(ui, "Antrean");
        parts::song_list(ui, cx, queue, queue.len(), Lead::Cover, current);
    });
}
