//! BFTX Musik, aplikasi desktop.

// Tanpa ini Windows membuka jendela konsol di belakang aplikasi.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    // Program yang sama juga menjalankan jendela masuk Google dan pesan galat,
    // masing-masing sebagai proses tersendiri.
    if let Some(code) = bftx_musik_app::login::run_if_asked().or_else(bftx_musik_app::crash::run_if_asked) {
        return code;
    }
    match bftx_musik_app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("BFTX Musik berhenti: {err}");
            ExitCode::FAILURE
        }
    }
}
