//! Jembatan mesin BFTX Musik untuk aplikasi Android.
//!
//! Kotlin memanggil satu fungsi, `Native.call(perintah, argumen)`. Argumen
//! dan jawabannya teks JSON. Jawaban yang berhasil berbentuk `{"ok": ...}`,
//! yang gagal `{"error": {"kind": ..., "message": ...}}`. Bentuk datanya ada
//! di [`dto`]. Hampir semua perintah menunggu jaringan, jadi Kotlin
//! memanggilnya di luar utas tampilan.
//!
//! Lagu tidak diputar di sini. Perintah `resolve` memberi alamat daftar audio
//! HLS dan berkas utuhnya, lalu pemutar Media3 di Android yang memutarnya.

mod dto;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use bftx_musik_core::account::Session;
use bftx_musik_core::model::{HomeMusic, SearchKind};
use bftx_musik_core::news::{self, Platform};
use bftx_musik_core::offline::{self, Saving, Trouble};
use bftx_musik_core::{Engine, Error, palette, translate, update};
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use serde_json::{Value, json};

/// Satu mesin selama aplikasi berjalan.
static ENGINE: OnceLock<Engine> = OnceLock::new();

fn engine() -> &'static Engine {
    ENGINE.get_or_init(Engine::new)
}

/// Lagu offline yang sedang disimpan, menurut ID lagunya.
static SAVING: Mutex<Vec<(String, Arc<Saving>)>> = Mutex::new(Vec::new());

fn saving() -> MutexGuard<'static, Vec<(String, Arc<Saving>)>> {
    SAVING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Menjalankan perintah `method` dengan argumen JSON `args` dan mengembalikan
/// jawabannya sebagai teks JSON. Tidak pernah panik ke pemanggil.
pub fn call(method: &str, args: &str) -> String {
    let answer = match std::panic::catch_unwind(|| dispatch(method, args)) {
        Ok(Ok(value)) => json!({ "ok": value }),
        Ok(Err(failure)) => json!({ "error": failure }),
        Err(_) => json!({ "error": { "kind": "other", "message": "mesin berhenti tiba-tiba" } }),
    };
    answer.to_string()
}

/// Jawaban sebuah perintah: isi, atau keterangan galat.
type Answer = Result<Value, Value>;

fn dispatch(method: &str, args: &str) -> Answer {
    let args: Value = if args.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(args).map_err(|err| failure("args", format!("argumen bukan JSON: {err}")))?
    };
    let engine = engine();
    match method {
        "ua" => Ok(json!(bftx_musik_core::innertube::UA_VISIONOS)),
        // Dipanggil saat aplikasi dibuka, supaya lagu pertama lebih cepat.
        // Kedua servernya disambung bersamaan. Benar kalau YouTube menjawab.
        "warm_up" => Ok(json!(std::thread::scope(|scope| {
            scope.spawn(|| engine.warm_up_hls());
            engine.warm_up()
        }))),
        "home" => {
            let music = home_music(&args)?;
            engine.home(music).map(|shelves| dto::shelves(&shelves)).map_err(error)
        }
        "search_songs" => {
            let query = text(&args, "query")?;
            engine.search_songs(&query).map(|songs| dto::songs(&songs)).map_err(error)
        }
        "search_links" => {
            let query = text(&args, "query")?;
            let kind = match text(&args, "kind")?.as_str() {
                "albums" => SearchKind::Albums,
                "artists" => SearchKind::Artists,
                "playlists" => SearchKind::Playlists,
                other => return Err(failure("args", format!("jenis pencarian tidak dikenal: {other}"))),
            };
            engine.search_links(&query, kind).map(|links| dto::links(&links)).map_err(error)
        }
        "open" => {
            let target = dto::target_from(&args).ok_or_else(|| failure("args", "halaman tidak dikenal".to_owned()))?;
            engine.open(&target).map(|page| dto::page(&page)).map_err(error)
        }
        "suggest" => {
            let text = text(&args, "text")?;
            engine.search_suggestions(&text).map(|found| json!(found)).map_err(error)
        }
        "radio" => {
            let id = text(&args, "id")?;
            engine.radio(&id).map(|songs| dto::songs(&songs)).map_err(error)
        }
        "related" => {
            let id = text(&args, "id")?;
            engine.related(&id).map(|shelves| dto::shelves(&shelves)).map_err(error)
        }
        "lyrics" => {
            let song = args
                .get("song")
                .and_then(dto::song_from)
                .ok_or_else(|| failure("args", "lagu tidak dikenal".to_owned()))?;
            let length = args.get("lengthMs").and_then(Value::as_u64).filter(|ms| *ms > 0).map(Duration::from_millis);
            engine.lyrics(&song, length).map(|found| found.as_ref().map_or(Value::Null, dto::lyrics)).map_err(error)
        }
        "resolve" => {
            let id = text(&args, "id")?;
            let resolved = engine.resolve(&id).map_err(error)?;
            let hls = engine.hls_audio_playlist(&resolved).ok();
            Ok(dto::resolved(&resolved, hls.as_deref()))
        }
        // Mengambil lagu `id` untuk didengar tanpa internet, dan menyimpannya
        // di `path` dengan kunci `key`. Menunggu sampai selesai atau
        // dihentikan. Jawabannya panjang lagunya.
        "offline_save" => {
            let (id, path) = (text(&args, "id")?, text(&args, "path")?);
            let key = dto::key_from(&args).ok_or_else(|| failure("args", "kunci lagu tidak dikenal".to_owned()))?;
            let mine = Arc::new(Saving::default());
            saving().push((id.clone(), Arc::clone(&mine)));
            let outcome = engine.download(&id, &mine).map_err(|err| mine.trouble(err)).and_then(|audio| {
                offline::save(Path::new(&path), &key, &audio).map_err(|_| Trouble::Disk)?;
                Ok(audio.contents.duration())
            });
            saving().retain(|(_, other)| !Arc::ptr_eq(other, &mine));
            outcome.map(|length| json!({ "lengthMs": length.as_millis() as u64 })).map_err(trouble)
        }
        // Bagian lagu `id` yang sudah diambil, dari 0 sampai 1.
        "offline_progress" => {
            let id = text(&args, "id")?;
            Ok(json!(saving().iter().rfind(|(other, _)| *other == id).map(|(_, saving)| saving.fraction())))
        }
        "offline_stop" => {
            let id = text(&args, "id")?;
            saving().iter().filter(|(other, _)| *other == id).for_each(|(_, saving)| saving.stop());
            Ok(Value::Null)
        }
        "set_session" => {
            let cookies = args.get("cookies").filter(|cookies| !cookies.is_null());
            engine.set_session(cookies.map(session).transpose()?);
            Ok(Value::Null)
        }
        "account" => engine.account().map(|account| dto::account(&account)).map_err(error),
        "library" => engine.youtube_library().map(|library| dto::library(&library)).map_err(error),
        // Akun dari sesi yang belum dipakai: yang baru didapat, atau yang
        // terakhir ditolak YouTube. Kukinya kembali dalam keadaan terbaru.
        "recognize" => {
            let (session, account) = engine.recognize(session(&args["cookies"])?).map_err(error)?;
            Ok(json!({ "cookies": session.cookies(), "account": dto::account(&account) }))
        }
        // Kabar tentang sesi yang dipakai sejak terakhir ditanya.
        "session_news" => {
            let refreshed = engine.take_refreshed_session();
            Ok(json!({
                "doubted": engine.take_session_doubt(),
                "cookies": refreshed.as_ref().map(Session::cookies),
            }))
        }
        "explore" => engine.explore().map(|explore| dto::explore(&explore)).map_err(error),
        "mood" => {
            let mood = dto::mood_from(&args).ok_or_else(|| failure("args", "suasana tidak dikenal".to_owned()))?;
            engine.mood(&mood).map(|shelves| dto::shelves(&shelves)).map_err(error)
        }
        "translate" => {
            let to = text(&args, "to")?;
            if translate::language_name(&to).is_none() {
                return Err(failure("args", format!("bahasa tidak dikenal: {to}")));
            }
            let lines = lines(&args)?;
            engine.translate_lyrics(&lines, &to).map(|found| dto::translation(&found)).map_err(translation_error)
        }
        "latin" => {
            let lines = lines(&args)?;
            engine.romanize_lyrics(&lines).map(|found| json!(found)).map_err(translation_error)
        }
        "latest" => engine
            .latest_version()
            .map(|version| json!({ "newer": update::is_newer(&version, update::RUNNING), "version": version }))
            .map_err(error),
        "newer" => Ok(json!(update::is_newer(&text(&args, "version")?, update::RUNNING))),
        // Perintah di bawah ini hanya menghitung, tidak menunggu jaringan.
        "catalog" => Ok(dto::catalog()),
        // Yang baru sejak versi `since`, atau semuanya kalau isian itu kosong.
        "news" => {
            let since = args.get("since").and_then(Value::as_str);
            Ok(dto::news(&news::since(since, update::RUNNING, Platform::Android)))
        }
        "palette" => {
            let look = dto::look_from(&args);
            Ok(dto::palette(&palette::resolve(&look.theme, look.accent.as_deref(), look.cover)))
        }
        "themes" => Ok(dto::themes(&dto::look_from(&args))),
        "cover_color" => {
            let pixels =
                dto::pixels_from(&args).ok_or_else(|| failure("args", "piksel sampul tidak dikenal".to_owned()))?;
            Ok(json!(dto::color(palette::main_color(pixels))))
        }
        other => Err(failure("args", format!("perintah tidak dikenal: {other}"))),
    }
}

/// Sesi akun Google dari daftar pasangan nama dan nilai kuki.
fn session(cookies: &Value) -> Result<Session, Value> {
    let cookies = dto::pairs(cookies).ok_or_else(|| failure("args", "kuki tidak dikenal".to_owned()))?;
    Session::new(cookies).ok_or_else(|| failure("signed_out", "kuki sesi Google tidak lengkap".to_owned()))
}

/// Musik yang didahulukan di beranda selama belum ada akun.
fn home_music(args: &Value) -> Result<HomeMusic, Value> {
    match text(args, "music")?.as_str() {
        "world" => Ok(HomeMusic::World),
        "local" => Ok(HomeMusic::Local),
        other => Err(failure("args", format!("musik beranda tidak dikenal: {other}"))),
    }
}

/// Isian teks `name` dari argumen, tidak boleh kosong.
fn text(args: &Value, name: &str) -> Result<String, Value> {
    args.get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| failure("args", format!("isian {name} kosong")))
}

/// Baris-baris lirik dari isian `lines`.
fn lines(args: &Value) -> Result<Vec<String>, Value> {
    args.get("lines")
        .and_then(Value::as_array)
        .and_then(|list| list.iter().map(|line| line.as_str().map(str::to_owned)).collect())
        .ok_or_else(|| failure("args", "isian lines bukan daftar teks".to_owned()))
}

fn failure(kind: &str, message: String) -> Value {
    json!({ "kind": kind, "message": message })
}

/// Galat mesin untuk Kotlin. `kind` menentukan kalimat yang ditampilkan:
/// `network` (tidak bisa terhubung), `signed_out` (sesi akun tidak dikenali),
/// `unplayable` (lagu tidak bisa diputar), dan sisanya.
fn error(err: Error) -> Value {
    let kind = match &err {
        Error::Network(_) => "network",
        Error::SignedOut => "signed_out",
        Error::Unplayable { .. } | Error::NoAudioFormat | Error::BadVideoId(_) => "unplayable",
        Error::Status { .. } => "status",
        Error::Parse(_) => "parse",
        _ => "other",
    };
    failure(kind, err.to_string())
}

/// Kenapa sebuah lagu tidak tersimpan. `network` dan `refused` bisa dicoba
/// lagi, `disk` berarti berkasnya tidak bisa ditulis.
fn trouble(trouble: Trouble) -> Value {
    let (kind, message) = match trouble {
        Trouble::Offline => ("network", "tidak ada internet"),
        Trouble::Cut => ("cut", "sambungannya putus di tengah jalan"),
        Trouble::Refused => ("refused", "YouTube menolak"),
        Trouble::Never => ("unplayable", "lagunya tidak bisa diambil"),
        Trouble::Disk => ("disk", "berkasnya tidak bisa ditulis"),
    };
    failure(kind, message.to_owned())
}

/// Galat Google Terjemahan. `refused` berarti Google sedang menolak
/// permintaan, jadi mesin beristirahat dulu beberapa menit.
fn translation_error(err: Error) -> Value {
    match err {
        Error::Status { code: 403 | 429 | 503, .. } => failure("refused", err.to_string()),
        other => error(other),
    }
}

/// `site.bftx.musik.Native.call(String, String): String?` di Kotlin.
#[unsafe(no_mangle)]
pub extern "system" fn Java_site_bftx_musik_Native_call<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    method: JString<'local>,
    args: JString<'local>,
) -> jstring {
    let Ok(method) = env.get_string(&method).map(String::from) else { return std::ptr::null_mut() };
    let Ok(args) = env.get_string(&args).map(String::from) else { return std::ptr::null_mut() };
    let answer = call(&method, &args);
    env.new_string(answer).map(|text| text.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(method: &str, args: &str) -> Value {
        serde_json::from_str(&call(method, args)).unwrap()
    }

    #[test]
    fn bad_calls_answer_with_errors_without_network() {
        assert_eq!(answer("entah", "{}")["error"]["kind"], "args");
        assert_eq!(answer("home", "{}")["error"]["kind"], "args");
        assert_eq!(answer("home", r#"{"music": "bulan"}"#)["error"]["kind"], "args");
        assert_eq!(answer("search_songs", "bukan json")["error"]["kind"], "args");
        assert_eq!(answer("search_songs", r#"{"query": "  "}"#)["error"]["kind"], "args");
        assert_eq!(answer("search_links", r#"{"query": "a", "kind": "lagu"}"#)["error"]["kind"], "args");
        assert_eq!(answer("open", r#"{"kind": "album", "id": "UCbukanalbum"}"#)["error"]["kind"], "args");
        assert_eq!(answer("lyrics", r#"{"song": {"id": "x"}}"#)["error"]["kind"], "args");
        assert_eq!(answer("resolve", r#"{"id": "bukan id"}"#)["error"]["kind"], "unplayable");
        assert_eq!(answer("mood", r#"{"title": "Santai"}"#)["error"]["kind"], "args");
        assert_eq!(answer("translate", r#"{"lines": ["satu"], "to": "xx"}"#)["error"]["kind"], "args");
        assert_eq!(answer("translate", r#"{"lines": [1], "to": "id"}"#)["error"]["kind"], "args");
        assert_eq!(answer("latin", "{}")["error"]["kind"], "args");
        assert_eq!(answer("cover_color", r#"{"pixels": "merah"}"#)["error"]["kind"], "args");
        assert_eq!(answer("newer", "{}")["error"]["kind"], "args");
    }

    #[test]
    fn saving_a_song_needs_its_key() {
        let key = "0f".repeat(32);
        let save = |id: &str, key: &str| {
            let args = json!({ "id": id, "path": "tidak/dipakai.lagu", "key": key }).to_string();
            answer("offline_save", &args)["error"]["kind"].clone()
        };
        assert_eq!(save("aaaaaaaaaa1", "0f"), "args");
        assert_eq!(save("aaaaaaaaaa1", &"zz".repeat(32)), "args");
        assert_eq!(save("bukan id", &key), "unplayable");
        assert!(saving().is_empty(), "yang selesai tidak diingat lagi");

        // Kemajuan dan penghentiannya hanya untuk lagu yang disebut.
        let mine = Arc::new(Saving::default());
        saving().push(("aaaaaaaaaa1".to_owned(), Arc::clone(&mine)));
        assert_eq!(answer("offline_progress", r#"{"id": "aaaaaaaaaa1"}"#)["ok"], 0.0);
        assert!(answer("offline_progress", r#"{"id": "aaaaaaaaaa2"}"#)["ok"].is_null());
        assert!(answer("offline_stop", r#"{"id": "aaaaaaaaaa2"}"#)["ok"].is_null());
        assert!(!mine.is_stopped());
        answer("offline_stop", r#"{"id": "aaaaaaaaaa1"}"#);
        assert!(mine.is_stopped());
        saving().clear();
        assert_eq!(answer("offline_stop", "{}")["error"]["kind"], "args");
        let kinds = [Trouble::Offline, Trouble::Cut, Trouble::Refused, Trouble::Never, Trouble::Disk]
            .map(|kind| trouble(kind)["kind"].clone());
        assert_eq!(kinds, ["network", "cut", "refused", "unplayable", "disk"]);
    }

    #[test]
    fn home_starts_with_the_chosen_music() {
        let chosen = |music: &str| home_music(&json!({ "music": music }));
        assert_eq!(chosen("world"), Ok(HomeMusic::World));
        assert_eq!(chosen("local"), Ok(HomeMusic::Local));
        assert!(chosen("").is_err());
    }

    #[test]
    fn texts_without_foreign_words_never_leave_the_phone() {
        // Baris tanpa huruf tidak diterjemahkan, dan baris Latin tidak perlu
        // bacaan, jadi keduanya selesai tanpa jaringan.
        let answer = |method, args| answer(method, args)["ok"].clone();
        assert_eq!(answer("translate", r#"{"lines": ["", "..."], "to": "id"}"#)["lines"], json!([null, null]));
        assert_eq!(answer("latin", r#"{"lines": ["satu", ""]}"#), json!([null, null]));
    }

    #[test]
    fn refusals_are_told_apart() {
        for code in [403, 429, 503] {
            assert_eq!(translation_error(Error::Status { code, what: "terjemahan" })["kind"], "refused");
        }
        assert_eq!(translation_error(Error::Status { code: 500, what: "terjemahan" })["kind"], "status");
        assert_eq!(translation_error(Error::Network("putus".to_owned()))["kind"], "network");
        assert_eq!(error(Error::Status { code: 429, what: "beranda" })["kind"], "status");
    }

    #[test]
    fn themes_follow_the_chosen_accent_and_cover() {
        let night = answer("palette", r#"{"theme": "malam"}"#)["ok"].clone();
        assert_eq!(night["dark"], true);
        assert_eq!(night["accent"], 0xFFEC_4899_u32);
        assert!(night["picture"].is_null(), "tema gelap memakai warna yang sama di atas gambar");
        let day = answer("palette", r#"{"theme": "terang", "accent": "biru", "cover": null}"#)["ok"].clone();
        assert_eq!(day["dark"], false);
        assert_eq!(day["picture"]["dark"], true);
        assert_eq!(answer("palette", "{}")["ok"], night, "tanpa pilihan, tema bawaan");

        let plain = answer("palette", r#"{"theme": "sampul"}"#)["ok"].clone();
        let green = answer("palette", r#"{"theme": "sampul", "cover": 4281558681}"#)["ok"].clone();
        assert_eq!(plain, night, "belum ada sampul");
        assert_ne!(green, night);

        let looks = answer("themes", r#"{"theme": "laut", "accent": "hijau", "cover": 4281558681}"#)["ok"].clone();
        assert_eq!(looks["themes"].as_array().unwrap().len(), palette::THEMES.len());
        assert_eq!(looks["themes"][0]["id"], "malam");
        assert_eq!(looks["themes"][1]["palette"]["dark"], true);
        assert_eq!(looks["accents"].as_array().unwrap().len(), palette::ACCENTS.len() + 1);
        assert!(looks["accents"][0]["id"].is_null());
        assert_eq!(looks["accents"][0]["color"], 0xFF38_BDF8_u32, "aksen bawaan tema Laut");
    }

    #[test]
    fn covers_give_one_colour() {
        let red = answer("cover_color", r#"{"pixels": [4290912020, 4290912020, 0]}"#)["ok"].as_u64().unwrap();
        assert_eq!(red >> 24, 0xFF);
        assert!((red >> 16) & 0xFF > (red & 0xFF) + 60, "{red:x}");
    }

    #[test]
    fn the_catalog_lists_every_choice() {
        let catalog = answer("catalog", "")["ok"].clone();
        assert_eq!(catalog["languages"][0], json!({ "code": "id", "name": "Indonesia" }));
        assert_eq!(catalog["bands"].as_array().unwrap().len(), 10);
        assert_eq!(catalog["presets"][0]["name"], "Datar");
        assert!(
            catalog["presets"].as_array().unwrap().iter().all(|preset| preset["gains"].as_array().unwrap().len() == 10)
        );
        assert_eq!(catalog["maxGain"], 12.0);
        assert_eq!(catalog["version"], update::RUNNING);
        assert_eq!(catalog["website"], update::WEBSITE);
    }

    #[test]
    fn news_is_told_up_to_the_running_version() {
        let all = answer("news", "{}")["ok"].clone();
        let told = news::since(None, update::RUNNING, Platform::Android);
        assert_eq!(all.as_array().unwrap().len(), told.len());
        assert_eq!(answer("news", r#"{"since": "99.0.0"}"#)["ok"], json!([]));
    }

    #[test]
    fn newer_versions_are_noticed() {
        assert_eq!(answer("newer", r#"{"version": "99.0.0"}"#)["ok"], true);
        assert_eq!(answer("newer", r#"{"version": "0.0.1"}"#)["ok"], false);
    }

    #[test]
    fn session_needs_the_signing_cookie() {
        assert_eq!(answer("set_session", r#"{"cookies": [["PREF", "hl=id"]]}"#)["error"]["kind"], "signed_out");
        assert_eq!(answer("set_session", r#"{"cookies": [["PREF"]]}"#)["error"]["kind"], "args");
        assert!(answer("set_session", r#"{"cookies": null}"#)["ok"].is_null());
        assert_eq!(answer("session_news", "")["ok"], json!({ "doubted": false, "cookies": null }));
        assert_eq!(answer("account", "")["error"]["kind"], "signed_out", "belum masuk");
        assert_eq!(answer("recognize", r#"{"cookies": [["PREF", "hl=id"]]}"#)["error"]["kind"], "signed_out");
        assert_eq!(answer("recognize", "{}")["error"]["kind"], "args");
        assert!(answer("ua", "")["ok"].as_str().unwrap().starts_with("Mozilla/5.0"));
    }
}
