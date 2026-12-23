package site.bftx.musik

import org.json.JSONObject

/**
 * Jembatan ke mesin Rust (crates/android di repo). Satu fungsi: nama perintah dan argumen JSON,
 * jawabannya JSON `{"ok": ...}` atau `{"error": {"kind", "message"}}`.
 */
object Native {
    init {
        System.loadLibrary("bftx_musik_android")
    }

    @JvmStatic
    external fun call(method: String, args: String): String?
}

/**
 * Galat dari mesin. [kind] `network` berarti tidak bisa terhubung, `signed_out` berarti sesi akun
 * Google tidak dikenali, `unplayable` berarti lagu tidak bisa diputar.
 */
class EngineError(val kind: String, message: String) : Exception(message) {
    val offline: Boolean get() = kind == "network"
    val signedOut: Boolean get() = kind == "signed_out"
}

/** Yang menjalankan perintah mesin. Hanya diganti di pengujian. */
internal var engine: (method: String, args: String) -> String? = { method, args -> Native.call(method, args) }

/**
 * Menjalankan perintah mesin dan mengembalikan isian `ok` (bisa [JSONObject.NULL]). Melempar
 * [EngineError] kalau gagal. Menunggu jaringan, jadi jangan dipanggil di utas tampilan.
 */
fun engineCall(method: String, args: JSONObject = JSONObject()): Any {
    val text = engine(method, args.toString()) ?: throw EngineError("other", "mesin tidak menjawab")
    val answer = JSONObject(text)
    val error = answer.optJSONObject("error")
    if (error != null) throw EngineError(error.optString("kind", "other"), error.optString("message", ""))
    return answer.opt("ok") ?: JSONObject.NULL
}
