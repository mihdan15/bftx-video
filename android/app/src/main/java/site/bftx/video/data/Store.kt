package site.bftx.video.data

import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.json.JSONArray
import org.json.JSONObject

/** Yang terjadi pada videonya saat aplikasi ditinggalkan. */
enum class Leaving(val key: String, val label: String) {
    PICTURE("gambar", "Gambar kecil"),
    SOUND("suara", "Suara saja"),
    PAUSE("jeda", "Jeda"),
    ;

    companion object {
        fun of(key: String): Leaving = entries.firstOrNull { it.key == key } ?: PICTURE
    }
}

/** Dub yang terakhir dipilih: [Sound.id], atau kode bahasanya saja kalau dipilih di Pengaturan. */
data class SoundChoice(val id: String, val name: String) {
    val language: String get() = id.substringBefore('.')
}

/** Letak video kecil: 0 di tepi kiri atau atas, 1 di tepi kanan atau bawah. */
data class MiniPlace(val x: Float = 1f, val y: Float = 1f)

/** Pengaturan yang diingat antar sesi. */
data class Settings(
    /** Kualitas yang dikunci, misalnya 720. Null berarti otomatis. */
    val quality: Int? = null,
    /** Kualitas paling tinggi lewat data seluler. Null berarti tanpa batas. */
    val mobileCap: Int? = 720,
    /** Setelah video selesai, video berikutnya diputar. */
    val autoplay: Boolean = true,
    /** Dub yang diputar kalau videonya punya. Null berarti suara asli. */
    val sound: SoundChoice? = null,
    /** Subtitle ditampilkan kalau videonya punya. */
    val captions: Boolean = false,
    /** Bahasa subtitle yang terakhir dipilih, misalnya `id`. */
    val captionLanguage: String? = null,
    val captionLook: CaptionLook = CaptionLook(),
    /** Kecepatan putar, 1 berarti biasa. */
    val rate: Float = 1f,
    val leaving: Leaving = Leaving.PICTURE,
    /** Video yang ditonton dicatat di riwayat. */
    val keepHistory: Boolean = true,
    /** Tempat video kecil terakhir dilepas. */
    val mini: MiniPlace = MiniPlace(),
    /** Versi baru aplikasi dicari sekali sehari. */
    val checkUpdates: Boolean = true,
    /** Kapan versi baru terakhir dicari, dalam detik sejak 1970, dan nomor versi yang ditemukan. */
    val updateChecked: Long = 0,
    val updateFound: String? = null,
    /** Di layar penuh, gambarnya memenuhi layar walaupun tepinya terpotong. */
    val fill: Boolean = false,
    /** Video baru dari kanal langganan diberitahukan. */
    val notify: Boolean = false,
    /** Kanal yang loncengnya berbeda dari [notify], menurut ID-nya. */
    val bells: Map<String, Boolean> = emptyMap(),
) {
    /** Video baru dari kanal ini diberitahukan. */
    fun rings(channel: String): Boolean = bells[channel] ?: notify

    fun withBell(channel: String, on: Boolean): Settings =
        copy(bells = if (on == notify) bells - channel else bells + (channel to on))

    /** Satu sakelar untuk semua kanal, jadi pengecualiannya dihapus. */
    fun withNotify(on: Boolean): Settings = copy(notify = on, bells = emptyMap())
}

/** Satu video di riwayat tontonan. */
data class Watched(
    val video: Video,
    /** Kapan terakhir ditonton, dalam detik sejak 1970. */
    val at: Long,
    /** Sampai detik berapa, dan panjang videonya. Nol untuk siaran langsung. */
    val position: Int,
    val length: Int,
) {
    /** Bagian yang sudah ditonton, 0 sampai 1. */
    val share: Float get() = if (length == 0) 0f else (position.toFloat() / length).coerceIn(0f, 1f)

    /** Ditinggalkan di tengah jalan, jadi masih bisa dilanjutkan. */
    val isUnfinished: Boolean get() = position >= 10 && position + CREDITS < length && share < 0.97f

    private companion object {
        /** Sisa video yang lebih pendek dari ini dianggap sudah selesai ditonton, dalam detik. */
        const val CREDITS = 15
    }
}

/** Video terkait dari satu video yang pernah ditonton. */
data class Picks(val from: String, val videos: List<Video>)

/** Tombol yang mengubah daftar pengguna. [kind] nama yang dikenal mesin. */
sealed interface Mark {
    val kind: String
    val id: String

    data class Liked(val video: Video) : Mark {
        override val kind get() = "liked"
        override val id get() = video.id
    }

    data class Later(val video: Video) : Mark {
        override val kind get() = "later"
        override val id get() = video.id
    }

    data class Following(val channel: Channel) : Mark {
        override val kind get() = "following"
        override val id get() = channel.id
    }

    data class Saved(val playlist: Playlist) : Mark {
        override val kind get() = "saved"
        override val id get() = playlist.id
    }
}

/**
 * Daftar yang disusun pengguna dengan tombol-tombol di aplikasi. Ada dua: yang disimpan di HP ini,
 * dan milik akun Google selama masuk. Semuanya urut dari yang terbaru.
 */
data class Lists(
    val later: List<Video> = emptyList(),
    val liked: List<Video> = emptyList(),
    /** Kanal langganan. */
    val channels: List<Channel> = emptyList(),
    /** Playlist yang disimpan. */
    val playlists: List<Playlist> = emptyList(),
    /** Unggahan terbaru kanal langganan, dan kapan terakhir diperiksa. */
    val latest: List<Video> = emptyList(),
    val latestAt: Long = 0,
) {
    fun isLater(id: String): Boolean = later.any { it.id == id }

    fun isLiked(id: String): Boolean = liked.any { it.id == id }

    fun isFollowing(channel: String): Boolean = channels.any { it.id == channel }

    fun isSaved(playlist: String): Boolean = playlists.any { it.id == playlist }

    fun has(mark: Mark): Boolean = when (mark) {
        is Mark.Liked -> isLiked(mark.id)
        is Mark.Later -> isLater(mark.id)
        is Mark.Following -> isFollowing(mark.id)
        is Mark.Saved -> isSaved(mark.id)
    }

    /**
     * Daftar dengan [mark] dinyalakan atau dimatikan. Unggahan kanal yang tidak dilanggani lagi
     * ikut hilang dari daftar terbaru.
     */
    fun with(mark: Mark, on: Boolean): Lists = when (mark) {
        is Mark.Liked -> copy(liked = put(liked, mark.video, on) { it.id == mark.id })
        is Mark.Later -> copy(later = put(later, mark.video, on) { it.id == mark.id })
        is Mark.Saved -> copy(playlists = put(playlists, mark.playlist, on) { it.id == mark.id })
        is Mark.Following -> copy(
            channels = put(channels, mark.channel, on) { it.id == mark.id },
            latest = if (on) latest else latest.filter { it.owner.id != mark.id },
        )
    }

    /**
     * Memperbarui unggahan terbaru dari kanal-kanal yang menjawab. Yang dari kanal lain dibiarkan,
     * misalnya karena umpannya sedang rusak. Foto kanalnya diisi dari daftar langganan. Video yang
     * diunggah dua kanal bersama-sama datang dua kali, dan dicatat sekali.
     */
    fun withUploads(uploads: List<Uploads>): Lists {
        val owners = channels.associateBy { it.id }
        val answered = uploads.filter { it.channel in owners }
        val names = answered.mapTo(HashSet<String?>()) { it.channel }
        val videos = latest.filter { it.owner.id !in names } + answered.flatMap { it.videos }
        val sorted = videos.distinctBy { it.id }.sortedByDescending { it.time ?: 0L }
        return copy(latest = sorted.take(LATEST_KEPT).map { video -> owners[video.owner.id]?.let { video.copy(owner = it.asOwner()) } ?: video })
    }

    val isEmpty: Boolean get() = later.isEmpty() && liked.isEmpty() && playlists.isEmpty() && channels.isEmpty()

    companion object {
        /** Unggahan terbaru yang diingat antar sesi. */
        const val LATEST_KEPT = 60

        /** Yang sudah ada di daftar tetap di tempatnya. */
        private fun <T> put(list: List<T>, item: T, on: Boolean, same: (T) -> Boolean): List<T> = when {
            !on -> list.filterNot(same)
            list.any(same) -> list
            else -> listOf(item) + list
        }
    }
}

/** Koleksi yang disimpan di HP ini. */
data class Library(
    /** Video yang pernah ditonton, tanpa kembar, urut dari yang terbaru. */
    val history: List<Watched> = emptyList(),
    val lists: Lists = Lists(),
    /** Bahan untuk rak anjuran di beranda. */
    val picks: List<Picks> = emptyList(),
    /** Kata yang terakhir dicari. */
    val searches: List<String> = emptyList(),
) {
    /** Bagian yang sudah ditonton per ID video. Yang sudah selesai bernilai 1. */
    val shares: Map<String, Float> by lazy { history.associate { it.video.id to if (it.isUnfinished) it.share else 1f } }

    /** Video yang ditinggalkan di tengah jalan. */
    val unfinished: List<Watched> get() = history.filter { it.isUnfinished }

    /** Detik untuk melanjutkan video yang belum selesai. */
    fun resume(id: String): Int? = history.firstOrNull { it.video.id == id }?.takeIf { it.isUnfinished }?.position

    /** Mencatat sampai mana video ditonton. Videonya pindah ke urutan teratas riwayat. */
    fun watched(video: Video, position: Int, length: Int, at: Long): Library =
        copy(history = (listOf(Watched(video, at, position, length)) + history.filter { it.video.id != video.id }).take(HISTORY_KEPT))

    fun forget(id: String): Library =
        copy(history = history.filter { it.video.id != id }, picks = picks.filter { it.from != id })

    /** Mengingat video terkait dari video yang ditonton, untuk anjuran di beranda. */
    fun rememberRelated(from: String, related: List<Video>): Library {
        val videos = related.filter { !it.short }.take(PICKS_EACH)
        val others = picks.filter { it.from != from }
        return copy(picks = if (videos.isEmpty()) others else (listOf(Picks(from, videos)) + others).take(PICKS_KEPT))
    }

    /** Anjuran dari video-video yang terakhir ditonton, bergantian asalnya, tanpa yang sudah ditonton. */
    fun suggested(most: Int): List<Video> {
        val chosen = LinkedHashMap<String, Video>()
        for (place in 0 until PICKS_EACH) {
            for (from in picks) {
                val video = from.videos.getOrNull(place) ?: continue
                if (video.id !in shares) chosen.putIfAbsent(video.id, video)
                if (chosen.size == most) return chosen.values.toList()
            }
        }
        return chosen.values.toList()
    }

    fun searched(query: String): Library {
        val text = query.trim()
        if (text.isEmpty()) return this
        return copy(searches = (listOf(text) + searches.filter { !it.equals(text, ignoreCase = true) }).take(SEARCHES_KEPT))
    }

    companion object {
        const val HISTORY_KEPT = 400
        const val SEARCHES_KEPT = 12

        /** Video terakhir yang video terkaitnya diingat, dan jumlahnya dari tiap video. */
        const val PICKS_KEPT = 4
        const val PICKS_EACH = 12
    }
}

/**
 * Pengaturan, koleksi, dan kabar unggahan di folder aplikasi, sebagai `pengaturan.json`,
 * `koleksi.json`, dan `unggahan.json`. Bentuk koleksinya sama dengan versi Windows. Diubah dari utas
 * tampilan saja. Berkas ditulis di utas lain, lewat berkas sementara yang lalu diganti namanya,
 * supaya berkas lama tidak rusak kalau penulisan terputus.
 */
class Store(private val folder: File) {
    private val writer = Executors.newSingleThreadScheduledExecutor { Thread(it, "video-simpan") }

    /** Penulisan yang masih menunggu, per nama berkas. */
    private class Waiting(val write: () -> Unit, val due: ScheduledFuture<*>)

    private val waiting = HashMap<String, Waiting>()

    private val _library = MutableStateFlow(read(LIBRARY)?.let(::library) ?: Library())
    val library: StateFlow<Library> = _library

    private val _settings = MutableStateFlow(read(SETTINGS)?.let(::settings) ?: Settings())
    val settings: StateFlow<Settings> = _settings

    private val _news = MutableStateFlow(read(NEWS)?.let(::news) ?: News())
    val news: StateFlow<News> = _news

    fun update(change: (Settings) -> Settings) {
        val next = change(_settings.value)
        if (next == _settings.value) return
        _settings.value = next
        later(SETTINGS) { settingsJson(next) }
    }

    fun change(change: (Library) -> Library) {
        val next = change(_library.value)
        if (next == _library.value) return
        _library.value = next
        later(LIBRARY) { libraryJson(next) }
    }

    fun note(change: (News) -> News) {
        val next = change(_news.value)
        if (next == _news.value) return
        _news.value = next
        later(NEWS) { newsJson(next) }
    }

    /** Mengubah daftar di HP ini. */
    fun mark(mark: Mark, on: Boolean) = change { it.copy(lists = it.lists.with(mark, on)) }

    fun clearHistory() = change { it.copy(history = emptyList(), picks = emptyList()) }

    fun clearSearches() = change { it.copy(searches = emptyList()) }

    /**
     * Berkasnya ditulis setelah tidak ada perubahan lagi sebentar, karena beberapa perubahan sering
     * datang beruntun.
     */
    private fun later(name: String, content: () -> JSONObject) {
        waiting[name]?.due?.cancel(false)
        val write = { write(name, content().toString()) }
        waiting[name] = Waiting(write, writer.schedule(write, SETTLE_MS, TimeUnit.MILLISECONDS))
    }

    /** Menulis yang masih menunggu sekarang juga, karena prosesnya bisa segera dihentikan. */
    fun flush() {
        for (left in waiting.values) if (left.due.cancel(false)) writer.execute(left.write)
        waiting.clear()
    }

    private fun write(name: String, text: String) {
        runCatching {
            folder.mkdirs()
            val temporary = File(folder, "$name.tmp")
            temporary.writeText(text)
            if (!temporary.renameTo(File(folder, name))) {
                File(folder, name).delete()
                temporary.renameTo(File(folder, name))
            }
        }
    }

    private fun read(name: String): JSONObject? {
        val file = File(folder, name)
        if (!file.exists()) return null
        return runCatching { JSONObject(file.readText()) }.getOrElse {
            // Berkas yang rusak disisihkan supaya tidak tertimpa berkas kosong.
            file.renameTo(File(folder, "$name.rusak"))
            null
        }
    }

    companion object {
        const val LIBRARY = "koleksi.json"
        const val SETTINGS = "pengaturan.json"
        const val NEWS = "unggahan.json"

        /** Berkas ditulis setelah isinya tidak berubah selama ini. */
        private const val SETTLE_MS = 400L

        private fun put(value: Any?): Any = value ?: JSONObject.NULL

        private fun number(o: JSONObject, name: String, usual: Int?): Int? = when {
            !o.has(name) -> usual
            o.isNull(name) -> null
            else -> o.optInt(name)
        }

        fun settingsJson(s: Settings): JSONObject = JSONObject()
            .put("quality", put(s.quality))
            .put("mobileCap", put(s.mobileCap))
            .put("autoplay", s.autoplay)
            .put("sound", put(s.sound?.let { JSONObject().put("id", it.id).put("name", it.name) }))
            .put("captions", s.captions)
            .put("captionLanguage", put(s.captionLanguage))
            .put("captionLook", lookJson(s.captionLook))
            .put("rate", s.rate.toDouble())
            .put("leaving", s.leaving.key)
            .put("keepHistory", s.keepHistory)
            .put("mini", JSONArray(listOf(s.mini.x.toDouble(), s.mini.y.toDouble())))
            .put("checkUpdates", s.checkUpdates)
            .put("updateChecked", s.updateChecked)
            .put("updateFound", put(s.updateFound))
            .put("fill", s.fill)
            .put("notify", s.notify)
            .put("bells", JSONObject().apply { for ((channel, on) in s.bells) put(channel, on) })

        /** Isian yang tidak ada, misalnya dari versi lama, memakai nilai bawaan. */
        fun settings(o: JSONObject): Settings {
            val usual = Settings()
            return Settings(
                quality = number(o, "quality", usual.quality),
                mobileCap = number(o, "mobileCap", usual.mobileCap),
                autoplay = o.optBoolean("autoplay", usual.autoplay),
                sound = o.optJSONObject("sound")?.let { sound -> Json.str(sound, "id")?.let { SoundChoice(it, sound.optString("name")) } },
                captions = o.optBoolean("captions", usual.captions),
                captionLanguage = Json.str(o, "captionLanguage"),
                captionLook = o.optJSONObject("captionLook")?.let(::look) ?: usual.captionLook,
                rate = o.optDouble("rate", usual.rate.toDouble()).toFloat().coerceIn(0.25f, 2f),
                leaving = Leaving.of(o.optString("leaving")),
                keepHistory = o.optBoolean("keepHistory", usual.keepHistory),
                mini = o.optJSONArray("mini")?.let { MiniPlace(share(it.optDouble(0)), share(it.optDouble(1))) } ?: usual.mini,
                checkUpdates = o.optBoolean("checkUpdates", usual.checkUpdates),
                updateChecked = o.optLong("updateChecked", usual.updateChecked),
                updateFound = Json.str(o, "updateFound"),
                fill = o.optBoolean("fill", usual.fill),
                notify = o.optBoolean("notify", usual.notify),
                bells = o.optJSONObject("bells")?.let { bells -> bells.keys().asSequence().associateWith { bells.optBoolean(it) } }.orEmpty(),
            )
        }

        fun newsJson(news: News): JSONObject = JSONObject()
            .put("checked", news.checked)
            .put("memory", Json.memoryJson(news.memory))
            .put("unseen", Json.videosJson(news.unseen))
            .put("listed", JSONArray(news.listed))

        fun news(o: JSONObject): News = News(
            checked = o.optLong("checked"),
            memory = Json.memory(o.optJSONObject("memory")),
            unseen = Json.videos(o.optJSONArray("unseen")),
            listed = Json.texts(o.optJSONArray("listed")).toSet(),
        )

        private fun lookJson(look: CaptionLook): JSONObject = JSONObject()
            .put("size", look.size.key)
            .put("ink", look.ink.key)
            .put("backing", look.backing.key)
            .put("edge", look.edge.key)
            .put("spot", look.spot.key)

        private fun look(o: JSONObject): CaptionLook = CaptionLook(
            size = part(o, "size", CaptionSize.MEDIUM),
            ink = part(o, "ink", CaptionInk.WHITE),
            backing = part(o, "backing", CaptionBacking.MEDIUM),
            edge = part(o, "edge", CaptionEdge.NONE),
            spot = part(o, "spot", CaptionSpot.BOTTOM),
        )

        /** Pilihan yang tidak dikenal, misalnya dari versi yang lebih baru, memakai [usual]. */
        private inline fun <reified T> part(o: JSONObject, name: String, usual: T): T where T : Enum<T>, T : LookPart =
            enumValues<T>().firstOrNull { it.key == o.optString(name) } ?: usual

        private fun share(number: Double): Float = if (number.isNaN()) 1f else number.toFloat().coerceIn(0f, 1f)

        /** Daftar pengguna, juga di dalam koleksi: isiannya sejajar dengan riwayat. */
        fun listsJson(lists: Lists): JSONObject = JSONObject()
            .put("later", Json.videosJson(lists.later))
            .put("liked", Json.videosJson(lists.liked))
            .put("channels", JSONArray(lists.channels.map(Json::channelJson)))
            .put("playlists", JSONArray(lists.playlists.map(Json::playlistJson)))
            .put("latest", Json.videosJson(lists.latest))
            .put("latest_at", lists.latestAt)

        fun lists(o: JSONObject): Lists = Lists(
            later = Json.videos(o.optJSONArray("later")),
            liked = Json.videos(o.optJSONArray("liked")),
            channels = Json.list(o.optJSONArray("channels"), Json::channel),
            playlists = Json.list(o.optJSONArray("playlists"), Json::playlist),
            latest = Json.videos(o.optJSONArray("latest")),
            latestAt = o.optLong("latest_at"),
        )

        fun libraryJson(library: Library): JSONObject = listsJson(library.lists)
            .put(
                "history",
                JSONArray(
                    library.history.map {
                        JSONObject()
                            .put("video", Json.videoJson(it.video))
                            .put("at", it.at)
                            .put("position", it.position)
                            .put("length", it.length)
                    },
                ),
            )
            .put("picks", JSONArray(library.picks.map { JSONObject().put("from", it.from).put("videos", Json.videosJson(it.videos)) }))
            .put("searches", JSONArray(library.searches))

        fun library(o: JSONObject): Library = Library(
            history = Json.list(o.optJSONArray("history")) { entry ->
                val video = entry.optJSONObject("video")?.let(Json::video) ?: return@list null
                Watched(video, entry.optLong("at"), entry.optInt("position"), entry.optInt("length"))
            }.distinctBy { it.video.id },
            lists = lists(o),
            picks = Json.list(o.optJSONArray("picks")) { Picks(it.optString("from"), Json.videos(it.optJSONArray("videos"))) },
            searches = Json.texts(o.optJSONArray("searches")),
        )
    }
}
