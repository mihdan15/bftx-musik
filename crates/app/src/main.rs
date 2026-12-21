//! BFTX Musik, aplikasi desktop.

// Tanpa ini Windows membuka jendela konsol di belakang aplikasi.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    bftx_musik_app::run()
}
