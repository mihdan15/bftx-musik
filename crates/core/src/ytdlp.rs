//! Jalur cadangan: meminta alamat audio lewat yt-dlp.
//!
//! Jalur utama ada di [`crate::innertube`]. yt-dlp dipakai kalau jalur utama
//! ditolak YouTube, karena yt-dlp diperbarui cepat setiap YouTube berubah.
//! Biayanya waktu: sekitar 3,4 detik per lagu, dibanding 0,1 detik lewat jalur
//! utama (diukur 21 Desember 2026).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::error::{Error, Result};
use crate::http::UA_WEB;
use crate::model::{AudioFormat, ResolveSource, Resolved, is_video_id};

/// Variabel lingkungan untuk menunjuk yt-dlp tertentu.
pub const ENV_PATH: &str = "BFTX_MUSIK_YTDLP";

#[cfg(windows)]
const BINARY: &str = "yt-dlp.exe";
#[cfg(not(windows))]
const BINARY: &str = "yt-dlp";

/// Hanya AAC-LC yang diminta, sama dengan yang bisa didekode mesin.
const FORMAT: &str = "140/bestaudio[acodec=mp4a.40.2]";

const PRINT: &str = "%(.{id,title,uploader,duration,format_id,ext,acodec,abr,asr,audio_channels,filesize,filesize_approx,url,http_headers})j";

/// Mencari yt-dlp. Urutannya: variabel `BFTX_MUSIK_YTDLP`, di sebelah program
/// ini, folder `tools` di folder kerja atau induk-induknya, lalu `PATH`.
pub fn find() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(ENV_PATH).map(PathBuf::from) {
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(program) = std::env::current_exe() {
        if let Some(folder) = program.parent() {
            let beside = folder.join(BINARY);
            if beside.is_file() {
                return Some(beside);
            }
        }
    }
    if let Ok(working) = std::env::current_dir() {
        for folder in working.ancestors() {
            let candidate = folder.join("tools").join(BINARY);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let search_path = std::env::var_os("PATH")?;
    std::env::split_paths(&search_path).map(|folder| folder.join(BINARY)).find(|path| path.is_file())
}

/// Meminta alamat audio sebuah lagu ke yt-dlp di `binary`.
pub fn resolve(binary: &Path, video_id: &str) -> Result<Resolved> {
    if !is_video_id(video_id) {
        return Err(Error::BadVideoId(video_id.to_owned()));
    }

    let mut command = Command::new(binary);
    command
        .args(["--no-warnings", "--no-playlist", "--socket-timeout", "15"])
        .args(["-f", FORMAT, "--print", PRINT])
        .arg(format!("https://music.youtube.com/watch?v={video_id}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    hide_console(&mut command);

    let output = command
        .output()
        .map_err(|err| Error::YtDlp(format!("tidak bisa dijalankan ({}): {err}", binary.display())))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let last_line = stderr.lines().rev().map(str::trim).find(|line| !line.is_empty());
        return Err(Error::YtDlp(last_line.unwrap_or("berhenti tanpa pesan").to_owned()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .find(|line| line.trim_start().starts_with('{'))
        .ok_or_else(|| Error::YtDlp("tidak ada keluaran".to_owned()))?;
    let info: Value = serde_json::from_str(line)?;
    parse_output(&info, video_id, now_secs())
}

/// Membaca satu baris JSON keluaran yt-dlp. `now` adalah detik sejak 1970,
/// untuk menghitung sisa masa berlaku alamat.
pub fn parse_output(info: &Value, video_id: &str, now: u64) -> Result<Resolved> {
    let text = |key: &str| info.get(key).and_then(Value::as_str);
    let number = |key: &str| info.get(key).and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0);

    let url = text("url").ok_or(Error::NoAudioFormat)?.to_owned();
    let format_id = text("format_id").unwrap_or("");
    let mime = match text("ext").unwrap_or("") {
        "m4a" | "mp4" => "audio/mp4",
        "webm" => "audio/webm",
        _ => "",
    };

    let format = AudioFormat {
        itag: format_id.split('-').next().and_then(|itag| itag.parse().ok()).unwrap_or(0),
        mime: mime.to_owned(),
        codecs: text("acodec").unwrap_or("").to_owned(),
        bitrate: number("abr").map(|kbps| (kbps * 1000.0).round() as u32).unwrap_or(0),
        content_length: number("filesize").or_else(|| number("filesize_approx")).map(|size| size as u64),
        sample_rate: number("asr").map(|rate| rate as u32),
        channels: number("audio_channels").map(|count| count as u8),
        duration_ms: number("duration").map(|seconds| (seconds * 1000.0).round() as u64),
        loudness_db: None,
        is_drc: format_id.ends_with("-drc"),
        is_default_track: true,
        url,
    };
    if !format.is_decodable() {
        return Err(Error::NoAudioFormat);
    }

    let expires_in_secs =
        query_value(&format.url, "expire").and_then(|at| at.parse::<u64>().ok()).map(|at| at.saturating_sub(now));
    let user_agent =
        info.pointer("/http_headers/User-Agent").and_then(Value::as_str).unwrap_or(UA_WEB).to_owned();

    Ok(Resolved {
        video_id: text("id").unwrap_or(video_id).to_owned(),
        title: text("title").map(str::to_owned),
        author: text("uploader").map(str::to_owned),
        duration_secs: number("duration").map(|seconds| seconds.round() as u32),
        format,
        expires_in_secs,
        source: ResolveSource::YtDlp,
        user_agent,
    })
}

/// Nilai parameter `key` pada bagian kueri sebuah alamat, apa adanya.
fn query_value<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let (_, query) = url.split_once('?')?;
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then_some(value)
    })
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Di Windows, program konsol yang dijalankan dari aplikasi berjendela
/// memunculkan jendela hitam sekilas. Bendera ini mencegahnya.
#[cfg(windows)]
fn hide_console(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_command: &mut Command) {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    // Bentuk keluaran yt-dlp 2026.10.26 untuk itag 140, dengan alamat diganti.
    fn sample() -> Value {
        json!({
            "id": "_BJpBN9ZReQ",
            "title": "Evaluasi",
            "uploader": "Hindia",
            "duration": 197,
            "format_id": "140",
            "ext": "m4a",
            "acodec": "mp4a.40.2",
            "abr": 129.591,
            "asr": 44100,
            "audio_channels": 2,
            "filesize": 3184040,
            "filesize_approx": 3184018,
            "url": "https://rr1---sn-contoh.googlevideo.com/videoplayback?expire=1797842368&itag=140&c=VISIONOS",
            "http_headers": { "User-Agent": "Mozilla/5.0 contoh" },
        })
    }

    #[test]
    fn reads_output() {
        let resolved = parse_output(&sample(), "xxxxxxxxxxx", 1_797_842_368 - 21_600).unwrap();
        assert_eq!(resolved.video_id, "_BJpBN9ZReQ");
        assert_eq!(resolved.title.as_deref(), Some("Evaluasi"));
        assert_eq!(resolved.author.as_deref(), Some("Hindia"));
        assert_eq!(resolved.duration_secs, Some(197));
        assert_eq!(resolved.expires_in_secs, Some(21_600));
        assert_eq!(resolved.source, ResolveSource::YtDlp);
        assert_eq!(resolved.user_agent, "Mozilla/5.0 contoh");
        assert_eq!(resolved.format.itag, 140);
        assert_eq!(resolved.format.mime, "audio/mp4");
        assert_eq!(resolved.format.bitrate, 129_591);
        assert_eq!(resolved.format.content_length, Some(3_184_040));
        assert_eq!(resolved.format.sample_rate, Some(44_100));
        assert_eq!(resolved.format.channels, Some(2));
        assert_eq!(resolved.format.duration_ms, Some(197_000));
    }

    #[test]
    fn expired_address_has_zero_left() {
        let resolved = parse_output(&sample(), "xxxxxxxxxxx", 2_000_000_000).unwrap();
        assert_eq!(resolved.expires_in_secs, Some(0));
    }

    #[test]
    fn undecodable_format_is_refused() {
        let mut info = sample();
        info["ext"] = json!("webm");
        info["acodec"] = json!("opus");
        assert!(matches!(parse_output(&info, "xxxxxxxxxxx", 0), Err(Error::NoAudioFormat)));
    }

    #[test]
    fn missing_address_is_refused() {
        let mut info = sample();
        info.as_object_mut().unwrap().remove("url");
        assert!(matches!(parse_output(&info, "xxxxxxxxxxx", 0), Err(Error::NoAudioFormat)));
    }

    #[test]
    fn query_values() {
        let url = "https://a.invalid/v?expire=12&itag=140&empty=";
        assert_eq!(query_value(url, "expire"), Some("12"));
        assert_eq!(query_value(url, "itag"), Some("140"));
        assert_eq!(query_value(url, "empty"), Some(""));
        assert_eq!(query_value(url, "tidak-ada"), None);
        assert_eq!(query_value("https://a.invalid/v", "expire"), None);
    }

    #[test]
    fn bad_video_id_is_refused_before_running_anything() {
        let missing = Path::new("yt-dlp-yang-tidak-ada");
        assert!(matches!(resolve(missing, "bukan id"), Err(Error::BadVideoId(_))));
    }
}
