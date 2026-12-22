package site.bftx.video.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsIgnoringVisibility
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.mutableStateSetOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.launch
import site.bftx.video.data.Channel
import site.bftx.video.data.Chapter
import site.bftx.video.data.Details
import site.bftx.video.data.Mark
import site.bftx.video.data.Opened
import site.bftx.video.data.Video
import site.bftx.video.data.videos
import site.bftx.video.play.PlayState
import site.bftx.video.play.Queued

/** Keadaan halaman tonton yang diingat selama videonya sama, juga saat videonya sedang kecil. */
@Stable
class Bacaan {
    val main = LazyListState()
    val beside = LazyListState()

    /** Yang terbuka komentarnya. Kalau tidak, video terkait. Hanya untuk halaman satu kolom. */
    var comments by mutableStateOf(false)

    /** Deskripsinya dibentangkan. */
    var described by mutableStateOf(false)

    /** Isi antreannya dibentangkan. */
    var queued by mutableStateOf(false)

    /** Komentar panjang yang dibentangkan. */
    val long = mutableStateSetOf<String>()
}

/** Isi halaman tonton di luar videonya: keterangan, antrean, video terkait, dan komentar. */
@OptIn(ExperimentalLayoutApi::class, ExperimentalFoundationApi::class)
@Composable
fun WatchPage(vm: AppVm, play: PlayState, video: Video, opened: Opened?, shape: Bentuk, lembar: Lembar, shaped: State<Float>, bacaan: Bacaan) {
    LaunchedEffect(video.id, vm.watch.turn) { vm.watch.need(video) }
    val view = vm.watch.view(video.id)
    val now by rememberUpdatedState(shape)
    val two = shape.side > 0
    val pages = PaddingValues(bottom = WindowInsets.navigationBarsIgnoringVisibility.asPaddingValues().calculateBottomPadding() + 24.dp)
    // Waktu yang ditulis di deskripsi dan komentar hanya bisa diketuk kalau ada di dalam videonya.
    val length = (video.seconds ?: opened?.seconds)?.toLong() ?: Long.MAX_VALUE

    val reading = two || bacaan.comments
    MoreAtEnd(bacaan.main, view.comments?.page.value?.more.takeIf { reading }) { vm.watch.moreComments(video.id) }
    MoreAtEnd(if (two) bacaan.beside else bacaan.main, view.related.more.takeIf { two || !bacaan.comments }) { vm.watch.moreRelated(video.id) }

    LazyColumn(
        Modifier.page(
            lembar,
            measured = { now.open(shaped.value).let { IntRect(0, it.bottom, now.main, now.height) } },
            placed = { now.box(it, shaped.value, lembar.spot.value).bottom },
        ),
        state = bacaan.main,
        contentPadding = pages,
    ) {
        heading(vm, video, view)
        if (two) {
            about(vm, video, view, opened, length, bacaan)
            item(key = "komentar-judul") { CommentTitle(view, play.live) }
            comments(vm, video, view, play.live, length, bacaan)
            return@LazyColumn
        }
        // Di atas deskripsi, supaya yang sedang memutar playlist langsung melihat lanjutannya.
        queue(vm, play, bacaan)
        about(vm, video, view, opened, length, bacaan)
        stickyHeader(key = "pilihan") { Tabs(bacaan) }
        if (bacaan.comments) comments(vm, video, view, play.live, length, bacaan) else related(vm, video, view)
    }
    if (two) {
        LazyColumn(
            Modifier.page(
                lembar,
                measured = { IntRect(now.main, now.top, now.width, now.height) },
                placed = { now.box(it, shaped.value, lembar.spot.value).top },
            ),
            state = bacaan.beside,
            contentPadding = pages,
        ) {
            queue(vm, play, bacaan)
            related(vm, video, view)
        }
    }
}

/**
 * Bagian halaman yang bergerak bersama videonya. Ukurannya tetap [measured] selama digeser, supaya
 * isinya tidak ditata ulang di setiap langkah. [placed] letak atasnya menurut [Lembar.open].
 */
private fun Modifier.page(lembar: Lembar, measured: () -> IntRect, placed: (Float) -> Int): Modifier = layout { measurable, constraints ->
    val place = measured()
    val placeable = measurable.measure(Constraints.fixed(place.width.coerceAtLeast(1), place.height.coerceAtLeast(1)))
    layout(constraints.maxWidth, constraints.maxHeight) {
        placeable.placeWithLayer(place.left, placed(lembar.open.value)) { alpha = ((lembar.open.value - 0.35f) / 0.65f).coerceIn(0f, 1f) }
    }
}

/** Judul video, kanalnya, dan tombol-tombolnya. */
private fun LazyListScope.heading(vm: AppVm, video: Video, view: WatchView) {
    val details = view.details.value
    item(key = "judul") {
        val title = video.title.ifEmpty { details?.title.orEmpty() }
        if (title.isEmpty()) {
            Blank(Modifier.padding(start = TEPI, end = TEPI, top = 18.dp).fillMaxWidth(0.8f).height(20.dp), 7.dp)
        } else {
            Text(
                title,
                style = Gaya.JudulVideo,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(start = TEPI, end = TEPI, top = 14.dp).semantics { heading() },
            )
        }
    }
    item(key = "kanal") { ChannelLine(vm, video, details) }
    item(key = "tombol") { Buttons(vm, video, details) }
}

/** Deskripsi videonya dan deretan babnya. */
private fun LazyListScope.about(vm: AppVm, video: Video, view: WatchView, opened: Opened?, length: Long, bacaan: Bacaan) {
    item(key = "deskripsi") {
        when (val load = view.details) {
            Load.Loading -> Blank(Modifier.fillMaxWidth().padding(horizontal = TEPI, vertical = 8.dp).height(96.dp), 14.dp)
            is Load.Failed -> Failure("Keterangan video ini tidak bisa dimuat.", load) { vm.watch.need(video) }
            is Load.Ready -> Description(vm, load.value, length, bacaan)
        }
    }
    val chapters = view.details.value?.chapters.orEmpty()
    if (chapters.isNotEmpty()) item(key = "bab") { Chapters(vm, video, chapters, opened, length) }
}

@Composable
private fun ChannelLine(vm: AppVm, video: Video, details: Details?) {
    val owner = video.owner
    // Kanalnya sudah bisa dibuka dan dilanggani sebelum keterangannya datang.
    val channel = details?.channel?.takeIf { it.id.isNotEmpty() } ?: owner.id?.let { Channel(it, owner.name, owner.avatar) }
    val name = channel?.name?.ifEmpty { null } ?: owner.name
    Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = TEPI, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier
                .weight(1f)
                .clip(RoundedCornerShape(14.dp))
                .clickable(enabled = channel != null, onClickLabel = "Buka kanal") { vm.openChannel(channel?.id, name) }
                .padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Avatar(channel?.avatar ?: owner.avatar, name, 42.dp)
            Column(Modifier.padding(start = 12.dp)) {
                Text(name, style = gaya(15.sp, FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
                details?.channel?.subscribers?.let { Text(it, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            }
        }
        if (channel != null) FollowButton(vm, channel, Modifier.padding(start = 8.dp))
    }
}

@Composable
private fun Buttons(vm: AppVm, video: Video, details: Details?) {
    val context = LocalContext.current
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = TEPI, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val liked = vm.isOn(Mark.Liked(video))
        val likes = details?.likes
        val spoken = if (liked) "Batal suka" else "Suka"
        Pill(
            likes ?: "Suka",
            icon = if (liked) Ikon.Suka else Ikon.SukaKosong,
            look = if (liked) PillLook.ON else PillLook.QUIET,
            description = listOfNotNull(spoken, likes).joinToString(", "),
            bounce = true,
        ) { vm.toggle(Mark.Liked(video)) }
        val later = vm.isOn(Mark.Later(video))
        Pill(
            "Tonton nanti",
            icon = if (later) Ikon.Centang else Ikon.Nanti,
            look = if (later) PillLook.ON else PillLook.QUIET,
            description = if (later) "Hapus dari Tonton nanti" else "Tonton nanti",
            bounce = true,
        ) { vm.toggleLater(video) }
        Pill("Bagikan", icon = Ikon.Bagikan, look = PillLook.QUIET) { vm.share(context, video.title, video.address) }
    }
}

/** Kotak keterangan video. Yang panjang dilipat sampai diketuk. */
@Composable
private fun Description(vm: AppVm, details: Details, length: Long, bacaan: Bacaan) {
    val context = LocalContext.current
    val open = bacaan.described
    val whole = details.description.trim()
    // Terlipat ditampilkan tanpa baris kosong, supaya tiga barisnya terisi.
    val text = remember(whole, open) { if (open) whole else whole.lineSequence().map(String::trimEnd).filter(String::isNotEmpty).take(4).joinToString("\n") }
    val long = remember(whole) { whole.lineSequence().count(String::isNotBlank) > 3 }
    var cut by remember(whole) { mutableStateOf(long) }
    val date = if (open) details.date else details.age ?: details.date
    val facts = listOfNotNull(details.views, date).joinToString(" \u00B7 ")
    if (facts.isEmpty() && whole.isEmpty()) return
    Column(
        Modifier
            .fillMaxWidth()
            .padding(horizontal = TEPI, vertical = 8.dp)
            .clip(RoundedCornerShape(14.dp))
            .background(Warna.Panel)
            .clickable(enabled = cut && !open, onClickLabel = "Selengkapnya") { bacaan.described = true }
            .padding(horizontal = 15.dp, vertical = 13.dp),
    ) {
        if (facts.isNotEmpty()) Text(facts, style = gaya(13.5.sp, FontWeight.SemiBold))
        if (whole.isEmpty()) return@Column
        RichText(
            text,
            Gaya.Biasa,
            Modifier.padding(top = if (facts.isEmpty()) 0.dp else 6.dp),
            length,
            lines = if (open) Int.MAX_VALUE else 3,
            onCut = { if (!open) cut = it || long },
        ) { vm.follow(context, it) }
        if (cut || open) {
            Text(
                if (open) "Ringkas" else "Selengkapnya",
                style = gaya(13.5.sp, FontWeight.SemiBold, Warna.AksenTeks),
                modifier = Modifier.padding(top = 4.dp).ketuk(if (open) "Ringkas" else "Selengkapnya") { bacaan.described = !open }.padding(vertical = 5.dp),
            )
        }
    }
}

/** Bab-bab video, masing-masing dengan gambar di waktunya. */
@Composable
private fun Chapters(vm: AppVm, video: Video, chapters: List<Chapter>, opened: Opened?, length: Long) {
    val time = vm.hub.time.collectAsStateWithLifecycle()
    val current by remember(chapters) { derivedStateOf { chapters.indexOfLast { it.start <= time.value.positionMs / 1000 } } }
    val list = rememberLazyListState()
    LaunchedEffect(current) { if (current > 0 && !list.isScrollInProgress) list.animateScrollToItem(current) }
    Column {
        SectionTitle("Bab")
        LazyRow(state = list, contentPadding = PaddingValues(horizontal = TEPI), horizontalArrangement = Arrangement.spacedBy(11.dp)) {
            itemsIndexed(chapters) { index, chapter ->
                val on = index == current
                val at = clock(chapter.start.toLong())
                Column(
                    Modifier
                        .width(150.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .clickable { vm.hub.seekTo(chapter.start * 1000L) }
                        .semantics { contentDescription = "Bab ${chapter.title}, $at" },
                ) {
                    Box(
                        Modifier.fillMaxWidth().aspectRatio(16f / 9f).clip(RoundedCornerShape(10.dp)).background(Warna.Permukaan)
                            .then(if (on) Modifier.border(2.dp, Warna.Aksen, RoundedCornerShape(10.dp)) else Modifier),
                    ) {
                        val board = opened?.board
                        if (board != null && board.width > 0 && length != Long.MAX_VALUE) {
                            // Gambar pertama sebuah bab sering masih gelap.
                            BoardPicture(video.id, board, chapter.start + 2.0, length.toDouble(), Modifier.fillMaxSize())
                        } else {
                            Picture(Images.video(video.id, pixels(150.dp)), Modifier.fillMaxSize())
                        }
                        Text(
                            at,
                            style = gaya(11.5.sp, FontWeight.SemiBold, Color.White),
                            modifier = Modifier.align(Alignment.BottomEnd).padding(6.dp).clip(RoundedCornerShape(6.dp))
                                .background(Color.Black.copy(alpha = 0.78f)).padding(horizontal = 6.dp, vertical = 2.dp),
                        )
                    }
                    Text(
                        chapter.title,
                        style = gaya(13.sp, FontWeight.SemiBold, if (on) Warna.AksenTeks else Warna.Teks, 17.5.sp),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(top = 7.dp, bottom = 4.dp).clearAndSetSemantics {},
                    )
                }
            }
        }
    }
}

/** Antrean, kalau ada yang dipilih pengguna selain video yang sedang ditonton. */
private fun LazyListScope.queue(vm: AppVm, play: PlayState, bacaan: Bacaan) {
    // Saran aplikasi yang menunggu di ujungnya sudah tampil sebagai video terkait.
    val listed = play.queue.withIndex().filter { (at, queued) -> !queued.auto || at <= play.index }
    if (listed.size < 2) return
    item(key = "antrean") { QueueCard(vm, play, listed, bacaan) }
}

@Composable
private fun QueueCard(vm: AppVm, play: PlayState, listed: List<IndexedValue<Queued>>, bacaan: Bacaan) {
    val open = bacaan.queued
    val next = listed.firstOrNull { it.index > play.index }?.value?.video
    Column(Modifier.fillMaxWidth().padding(horizontal = TEPI, vertical = 8.dp).clip(RoundedCornerShape(14.dp)).background(Warna.Panel)) {
        Row(
            Modifier.fillMaxWidth().clickable(onClickLabel = if (open) "Sembunyikan isi antrean" else "Tampilkan isi antrean") { bacaan.queued = !open }
                .padding(start = 15.dp, end = 12.dp, top = 11.dp, bottom = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Text(play.playlist ?: "Antrean", style = Gaya.Utama, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    if (next != null) "Berikutnya: ${next.title}" else "Ini video terakhir",
                    style = Gaya.Kecil,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Text("${play.index + 1} / ${listed.size}", style = Gaya.Kecil, modifier = Modifier.padding(horizontal = 10.dp))
            androidx.compose.material3.Icon(if (open) Ikon.Naik else Ikon.Turun, contentDescription = null, tint = Warna.Redup, modifier = Modifier.size(22.dp))
        }
        if (!open) return@Column
        // Dibuka di dekat video yang sedang ditonton.
        val list = rememberLazyListState(initialFirstVisibleItemIndex = (play.index - 1).coerceAtLeast(0))
        LazyColumn(Modifier.fillMaxWidth().heightIn(max = QUEUE_ROW * 5.4f), state = list) {
            items(listed, key = { it.index }) { (index, queued) -> QueueRow(vm, queued.video, index, play.index) }
        }
        if (next != null) TextButton("Kosongkan antrean", Modifier.padding(horizontal = 4.dp, vertical = 2.dp)) { vm.hub.clearUpcoming() }
    }
}

private val QUEUE_ROW = 66.dp

@Composable
private fun QueueRow(vm: AppVm, video: Video, index: Int, current: Int) {
    val on = index == current
    Row(
        Modifier
            .fillMaxWidth()
            .height(QUEUE_ROW)
            .background(if (on) Warna.Aksen.copy(alpha = 0.12f) else Color.Transparent)
            .clickable { if (on) vm.hub.seekTo(0) else vm.hub.jumpTo(index) }
            .semantics { contentDescription = "Nomor ${index + 1}, ${video.title}, ${video.owner.name}" }
            .padding(start = 6.dp, end = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "${index + 1}",
            style = gaya(12.sp, FontWeight.SemiBold, if (on) Warna.AksenTeks else Warna.Samar),
            textAlign = TextAlign.Center,
            maxLines = 1,
            modifier = Modifier.width(30.dp).clearAndSetSemantics {},
        )
        VideoPicture(vm, video, 92.dp, corner = 8.dp)
        Column(Modifier.weight(1f).padding(horizontal = 11.dp).clearAndSetSemantics {}) {
            Text(
                video.title,
                style = gaya(13.sp, FontWeight.SemiBold, if (on) Warna.AksenTeks else Warna.Teks, 17.sp),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Text(video.owner.name, style = gaya(12.sp, color = Warna.Redup), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (index > current) IconTap(Ikon.Tutup, "Keluarkan ${video.title} dari antrean", tint = Warna.Samar, size = 18.dp) { vm.hub.remove(index) }
    }
}

/** Pilihan antara video terkait dan komentar, yang tetap terlihat selama halamannya digulung. */
@Composable
private fun Tabs(bacaan: Bacaan) {
    val scope = rememberCoroutineScope()
    fun open(comments: Boolean) {
        val changed = bacaan.comments != comments
        bacaan.comments = comments
        val list = bacaan.main
        val here = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == "pilihan" } ?: return
        scope.launch {
            when {
                // Pilihannya sedang menempel di tepi atas: isi yang baru dibaca dari awal.
                here.offset <= 0 -> if (changed) list.scrollToItem(here.index)
                // Pilihannya masih di bagian bawah layar, jadi isinya belum kelihatan.
                here.offset > list.layoutInfo.viewportSize.height / 2 -> list.animateScrollToItem(here.index)
            }
        }
    }
    Row(Modifier.fillMaxWidth().background(Warna.Latar).padding(horizontal = TEPI, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Chip("Video terkait", on = !bacaan.comments) { open(false) }
        Chip("Komentar", on = bacaan.comments, icon = Ikon.Komentar) { open(true) }
    }
}

private fun LazyListScope.related(vm: AppVm, video: Video, view: WatchView) {
    if (view.details == Load.Loading) {
        items(5, key = { "tunggu-$it" }) { RowWaiting() }
        return
    }
    if (view.details is Load.Failed) return
    val videos = view.related.items.videos
    if (videos.isEmpty()) item(key = "kosong") { Note("YouTube tidak memberi video terkait.") }
    items(videos, key = { "terkait-${it.id}" }, contentType = { "terkait" }) { VideoRow(vm, it) }
    if (view.related.more != null) item(key = "lanjutan") { Busy() }
}

/** Baris kosong selama video terkaitnya dimuat. */
@Composable
private fun RowWaiting(picture: Dp = 144.dp) {
    Row(Modifier.padding(horizontal = TEPI, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Blank(Modifier.size(picture, picture * 9 / 16), 10.dp)
        Column(Modifier.padding(start = 12.dp)) {
            Blank(Modifier.fillMaxWidth(0.9f).height(14.dp), 6.dp)
            Spacer(Modifier.height(8.dp))
            Blank(Modifier.fillMaxWidth(0.55f).height(12.dp), 6.dp)
        }
    }
}
