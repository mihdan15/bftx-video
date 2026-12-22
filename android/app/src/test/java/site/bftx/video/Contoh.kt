package site.bftx.video

import site.bftx.video.data.Account
import site.bftx.video.data.Board
import site.bftx.video.data.Broadcast
import site.bftx.video.data.Channel
import site.bftx.video.data.ChannelPage
import site.bftx.video.data.ChannelTab
import site.bftx.video.data.Chapter
import site.bftx.video.data.Comment
import site.bftx.video.data.Comments
import site.bftx.video.data.Details
import site.bftx.video.data.Feed
import site.bftx.video.data.Item
import site.bftx.video.data.Lists
import site.bftx.video.data.Opened
import site.bftx.video.data.Owner
import site.bftx.video.data.Playlist
import site.bftx.video.data.PlaylistPage
import site.bftx.video.data.SearchPage
import site.bftx.video.data.Shelf
import site.bftx.video.data.Sort
import site.bftx.video.data.Sound
import site.bftx.video.data.SoundKind
import site.bftx.video.data.Topic
import site.bftx.video.data.Track
import site.bftx.video.data.Variant
import site.bftx.video.data.Video
import site.bftx.video.ui.Load
import site.bftx.video.ui.Personal
import site.bftx.video.ui.Section
import site.bftx.video.ui.Stream

/** Video, kanal, dan komentar karangan untuk uji, sama dengan bahan uji versi Windows. */
object Contoh {
    private fun slug(name: String) = name.filter { it.isLetterOrDigit() }

    fun owner(name: String) = Owner(name, "UC${slug(name)}", "https://yt3.ggpht.com/${slug(name)}=s88")

    fun channel(name: String, subscribers: String = "310 rb subscriber") = Channel(
        id = "UC${slug(name)}",
        name = name,
        avatar = owner(name).avatar,
        subscribers = subscribers,
        handle = "@${slug(name).lowercase()}",
        about = "Tentang kanal karangan ini, dalam satu kalimat pendek.",
    )

    fun video(id: String, title: String, from: String, views: String, age: String?, seconds: Int?) =
        Video(id, title, owner(from), seconds, "$views x ditonton", age)

    val videos = listOf(
        video("video-aaa01", "Naik Kereta Malam ke Surabaya", "Jalan Rel", "1,2 jt", "3 minggu lalu", 1437),
        video("video-aaa02", "Rendang di Dapur Kecil", "Dapur Bu Sari", "842 rb", "2 hari lalu", 912),
        video(
            "video-aaa03",
            "Membangun Rumah Kayu Sendirian, dari Hari Pertama sampai Atapnya Terpasang dan Hujan Pertama Turun",
            "Bengkel di Ujung Jalan Sebelah Rumah Kepala Desa",
            "5,7 jt",
            "1 tahun lalu",
            11_178,
        ),
        video("video-aaa04", "Belajar Rust dari Nol", "Kelas Kode", "98 rb", "5 bulan lalu", 3605),
        video("video-aaa05", "Konser Senja Kala di Teras Kota", "Senja Kala", "310 rb", "8 jam lalu", 251),
        video("video-aaa06", "Kucing yang Menunggu di Stasiun", "Kisah Kota", "17 jt", "4 tahun lalu", 61),
        video("video-aaa07", "Mendaki Lawu Lewat Candi Cetho", "Jejak Kaki", "44 rb", "6 hari lalu", 2210),
        video("video-aaa08", "Merakit Sepeda Tua", "Bengkel Pak Min", "1,5 rb", "11 jam lalu", 1822),
    )

    val recommended = videos + listOf(
        video("video-bbb01", "Menanam Cabai di Balkon Lantai Tujuh", "Kebun Atap", "221 rb", "4 hari lalu", 734),
        video("video-bbb02", "Naik Angkot Keliling Kota Seharian", "Kisah Kota", "1,9 jt", "2 bulan lalu", 1540),
        video("video-bbb03", "Belajar Gitar dari Tiga Kunci", "Senja Kala", "88 rb", "1 minggu lalu", 623),
        video("video-bbb04", "Soto Lamongan untuk Sepuluh Orang", "Dapur Bu Sari", "402 rb", "1 hari lalu", 1104),
        video("video-bbb05", "Memperbaiki Radio Tabung Peninggalan Kakek", "Bengkel Pak Min", "67 rb", "3 hari lalu", 2745),
        video("video-bbb06", "Stasiun Kecil yang Hampir Dilupakan", "Jalan Rel", "530 rb", "5 hari lalu", 988),
        video("video-bbb07", "Menulis Kompilator Mungil", "Kelas Kode", "31 rb", "2 minggu lalu", 5210),
        video("video-bbb08", "Semalam di Ranu Kumbolo", "Jejak Kaki", "276 rb", "3 minggu lalu", 1690),
        video("video-bbb09", "Pasar Ikan Jam Tiga Pagi", "Kisah Kota", "3,1 jt", "8 bulan lalu", 812),
        video("video-bbb10", "Menyusun Rak Buku dari Peti Bekas", "Bengkel Pak Min", "154 rb", "9 hari lalu", 1320),
        video("video-bbb11", "Lagu Pengantar Hujan", "Senja Kala", "2,2 jt", "1 bulan lalu", 238),
        video("video-bbb12", "Membaca Peta Tanpa Sinyal", "Jejak Kaki", "59 rb", "6 bulan lalu", 905),
    )

    /** Video game, berita, dan olahraga, untuk rak topik lain. */
    fun more(topic: String): List<Video> = (1..5).map { number ->
        video("${topic.padEnd(9, '-').take(9)}0$number", "$topic nomor $number", "Kanal $topic", "12 rb", "1 hari lalu", 300 + number)
    }

    fun live(id: String, title: String, from: String) =
        Video(id, title, owner(from), views = "2,4 rb sedang menonton", broadcast = Broadcast.LIVE)

    val live = listOf(
        live("siaran-aa01", "Kamera Stasiun Tugu", "Jalan Rel"),
        live("siaran-aa02", "Radio Santai Sore", "Senja Kala"),
        live("siaran-aa03", "Lomba Layang-Layang", "Kisah Kota"),
    )

    val shorts = listOf("Payung terbalik", "Ayam menyeberang", "Tukang parkir menari", "Hujan sebelah").mapIndexed { index, title ->
        Video("shorts-aa0$index", title, owner("Kisah Kota"), views = "2 jt x ditonton", short = true)
    }

    private fun playlist(id: String, title: String, from: String, size: String) =
        Playlist(id, title, owner(from), size, "https://i.ytimg.com/vi/$id/mqdefault.jpg")

    val playlists = listOf(
        playlist("PLaaaaaaaa1", "Lagu untuk Perjalanan Jauh", "Senja Kala", "42 video"),
        playlist("PLaaaaaaaa2", "Resep Sehari-hari", "Dapur Bu Sari", "118 video"),
        playlist("PLaaaaaaaa3", "Kereta dari Ujung ke Ujung", "Jalan Rel", "9 video"),
        playlist("PLaaaaaaaa4", "Rumah Kayu", "Bengkel Pak Min", "23 video"),
    )

    fun items(videos: List<Video>): List<Item> = videos.map(Item::OfVideo)

    val topics: Map<Topic, List<Shelf>> = mapOf(
        Topic.MUSIC to listOf(
            Shelf("Video klip terbaru", items(videos)),
            Shelf("Playlist pilihan", playlists.map(Item::OfPlaylist)),
        ),
        Topic.GAMING to listOf(Shelf("Video Trending", items(more("Game"))), Shelf("Shorts", items(shorts))),
        Topic.NEWS to listOf(Shelf("Jembatan baru dibuka", items(more("Berita"))), Shelf("Panen raya dimulai", items(more("Kabar")))),
        Topic.SPORTS to listOf(Shelf("Sorotan", items(more("Olahraga")))),
        Topic.LIVE to listOf(Shelf("Live sekarang", items(live))),
    )

    val channels = listOf("Jalan Rel", "Senja Kala", "Dapur Bu Sari", "Jejak Kaki", "Kelas Kode", "Bengkel Pak Min").map { channel(it) }

    val lists = Lists(
        later = recommended.subList(9, 17),
        liked = recommended.subList(3, 9),
        channels = channels,
        playlists = playlists,
        latest = recommended.subList(6, 18),
        latestAt = 1,
    )

    /** Akun karangan yang semua isinya sudah dimuat. */
    val personal = Personal(
        account = Account("Sari Contoh", "@saricontoh", "https://yt3.ggpht.com/SariContoh=s108"),
        lists = lists,
        home = Stream(recommended, shorts),
        latest = Stream(lists.latest, shorts),
        history = Stream(recommended.subList(4, 20)),
        progress = Section.entries.associateWith { Load.Ready(Unit) },
    )

    val chapters = listOf(Chapter("Berangkat dari Gambir", 0), Chapter("Makan di gerbong restorasi", 180), Chapter("Tiba di Surabaya", 1200))

    const val DESCRIPTION = "Perjalanan sembilan jam di gerbong ekonomi.\n\n0:00 Berangkat dari Gambir\n3:00 Makan di gerbong restorasi\n" +
        "20:00 Tiba di Surabaya\n\nPeta perjalanannya: https://contoh.id/peta/kereta-malam\n#kereta #perjalanan"

    fun details(video: Video) = Details(
        title = video.title,
        channel = channel(video.owner.name, "1,26 jt subscriber"),
        views = "1.204.331 x ditonton",
        date = "1 Des 2026",
        age = "3 minggu lalu",
        likes = "111 rb",
        liked = null,
        subscribed = null,
        description = DESCRIPTION,
        related = recommended.drop(1),
        moreRelated = null,
        comments = "kunci-komentar",
        commentCount = "5,2 rb",
        chapters = if (video.short) emptyList() else chapters,
        forKids = false,
    )

    private fun comment(author: String, text: String, published: String) = Comment(
        author = author,
        authorId = "UC${slug(author)}",
        avatar = "https://yt3.ggpht.com/${slug(author)}=s88",
        text = text,
        published = published,
        likes = "87",
        replyCount = null,
        replies = null,
        pinned = false,
        byOwner = false,
    )

    val comments = Comments(
        total = "5.284 Komentar",
        list = listOf(
            comment("@jalanrel", "Terima kasih sudah menonton. Peta ada di keterangan video.", "2 minggu lalu").copy(pinned = true, byOwner = true),
            comment("@rina_sore", "Menit 3:00 paling lucu, saya putar berkali-kali.", "5 hari lalu").copy(replyCount = "2", replies = "kunci-balasan"),
            comment("@pakmin", "Saya naik kereta ini tiap bulan. ".repeat(40).trim(), "1 hari lalu"),
            comment("@dewi", "Gerbong restorasinya masih sama seperti sepuluh tahun lalu.", "20 jam lalu"),
        ),
        sorts = listOf(Sort("Teratas", "a"), Sort("Terbaru", "b")),
    )

    val answers = Comments(list = listOf(comment("@dewi", "Setuju.", "4 hari lalu"), comment("@jalanrel", "Itu memang kejadian sungguhan.", "3 hari lalu").copy(byOwner = true)))

    val sounds = listOf(
        Sound("id.4", "Indonesia", "id", SoundKind.ORIGINAL),
        Sound("ar.10", "Arab", "ar", SoundKind.AUTO),
        Sound("en.3", "Inggris", "en", SoundKind.DUB),
        Sound("ja.10", "Jepang", "ja", SoundKind.AUTO),
        Sound("zh-Hant.10", "Mandarin (Tradisional)", "zh-Hant", SoundKind.AUTO),
        Sound("es-419.10", "Spanyol (Amerika Latin)", "es-419", SoundKind.AUTO),
        Sound("es-US.10", "Spanyol (AS)", "es-US", SoundKind.AUTO),
    )

    fun opened(video: Video, live: Boolean = false) = Opened(
        id = video.id,
        title = video.title,
        channel = video.owner.name,
        channelId = video.owner.id,
        seconds = if (video.short) 23 else video.seconds,
        live = live,
        userAgent = "uji",
        master = "",
        variants = listOf(360 to 640, 720 to 1280, 1080 to 1920).map { (small, big) ->
            if (video.short) Variant(small, small, big, 25f) else Variant(small, big, small, 25f)
        },
        sounds = if (live) emptyList() else sounds,
        loudness = null,
        board = null,
        tracks = listOf(Track("Indonesia", "id", false), Track("Inggris (dibuat otomatis)", "en", true)),
    )

    val board = Board(160, 90, 5, 5)

    val search = SearchPage(
        Feed(listOf(Item.OfChannel(channel("Jalan Rel", "1,26 jt subscriber"))) + items(recommended.take(4)) + Item.OfPlaylist(playlists[2]) + items(recommended.drop(12).take(4))),
        shorts,
        null,
    )

    val channelPage = ChannelPage(
        channel("Jalan Rel", "1,26 jt subscriber"),
        "https://yt3.googleusercontent.com/spanduk-jalan-rel=w1060-fcrop64=1,00005a57ffffa5a8-k-c0xffffffff-no-nd-rj",
        "318 video",
        listOf(ChannelTab("home", "Beranda", ""), ChannelTab("videos", "Video", "v"), ChannelTab("shorts", "Shorts", "s"), ChannelTab("playlists", "Playlist", "p")),
        listOf(Shelf("Paling banyak ditonton", items(recommended.take(6))), Shelf("Shorts", items(shorts)), Shelf("Playlist", playlists.map(Item::OfPlaylist))),
    )

    val playlistPage = PlaylistPage(playlists[2], "Semua perjalanan kereta dari barat ke timur, urut dari yang pertama.", Feed(items(recommended.take(9))))
}
