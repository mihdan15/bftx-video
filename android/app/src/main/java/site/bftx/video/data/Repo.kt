package site.bftx.video.data

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import site.bftx.video.EngineError
import site.bftx.video.engineCall
import site.bftx.video.play.ShortsApi

/** Permintaan ke akun Google yang sedang dipakai. Diganti tiruan di uji. */
interface AccountApi {
    /** Memakai kuki sesi akun Google, atau kembali tanpa akun kalau [cookies] null. */
    suspend fun setSession(cookies: List<Pair<String, String>>?)

    suspend fun account(): Account

    suspend fun recommendations(): Feed

    suspend fun subscriptions(): Feed

    suspend fun history(): Feed

    suspend fun channels(): List<Channel>

    suspend fun playlists(): List<Playlist>

    suspend fun playlist(id: String): PlaylistPage

    suspend fun more(from: From, token: String): Feed

    /** Meneruskan sebuah tombol ke akun YouTube. */
    suspend fun mark(mark: Mark, on: Boolean)
}

/** Versi yang dirilis. [newer] kalau lebih baru dari yang sedang berjalan. */
data class Release(val version: String, val newer: Boolean)

/** Permintaan ke mesin, dijalankan di utas jaringan. */
object Repo : AccountApi, ShortsApi, UploadsApi {
    private suspend fun <T> io(block: () -> T): T = withContext(Dispatchers.IO) { readable(block) }

    /** Jawaban yang bentuknya tidak dikenal dijadikan galat mesin, supaya tidak menghentikan aplikasi. */
    private inline fun <T> readable(block: () -> T): T = try {
        block()
    } catch (error: JSONException) {
        throw EngineError("parse", error.message ?: "jawaban mesin tidak terbaca")
    }

    private fun array(value: Any): JSONArray =
        value as? JSONArray ?: throw EngineError("parse", "jawaban mesin tidak berbentuk daftar")

    private fun obj(value: Any): JSONObject =
        value as? JSONObject ?: throw EngineError("parse", "jawaban mesin tidak berbentuk objek")

    private fun args(vararg fields: Pair<String, Any?>): JSONObject =
        JSONObject().apply { for ((name, value) in fields) put(name, value ?: JSONObject.NULL) }

    suspend fun topic(topic: Topic): List<Shelf> = io { Json.shelves(array(engineCall("topic", args("topic" to topic.key)))) }

    suspend fun search(query: String, filter: Filter): SearchPage =
        io { Json.search(obj(engineCall("search", args("query" to query, "filter" to filter.key)))) }

    /** Saran pencarian untuk teks yang sedang diketik. */
    suspend fun suggest(text: String): List<String> = io { Json.texts(array(engineCall("suggest", args("text" to text)))) }

    /** Potongan berikutnya dari sebuah daftar. */
    override suspend fun more(from: From, token: String): Feed =
        io { Json.feed(obj(engineCall("more", args("from" to from.key, "token" to token)))) }

    suspend fun channel(id: String): ChannelPage = io {
        Json.channelPage(obj(engineCall("channel", args("id" to id)))) ?: throw EngineError("parse", "halaman kanal tidak dikenal")
    }

    /** Isi tab kanal. [params] dari [ChannelTab.params]. Urutan lain diminta dengan [more]. */
    suspend fun channelTab(id: String, params: String): ChannelFeed =
        io { Json.channelFeed(obj(engineCall("channel_tab", args("id" to id, "params" to params)))) }

    override suspend fun uploads(channels: List<Channel>, memory: Map<String, String>, most: Int): Checked = io {
        val asked = args("channels" to JSONArray(channels.map(Json::channelJson)), "memory" to Json.memoryJson(memory), "most" to most)
        Json.checked(obj(engineCall("uploads", asked)))
    }

    /** ID kanal dari nama pengenalnya, misalnya `@BlenderOfficial`. */
    suspend fun handle(handle: String): String = io { engineCall("handle", args("handle" to handle)) as String }

    override suspend fun playlist(id: String): PlaylistPage = io {
        Json.playlistPage(obj(engineCall("playlist", args("id" to id)))) ?: throw EngineError("parse", "playlist tidak dikenal")
    }

    /** Satu Shorts pilihan YouTube, dan kunci untuk yang sesudahnya. */
    suspend fun shorts(): Feed = io { Json.feed(obj(engineCall("shorts"))) }

    override suspend fun shortsAfter(id: String): Feed = io { Json.feed(obj(engineCall("shorts_after", args("id" to id)))) }

    // Keterangan video ditanyakan halaman tonton dan layanan pemutar. Yang sama hanya diminta sekali.
    private val background = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /** Yang terakhir diminta, urut dari yang paling lama. Dipakai dari beberapa utas. */
    private val details = LinkedHashMap<String, Deferred<Details>>()

    suspend fun details(id: String): Details {
        val asked = synchronized(details) {
            details.getOrPut(id) {
                while (details.size >= DETAILS_KEPT) details.remove(details.keys.first())
                background.async { Json.details(obj(engineCall("details", args("id" to id)))) }
            }
        }
        try {
            return asked.await()
        } catch (error: EngineError) {
            synchronized(details) { if (details[id] === asked) details.remove(id) }
            throw error
        }
    }

    /** Keterangan yang tersimpan dibuang, karena isinya bergantung pada akun yang membacanya. */
    fun forgetDetails() = synchronized(details) { details.clear() }

    /** Keterangan sebuah video dibuang, supaya tombol yang baru ditekan ikut terbaca lain kali. */
    fun forgetDetails(id: String) {
        synchronized(details) { details.remove(id) }
    }

    /** Memasang keterangan karangan. Hanya untuk pengujian tampilan. */
    fun putDetails(id: String, value: Details) {
        synchronized(details) { details[id] = CompletableDeferred(value) }
    }

    suspend fun comments(token: String): Comments = io { Json.comments(obj(engineCall("comments", args("token" to token)))) }

    /** Versi aplikasi yang terakhir dirilis, menurut GitHub. */
    suspend fun newestVersion(): Release = io {
        val found = obj(engineCall("update"))
        Release(found.getString("version"), found.getBoolean("newer"))
    }

    /** Versi [version] lebih baru dari yang sedang berjalan. */
    suspend fun isNewer(version: String): Boolean = io { engineCall("is_newer", args("version" to version)) == true }

    /** Menyiapkan sebuah video untuk diputar. Menunggu jaringan di utas pemanggil. */
    fun openBlocking(id: String): Opened = readable { Json.opened(obj(engineCall("open", args("id" to id)))) }

    /** Isi subtitle nomor [track] dari video yang sudah dibuka. */
    suspend fun captions(id: String, track: Int): List<Cue> =
        io { Json.cues(array(engineCall("captions", args("id" to id, "track" to track)))) }

    // Dua yang di bawah ini hanya menghitung di mesin, jadi boleh dipanggil di utas tampilan.

    /** Membaca alamat YouTube. Null untuk tulisan biasa. */
    fun link(text: String): Link? {
        if (text.isBlank()) return null
        return (engineCall("link", args("text" to text)) as? JSONObject)?.let(Json::link)
    }

    /** Gambar pratinjau untuk detik [at] di video sepanjang [length] detik. */
    fun tile(id: String, at: Double, length: Double): Tile? = try {
        (engineCall("tile", args("id" to id, "at" to at, "length" to length)) as? JSONObject)?.let(Json::tile)
    } catch (_: EngineError) {
        null
    }

    // Akun Google.

    override suspend fun setSession(cookies: List<Pair<String, String>>?) = io {
        val list = cookies?.let { pairs -> JSONArray(pairs.map { JSONArray().put(it.first).put(it.second) }) }
        engineCall("set_session", args("cookies" to list))
        Unit
    }

    override suspend fun account(): Account = io { Json.account(obj(engineCall("account"))) }

    override suspend fun recommendations(): Feed = io { Json.feed(obj(engineCall("recommendations"))) }

    override suspend fun subscriptions(): Feed = io { Json.feed(obj(engineCall("subscriptions"))) }

    override suspend fun history(): Feed = io { Json.feed(obj(engineCall("history"))) }

    override suspend fun channels(): List<Channel> = io { Json.list(array(engineCall("channels")), Json::channel) }

    override suspend fun playlists(): List<Playlist> = io { Json.list(array(engineCall("playlists")), Json::playlist) }

    override suspend fun mark(mark: Mark, on: Boolean) = io {
        engineCall("mark", args("kind" to mark.kind, "id" to mark.id, "on" to on))
        Unit
    }

    /** Keterangan dari sebanyak ini video disimpan. Shorts bisa ditonton ratusan sekali buka. */
    private const val DETAILS_KEPT = 60
}
