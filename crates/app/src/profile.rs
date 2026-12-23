//! Profil akun Google di bilah atas: foto akun yang sedang dipakai, atau
//! tombol Masuk. Mengekliknya membuka menu akunnya.

use bftx_musik_core::model::Account;
use egui::{
    Align, Color32, CursorIcon, Id, Label, Layout, Popup, PopupCloseBehavior, Pos2, Rect, RectAlign, Response,
    RichText, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::images::Images;
use crate::pages::{CHECKING, SESSION_EXPIRED, SIGNING_IN};
use crate::settings::Section;
use crate::view::{AccountState, Action, ViewState};
use crate::widgets::{self, Icon, PillLook};
use crate::{paint, parts, theme};

const SETTINGS: &str = "Akun dan pengaturan";
const ABOUT: &str =
    "Masuk dengan akun Google untuk membawa playlist, album, dan riwayat YouTube Music Anda ke Koleksi.";

/// Pengenal menu akunnya, untuk dibuka tanpa diklik.
pub fn menu_id() -> Id {
    Id::unique("menu-akun")
}

/// Menggambar tombolnya dengan tepi kanan tengah di `right`. Mengembalikan
/// tempatnya.
pub fn button(
    ui: &mut Ui,
    right: Pos2,
    state: &mut ViewState,
    images: &mut Images,
    account: &AccountState,
    actions: &mut Vec<Action>,
) -> Rect {
    let response = match account {
        AccountState::SignedIn { account, .. } => photo(ui, right, images, account),
        AccountState::SignedOut => pill(ui, right, "Masuk", "Masuk ke akun Google", false, false),
        AccountState::SigningIn | AccountState::Checking => {
            pill(ui, right, "Masuk", "Sedang masuk ke akun Google", false, true)
        }
        AccountState::Expired => pill(ui, right, "Masuk lagi", "Masuk lagi ke akun Google", true, false),
        AccountState::Failed(_) => pill(ui, right, "Masuk", "Masuk ke akun Google", true, false),
    };
    let rect = response.rect;
    Popup::menu(&response)
        .id(menu_id())
        .frame(parts::menu_frame())
        .align(RectAlign::BOTTOM_END)
        .gap(8.0)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .show(|ui| menu(ui, state, images, account, actions));
    rect
}

/// Foto akun yang bulat. Tepinya menyala saat ditunjuk.
fn photo(ui: &mut Ui, right: Pos2, images: &mut Images, account: &Account) -> Response {
    const SIDE: f32 = 34.0;
    let rect = Rect::from_min_size(pos2(right.x - SIDE, right.y - SIDE / 2.0), Vec2::splat(SIDE));
    let response = ui.interact(rect, Id::unique("akun"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Akun {}", account.name)));
    widgets::avatar(ui, images, rect, account.photo.as_deref(), &account.name);
    let lit = response.hovered() || response.has_focus();
    let ring = if lit { theme::accent_text() } else { theme::veil(40) };
    ui.painter().circle_stroke(rect.center(), SIDE / 2.0 + 1.5, Stroke::new(1.5, ring));
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Tombol lonjong bertulisan `label` dengan gambar orang, atau lingkaran yang
/// berputar kalau `busy`. `name` dibacakan pembaca layar. `urgent` benar kalau
/// pengguna perlu melihatnya.
fn pill(ui: &mut Ui, right: Pos2, label: &str, name: &str, urgent: bool, busy: bool) -> Response {
    const HEIGHT: f32 = 36.0;
    const SIDE: f32 = 14.0;
    const ICON: f32 = 16.0;
    let ink = if urgent { theme::on_accent() } else { theme::text() };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(13.5), ink);
    let width = (galley.size().x + ICON + 8.0 + 2.0 * SIDE).ceil();
    let rect = Rect::from_min_size(pos2(right.x - width, right.y - HEIGHT / 2.0), vec2(width, HEIGHT));
    let response = ui.interact(rect, Id::unique("akun"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let lit = response.hovered() || response.has_focus();
    let radius = HEIGHT / 2.0;
    let painter = ui.painter();
    if urgent {
        paint::accent(painter, rect, radius, 1.0);
        if lit {
            painter.rect_filled(rect, radius, theme::on_accent().gamma_multiply(0.09));
        }
    } else {
        painter.rect_filled(rect, radius, theme::veil(if lit { 34 } else { 18 }));
    }
    if response.has_focus() {
        painter.rect_stroke(rect.expand(2.0), radius + 2.0, Stroke::new(1.5, theme::strong()), StrokeKind::Middle);
    }
    let icon = Rect::from_min_size(pos2(rect.left() + SIDE, rect.center().y - ICON / 2.0), Vec2::splat(ICON));
    if busy {
        widgets::spin(ui, icon.center(), 6.0, ink);
    } else {
        widgets::paint_icon(painter, icon, Icon::Person, ink);
    }
    painter.galley(pos2(icon.right() + 8.0, rect.center().y - galley.size().y / 2.0), galley, Color32::PLACEHOLDER);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Isi menunya: nama akun, pengaturannya, dan Keluar. Sebelum masuk, isinya
/// penjelasan dan tombol masuk.
fn menu(ui: &mut Ui, state: &mut ViewState, images: &mut Images, account: &AccountState, actions: &mut Vec<Action>) {
    ui.set_width(268.0);
    ui.spacing_mut().item_spacing.y = 0.0;
    match account {
        AccountState::SignedIn { account, .. } => identity(ui, images, account),
        AccountState::SigningIn => about(ui, SIGNING_IN, None, actions),
        AccountState::Checking => about(ui, CHECKING, None, actions),
        AccountState::Expired => about(ui, SESSION_EXPIRED, Some("Masuk lagi"), actions),
        AccountState::Failed(detail) => {
            about(ui, &format!("Masuk belum berhasil. {detail}"), Some("Coba masuk lagi"), actions);
        }
        AccountState::SignedOut => about(ui, ABOUT, Some("Masuk dengan Google"), actions),
    }
    parts::menu_line(ui);
    if parts::menu_item(ui, Icon::Settings, SETTINGS).clicked() {
        state.open_settings_at(Section::Account);
    }
    if account.can_sign_out() && parts::menu_item(ui, Icon::Leave, "Keluar").clicked() {
        actions.push(Action::SignOut);
    }
}

/// Foto, nama, dan alamat akun yang sedang dipakai.
fn identity(ui: &mut Ui, images: &mut Images, account: &Account) {
    const SIDE: f32 = 42.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
    let picture = Rect::from_min_size(pos2(rect.left() + 10.0, rect.center().y - SIDE / 2.0), Vec2::splat(SIDE));
    widgets::avatar(ui, images, picture, account.photo.as_deref(), &account.name);
    let texts = Rect::from_min_max(pos2(picture.right() + 12.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom()));
    let name = RichText::new(&account.name).font(theme::semibold(15.0)).color(theme::strong());
    let Some(handle) = &account.handle else {
        parts::text_in(ui, texts, Align::Min, name);
        return;
    };
    let mut lines = parts::column(ui, Rect::from_center_size(texts.center(), vec2(texts.width(), 38.0)), Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(parts::plain_label(name));
    lines.add(parts::plain_label(RichText::new(handle).font(theme::regular(12.5)).color(theme::muted())));
}

/// Penjelasan `text`, dengan tombol masuk bertulisan `button` kalau ada.
fn about(ui: &mut Ui, text: &str, button: Option<&str>, actions: &mut Vec<Action>) {
    // Menu meratakan isinya ke kedua tepi, jadi tulisannya diberi susunan sendiri.
    let layout = Layout::top_down(Align::Min);
    egui::Frame::new().inner_margin(10).show(ui, |ui| {
        ui.with_layout(layout, |ui| {
            ui.add(Label::new(RichText::new(text).font(theme::regular(13.5)).color(theme::text())).wrap());
            if let Some(button) = button {
                ui.add_space(12.0);
                if widgets::pill_button(ui, None, button, button, PillLook::Primary).clicked() {
                    actions.push(Action::SignIn);
                }
            }
        });
    });
}
