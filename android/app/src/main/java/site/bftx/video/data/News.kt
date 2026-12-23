package site.bftx.video.data

import org.json.JSONObject

/** Unggahan terakhir sebuah kanal. */
data class Uploads(val channel: String, val videos: List<Video>)

/** Hasil memeriksa beberapa kanal. */
data class Checked(
    /** Dari kanal yang menjawab saja. */
    val uploads: List<Uploads> = emptyList(),
    /** Video yang belum pernah dikabarkan, dari yang terbaru. */
    val fresh: List<Video> = emptyList(),
    /** Ingatan mesin sesudahnya, untuk pemeriksaan berikutnya. */
    val memory: Map<String, String> = emptyMap(),
)

/** Pemeriksa unggahan kanal. Diganti tiruan di uji. */
interface UploadsApi {
    /** Memeriksa paling banyak [most] dari [channels]. Yang paling lama tidak ditanya didahulukan. */
    suspend fun uploads(channels: List<Channel>, memory: Map<String, String>, most: Int): Checked
}

/** Kabar tentang video baru dari kanal yang loncengnya menyala. */
data class News(
    /** Kapan kanal-kanal itu terakhir diperiksa, dalam detik sejak 1970. */
    val checked: Long = 0,
    /** Ingatan mesin tentang tiap kanal itu, berupa JSON menurut ID kanalnya. */
    val memory: Map<String, String> = emptyMap(),
    /** Video baru yang belum dilihat, dari yang terbaru. */
    val unseen: List<Video> = emptyList(),
    /** Isi halaman Langganan saat terakhir dilihat. Video di sini tidak dikabarkan lagi. */
    val listed: Set<String> = emptySet(),
) {
    /** Kanal yang belum pernah dibaca, jadi belum diketahui videonya yang mana yang lama. */
    val unread: Set<String> get() = memory.filterValues { JSONObject(it).optLong("asked") == 0L }.keys

    /** Menyamakan daftar kanalnya dengan [channels]. Yang tidak disebut lagi dilupakan. */
    fun following(channels: Collection<String>): News =
        copy(memory = channels.associateWith { memory[it] ?: UNREAD }, unseen = unseen.filter { it.owner.id in channels })

    /**
     * Yang perlu dikabarkan dari sebuah pemeriksaan. Yang sudah ditonton atau sudah terlihat di
     * halaman Langganan dilewati, juga kanal yang loncengnya dimatikan selama pemeriksaannya berjalan.
     */
    fun worthTelling(checked: Checked, watched: Set<String>): List<Video> =
        checked.fresh.filter { it.owner.id in memory && it.id !in watched && it.id !in listed }

    /** Mencatat hasil pemeriksaan dan video yang dikabarkan darinya. */
    fun after(checked: Checked, told: List<Video>): News = copy(
        memory = memory.mapValues { (channel, known) -> checked.memory[channel] ?: known },
        unseen = (told + unseen).distinctBy { it.id }.take(UNSEEN_KEPT),
    )

    /** Halaman Langganan dilihat, dengan [videos] di daftarnya. */
    fun looked(videos: List<Video>): News = copy(unseen = emptyList(), listed = videos.mapTo(LinkedHashSet()) { it.id })

    /** Video [id] sudah dibuka. */
    fun opened(id: String): News = copy(unseen = unseen.filter { it.id != id })

    private companion object {
        const val UNREAD = "{}"
        const val UNSEEN_KEPT = 100
    }
}

/** Nama kanal pemilik [videos], misalnya "Dapur Sari, Rumah Kayu, dan 3 kanal lain". */
fun owners(videos: List<Video>): String {
    val names = videos.map { it.owner.name }.distinct()
    return when (names.size) {
        0, 1 -> names.firstOrNull().orEmpty()
        2 -> "${names[0]} dan ${names[1]}"
        3 -> "${names[0]}, ${names[1]}, dan ${names[2]}"
        else -> "${names[0]}, ${names[1]}, dan ${names.size - 2} kanal lain"
    }
}
