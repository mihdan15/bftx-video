package site.bftx.video.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.video.data.Broadcast
import site.bftx.video.data.Channel
import site.bftx.video.data.Mark
import site.bftx.video.data.Playlist
import site.bftx.video.data.Video

private val SUDUT = 13.dp

/** Panjang video, atau tanda siaran langsung, di pojok gambarnya. */
@Composable
private fun Tag(text: String, modifier: Modifier = Modifier, color: Color = Color.Black.copy(alpha = 0.78f)) {
    Text(
        text,
        style = gaya(11.5.sp, FontWeight.SemiBold, Color.White),
        maxLines = 1,
        modifier = modifier.clip(RoundedCornerShape(6.dp)).background(color).padding(horizontal = 6.dp, vertical = 2.dp),
    )
}

/**
 * Gambar sebuah video selebar [width], berbentuk 16:9. Di pojoknya panjang videonya, dan di tepi
 * bawahnya garis sampai mana videonya pernah ditonton.
 */
@Composable
fun VideoPicture(vm: AppVm, video: Video, width: Dp, modifier: Modifier = Modifier, corner: Dp = SUDUT) {
    Box(modifier.width(width).aspectRatio(16f / 9f).clip(RoundedCornerShape(corner)).background(Warna.Permukaan)) {
        Picture(Images.video(video.id, pixels(width)), Modifier.fillMaxSize())
        val place = Modifier.align(Alignment.BottomEnd).padding(7.dp)
        when (video.broadcast) {
            Broadcast.LIVE -> Tag("LIVE", place, Warna.Aksen)
            Broadcast.UPCOMING -> Tag("Segera", place)
            Broadcast.NO -> video.seconds?.let { Tag(clock(it.toLong()), place) }
        }
        val share = vm.library.shares[video.id]
        if (share != null) {
            Box(Modifier.align(Alignment.BottomStart).fillMaxWidth().height(4.dp).background(Color.White.copy(alpha = 0.32f))) {
                Box(Modifier.fillMaxWidth(share).fillMaxHeight().background(Warna.Aksen))
            }
        }
    }
}

/** Yang dibacakan pembaca layar untuk sebuah kartu video. */
private fun spoken(video: Video): String = listOfNotNull(
    video.title.ifEmpty { null },
    video.owner.name.ifEmpty { null },
    if (video.isLive) "siaran langsung" else video.seconds?.let { clock(it.toLong()) },
    video.facts.ifEmpty { null },
).joinToString(", ")

/** Pilihan tambahan di menu sebuah video, misalnya mengeluarkannya dari riwayat. */
class Extra(val label: String, val onClick: () -> Unit)

/** Tombol titik tiga dengan menu videonya. Menunya juga terbuka kalau kartunya ditekan lama. */
@Composable
private fun MoreButton(vm: AppVm, video: Video, open: Boolean, onOpen: (Boolean) -> Unit, modifier: Modifier = Modifier, extra: Extra? = null) {
    val context = LocalContext.current
    Box(modifier) {
        IconTap(Ikon.Lainnya, "Pilihan untuk ${video.title}", tint = Warna.Redup, size = 20.dp) { onOpen(true) }
        Menu(open, onDismiss = { onOpen(false) }) {
            val choose = { action: () -> Unit ->
                onOpen(false)
                action()
            }
            MenuItem("Putar berikutnya", Ikon.Daftar) { choose { vm.playNext(video) } }
            MenuItem("Tambah ke antrean", Ikon.TambahAntrean) { choose { vm.enqueue(video) } }
            val later = vm.isOn(Mark.Later(video))
            MenuItem(if (later) "Hapus dari Tonton nanti" else "Tonton nanti", Ikon.Nanti) { choose { vm.toggleLater(video) } }
            MenuItem("Bagikan", Ikon.Bagikan) { choose { vm.share(context, video.title, video.address) } }
            if (video.owner.id != null) {
                MenuItem("Buka kanal", Ikon.Orang) { choose { vm.openChannel(video.owner.id, video.owner.name) } }
            }
            if (extra != null) MenuItem(extra.label, Ikon.Hapus) { choose(extra.onClick) }
        }
    }
}

/** Kartu video dengan gambar selebar [width], untuk daftar utama. */
@Composable
fun VideoCard(vm: AppVm, video: Video, width: Dp, modifier: Modifier = Modifier, extra: Extra? = null, onClick: () -> Unit = { vm.open(video) }) {
    var menu by remember { mutableStateOf(false) }
    Column(
        modifier
            .width(width)
            .clip(RoundedCornerShape(SUDUT))
            .combinedClickable(onClick = onClick, onLongClick = { menu = true }, onLongClickLabel = "Buka pilihan")
            .semantics { contentDescription = spoken(video) },
    ) {
        VideoPicture(vm, video, width)
        Row(Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 8.dp)) {
            if (video.owner.avatar != null) {
                Avatar(
                    video.owner.avatar,
                    video.owner.name,
                    36.dp,
                    Modifier.clip(RoundedCornerShape(50)).clickable(onClickLabel = "Buka kanal ${video.owner.name}") {
                        vm.openChannel(video.owner.id, video.owner.name)
                    },
                )
                Spacer(Modifier.width(11.dp))
            }
            Column(Modifier.weight(1f).clearAndSetSemantics {}) {
                Text(video.title, style = gaya(15.sp, FontWeight.SemiBold, line = 20.sp), maxLines = 2, overflow = TextOverflow.Ellipsis)
                val detail = listOfNotNull(video.owner.name.ifEmpty { null }, video.facts.ifEmpty { null }).joinToString(" \u00B7 ")
                if (detail.isNotEmpty()) {
                    Text(detail, style = Gaya.Kecil, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 3.dp))
                }
            }
            MoreButton(vm, video, menu, { menu = it }, Modifier.padding(start = 2.dp).size(36.dp), extra)
        }
    }
}

/**
 * Satu baris video dengan gambar kecil di kiri. [current] untuk video yang sedang diputar, dan
 * [number] nomornya di playlist.
 */
@Composable
fun VideoRow(
    vm: AppVm,
    video: Video,
    modifier: Modifier = Modifier,
    current: Boolean = false,
    number: Int? = null,
    picture: Dp = 144.dp,
    extra: Extra? = null,
    onClick: () -> Unit = { vm.open(video) },
) {
    var menu by remember { mutableStateOf(false) }
    Row(
        modifier
            .fillMaxWidth()
            .background(if (current) Warna.Aksen.copy(alpha = 0.12f) else Color.Transparent)
            .combinedClickable(onClick = onClick, onLongClick = { menu = true }, onLongClickLabel = "Buka pilihan")
            .semantics { contentDescription = spoken(video) }
            .padding(start = if (number == null) TEPI else 6.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (number != null) {
            Text(
                "$number",
                style = gaya(12.5.sp, FontWeight.SemiBold, if (current) Warna.AksenTeks else Warna.Samar),
                textAlign = TextAlign.Center,
                maxLines = 1,
                modifier = Modifier.width(32.dp).clearAndSetSemantics {},
            )
        }
        VideoPicture(vm, video, picture, corner = 10.dp)
        Column(Modifier.weight(1f).padding(start = 12.dp).clearAndSetSemantics {}) {
            Text(
                video.title,
                style = gaya(14.sp, FontWeight.SemiBold, if (current) Warna.AksenTeks else Warna.Teks, 18.5.sp),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(3.dp))
            if (video.owner.name.isNotEmpty()) Text(video.owner.name, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (video.facts.isNotEmpty()) Text(video.facts, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        MoreButton(vm, video, menu, { menu = it }, Modifier.size(40.dp), extra)
    }
}

/** Isi deretan mendatar rata dengan tepi halaman. */
private val DERETAN = PaddingValues(horizontal = TEPI)

/**
 * Isi sebuah deretan tanpa kembar. Daftar bergulir berhenti dengan galat kalau dua isinya berkunci
 * sama, sedangkan YouTube kadang mengirim isi yang sama dua kali.
 */
@Composable
private fun <T> once(list: List<T>, id: (T) -> String): List<T> = remember(list) { list.distinctBy(id) }

/** Deretan kartu video yang digulung ke samping. */
@Composable
fun VideoStrip(vm: AppVm, videos: List<Video>, width: Dp = 236.dp, extra: ((Video) -> Extra)? = null) {
    val shown = once(videos) { it.id }
    LazyRow(contentPadding = DERETAN, horizontalArrangement = Arrangement.spacedBy(Kolom.JARAK)) {
        items(shown, key = { it.id }) { VideoCard(vm, it, width, extra = extra?.invoke(it)) }
    }
}

/** Deretan video dengan nomor urut besar di depannya, untuk yang sedang ramai ditonton. */
@Composable
fun RankedStrip(vm: AppVm, videos: List<Video>, width: Dp = 212.dp) {
    val shown = once(videos) { it.id }
    LazyRow(contentPadding = DERETAN, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        itemsIndexed(shown, key = { _, video -> video.id }) { index, video ->
            Row(Modifier.semantics { contentDescription = "Nomor ${index + 1}" }) {
                Text(
                    "${index + 1}",
                    style = gaya(64.sp, FontWeight.Bold, Warna.PermukaanTinggi, 64.sp),
                    modifier = Modifier.padding(top = (width * 9 / 16 - 72.dp).coerceAtLeast(0.dp), end = 4.dp).clearAndSetSemantics {},
                )
                VideoCard(vm, video, width)
            }
        }
    }
}

/** Kartu Shorts dengan gambar tegak. */
@Composable
fun ShortCard(vm: AppVm, video: Video, width: Dp, modifier: Modifier = Modifier, onClick: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Box(modifier.width(width)) {
        Column(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(SUDUT))
                .combinedClickable(onClick = onClick, onLongClick = { menu = true }, onLongClickLabel = "Buka pilihan")
                .semantics { contentDescription = spoken(video) },
        ) {
            Box(Modifier.fillMaxWidth().aspectRatio(9f / 16f).clip(RoundedCornerShape(SUDUT)).background(Warna.Permukaan)) {
                Picture(Images.upright(video.id), Modifier.fillMaxSize())
            }
            Text(
                video.title,
                style = gaya(13.5.sp, FontWeight.SemiBold, line = 18.sp),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(top = 8.dp).clearAndSetSemantics {},
            )
            video.views?.let {
                Text(it, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp, bottom = 6.dp).clearAndSetSemantics {})
            }
        }
        // Menunya hanya dibuka dengan menekan lama, supaya gambarnya tidak tertutup tombol.
        Box(Modifier.align(Alignment.TopEnd)) { if (menu) ShortMenu(vm, video) { menu = false } }
    }
}

@Composable
private fun ShortMenu(vm: AppVm, video: Video, onDismiss: () -> Unit) {
    val context = LocalContext.current
    Menu(expanded = true, onDismiss = onDismiss) {
        MenuItem(if (vm.isOn(Mark.Later(video))) "Hapus dari Tonton nanti" else "Tonton nanti", Ikon.Nanti) {
            onDismiss()
            vm.toggleLater(video)
        }
        MenuItem("Bagikan", Ikon.Bagikan) {
            onDismiss()
            vm.share(context, video.title, video.address)
        }
    }
}

/** Deretan Shorts. Yang dibuka bisa digeser ke yang lain di deretan ini. */
@Composable
fun ShortStrip(vm: AppVm, videos: List<Video>, width: Dp = 138.dp) {
    val shown = once(videos) { it.id }
    LazyRow(contentPadding = DERETAN, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        itemsIndexed(shown, key = { _, video -> video.id }) { index, video -> ShortCard(vm, video, width) { vm.shorts(shown, index) } }
    }
}

/** Gambar sebuah playlist, dengan jumlah isinya di tepi bawah. */
@Composable
private fun PlaylistPicture(playlist: Playlist, width: Dp, corner: Dp = SUDUT) {
    Box(Modifier.width(width).aspectRatio(16f / 9f).clip(RoundedCornerShape(corner)).background(Warna.Permukaan)) {
        Picture(playlist.thumbnail?.let { Images.wide(it, pixels(width)) }, Modifier.fillMaxSize())
        Row(
            Modifier.align(Alignment.BottomStart).fillMaxWidth().background(Color.Black.copy(alpha = 0.66f)).padding(horizontal = 9.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Ikon.Daftar, contentDescription = null, tint = Color.White, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(5.dp))
            Text(playlist.size ?: "Playlist", style = gaya(11.5.sp, FontWeight.SemiBold, Color.White), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

private fun spoken(playlist: Playlist): String =
    listOfNotNull("Playlist ${playlist.title}", playlist.owner.name.ifEmpty { null }, playlist.size).joinToString(", ")

@Composable
fun PlaylistCard(vm: AppVm, playlist: Playlist, width: Dp, modifier: Modifier = Modifier) {
    Column(
        modifier
            .width(width)
            .clip(RoundedCornerShape(SUDUT))
            .clickable { vm.openPlaylist(playlist) }
            .semantics { contentDescription = spoken(playlist) },
    ) {
        PlaylistPicture(playlist, width)
        Column(Modifier.padding(top = 9.dp, bottom = 8.dp).clearAndSetSemantics {}) {
            Text(playlist.title, style = gaya(14.5.sp, FontWeight.SemiBold, line = 19.sp), maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (playlist.owner.name.isNotEmpty()) {
                Text(playlist.owner.name, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp))
            }
        }
    }
}

@Composable
fun PlaylistRow(vm: AppVm, playlist: Playlist, modifier: Modifier = Modifier) {
    Row(
        modifier
            .fillMaxWidth()
            .clickable { vm.openPlaylist(playlist) }
            .semantics { contentDescription = spoken(playlist) }
            .padding(horizontal = TEPI, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PlaylistPicture(playlist, 144.dp, corner = 10.dp)
        Column(Modifier.weight(1f).padding(start = 12.dp).clearAndSetSemantics {}) {
            Text(playlist.title, style = gaya(14.sp, FontWeight.SemiBold, line = 18.5.sp), maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (playlist.owner.name.isNotEmpty()) {
                Text(playlist.owner.name, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 3.dp))
            }
        }
    }
}

@Composable
fun PlaylistStrip(vm: AppVm, playlists: List<Playlist>, width: Dp = 200.dp) {
    val shown = once(playlists) { it.id }
    LazyRow(contentPadding = DERETAN, horizontalArrangement = Arrangement.spacedBy(Kolom.JARAK)) {
        items(shown, key = { it.id }) { PlaylistCard(vm, it, width) }
    }
}

/** Tombol Langganan. Setelah ditekan bertuliskan Berlangganan. */
@Composable
fun FollowButton(vm: AppVm, channel: Channel, modifier: Modifier = Modifier) {
    val on = vm.isOn(Mark.Following(channel))
    Pill(
        if (on) "Berlangganan" else "Langganan",
        modifier,
        look = if (on) PillLook.QUIET else PillLook.FULL,
        description = if (on) "Berlangganan ${channel.name}, ketuk untuk berhenti" else "Langganan ${channel.name}",
    ) { vm.toggle(Mark.Following(channel)) }
}

@Composable
fun ChannelRow(vm: AppVm, channel: Channel, modifier: Modifier = Modifier, follow: Boolean = true) {
    Row(
        modifier
            .fillMaxWidth()
            .clickable { vm.openChannel(channel.id, channel.name) }
            .padding(horizontal = TEPI, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Avatar(channel.avatar, channel.name, 56.dp)
        Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
            Text(channel.name, style = Gaya.Utama, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val detail = listOfNotNull(channel.handle, channel.subscribers).joinToString(" \u00B7 ")
            if (detail.isNotEmpty()) Text(detail, style = Gaya.Kecil, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        if (follow) FollowButton(vm, channel)
    }
}

/** Foto kanal bulat dengan namanya di bawah, untuk deretan langganan. */
@Composable
fun ChannelBubble(vm: AppVm, channel: Channel) {
    Column(
        Modifier
            .width(76.dp)
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClickLabel = "Buka kanal") { vm.openChannel(channel.id, channel.name) }
            .padding(vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Avatar(channel.avatar, channel.name, 60.dp)
        Spacer(Modifier.height(7.dp))
        Text(channel.name, style = gaya(12.sp, color = Warna.Redup), textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
fun ChannelStrip(vm: AppVm, channels: List<Channel>) {
    val shown = once(channels) { it.id }
    LazyRow(contentPadding = PaddingValues(horizontal = 10.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        items(shown, key = { it.id }) { ChannelBubble(vm, it) }
    }
}
