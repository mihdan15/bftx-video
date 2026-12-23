package site.bftx.video.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector1D
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.VerticalPager
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.ScaleFactor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import site.bftx.video.data.CaptionSpot
import site.bftx.video.data.Channel
import site.bftx.video.data.Mark
import site.bftx.video.data.Opened
import site.bftx.video.data.Video
import site.bftx.video.play.Failed
import site.bftx.video.play.Openings
import site.bftx.video.play.PlayNotes
import site.bftx.video.play.PlayState

/**
 * Letak gambar diam sebuah Shorts di ruangnya, sama persis dengan letak videonya nanti. [status]
 * tinggi bilah status di dalam ruang itu, dibaca saat menggambar.
 */
class Tegak(private val status: () -> Int) : ContentScale, Alignment {
    override fun computeScaleFactor(srcSize: Size, dstSize: Size): ScaleFactor {
        val rect = Bentuk.upright(space(dstSize.width.roundToInt(), dstSize.height.roundToInt()), srcSize.width / srcSize.height, status())
        return ScaleFactor(rect.width / srcSize.width, rect.height / srcSize.height)
    }

    override fun align(size: IntSize, space: IntSize, layoutDirection: LayoutDirection): IntOffset =
        Bentuk.upright(space(space.width, space.height), size.width.toFloat() / size.height.coerceAtLeast(1), status()).topLeft

    private fun space(width: Int, height: Int) = IntRect(0, 0, width, height)
}

/**
 * Geseran deretan Shorts, yang selalu sejalan dengan urutannya di pemutar. Shorts yang hampir pas di
 * tengah layar langsung diputar, tanpa menunggu gerakannya selesai.
 */
@Composable
fun rememberPages(vm: AppVm, deck: Deck): PagerState {
    val now by rememberUpdatedState(deck)
    val pages = remember(vm.watch.decks) { PagerState(deck.index) { now.videos.size } }
    val held by pages.interactionSource.collectIsDraggedAsState()
    LaunchedEffect(pages) {
        snapshotFlow { if (held || abs(pages.currentPageOffsetFraction) > HAMPIR) null else pages.currentPage }
            .collect { page -> if (page != null && now.ready && page != now.index) vm.hub.jumpTo(page) }
    }
    // Urutannya juga bisa berganti dari kendali di layar kunci.
    LaunchedEffect(pages, deck.index) {
        if (pages.currentPage != deck.index && !pages.isScrollInProgress) pages.scrollToPage(deck.index)
    }
    return pages
}

/** Bagian layar yang tersisa saat sebuah Shorts dianggap sudah di tempatnya. */
private const val HAMPIR = 0.12f

/**
 * Halaman Shorts di atas videonya: satu Shorts satu layar, digeser ke atas untuk yang berikutnya.
 * Videonya digambar [WatchLayer] di bawah lapisan ini. [area] ruangnya, yang menyempit selama
 * lembarnya terbuka sebanyak [slide].
 */
@Composable
fun ShortsLayer(
    vm: AppVm,
    play: PlayState,
    deck: Deck,
    pages: PagerState,
    kendali: Kendali,
    bacaan: Bacaan,
    shape: Bentuk,
    slide: Animatable<Float, AnimationVector1D>,
    area: () -> IntRect,
) {
    val watch = vm.watch
    val video = deck.videos.getOrNull(deck.index) ?: return
    val known by Openings.known.collectAsStateWithLifecycle()
    val page = shape.open(PlayState.TALL)
    val bottom = with(LocalDensity.current) { (shape.height - page.bottom).toDp() }
    val top = with(LocalDensity.current) { shape.top.toDp() }
    val strip = with(LocalDensity.current) { shape.strip.toDp() }
    NeedDetails(vm, deck)

    // Tombol dan tulisannya muncul setelah halamannya terbuka, dan memudar selama lembarnya naik.
    val shown = remember { Animatable(0f) }
    LaunchedEffect(Unit) { shown.animateTo(1f, tween(Gerak.HALAMAN)) }
    val clear = remember(slide) { { shown.value * (1f - slide.value * 2.5f).coerceIn(0f, 1f) } }

    VerticalPager(
        state = pages,
        modifier = Modifier.fillMaxSize().padding(bottom = bottom),
        beyondViewportPageCount = 1,
        flingBehavior = PagerDefaults.flingBehavior(pages, snapAnimationSpec = spring(stiffness = 700f), snapPositionalThreshold = 0.28f),
        userScrollEnabled = deck.ready && watch.sheet == null,
        key = { deck.videos.getOrNull(it)?.id ?: it },
        // Videonya tidak ikut melar, jadi tulisan di atasnya juga tidak.
        overscrollEffect = null,
    ) { index ->
        val here = deck.videos.getOrNull(index) ?: return@VerticalPager
        ShortPage(vm, play, here, known[here.id], index == deck.index, deck.ready, kendali, shape.top, top, strip, area, clear)
    }
    // Video yang sedang digeser tidak ikut tampil di balik bilah navigasi.
    Box(Modifier.at { IntRect(0, page.bottom, shape.width, shape.height) }.background(Color.Black))
    if (watch.sheet == null) {
        TopTaps(vm, deck.ready, Modifier.padding(top = top).graphicsLayer { alpha = clear() })
    } else {
        Box(Modifier.fillMaxSize().clickable(interactionSource = null, indication = null, onClickLabel = "Tutup") { watch.sheet = null })
    }
    ShortSheet(vm, play, video, known[video.id], shape, slide, bacaan)
}

/** Meminta keterangan Shorts yang sedang ditonton, lalu yang berikutnya. Yang cepat dilewati tidak ditanyakan. */
@Composable
private fun NeedDetails(vm: AppVm, deck: Deck) {
    val now = deck.videos.getOrNull(deck.index) ?: return
    val next = deck.videos.getOrNull(deck.index + 1)
    val known = vm.watch.view(now.id).details is Load.Ready
    LaunchedEffect(now.id, vm.watch.turn) {
        delay(LEWAT_MS)
        vm.watch.need(now)
    }
    LaunchedEffect(next?.id, known) { if (known && next != null) vm.watch.need(next) }
}

/** Shorts yang ditinggalkan sebelum selama ini dianggap dilewati. */
private const val LEWAT_MS = 300L

/** Shorts pertamanya masih dicari, atau tidak bisa diminta. */
@Composable
fun ShortsWaiting(vm: AppVm, shape: Bentuk) {
    val missing = vm.watch.missing
    val top = with(LocalDensity.current) { shape.top.toDp() }
    Box(Modifier.fillMaxSize()) {
        if (missing == null) {
            Box(Modifier.align(Alignment.Center)) { Spinner(38.dp, Color.White) }
        } else {
            Failure("Shorts tidak bisa dimuat.", missing, Modifier.align(Alignment.Center)) { vm.watch.browse() }
        }
        TopTaps(vm, ready = false, Modifier.padding(top = top))
    }
}

/** Tombol tutup, setelan, dan timer tidur di atas halaman Shorts. */
@Composable
private fun TopTaps(vm: AppVm, ready: Boolean, modifier: Modifier) {
    val round = Modifier.size(42.dp).clip(CircleShape).background(Gelap)
    Row(modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        IconTap(Ikon.Kembali, "Tutup Shorts", round, Color.White, 23.dp) { vm.watch.close() }
        Spacer(Modifier.weight(1f))
        if (!ready) return@Row
        SleepTap(vm, Modifier.height(42.dp).clip(CircleShape).background(Gelap))
        IconTap(Ikon.Pengaturan, "Setelan video", round, Color.White, 23.dp) { vm.watch.panel = Panel.MAIN }
    }
}

/** Latar tombol di atas gambar. */
private val Gelap = Color.Black.copy(alpha = 0.36f)

/** Tulisan di atas gambar tetap terbaca di gambar yang terang. */
private fun TextStyle.berbayang(): TextStyle = copy(shadow = Shadow(Color.Black.copy(alpha = 0.55f), Offset(0f, 1f), 5f))

/** Lebar tombol di sisi Shorts beserta tulisannya, dan jaraknya dari tepi. */
private val LAJUR = 64.dp
private val PINGGIR = 6.dp

/** Tinggi garis waktu di bawah Shorts yang bisa ditarik. */
private val GARIS = 24.dp

/**
 * Satu Shorts: gambar diamnya sampai videonya tampil, lalu tombol dan keterangannya. Semuanya di
 * dalam gambarnya, setinggi [strip] dari tepi bawah ruangnya.
 */
@Composable
private fun ShortPage(
    vm: AppVm,
    play: PlayState,
    video: Video,
    opened: Opened?,
    current: Boolean,
    ready: Boolean,
    kendali: Kendali,
    status: Int,
    top: Dp,
    strip: Dp,
    area: () -> IntRect,
    clear: () -> Float,
) {
    val failure by PlayNotes.failure.collectAsStateWithLifecycle()
    val failed = failure?.takeIf { current && ready && it.id == video.id }
    val live = current && ready
    val details = vm.watch.view(video.id).details.value
    BoxWithConstraints(Modifier.fillMaxSize().then(if (current) Modifier else Modifier.clearAndSetSemantics {})) {
        Still(vm.watch.still(video.id), live && play.drawn, status, if (current) area else null)
        if (failed == null) Box(Modifier.fillMaxSize().ketukanShorts(vm, play, video, live, kendali))
        val space = maxWidth
        // Di layar lebar keterangannya selebar videonya, dan tombolnya di sampingnya.
        val column = if (space < 480.dp) space else maxOf(maxHeight * 9 / 16, 340.dp).coerceAtMost(space)
        val free = (space - column) / 2
        val beside = free >= LAJUR + PINGGIR * 2
        val scrubbed = live && kendali.scrub != null
        val rest by animateFloatAsState(if (scrubbed) 0f else 1f, tween(Gerak.KENDALI), label = "tulisan Shorts")
        Box(Modifier.fillMaxSize().padding(bottom = strip).graphicsLayer { alpha = clear() * rest }) {
            Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().height(110.dp).background(Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.32f), Color.Transparent))))
            Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(300.dp).background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.62f)))))
            if (failed != null) return@Box
            val high = vm.settings.captionLook.spot == CaptionSpot.TOP
            val written = opened?.takeIf { live && play.drawn && !scrubbed && vm.watch.sheet == null }
            if (written != null && high) Written(vm, written, column, Modifier.align(Alignment.TopCenter).padding(top = top + 62.dp))
            Column(Modifier.align(Alignment.BottomCenter).width(column).padding(bottom = GARIS)) {
                if (written != null && !high) Written(vm, written, column, Modifier.align(Alignment.CenterHorizontally).padding(bottom = 14.dp))
                About(vm, video, details?.channel, Modifier.padding(start = 14.dp, end = if (beside) 14.dp else LAJUR + PINGGIR * 2))
            }
            Taps(vm, video, details?.likes, details?.commentCount, Modifier.align(Alignment.BottomEnd).padding(end = if (beside) free - LAJUR - PINGGIR * 2 else PINGGIR, bottom = GARIS))
        }
        Waiting(live && failed == null && play.loading || current && !ready, video.id, Modifier.align(Alignment.Center))
        AnimatedVisibility(
            live && !play.wanted && failed == null && !scrubbed && vm.watch.sheet == null,
            Modifier.align(Alignment.Center),
            enter = fadeIn(tween(Gerak.KENDALI)) + scaleIn(tween(Gerak.KENDALI), initialScale = 1.3f),
            exit = fadeOut(tween(Gerak.KENDALI)),
        ) {
            Box(Modifier.size(76.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.42f)), contentAlignment = Alignment.Center) {
                Icon(Ikon.Putar, contentDescription = null, tint = Color.White, modifier = Modifier.size(46.dp))
            }
        }
        AnimatedVisibility(live && kendali.hurried, Modifier.align(Alignment.TopCenter).padding(top = top + 14.dp), enter = fadeIn(tween(Gerak.KENDALI)), exit = fadeOut(tween(Gerak.KENDALI))) {
            HurryMark()
        }
        if (failed != null) {
            ShortFailure(vm, video, failed, Modifier.align(Alignment.Center))
        } else {
            Progress(vm, video, opened, live, kendali, column, Modifier.align(Alignment.BottomCenter).padding(bottom = strip).graphicsLayer { alpha = clear() })
        }
    }
}

/**
 * Gambar diam sebelum videonya tampil. Latarnya hitam, supaya gambar Shorts sebelumnya yang masih
 * tertinggal di bawahnya tidak kelihatan. [area] ruangnya untuk Shorts yang sedang ditonton.
 */
@Composable
private fun Still(url: String?, drawn: Boolean, status: Int, area: (() -> IntRect)?) {
    val left = remember { Animatable(if (drawn) 0f else 1f) }
    LaunchedEffect(drawn) { if (drawn) left.animateTo(0f, tween(Gerak.HILANG)) else left.snapTo(1f) }
    val now by rememberUpdatedState(area)
    val scale = remember(status) { Tegak { (status - (now?.invoke()?.top ?: 0)).coerceAtLeast(0) } }
    Box(Modifier.fillMaxSize().graphicsLayer { alpha = if (drawn) left.value else 1f }.background(Color.Black)) {
        Picture(url, if (area == null) Modifier.fillMaxSize() else Modifier.at(area), scale, scale)
    }
}

/** Subtitle Shorts, di antara tombol-tombolnya. */
@Composable
private fun Written(vm: AppVm, opened: Opened, column: Dp, modifier: Modifier) {
    CaptionText(vm, opened, vm.settings, 15.sp, column - (LAJUR + PINGGIR) * 2, modifier)
}

/**
 * Ketukan di atas Shorts: sekali untuk menjeda atau melanjutkan, dua kali untuk menyukai, dan tahan
 * untuk mempercepat. Jempolnya muncul di tempat yang diketuk.
 */
@Composable
private fun Modifier.ketukanShorts(vm: AppVm, play: PlayState, video: Video, live: Boolean, kendali: Kendali): Modifier {
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val now by rememberUpdatedState(play)
    val on by rememberUpdatedState(live)
    // Judulnya kadang baru datang setelah halamannya dibuat.
    val here by rememberUpdatedState(video)
    val burst = remember { Animatable(1f) }
    var spot by remember { mutableStateOf(Offset.Zero) }
    fun usual() {
        if (!kendali.hurried) return
        kendali.hurried = false
        vm.hub.hurry(false, vm.settings.rate)
    }
    return semantics {
        contentDescription = "Shorts ${video.title}"
        onClick(if (play.wanted) "Jeda" else "Putar") {
            vm.hub.togglePause()
            true
        }
        // Kendalinya berganti setiap kali videonya berganti, juga untuk halaman yang tetap ada di sebelahnya.
    }.pointerInput(video.id, kendali) {
        detectTapGestures(
            onTap = { if (on) vm.hub.togglePause() },
            onDoubleTap = { at ->
                spot = at
                haptic.performHapticFeedback(HapticFeedbackType.ToggleOn)
                if (!vm.isOn(Mark.Liked(here))) vm.toggle(Mark.Liked(here))
                scope.launch {
                    burst.snapTo(0f)
                    burst.animateTo(1f, tween(JEMPOL_MS))
                }
            },
            onLongPress = {
                if (on && now.playing) {
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    kendali.hurried = true
                    vm.hub.hurry(true, vm.settings.rate)
                }
            },
            onPress = {
                try {
                    tryAwaitRelease()
                } finally {
                    usual()
                }
            },
        )
    }.jempol(burst, { spot })
}

private const val JEMPOL_MS = 700

/** Jempol besar yang muncul sesaat di [spot]. [burst] dari nol sampai satu. */
@Composable
private fun Modifier.jempol(burst: Animatable<Float, AnimationVector1D>, spot: () -> Offset): Modifier {
    val painter = rememberVectorPainter(Ikon.Suka)
    val tint = remember { ColorFilter.tint(Warna.Aksen) }
    return drawBehind {
        val share = burst.value
        if (share >= 1f) return@drawBehind
        // Membesar cepat, diam sebentar, lalu naik dan memudar.
        val grown = (share / 0.18f).coerceAtMost(1f)
        val gone = ((share - 0.6f) / 0.4f).coerceIn(0f, 1f)
        val side = 104.dp.toPx() * (0.5f + 0.5f * grown)
        val at = spot() - Offset(side / 2, side * 0.75f + 40.dp.toPx() * gone)
        translate(at.x, at.y) { with(painter) { draw(Size(side, side), grown * (1f - gone), tint) } }
    }
}

/** Kanal sebuah video: dari keterangannya, atau dari daftar tempatnya ditemukan. */
fun channelOf(video: Video, known: Channel?): Channel? =
    known?.takeIf { it.id.isNotEmpty() } ?: video.owner.id?.let { Channel(it, video.owner.name, video.owner.avatar) }

/** Kanal dan judul Shorts. Judulnya membuka deskripsinya. */
@Composable
private fun About(vm: AppVm, video: Video, known: Channel?, modifier: Modifier) {
    val channel = channelOf(video, known)
    val name = channel?.name?.ifEmpty { null } ?: video.owner.name
    Column(modifier.fillMaxWidth()) {
        if (name.isNotEmpty()) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Row(
                    Modifier.weight(1f, fill = false).clip(RoundedCornerShape(50))
                        .clickable(enabled = channel != null, onClickLabel = "Buka kanal") { vm.openChannel(channel?.id, name) }
                        .padding(end = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Avatar(channel?.avatar ?: video.owner.avatar, name, 36.dp)
                    Text(
                        name,
                        style = gaya(14.5.sp, FontWeight.SemiBold, Color.White).berbayang(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(start = 10.dp),
                    )
                }
                if (channel != null) Follow(vm, channel)
            }
        }
        if (video.title.isNotEmpty()) {
            Text(
                video.title,
                style = gaya(14.sp, color = Color.White, line = 19.sp).berbayang(),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(top = 5.dp).ketuk("Deskripsi") { vm.watch.sheet = Sheet.ABOUT }.padding(vertical = 4.dp),
            )
        }
    }
}

/** Tombol Langganan yang ringkas. Tempat sentuhnya lebih tinggi dari gambarnya. */
@Composable
private fun Follow(vm: AppVm, channel: Channel) {
    val on = vm.isOn(Mark.Following(channel))
    Box(
        Modifier
            .clickable(interactionSource = null, indication = null, role = Role.Button) { vm.toggle(Mark.Following(channel)) }
            .semantics { contentDescription = if (on) "Berlangganan ${channel.name}, ketuk untuk berhenti" else "Langganan ${channel.name}" }
            .padding(vertical = 7.dp),
    ) {
        Text(
            if (on) "Berlangganan" else "Langganan",
            style = gaya(12.5.sp, FontWeight.SemiBold, Color.White),
            maxLines = 1,
            modifier = Modifier.clip(RoundedCornerShape(50)).background(if (on) Color.White.copy(alpha = 0.2f) else Warna.Aksen)
                .padding(horizontal = 13.dp, vertical = 7.dp).clearAndSetSemantics {},
        )
    }
}

/** Tombol di sisi Shorts. */
@Composable
private fun Taps(vm: AppVm, video: Video, likes: String?, comments: String?, modifier: Modifier) {
    val context = LocalContext.current
    Column(modifier.width(LAJUR), verticalArrangement = Arrangement.spacedBy(13.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        val liked = vm.isOn(Mark.Liked(video))
        val spoken = if (liked) "Batal suka" else "Suka"
        RoundLabel(if (liked) Ikon.Suka else Ikon.SukaKosong, likes ?: "Suka", listOfNotNull(spoken, likes).joinToString(", "), on = liked) {
            vm.toggle(Mark.Liked(video))
        }
        RoundLabel(Ikon.Komentar, comments ?: "Komentar", listOfNotNull("Komentar", comments).joinToString(", ")) { vm.watch.sheet = Sheet.COMMENTS }
        val later = vm.isOn(Mark.Later(video))
        RoundLabel(
            if (later) Ikon.Centang else Ikon.Nanti,
            if (later) "Tersimpan" else "Nanti",
            if (later) "Hapus dari Tonton nanti" else "Tonton nanti",
            on = later,
        ) { vm.toggleLater(video) }
        RoundLabel(Ikon.Bagikan, "Bagikan", "Bagikan") { vm.share(context, video.title, video.address) }
    }
}

/** Tombol bulat dengan tulisan di bawahnya. */
@Composable
private fun RoundLabel(icon: ImageVector, label: String, description: String, on: Boolean = false, onClick: () -> Unit) {
    Column(
        Modifier
            .fillMaxWidth()
            .clickable(interactionSource = null, indication = ripple(bounded = false, radius = 36.dp), role = Role.Button, onClick = onClick)
            .semantics { contentDescription = description },
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(Modifier.size(46.dp).clip(CircleShape).background(Gelap), contentAlignment = Alignment.Center) {
            BouncyIcon(on, icon, null, if (on) Warna.Aksen else Color.White, 25.dp)
        }
        Text(
            label,
            style = gaya(12.sp, FontWeight.SemiBold, Color.White).berbayang(),
            maxLines = 1,
            modifier = Modifier.padding(top = 4.dp).clearAndSetSemantics {},
        )
    }
}

/** Lingkaran berputar, kalau menunggunya sudah terasa lama. */
@Composable
private fun Waiting(busy: Boolean, id: String, modifier: Modifier) {
    var slow by remember(id) { mutableStateOf(false) }
    LaunchedEffect(busy, id) {
        slow = false
        if (busy) {
            delay(LAMA_MS)
            slow = true
        }
    }
    if (busy && slow) Box(modifier) { Spinner(38.dp, Color.White) }
}

private const val LAMA_MS = 400L

/** Garis waktu selebar [width] di tepi bawah Shorts. Ditarik ke samping untuk pindah ke bagian lain. */
@Composable
private fun Progress(vm: AppVm, video: Video, opened: Opened?, live: Boolean, kendali: Kendali, width: Dp, modifier: Modifier) {
    val owner = LocalLifecycleOwner.current
    val time by vm.hub.time.collectAsStateWithLifecycle()
    val length by rememberUpdatedState(if (live) time.lengthMs else 0L)
    val share = remember { mutableFloatStateOf(0f) }
    // Shorts sering hanya belasan detik, jadi garisnya digerakkan lebih sering dari waktu di hub.
    LaunchedEffect(live, video.id, owner) {
        share.floatValue = 0f
        if (!live) return@LaunchedEffect
        owner.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                if (length > 0) share.floatValue = (vm.hub.positionMs().toFloat() / length).coerceIn(0f, 1f)
                delay(LANGKAH_MS)
            }
        }
    }
    val at = kendali.scrub.takeIf { live }
    Box(modifier.width(width)) {
        Box(
            Modifier
                .align(Alignment.BottomCenter)
                .fillMaxWidth()
                .height(GARIS)
                .semantics {
                    contentDescription = "Posisi"
                    stateDescription = "${clock(time.positionMs / 1000)} dari ${clock(length / 1000)}"
                    progressBarRangeInfo = ProgressBarRangeInfo(if (length > 0) (time.positionMs.toFloat() / length).coerceIn(0f, 1f) else 0f, 0f..1f)
                    setProgress { target ->
                        vm.hub.seekTo((target * length).toLong())
                        true
                    }
                }
                .pointerInput(video.id, kendali) {
                    detectHorizontalDragGestures(
                        onDragStart = { if (length > 0) kendali.scrub = (it.x / size.width).coerceIn(0f, 1f) },
                        onDragEnd = {
                            kendali.scrub?.let { vm.hub.seekTo((it * length).toLong()) }
                            kendali.scrub = null
                        },
                        onDragCancel = { kendali.scrub = null },
                    ) { change, _ ->
                        change.consume()
                        if (kendali.scrub != null) kendali.scrub = (change.position.x / size.width).coerceIn(0f, 1f)
                    }
                }
                .drawBehind {
                    val now = kendali.scrub.takeIf { live }
                    val thick = (if (now != null) 5.dp else 2.5.dp).toPx()
                    val filled = (now ?: share.floatValue) * size.width
                    val y = size.height - thick
                    drawRect(Color.White.copy(alpha = 0.28f), Offset(0f, y), Size(size.width, thick))
                    drawRoundRect(Warna.Aksen, Offset(0f, y), Size(filled, thick), CornerRadius(if (now != null) thick / 2 else 0f))
                    if (now != null) drawCircle(Warna.Aksen, 8.dp.toPx(), Offset(filled, size.height - thick / 2))
                },
        )
        if (at != null) {
            val seconds = at * length / 1000.0
            val board = opened?.board?.takeIf { it.width > 0 }
            val bubble = if (board == null) 120.dp else if (board.height > board.width) 104.dp else 160.dp
            Column(
                Modifier.align(Alignment.BottomStart).offset(x = (width * at - bubble / 2).coerceIn(12.dp, maxOf(width - bubble - 12.dp, 12.dp)), y = -GARIS).width(bubble),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (board != null) Preview(video.id, board, seconds, length / 1000.0, bubble)
                Text(
                    "${clock(seconds.toLong())} / ${clock(length / 1000)}",
                    style = gaya(15.sp, FontWeight.Bold, Color.White).berbayang(),
                    maxLines = 1,
                    modifier = Modifier.padding(top = 7.dp),
                )
            }
        }
    }
}

private const val LANGKAH_MS = 50L

/** Shorts yang tidak bisa diputar. Yang lain tetap bisa digeser. */
@Composable
private fun ShortFailure(vm: AppVm, video: Video, failure: Failed, modifier: Modifier) {
    val context = LocalContext.current
    val shown = failure.explained(vm.watch.view(video.id).details.value?.forKids == true)
    Column(
        modifier.widthIn(max = 420.dp).padding(horizontal = 24.dp).clip(RoundedCornerShape(20.dp)).background(Warna.Bayang.copy(alpha = 0.86f)).padding(20.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(shown.title, style = gaya(16.5.sp, FontWeight.Bold, Color.White, 22.sp), textAlign = TextAlign.Center)
        Text(shown.text, style = gaya(13.5.sp, color = Color.White.copy(alpha = 0.8f), line = 19.sp), textAlign = TextAlign.Center, modifier = Modifier.padding(top = 7.dp))
        Row(Modifier.padding(top = 15.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Pill("Coba lagi") { vm.hub.retry() }
            if (!shown.offline) Pill("Buka di YouTube", look = PillLook.QUIET) { vm.openOutside(context, video.address) }
        }
    }
}

/** Komentar atau deskripsi Shorts, di lembar yang mendorong videonya ke atas. */
@Composable
private fun ShortSheet(vm: AppVm, play: PlayState, video: Video, opened: Opened?, shape: Bentuk, slide: Animatable<Float, AnimationVector1D>, bacaan: Bacaan) {
    val watch = vm.watch
    // Isinya tetap digambar selama lembarnya turun.
    var last by remember { mutableStateOf(Sheet.COMMENTS) }
    watch.sheet?.let { last = it }
    val up by remember(slide) { derivedStateOf { slide.value > 0f } }
    if (!up && watch.sheet == null) return

    val scope = rememberCoroutineScope()
    val view = watch.view(video.id)
    val density = LocalDensity.current
    val wide = with(density) { 560.dp.roundToPx() }.coerceAtMost(shape.width)
    val navigation = with(density) { (shape.height - shape.open(PlayState.TALL).bottom).toDp() }
    val pull = remember(slide, shape.sheet) { Tarikan(slide, shape.sheet, scope) { watch.sheet = null } }
    val length = (video.seconds ?: opened?.seconds)?.toLong() ?: Long.MAX_VALUE
    val comments = last == Sheet.COMMENTS
    val list = if (comments) bacaan.main else bacaan.beside
    if (comments) MoreAtEnd(list, view.comments?.page?.value?.more) { watch.moreComments(video.id) }

    val left = (shape.width - wide) / 2
    Column(
        Modifier
            .at {
                val from = shape.height - (shape.sheet * slide.value).roundToInt()
                IntRect(left, from, left + wide, from + shape.sheet)
            }
            .clip(RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp))
            .background(Warna.Panel)
            .clickable(interactionSource = null, indication = null) {}
            .semantics { paneTitle = if (comments) "Komentar" else "Deskripsi" }
            .nestedScroll(pull),
    ) {
        Column(
            Modifier.fillMaxWidth().draggable(
                rememberDraggableState { pull.move(it) },
                Orientation.Vertical,
                onDragStopped = { pull.drop(it) },
            ),
        ) {
            Box(Modifier.align(Alignment.CenterHorizontally).padding(top = 9.dp).size(36.dp, 4.dp).background(Warna.Samar, CircleShape))
            Row(Modifier.fillMaxWidth().padding(start = TEPI, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                val total = view.comments?.page?.value?.total?.lowercase()
                Text(
                    if (comments) total ?: "Komentar" else "Deskripsi",
                    style = gaya(17.sp, FontWeight.Bold, Warna.Kuat),
                    maxLines = 1,
                    modifier = Modifier.weight(1f).semantics { heading() },
                )
                IconTap(Ikon.Tutup, "Tutup", tint = Warna.Redup, size = 22.dp) { watch.sheet = null }
            }
        }
        LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(bottom = navigation + 16.dp)) {
            val load = view.details
            when {
                load is Load.Failed -> item(key = "gagal") {
                    Failure(if (comments) "Komentar tidak bisa dimuat." else "Deskripsinya tidak bisa dimuat.", load) { watch.need(video) }
                }
                comments -> comments(vm, video, view, play.live, length, bacaan)
                load is Load.Ready -> item(key = "deskripsi") {
                    val context = LocalContext.current
                    val details = load.value
                    Column(Modifier.fillMaxWidth().padding(horizontal = TEPI)) {
                        Text(video.title.ifEmpty { details.title }, style = Gaya.JudulVideo)
                        val facts = listOfNotNull(details.views, details.date).joinToString(" \u00B7 ")
                        if (facts.isNotEmpty()) Text(facts, style = gaya(13.5.sp, FontWeight.SemiBold, Warna.Redup), modifier = Modifier.padding(top = 8.dp))
                        val whole = details.description.trim()
                        if (whole.isEmpty()) {
                            Text("Shorts ini tanpa deskripsi.", style = Gaya.Biasa, modifier = Modifier.padding(top = 12.dp))
                        } else {
                            RichText(whole, Gaya.Biasa, Modifier.padding(top = 12.dp), length) { vm.follow(context, it) }
                        }
                    }
                }
                else -> item(key = "tunggu") {
                    Column(Modifier.padding(horizontal = TEPI)) {
                        Blank(Modifier.fillMaxWidth(0.8f).height(20.dp), 7.dp)
                        Spacer(Modifier.height(12.dp))
                        Blank(Modifier.fillMaxWidth().height(90.dp), 12.dp)
                    }
                }
            }
        }
    }
}

/** Menarik lembar Shorts turun, dari judulnya atau dari daftarnya yang sudah di paling atas. */
private class Tarikan(
    private val slide: Animatable<Float, AnimationVector1D>,
    private val height: Int,
    private val scope: CoroutineScope,
    private val onClose: () -> Unit,
) : NestedScrollConnection {
    /** Menggeser lembarnya sejauh [delta] piksel. Mengembalikan yang terpakai. */
    fun move(delta: Float): Float {
        val next = (slide.value - delta / height).coerceIn(0f, 1f)
        val used = (slide.value - next) * height
        if (used != 0f) scope.launch(start = CoroutineStart.UNDISPATCHED) { slide.snapTo(next) }
        return used
    }

    /** Dilepas dengan kecepatan [velocity]: turun kalau dilempar atau sudah cukup jauh, atau naik lagi. */
    fun drop(velocity: Float) {
        if (velocity > LEMPAR || (velocity > -LEMPAR && slide.value < 0.72f)) {
            onClose()
        } else {
            scope.launch { slide.animateTo(1f, spring(Spring.DampingRatioNoBouncy, 420f)) }
        }
    }

    override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset =
        if (available.y < 0 && slide.value < 1f) Offset(0f, move(available.y)) else Offset.Zero

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset =
        if (available.y > 0 && source == NestedScrollSource.UserInput) Offset(0f, move(available.y)) else Offset.Zero

    override suspend fun onPreFling(available: Velocity): Velocity {
        if (slide.value >= 1f) return Velocity.Zero
        drop(available.y)
        return available
    }

    private companion object {
        const val LEMPAR = 900f
    }
}
