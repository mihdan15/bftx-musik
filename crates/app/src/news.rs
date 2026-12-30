//! Dialog Yang baru, yang tampil sekali sesudah aplikasinya diperbarui. Isinya
//! dari [`bftx_musik_core::news`], dan bisa dibuka lagi dari bagian Tentang di
//! Pengaturan.

use bftx_musik_core::news::{self, Change, Mark, News, Platform};
use bftx_musik_core::update;
use egui::{Align, Context, Label, Layout, Rect, RichText, ScrollArea, Sense, Ui, Vec2, vec2};

use crate::view::{Action, ViewState};
use crate::widgets::{self, Icon, PillLook};
use crate::{parts, theme};

const WIDTH: f32 = 440.0;

/// Dialog yang sedang terbuka.
pub struct Dialog {
    /// Yang diceritakan, versi terbaru lebih dulu. Tidak pernah kosong.
    told: Vec<News>,
    /// Kapan dialognya dibuka.
    opened: Option<f64>,
}

impl Dialog {
    /// Kosong kalau tidak ada yang diceritakan.
    pub fn new(told: Vec<News>) -> Option<Dialog> {
        (!told.is_empty()).then_some(Dialog { told, opened: None })
    }
}

/// Yang diceritakan waktu aplikasinya dibuka dengan versi `running`. `seen`
/// versi yang terakhir dibuka. Pemasangan baru, yang folder datanya belum
/// pernah dipakai (`used`), tidak diceritakan apa-apa.
pub fn untold(seen: Option<&str>, used: bool, running: &str) -> Vec<News> {
    if seen.is_none() && !used { Vec::new() } else { news::since(seen, running, Platform::Windows) }
}

/// Yang baru di versi yang sedang berjalan.
pub fn latest() -> Option<News> {
    news::since(None, update::RUNNING, Platform::Windows).into_iter().next()
}

/// Menggambar dialognya, kalau sedang terbuka.
pub fn show(ctx: &Context, state: &mut ViewState, actions: &[Action]) {
    let Some(Dialog { told, mut opened }) = state.news.take() else { return };
    let title = format!("Yang baru di versi {}", told[0].version);
    let closed = parts::dialog(ctx, "yang-baru", &title, WIDTH, &mut opened, |ui| contents(ui, &told));
    // Mini player menggantikan jendela besar, jadi dialognya ikut tertutup.
    if !closed && !actions.contains(&Action::ToggleMini) {
        state.news = Some(Dialog { told, opened });
    }
}

/// Isi dialog di bawah judulnya. Mengembalikan benar kalau tombolnya diklik.
fn contents(ui: &mut Ui, told: &[News]) -> bool {
    ui.add_space(18.0);
    let most = (ui.ctx().content_rect().height() - 260.0).clamp(160.0, 420.0);
    ScrollArea::vertical().id_salt("yang-baru").max_height(most).auto_shrink([false, true]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 16.0;
        for (index, news) in told.iter().enumerate() {
            if index > 0 {
                let text = RichText::new(format!("Versi {}", news.version)).font(theme::bold(16.0));
                ui.add(parts::plain_label(text.color(theme::strong())));
            }
            news.changes.iter().for_each(|change| row(ui, change));
        }
    });
    ui.add_space(22.0);
    ui.allocate_ui_with_layout(vec2(WIDTH, widgets::PILL_HEIGHT), Layout::right_to_left(Align::Center), |ui| {
        widgets::pill_button(ui, None, "Tutup", "Tutup", PillLook::Primary).clicked()
    })
    .inner
}

/// Satu perubahan: ikonnya, namanya, dan di mana menemukannya.
fn row(ui: &mut Ui, change: &Change) {
    const MARK: f32 = 40.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(MARK), Sense::hover());
        ui.painter().rect_filled(rect, 12, theme::accent().gamma_multiply(0.2));
        let icon = match change.mark {
            Mark::Offline => Icon::Keep,
            Mark::Mini => Icon::Mini,
            Mark::Lyrics => Icon::Lines,
            Mark::Queue => Icon::Shuffle,
            Mark::Related => Icon::Radio,
            Mark::Home => Icon::Home,
        };
        let area = Rect::from_center_size(rect.center(), Vec2::splat(20.0));
        widgets::paint_icon(ui.painter(), area, icon, theme::accent_text());
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = RichText::new(change.title).font(theme::semibold(15.0)).color(theme::text());
            ui.add(Label::new(title).wrap());
            let text = RichText::new(change.text).font(theme::regular(13.5)).color(theme::muted());
            ui.add(Label::new(text).wrap());
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_updated_app_tells_its_news() {
        let versions = |seen: Option<&str>, used: bool| untold(seen, used, "0.8.0").len();
        assert_eq!(versions(None, false), 0, "baru dipasang");
        assert_eq!(versions(None, true), 1, "diperbarui dari versi yang belum mencatat versinya");
        assert_eq!(versions(Some("0.7.0"), true), 1);
        assert_eq!(versions(Some("0.8.0"), true), 0, "sudah pernah tampil");
        assert!(Dialog::new(Vec::new()).is_none());
    }
}
