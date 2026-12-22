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

use std::sync::OnceLock;
use std::time::Duration;

use bftx_musik_core::account::Session;
use bftx_musik_core::model::SearchKind;
use bftx_musik_core::{Engine, Error};
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use serde_json::{Value, json};

/// Satu mesin selama aplikasi berjalan.
static ENGINE: OnceLock<Engine> = OnceLock::new();

fn engine() -> &'static Engine {
    ENGINE.get_or_init(Engine::new)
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
        "home" => engine.home().map(|shelves| json!(shelves.iter().map(dto::shelf).collect::<Vec<_>>())).map_err(error),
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
        "set_session" => match args.get("cookies") {
            None | Some(Value::Null) => {
                engine.set_session(None);
                Ok(Value::Null)
            }
            Some(list) => {
                let cookies = dto::pairs(list).ok_or_else(|| failure("args", "kuki tidak dikenal".to_owned()))?;
                let session = Session::new(cookies)
                    .ok_or_else(|| failure("signed_out", "kuki sesi Google tidak lengkap".to_owned()))?;
                engine.set_session(Some(session));
                Ok(Value::Null)
            }
        },
        "account" => engine.account().map(|account| dto::account(&account)).map_err(error),
        "library" => engine.youtube_library().map(|library| dto::library(&library)).map_err(error),
        "session_rejected" => Ok(json!(engine.take_session_rejected())),
        other => Err(failure("args", format!("perintah tidak dikenal: {other}"))),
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
        assert_eq!(answer("search_songs", "bukan json")["error"]["kind"], "args");
        assert_eq!(answer("search_songs", r#"{"query": "  "}"#)["error"]["kind"], "args");
        assert_eq!(answer("search_links", r#"{"query": "a", "kind": "lagu"}"#)["error"]["kind"], "args");
        assert_eq!(answer("open", r#"{"kind": "album", "id": "UCbukanalbum"}"#)["error"]["kind"], "args");
        assert_eq!(answer("lyrics", r#"{"song": {"id": "x"}}"#)["error"]["kind"], "args");
        assert_eq!(answer("resolve", r#"{"id": "bukan id"}"#)["error"]["kind"], "unplayable");
    }

    #[test]
    fn session_needs_the_signing_cookie() {
        assert_eq!(answer("set_session", r#"{"cookies": [["PREF", "hl=id"]]}"#)["error"]["kind"], "signed_out");
        assert_eq!(answer("set_session", r#"{"cookies": [["PREF"]]}"#)["error"]["kind"], "args");
        assert!(answer("set_session", r#"{"cookies": null}"#)["ok"].is_null());
        assert_eq!(answer("session_rejected", "")["ok"], false);
        assert_eq!(answer("account", "")["error"]["kind"], "signed_out", "belum masuk");
        assert!(answer("ua", "")["ok"].as_str().unwrap().starts_with("Mozilla/5.0"));
    }
}
