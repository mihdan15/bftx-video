package site.bftx.video.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import site.bftx.video.data.Mark
import site.bftx.video.data.Playlist
import site.bftx.video.data.PlaylistPage
import site.bftx.video.data.Video
import site.bftx.video.data.videos

/** ID video yang sedang diputar. Halaman yang membacanya tidak ikut digambar ulang oleh perubahan lain. */
@Composable
fun rememberPlaying(vm: AppVm): State<String?> {
    val play = vm.hub.state.collectAsStateWithLifecycle()
    return remember(play) { derivedStateOf { play.value.video?.id } }
}

@Composable
fun PlaylistScreen(vm: AppVm, screen: Screen.OfPlaylist) {
    val list = rememberLazyListState()
    val kolom = kolom()
    val context = LocalContext.current
    val view = vm.playlist(screen.id)
    val page = view.page.value
    val playing by rememberPlaying(vm)
    val title = page?.playlist?.title?.ifEmpty { null } ?: screen.title
    MoreAtEnd(list, view.list.more) { vm.moreOfPlaylist(screen.id) }
    LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = LocalUjung.current) {
        item(key = "bilah") {
            TopBar(vm, title) {
                if (page != null) IconTap(Ikon.Bagikan, "Bagikan playlist ini", tint = Warna.Redup) { vm.share(context, title, page.playlist.address) }
            }
        }
        when (val load = view.page) {
            Load.Loading -> item(key = "tunggu") { Busy() }
            is Load.Failed -> item(key = "gagal") { Failure("Playlist ini tidak bisa dibuka.", load) { vm.loadPlaylist(screen.id) } }
            is Load.Ready -> {
                val videos = view.list.items.videos
                item(key = "kepala") { Header(vm, load.value, title, videos, kolom) }
                if (videos.isEmpty()) item(key = "kosong") { Note("Playlist ini kosong.") }
                numbered(vm, videos, kolom, playing) { vm.play(videos, it, title) }
                if (view.list.more != null) item(key = "lanjutan") { Busy() }
            }
        }
    }
}

@Composable
private fun Header(vm: AppVm, page: PlaylistPage, title: String, videos: List<Video>, kolom: Kolom) {
    val picture = page.playlist.thumbnail?.let { Images.wide(it, pixels(kolom.lebar)) } ?: videos.firstOrNull()?.let { Images.video(it.id, pixels(kolom.lebar)) }
    val wide = kolom.lebar >= 600.dp
    val art = @Composable { modifier: Modifier ->
        Box(modifier.aspectRatio(16f / 9f).clip(RoundedCornerShape(16.dp)).background(Warna.Permukaan)) { Picture(picture, Modifier.fillMaxSize()) }
    }
    Column(Modifier.padding(start = TEPI, end = TEPI, bottom = 10.dp)) {
        if (wide) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                art(Modifier.width(300.dp))
                Spacer(Modifier.width(22.dp))
                Column(Modifier.weight(1f)) { Facts(vm, page, title, videos) }
            }
        } else {
            art(Modifier.fillMaxWidth())
            Facts(vm, page, title, videos)
        }
    }
}

@Composable
private fun Facts(vm: AppVm, page: PlaylistPage, title: String, videos: List<Video>) {
    val playlist = page.playlist
    Text(title, style = gaya(22.sp, FontWeight.Bold, Warna.Kuat, 28.sp), maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 14.dp))
    val facts = listOfNotNull(playlist.owner.name.ifEmpty { null }, playlist.size).joinToString(" \u00B7 ")
    if (facts.isNotEmpty()) {
        val owner = playlist.owner
        val open = if (owner.id != null) Modifier.ketuk("Buka kanal ${owner.name}") { vm.openChannel(owner.id, owner.name) } else Modifier
        Text(facts, style = Gaya.Biasa, modifier = Modifier.padding(top = 5.dp).then(open))
    }
    page.description?.let { Text(it, style = Gaya.Kecil, maxLines = 3, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 7.dp)) }
    if (videos.isNotEmpty()) {
        // Playlist milik sendiri, Tonton nanti, dan Disukai sudah ada di Koleksi.
        val savable = playlist.id != Playlist.LATER && playlist.id != Playlist.LIKED &&
            vm.akun.personal?.owns(playlist) != true
        PlayButtons(vm, videos, title) {
            if (savable) {
                val saved = vm.isOn(Mark.Saved(playlist))
                Pill(if (saved) "Tersimpan" else "Simpan", icon = if (saved) Ikon.Tersimpan else Ikon.Simpan, look = if (saved) PillLook.ON else PillLook.QUIET) {
                    vm.toggle(Mark.Saved(playlist))
                }
            }
        }
    }
}

/** Tombol untuk memutar seluruh daftar, berurutan atau diacak. */
@Composable
fun PlayButtons(vm: AppVm, videos: List<Video>, title: String, modifier: Modifier = Modifier, more: @Composable () -> Unit = {}) {
    Row(modifier.padding(top = 14.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Pill("Putar semua", icon = Ikon.Putar) { vm.play(videos, 0, title) }
        Pill("Acak", icon = Ikon.Acak, look = PillLook.QUIET) { vm.play(videos.shuffled(), 0, title) }
        more()
    }
}

/** Isi playlist dengan nomornya. Yang diputar melanjutkan ke video sesudahnya. */
fun LazyListScope.numbered(
    vm: AppVm,
    videos: List<Video>,
    kolom: Kolom,
    playing: String?,
    extra: ((Video) -> Extra)? = null,
    onPlay: (Int) -> Unit,
) {
    val rows = videos.withIndex().chunked(kolom.baris)
    // Video yang sama bisa ada dua kali di satu playlist, jadi pembedanya urutannya.
    items(rows, key = { "isi-${it.first().index}" }, contentType = { "isi" }) { row ->
        Row(Modifier.fillMaxWidth()) {
            for ((index, video) in row) {
                VideoRow(vm, video, Modifier.weight(1f), current = video.id == playing, number = index + 1, picture = 128.dp, extra = extra?.invoke(video)) {
                    onPlay(index)
                }
            }
            repeat(kolom.baris - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
}
