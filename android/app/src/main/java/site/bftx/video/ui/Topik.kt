package site.bftx.video.ui

import site.bftx.video.data.Item
import site.bftx.video.data.Playlist
import site.bftx.video.data.Shelf
import site.bftx.video.data.Topic
import site.bftx.video.data.Video
import site.bftx.video.data.videos

/** Beranda tanpa akun, disusun dari rak-rak topik YouTube. Aturannya sama dengan versi Windows. */
class HomeParts(
    /** Video besar di atas. */
    val hero: List<Video>,
    /** Video terkait dari yang baru ditonton. */
    val suggested: List<Video>,
    val clips: List<Video>,
    val games: List<Video>,
    /** Satu video dari tiap peristiwa. */
    val news: List<Video>,
    val shorts: List<Video>,
    val live: List<Video>,
    val sports: List<Video>,
    val playlists: List<Playlist>,
) {
    companion object {
        const val HERO = 5
        const val SHELF = 20
        private const val SHORTS = 24
        private const val NEWS = 8

        fun arrange(topics: Map<Topic, List<Shelf>>, suggested: List<Video>): HomeParts {
            fun shelves(topic: Topic) = topics[topic].orEmpty()

            fun first(topic: Topic, place: Int): Video? =
                shelves(topic).map(::large).firstOrNull { it.size >= 3 }?.getOrNull(place)

            val news = shelves(Topic.NEWS).mapNotNull { large(it).firstOrNull() }.distinctBy { it.id }.take(NEWS)
            val hero = listOfNotNull(
                suggested.firstOrNull(),
                first(Topic.MUSIC, 0),
                first(Topic.GAMING, 0),
                first(Topic.SPORTS, 0),
                news.firstOrNull(),
                first(Topic.MUSIC, 1),
                first(Topic.SPORTS, 1),
            ).distinctBy { it.id }.take(HERO)

            return HomeParts(
                hero = hero,
                suggested = unseen(suggested, hero),
                clips = unseen(plainShelf(shelves(Topic.MUSIC)), hero),
                games = trending(shelves(Topic.GAMING)),
                news = news,
                shorts = shelves(Topic.GAMING).flatMap { it.items.videos }.filter { it.short }.distinctBy { it.id }.take(SHORTS),
                live = plainShelf(shelves(Topic.LIVE)),
                sports = unseen(plainShelf(shelves(Topic.SPORTS)), hero),
                playlists = playlists(shelves(Topic.MUSIC)),
            )
        }

        /** Video yang cocok tampil besar: bukan Shorts, bukan siaran langsung, dan panjangnya diketahui. */
        private fun large(shelf: Shelf): List<Video> = plain(shelf).filter { !it.isLive && it.seconds != null }

        /** Rak video pertama yang isinya cukup banyak. */
        private fun plainShelf(shelves: List<Shelf>): List<Video> =
            shelves.map(::plain).firstOrNull { it.size >= 3 }.orEmpty().take(SHELF)

        /** Rak yang disebut YouTube sedang ramai, atau rak video pertama. */
        private fun trending(shelves: List<Shelf>): List<Video> =
            shelves.firstOrNull { it.isTrending && plain(it).size >= 3 }?.let { plain(it).take(SHELF) } ?: plainShelf(shelves)

        private fun playlists(shelves: List<Shelf>): List<Playlist> = shelves
            .map { shelf -> shelf.items.mapNotNull { (it as? Item.OfPlaylist)?.playlist }.distinctBy { it.id } }
            .firstOrNull { it.size >= 3 }.orEmpty().take(SHELF)

        /** Isi rak tanpa video yang sudah tampil besar, selama sisanya masih cukup banyak. */
        private fun unseen(videos: List<Video>, hero: List<Video>): List<Video> {
            val rest = videos.filter { video -> hero.none { it.id == video.id } }
            return if (rest.size >= 4) rest else videos
        }
    }
}

/** Video biasa di sebuah rak, tanpa Shorts dan tanpa kembar. */
fun plain(shelf: Shelf): List<Video> = shelf.items.videos.filter { !it.short }.distinctBy { it.id }

val Shelf.isTrending: Boolean get() = title.contains("trending", ignoreCase = true)
