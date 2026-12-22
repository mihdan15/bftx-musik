//! Menangkap panik.
//!
//! Pustaka yang membaca berkas dari internet (lagu, gambar, jawaban server)
//! bisa panik karena berkas yang rusak. Di sini panik itu menjadi kegagalan
//! biasa, supaya utas yang memanggilnya tetap jalan.

use std::cell::Cell;
use std::panic::{self, AssertUnwindSafe};

thread_local! {
    static CAUGHT: Cell<bool> = const { Cell::new(false) };
}

/// Hasil `work`, atau kosong kalau `work` panik. Nilai yang sedang diubah
/// `work` saat panik bisa setengah jadi, jadi jangan dipakai lagi sesudahnya.
pub fn catch<T>(work: impl FnOnce() -> T) -> Option<T> {
    let outer = CAUGHT.replace(true);
    let outcome = panic::catch_unwind(AssertUnwindSafe(work));
    CAUGHT.set(outer);
    outcome.ok()
}

/// Benar kalau panik di utas ini sekarang akan ditangkap [`catch`]. Untuk kode
/// yang dipanggil saat ada panik dan perlu tahu apakah utasnya berakhir.
pub fn catches() -> bool {
    CAUGHT.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panics_become_nothing() {
        assert_eq!(catch(|| 7), Some(7));
        assert_eq!(catch(|| -> u32 { panic!("dibuat panik") }), None);
    }

    #[test]
    fn threads_know_when_a_panic_is_caught() {
        assert!(!catches());
        let inner = catch(|| {
            assert_eq!(catch(|| panic!("dibuat panik")), None);
            catches()
        });
        assert_eq!(inner, Some(true), "panik di dalam tidak mematikan penjaga di luarnya");
        assert!(!catches());
    }
}
