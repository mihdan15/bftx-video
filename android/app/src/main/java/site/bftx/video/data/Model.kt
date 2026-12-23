package site.bftx.video.data

import org.json.JSONArray
import org.json.JSONObject

/** Kanal pemilik sebuah video atau playlist. */
data class Owner(val name: String = "", val id: String? = null, val avatar: String? = null)

enum class Broadcast(val key: String) {
    NO("No"),
    LIVE("Live"),
    UPCOMING("Upcoming"),
}

/** Satu video di daftar mana pun. Bentuk JSON-nya sama dengan berkas koleksi di Windows. */
data class Video(
    val id: String,
    val title: String = "",
    val owner: Owner = Owner(),
    val seconds: Int? = null,
    /** Jumlah penonton seperti ditulis YouTube. */
    val views: String? = null,
    /** "9 tahun lalu" dari YouTube, atau `@` diikuti detik sejak 1970. Dibaca lewat [age]. */
    val published: String? = null,
    val broadcast: Broadcast = Broadcast.NO,
    /** Video tegak pendek (Shorts). */
    val short: Boolean = false,
    /** Potongan deskripsi yang cocok dengan kata pencarian. Tidak ikut disimpan. */
    val snippet: String? = null,
) {
    val isLive: Boolean get() = broadcast == Broadcast.LIVE

    val address: String get() = if (short) "https://www.youtube.com/shorts/$id" else "https://www.youtube.com/watch?v=$id"

    /** Kapan diunggah atau mulai disiarkan, dalam detik sejak 1970, kalau waktunya diketahui. */
    val time: Long? get() = published?.takeIf { it.startsWith("@") }?.drop(1)?.toLongOrNull()

    /** Umur video, atau kapan siarannya mulai. */
    fun age(now: Long = System.currentTimeMillis() / 1000): String? =
        if (published?.startsWith("@") == true) time?.let { relative(it, now) } else published

    /** Jumlah penonton dan umur video, untuk satu baris di bawah judulnya. */
    val facts: String get() = listOfNotNull(views, age()).joinToString(" \u00B7 ")

    /** Video yang isian kosongnya dilengkapi dari halaman tontonnya, misalnya yang dibuka dari tautan. */
    fun completed(details: Details): Video = copy(
        title = title.ifEmpty { details.title },
        owner = if (details.channel.id.isEmpty()) owner else details.channel.asOwner(),
        views = views ?: details.views?.let(::shortViews),
        published = published ?: details.age,
    )
}

/**
 * Jumlah penonton yang diringkas seperti di daftar video: "23.715.040 x ditonton" menjadi
 * "23 jt x ditonton".
 */
fun shortViews(views: String): String {
    val count = views.substringBefore(' ').replace(".", "").toLongOrNull()
    if (count == null || count < 1000 || ' ' !in views) return views
    return "${shortCount(count)} ${views.substringAfter(' ')}"
}

/** Angka yang diringkas: 12345 menjadi "12 rb", 1500000 menjadi "1,5 jt". */
fun shortCount(count: Long): String {
    val (unit, name) = when {
        count < 1_000L -> return count.toString()
        count < 1_000_000L -> 1_000L to "rb"
        count < 1_000_000_000L -> 1_000_000L to "jt"
        else -> 1_000_000_000L to "M"
    }
    val tenths = count * 10 / unit
    return if (tenths < 100 && tenths % 10 != 0L) "${tenths / 10},${tenths % 10} $name" else "${tenths / 10} $name"
}

/** Jarak waktu [then] dari [now], dalam detik: "3 hari lalu" atau "Mulai 2 jam lagi". */
fun relative(then: Long, now: Long): String {
    val span = kotlin.math.abs(then - now)
    val unit = listOf(
        31_536_000L to "tahun",
        2_592_000L to "bulan",
        604_800L to "minggu",
        86_400L to "hari",
        3_600L to "jam",
        60L to "menit",
    ).firstOrNull { span >= it.first }
    return when {
        unit == null -> if (then > now) "Segera mulai" else "Baru saja"
        then > now -> "Mulai ${span / unit.first} ${unit.second} lagi"
        else -> "${span / unit.first} ${unit.second} lalu"
    }
}

data class Playlist(
    val id: String,
    val title: String = "",
    val owner: Owner = Owner(),
    /** Isinya, misalnya "38 video". */
    val size: String? = null,
    val thumbnail: String? = null,
) {
    val address: String get() = "https://www.youtube.com/playlist?list=$id"

    companion object {
        /** Playlist Tonton nanti milik akun. */
        const val LATER = "WL"

        /** Playlist video yang disukai akun. */
        const val LIKED = "LL"
    }
}

data class Channel(
    val id: String,
    val name: String = "",
    val avatar: String? = null,
    val subscribers: String? = null,
    val handle: String? = null,
    val about: String? = null,
) {
    val address: String get() = "https://www.youtube.com/channel/$id"

    fun asOwner(): Owner = Owner(name, id, avatar)
}

data class Account(val name: String, val handle: String? = null, val photo: String? = null)

sealed interface Item {
    data class OfVideo(val video: Video) : Item

    data class OfPlaylist(val playlist: Playlist) : Item

    data class OfChannel(val channel: Channel) : Item
}

val List<Item>.videos: List<Video> get() = mapNotNull { (it as? Item.OfVideo)?.video }

data class Shelf(val title: String, val items: List<Item>)

/** Sepotong daftar. [more] kunci untuk meminta potongan berikutnya. */
data class Feed(val items: List<Item> = emptyList(), val more: String? = null)

data class SearchPage(val feed: Feed, val shorts: List<Video>, val corrected: String?)

enum class Filter(val key: String, val label: String) {
    ALL("all", "Semua"),
    VIDEOS("videos", "Video"),
    CHANNELS("channels", "Kanal"),
    PLAYLISTS("playlists", "Playlist"),
    LIVE("live", "Live"),
    WEEK("week", "Minggu ini"),
    LONG("long", "Di atas 20 menit"),
}

enum class Topic(val key: String, val label: String) {
    MUSIC("music", "Musik"),
    GAMING("gaming", "Game"),
    NEWS("news", "Berita"),
    SPORTS("sports", "Olahraga"),
    LIVE("live", "Live"),
}

/** Asal sebuah kunci lanjutan. */
enum class From(val key: String) {
    CHANNEL("channel"),
    SEARCH("search"),
    RELATED("related"),
    PLAYLIST("playlist"),
    ACCOUNT("account"),
    SHORTS("shorts"),
}

/** Lanjutan sebuah daftar: kuncinya, dan asal kunci itu. */
data class Onward(val from: From, val token: String)

data class ChannelTab(val key: String, val name: String, val params: String)

/** Pilihan urutan, dengan kunci lanjutan yang meminta daftarnya. */
data class Sort(val name: String, val token: String)

data class ChannelPage(
    val channel: Channel,
    val banner: String?,
    val videos: String?,
    val tabs: List<ChannelTab>,
    val shelves: List<Shelf>,
)

data class ChannelFeed(val feed: Feed, val sorts: List<Sort> = emptyList())

data class PlaylistPage(val playlist: Playlist, val description: String?, val feed: Feed)

data class Chapter(val title: String, val start: Int)

/** Keterangan video yang sedang ditonton. */
data class Details(
    val title: String,
    val channel: Channel,
    val views: String?,
    val date: String?,
    val age: String?,
    val likes: String?,
    /** Disukai akun yang masuk. Null kalau dibaca tanpa akun. */
    val liked: Boolean?,
    val subscribed: Boolean?,
    val description: String,
    val related: List<Video>,
    val moreRelated: String?,
    /** Kunci komentar. Null kalau komentarnya dimatikan. */
    val comments: String?,
    val commentCount: String?,
    val chapters: List<Chapter>,
    val forKids: Boolean,
)

data class Comment(
    val author: String,
    val authorId: String?,
    val avatar: String?,
    val text: String,
    val published: String,
    val likes: String?,
    val replyCount: String?,
    val replies: String?,
    val pinned: Boolean,
    val byOwner: Boolean,
)

data class Comments(
    val total: String? = null,
    val list: List<Comment> = emptyList(),
    val more: String? = null,
    val sorts: List<Sort> = emptyList(),
)

/** Satu pilihan kualitas gambar. [quality] angka yang ditulis di menu, misalnya 1080. */
data class Variant(val quality: Int, val width: Int, val height: Int, val fps: Float)

/** Jenis sebuah suara. [key] sebutan dari mesin, [label] yang ditulis di menu. */
enum class SoundKind(val key: String, val label: String?) {
    ORIGINAL("original", "asli"),
    DUB("dub", "dub"),

    /** Dub yang dibuat YouTube dengan mesin. */
    AUTO("auto", "dub otomatis"),

    /** Dengan narator yang menceritakan gambarnya. */
    DESCRIBED("described", "deskripsi audio"),
    OTHER("other", null),
    ;

    companion object {
        fun of(key: String): SoundKind = entries.firstOrNull { it.key == key } ?: OTHER
    }
}

/**
 * Satu suara yang bisa dipilih: suara asli atau dub. [id] bahasa lalu angka jenisnya, misalnya
 * `id.10`. Tandanya sama di video lain, jadi dipakai untuk mengingat pilihan. [loudness] dalam LUFS.
 */
data class Sound(val id: String, val name: String, val language: String, val kind: SoundKind, val loudness: Double? = null)

/** Ukuran gambar pratinjau dan susunannya di satu lembar. */
data class Board(val width: Int, val height: Int, val columns: Int, val rows: Int)

/** Letak satu gambar pratinjau di lembarnya. */
data class Tile(val url: String, val column: Int, val row: Int)

/** Satu pilihan subtitle. */
data class Track(val name: String, val language: String, val automatic: Boolean)

/** Satu baris subtitle, dalam detik. */
data class Cue(val start: Double, val end: Double, val text: String)

/**
 * Video yang siap diputar. [master] memuat alamat IP pengguna, jadi hanya diberikan ke pemutar dan
 * tidak pernah ditulis ke log atau berkas.
 */
data class Opened(
    val id: String,
    val title: String,
    val channel: String,
    val channelId: String?,
    val seconds: Int?,
    val live: Boolean,
    val userAgent: String,
    val master: String,
    val variants: List<Variant>,
    /** Suara asli, lalu dubnya. Kosong kalau suaranya menyatu dengan gambar, seperti siaran langsung. */
    val sounds: List<Sound>,
    /** Kekerasan suara asli menurut YouTube, dalam LUFS. */
    val loudness: Double?,
    val board: Board?,
    val tracks: List<Track>,
) {
    override fun toString(): String = "Opened($id)"
}

/** Alamat YouTube yang ditempel atau dibagikan ke aplikasi ini. */
sealed interface Link {
    /** [short] kalau alamatnya alamat Shorts. */
    data class ToVideo(val id: String, val start: Int?, val short: Boolean = false) : Link

    data class ToPlaylist(val id: String) : Link

    data class ToChannel(val id: String) : Link

    /** Nama pengenal kanal. ID-nya harus ditanyakan ke YouTube. */
    data class ToHandle(val handle: String) : Link
}

/** Membaca dan menulis bentuk JSON mesin (lihat crates/android/src/dto.rs). */
object Json {
    fun str(o: JSONObject, name: String): String? =
        if (o.isNull(name)) null else o.optString(name).takeIf { it.isNotEmpty() }

    private fun int(o: JSONObject, name: String): Int? = if (o.isNull(name)) null else o.optInt(name)

    private fun decimal(o: JSONObject, name: String): Double? = if (o.isNull(name)) null else o.optDouble(name)

    private fun bool(o: JSONObject, name: String): Boolean? = if (o.isNull(name)) null else o.optBoolean(name)

    fun <T : Any> list(a: JSONArray?, read: (JSONObject) -> T?): List<T> =
        if (a == null) emptyList() else (0 until a.length()).mapNotNull { a.optJSONObject(it)?.let(read) }

    fun texts(a: JSONArray?): List<String> =
        if (a == null) emptyList() else (0 until a.length()).mapNotNull { a.optString(it).takeIf(String::isNotBlank) }

    private fun put(value: Any?): Any = value ?: JSONObject.NULL

    private fun owner(o: JSONObject?): Owner =
        if (o == null) Owner() else Owner(str(o, "name") ?: "", str(o, "id"), str(o, "avatar"))

    private fun ownerJson(owner: Owner): JSONObject =
        JSONObject().put("name", owner.name).put("id", put(owner.id)).put("avatar", put(owner.avatar))

    fun video(o: JSONObject): Video? {
        val id = str(o, "id") ?: return null
        return Video(
            id = id,
            title = str(o, "title") ?: "",
            owner = owner(o.optJSONObject("owner")),
            seconds = int(o, "seconds"),
            views = str(o, "views"),
            published = str(o, "published"),
            broadcast = Broadcast.entries.firstOrNull { it.key == o.optString("broadcast") } ?: Broadcast.NO,
            short = o.optBoolean("short"),
            snippet = str(o, "snippet"),
        )
    }

    fun videoJson(video: Video): JSONObject = JSONObject()
        .put("id", video.id)
        .put("title", video.title)
        .put("owner", ownerJson(video.owner))
        .put("seconds", put(video.seconds))
        .put("views", put(video.views))
        .put("published", put(video.published))
        .put("broadcast", video.broadcast.key)
        .put("short", video.short)

    fun videos(a: JSONArray?): List<Video> = list(a, ::video)

    fun checked(o: JSONObject): Checked = Checked(
        uploads = list(o.optJSONArray("uploads")) { Uploads(it.optString("channel"), videos(it.optJSONArray("videos"))) },
        fresh = videos(o.optJSONArray("fresh")),
        memory = memory(o.optJSONObject("memory")),
    )

    /** Ingatan mesin tentang tiap kanal. Isinya tidak dibaca di sini, hanya dikirim kembali. */
    fun memory(o: JSONObject?): Map<String, String> =
        o?.keys()?.asSequence()?.mapNotNull { id -> o.optJSONObject(id)?.let { id to it.toString() } }?.toMap().orEmpty()

    fun memoryJson(memory: Map<String, String>): JSONObject =
        JSONObject().apply { for ((id, known) in memory) put(id, JSONObject(known)) }

    fun videosJson(videos: List<Video>): JSONArray = JSONArray(videos.map(::videoJson))

    fun playlist(o: JSONObject): Playlist? {
        val id = str(o, "id") ?: return null
        return Playlist(id, str(o, "title") ?: "", owner(o.optJSONObject("owner")), str(o, "size"), str(o, "thumbnail"))
    }

    fun playlistJson(playlist: Playlist): JSONObject = JSONObject()
        .put("id", playlist.id)
        .put("title", playlist.title)
        .put("owner", ownerJson(playlist.owner))
        .put("size", put(playlist.size))
        .put("thumbnail", put(playlist.thumbnail))

    fun channel(o: JSONObject): Channel? {
        val id = str(o, "id") ?: return null
        return Channel(id, str(o, "name") ?: "", str(o, "avatar"), str(o, "subscribers"), str(o, "handle"), str(o, "about"))
    }

    fun channelJson(channel: Channel): JSONObject = JSONObject()
        .put("id", channel.id)
        .put("name", channel.name)
        .put("avatar", put(channel.avatar))
        .put("subscribers", put(channel.subscribers))
        .put("handle", put(channel.handle))
        .put("about", put(channel.about))

    fun account(o: JSONObject): Account = Account(str(o, "name") ?: "Akun Google", str(o, "handle"), str(o, "photo"))

    fun accountJson(account: Account): JSONObject =
        JSONObject().put("name", account.name).put("handle", put(account.handle)).put("photo", put(account.photo))

    private fun item(o: JSONObject): Item? =
        o.optJSONObject("video")?.let(::video)?.let(Item::OfVideo)
            ?: o.optJSONObject("playlist")?.let(::playlist)?.let(Item::OfPlaylist)
            ?: o.optJSONObject("channel")?.let(::channel)?.let(Item::OfChannel)

    fun shelves(a: JSONArray?): List<Shelf> = list(a) { o ->
        val items = list(o.optJSONArray("items"), ::item)
        if (items.isEmpty()) null else Shelf(str(o, "title") ?: "", items)
    }

    fun feed(o: JSONObject): Feed = Feed(list(o.optJSONArray("items"), ::item), str(o, "more"))

    fun search(o: JSONObject): SearchPage = SearchPage(feed(o), videos(o.optJSONArray("shorts")), str(o, "corrected"))

    private fun sorts(a: JSONArray?): List<Sort> =
        list(a) { o -> Sort(str(o, "name") ?: return@list null, str(o, "token") ?: return@list null) }

    fun channelPage(o: JSONObject): ChannelPage? {
        val channel = o.optJSONObject("channel")?.let(::channel) ?: return null
        val tabs = list(o.optJSONArray("tabs")) { tab ->
            ChannelTab(str(tab, "tab") ?: return@list null, str(tab, "name") ?: return@list null, str(tab, "params") ?: "")
        }
        return ChannelPage(channel, str(o, "banner"), str(o, "videos"), tabs, shelves(o.optJSONArray("shelves")))
    }

    fun channelFeed(o: JSONObject): ChannelFeed = ChannelFeed(feed(o), sorts(o.optJSONArray("sorts")))

    fun playlistPage(o: JSONObject): PlaylistPage? {
        val playlist = o.optJSONObject("playlist")?.let(::playlist) ?: return null
        return PlaylistPage(playlist, str(o, "description"), feed(o))
    }

    fun details(o: JSONObject): Details = Details(
        title = str(o, "title") ?: "",
        // Kanal yang ID-nya tidak disebut YouTube tetap punya nama.
        channel = o.optJSONObject("channel")?.let { channel(it) ?: Channel("", str(it, "name") ?: "", str(it, "avatar")) } ?: Channel(""),
        views = str(o, "views"),
        date = str(o, "date"),
        age = str(o, "age"),
        likes = str(o, "likes"),
        liked = bool(o, "liked"),
        subscribed = bool(o, "subscribed"),
        description = str(o, "description") ?: "",
        related = videos(o.optJSONArray("related")),
        moreRelated = str(o, "moreRelated"),
        comments = str(o, "comments"),
        commentCount = str(o, "commentCount"),
        chapters = list(o.optJSONArray("chapters")) { Chapter(str(it, "title") ?: "", it.optInt("start")) },
        forKids = o.optBoolean("forKids"),
    )

    private fun comment(o: JSONObject): Comment = Comment(
        author = str(o, "author") ?: "",
        authorId = str(o, "authorId"),
        avatar = str(o, "avatar"),
        text = str(o, "text") ?: "",
        published = str(o, "published") ?: "",
        likes = str(o, "likes"),
        replyCount = str(o, "replyCount"),
        replies = str(o, "replies"),
        pinned = o.optBoolean("pinned"),
        byOwner = o.optBoolean("byOwner"),
    )

    fun comments(o: JSONObject): Comments =
        Comments(str(o, "total"), list(o.optJSONArray("list"), ::comment), str(o, "more"), sorts(o.optJSONArray("sorts")))

    fun opened(o: JSONObject): Opened = Opened(
        id = o.getString("id"),
        title = str(o, "title") ?: "",
        channel = str(o, "channel") ?: "",
        channelId = str(o, "channelId"),
        seconds = int(o, "seconds"),
        live = o.optBoolean("live"),
        userAgent = o.getString("userAgent"),
        master = o.getString("master"),
        variants = list(o.optJSONArray("variants")) {
            Variant(it.optInt("quality"), it.optInt("width"), it.optInt("height"), it.optDouble("fps", 30.0).toFloat())
        },
        sounds = list(o.optJSONArray("sounds")) {
            Sound(it.getString("id"), str(it, "name") ?: "", str(it, "language") ?: "", SoundKind.of(it.optString("kind")), decimal(it, "loudness"))
        },
        loudness = decimal(o, "loudness"),
        board = o.optJSONObject("storyboard")?.let {
            Board(it.optInt("width"), it.optInt("height"), it.optInt("columns"), it.optInt("rows"))
        },
        tracks = list(o.optJSONArray("captions")) {
            Track(str(it, "name") ?: "", str(it, "language") ?: "", it.optBoolean("automatic"))
        },
    )

    fun tile(o: JSONObject): Tile? = str(o, "url")?.let { Tile(it, o.optInt("column"), o.optInt("row")) }

    fun cues(a: JSONArray?): List<Cue> = list(a) { Cue(it.optDouble("start"), it.optDouble("end"), it.optString("text")) }

    fun link(o: JSONObject): Link? {
        val id = str(o, "id") ?: return null
        return when (o.optString("kind")) {
            "video" -> Link.ToVideo(id, int(o, "start"), o.optBoolean("short"))
            "playlist" -> Link.ToPlaylist(id)
            "channel" -> Link.ToChannel(id)
            "handle" -> Link.ToHandle(id)
            else -> null
        }
    }
}
