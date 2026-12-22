package site.bftx.video

import org.json.JSONObject

/**
 * Jembatan ke mesin Rust (crates/android di repo). Satu fungsi: nama perintah dan argumen JSON,
 * jawabannya JSON `{"ok": ...}` atau `{"error": {"kind", "message"}}`.
 */
object Native {
    init {
        System.loadLibrary("bftx_video_android")
    }

    @JvmStatic
    external fun call(method: String, args: String): String?
}

/**
 * Galat dari mesin. [kind] `network` berarti tidak bisa terhubung, `signed_out` berarti sesi akun
 * Google tidak dikenali, `unplayable` berarti YouTube menolak memutar videonya dengan keterangan
 * [status].
 */
class EngineError(val kind: String, message: String, val status: String? = null) : Exception(message) {
    val offline: Boolean get() = kind == "network"
}

/**
 * Menjalankan perintah mesin dan mengembalikan isian `ok` (bisa [JSONObject.NULL]). Melempar
 * [EngineError] kalau gagal. Hampir semuanya menunggu jaringan, jadi jangan dipanggil di utas
 * tampilan.
 */
fun engineCall(method: String, args: JSONObject = JSONObject()): Any {
    val text = Native.call(method, args.toString()) ?: throw EngineError("other", "mesin tidak menjawab")
    val answer = JSONObject(text)
    val error = answer.optJSONObject("error")
    if (error != null) {
        throw EngineError(error.optString("kind", "other"), error.optString("message", ""), error.optString("status").ifEmpty { null })
    }
    return answer.opt("ok") ?: JSONObject.NULL
}
