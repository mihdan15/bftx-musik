//! Membaca jawaban `player`: boleh tidaknya lagu diputar dan format audionya.

use serde_json::Value;

use super::UA_VISIONOS;
use crate::error::{Error, Result};
use crate::model::{AudioFormat, ResolveSource, Resolved, pick_format};

/// Mengubah jawaban `player` menjadi alamat audio yang siap diambil.
///
/// `video_id` dipakai kalau jawaban tidak menyebut ID lagunya.
pub fn parse_player(answer: &Value, video_id: &str) -> Result<Resolved> {
    let status = answer.pointer("/playabilityStatus/status").and_then(Value::as_str).unwrap_or("");
    if status != "OK" {
        let reason = answer.pointer("/playabilityStatus/reason").and_then(Value::as_str).unwrap_or("");
        let status = if status.is_empty() { "TANPA_STATUS" } else { status };
        return Err(Error::Unplayable { status: status.to_owned(), reason: reason.to_owned() });
    }

    let formats = parse_formats(answer);
    let format = pick_format(&formats).cloned().ok_or(Error::NoAudioFormat)?;

    let details = answer.get("videoDetails");
    let text = |key: &str| details.and_then(|d| d.get(key)).and_then(Value::as_str).map(str::to_owned);

    Ok(Resolved {
        video_id: text("videoId").unwrap_or_else(|| video_id.to_owned()),
        title: text("title"),
        author: text("author").map(strip_topic),
        duration_secs: details
            .and_then(|d| d.get("lengthSeconds"))
            .and_then(as_u64)
            .and_then(|seconds| u32::try_from(seconds).ok()),
        format,
        expires_in_secs: answer.pointer("/streamingData/expiresInSeconds").and_then(as_u64),
        source: ResolveSource::InnerTube,
        user_agent: UA_VISIONOS.to_owned(),
        hls_manifest: answer.pointer("/streamingData/hlsManifestUrl").and_then(Value::as_str).map(str::to_owned),
    })
}

/// Semua format audio dalam jawaban yang alamatnya langsung bisa dipakai.
/// Format video dan format yang alamatnya masih disandikan dilewati.
pub fn parse_formats(answer: &Value) -> Vec<AudioFormat> {
    answer
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(parse_format).collect())
        .unwrap_or_default()
}

fn parse_format(entry: &Value) -> Option<AudioFormat> {
    let (mime, codecs) = split_mime(entry.get("mimeType")?.as_str()?);
    if !mime.starts_with("audio/") {
        return None;
    }
    let url = entry.get("url")?.as_str()?.to_owned();
    let number = |key: &str| entry.get(key).and_then(as_u64);

    Some(AudioFormat {
        itag: u32::try_from(number("itag")?).ok()?,
        mime: mime.to_owned(),
        codecs: codecs.to_owned(),
        bitrate: number("averageBitrate")
            .or_else(|| number("bitrate"))
            .and_then(|bits| u32::try_from(bits).ok())
            .unwrap_or(0),
        content_length: number("contentLength"),
        sample_rate: number("audioSampleRate").and_then(|rate| u32::try_from(rate).ok()),
        channels: number("audioChannels").and_then(|count| u8::try_from(count).ok()),
        duration_ms: number("approxDurationMs"),
        loudness_db: entry.get("loudnessDb").and_then(Value::as_f64).map(|db| db as f32),
        is_drc: entry.get("isDrc").and_then(Value::as_bool).unwrap_or(false),
        is_default_track: entry.pointer("/audioTrack/audioIsDefault").and_then(Value::as_bool).unwrap_or(true),
        url,
    })
}

/// Memecah `audio/mp4; codecs="mp4a.40.2"` menjadi jenis wadah dan kodek.
fn split_mime(mime_type: &str) -> (&str, &str) {
    let (mime, rest) = mime_type.split_once(';').unwrap_or((mime_type, ""));
    let codecs = rest.split_once("codecs=").map(|(_, codecs)| codecs.trim().trim_matches('"')).unwrap_or("");
    (mime.trim(), codecs)
}

/// YouTube mengirim banyak angka sebagai teks, misalnya `"3184040"`.
fn as_u64(value: &Value) -> Option<u64> {
    match value {
        Value::String(text) => text.parse().ok(),
        other => other.as_u64(),
    }
}

/// Kanal lagu buatan YouTube bernama "Hindia - Topic". Akhiran itu bukan
/// bagian dari nama penyanyi.
fn strip_topic(author: String) -> String {
    match author.strip_suffix(" - Topic") {
        Some(name) => name.to_owned(),
        None => author,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const OK: &str = include_str!("../../tests/data/player_ok.json");
    const LOGIN_REQUIRED: &str = include_str!("../../tests/data/player_login_required.json");

    #[test]
    fn reads_real_answer() {
        let answer: Value = serde_json::from_str(OK).unwrap();

        let formats = parse_formats(&answer);
        let itags: Vec<u32> = formats.iter().map(|f| f.itag).collect();
        assert_eq!(itags, [139, 140, 249, 250, 251], "format video harus dilewati");

        let resolved = parse_player(&answer, "xxxxxxxxxxx").unwrap();
        assert_eq!(resolved.video_id, "_BJpBN9ZReQ");
        assert_eq!(resolved.title.as_deref(), Some("Evaluasi"));
        assert_eq!(resolved.author.as_deref(), Some("Hindia"));
        assert_eq!(resolved.duration_secs, Some(197));
        assert_eq!(resolved.expires_in_secs, Some(21_540));
        assert_eq!(resolved.source, ResolveSource::InnerTube);

        let format = &resolved.format;
        assert_eq!(format.itag, 140);
        assert_eq!(format.mime, "audio/mp4");
        assert_eq!(format.codecs, "mp4a.40.2");
        assert_eq!(format.bitrate, 129_591);
        assert_eq!(format.content_length, Some(3_184_040));
        assert_eq!(format.sample_rate, Some(44_100));
        assert_eq!(format.channels, Some(2));
        assert_eq!(format.duration_ms, Some(196_558));
        assert_eq!(format.loudness_db, Some(6.87));
        assert!(!format.is_drc);
        assert!(format.is_default_track);
        assert!(format.url.contains("itag=140"));
    }

    #[test]
    fn refusal_carries_status_and_reason() {
        let answer: Value = serde_json::from_str(LOGIN_REQUIRED).unwrap();
        match parse_player(&answer, "_BJpBN9ZReQ") {
            Err(Error::Unplayable { status, reason }) => {
                assert_eq!(status, "LOGIN_REQUIRED");
                assert!(reason.contains("bukan bot"));
            }
            other => panic!("seharusnya ditolak, hasilnya {other:?}"),
        }
    }

    #[test]
    fn empty_answer_is_a_refusal() {
        assert!(matches!(
            parse_player(&json!({}), "_BJpBN9ZReQ"),
            Err(Error::Unplayable { status, .. }) if status == "TANPA_STATUS"
        ));
    }

    #[test]
    fn playable_without_usable_audio() {
        let answer = json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "adaptiveFormats": [
                { "itag": 251, "mimeType": "audio/webm; codecs=\"opus\"", "url": "https://contoh.invalid/a" },
                { "itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "signatureCipher": "s=x&url=y" },
            ] },
        });
        assert!(matches!(parse_player(&answer, "_BJpBN9ZReQ"), Err(Error::NoAudioFormat)));
    }

    #[test]
    fn mime_parts() {
        assert_eq!(split_mime("audio/mp4; codecs=\"mp4a.40.2\""), ("audio/mp4", "mp4a.40.2"));
        assert_eq!(split_mime("audio/webm; codecs=\"opus\""), ("audio/webm", "opus"));
        assert_eq!(split_mime("audio/mp4"), ("audio/mp4", ""));
    }

    #[test]
    fn topic_suffix() {
        assert_eq!(strip_topic("Hindia - Topic".to_owned()), "Hindia");
        assert_eq!(strip_topic("Hindia".to_owned()), "Hindia");
    }
}
