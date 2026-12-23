package site.bftx.video.ui

import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VectorConverter
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsIgnoringVisibility
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsIgnoringVisibility
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.systemGestureExclusion
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import site.bftx.video.data.MiniPlace
import site.bftx.video.data.Opened
import site.bftx.video.data.Video
import site.bftx.video.play.PlayState

/** Tinggi menu bawah. */
val MENU = 60.dp

/** Tinggi keterangan di bawah gambar video kecil, jaraknya dari tepi, dan lengkung pojoknya. */
private val KAKI = 54.dp
val JARAK_KECIL = 12.dp
private val LENGKUNG = 14.dp

/** Video kecil yang dilepas sedekat ini dengan tepi menempel ke sana. */
private val MENEMPEL = 40.dp

/** Lama lemparannya diteruskan setelah dilepas, dalam detik. */
private const val LEMPARAN = 0.1f

/** Ukuran video kecil beserta keterangannya di jendela sebesar [width] x [height]. */
fun miniSize(width: Dp, height: Dp): DpSize {
    val wide = minOf(width * 0.58f, height * 0.32f * 16 / 9).coerceIn(200.dp, 336.dp)
    return DpSize(wide, wide * 9 / 16 + KAKI)
}

/** Lebar layar yang cukup untuk dua kolom di halaman tonton. */
private val DUA_KOLOM = 840.dp

/** Pengganti gambar videonya di uji tampilan, yang tidak punya pemutar. */
val LocalPengisiLayar = staticCompositionLocalOf<(@Composable (String) -> Unit)?> { null }

/** Gerakan halaman tonton di layar, dan letak video kecilnya. */
@Stable
class Lembar(spot: MiniPlace = MiniPlace()) {
    /** 0 saat videonya kecil, 1 saat halamannya penuh. */
    val open = Animatable(0f)

    /** Letak video kecil di ruang geraknya, dengan angka yang sama seperti [MiniPlace]. */
    val spot = Animatable(Offset(spot.x, spot.y), Offset.VectorConverter)

    /** Tinggi video kecil beserta keterangannya, dalam piksel. */
    var height by mutableIntStateOf(0)

    /** [Bentuk.strip] Shorts yang sedang terbuka. */
    var strip by mutableIntStateOf(0)

    /** Videonya baru dibuka dan belum pernah kecil, jadi keterangan kecilnya tidak ikut tampil. */
    var fresh by mutableStateOf(true)

    /** Halaman tontonnya menutupi semua yang di belakangnya. */
    val covers by derivedStateOf { open.value > 0.999f }

    /** Videonya sudah kecil sepenuhnya. */
    val small by derivedStateOf { open.value < 0.001f }

    /** Video kecilnya ada di bagian bawah layar. */
    val low by derivedStateOf { this.spot.value.y > 0.7f }

    suspend fun settle(full: Boolean) {
        open.animateTo(if (full) 1f else 0f, spring(Spring.DampingRatioNoBouncy, 420f))
        fresh = false
    }

    suspend fun reset() {
        open.snapTo(0f)
        fresh = true
    }
}

/** Letak bagian-bagian halaman tonton, dalam piksel. */
class Bentuk(
    val width: Int,
    val height: Int,
    /** Tinggi bilah status. */
    val top: Int,
    /** Tinggi menu bawah dan bilah navigasi. */
    below: Int,
    /** Ukuran video kecil beserta keterangannya, dan jaraknya dari tepi. */
    private val mini: IntSize,
    margin: Int,
    /** Lebar kolom kanan. Nol kalau halamannya satu kolom. */
    val side: Int,
    /** Videonya mengisi seluruh jendela. */
    val filled: Boolean,
    /** Tinggi bilah navigasi kalau yang ditonton Shorts, yang memenuhi sisanya. Null untuk video biasa. */
    private val shorts: Int? = null,
) {
    /** Lebar kolom videonya. */
    val main: Int get() = width - side

    /** Tinggi lembar komentar di bawah Shorts. */
    val sheet: Int = (height * 0.64f).roundToInt()

    /** Sisa ruang di bawah gambar Shorts tegak, di layar yang lebih panjang dari gambarnya. */
    val strip: Int = if (shorts == null) 0 else (height - shorts - upright(IntRect(0, 0, width, height - shorts), PlayState.TALL, top).bottom).coerceAtLeast(0)

    /** Kotak video saat halamannya terbuka, untuk gambar dengan perbandingan [aspect]. */
    fun open(aspect: Float): IntRect {
        if (filled) return IntRect(0, 0, width, height)
        if (shorts != null) return IntRect(0, 0, width, height - shorts)
        val most = height * if (side > 0) 0.72f else 0.6f
        val usual = (main * 9f / 16f).coerceAtMost(most)
        val tall = (main / aspect).coerceIn(usual, most)
        return IntRect(0, top, main, top + tall.roundToInt())
    }

    /** Ruang gerak pojok kiri atas video kecil: di antara bilah status dan menu bawah. */
    val room: IntRect = IntRect(
        margin,
        top + margin,
        (width - margin - mini.width).coerceAtLeast(margin),
        (height - below - margin - mini.height).coerceAtLeast(top + margin),
    )

    /** Video kecil beserta keterangannya di [spot]. */
    fun card(spot: Offset): IntRect =
        IntRect(IntOffset(room.left + (room.width * spot.x).roundToInt(), room.top + (room.height * spot.y).roundToInt()), mini)

    /** Letak video kecil setelah digeser [by] piksel dari [spot]. Geserannya berhenti di tepi. */
    fun moved(spot: Offset, by: Offset): Offset {
        fun along(share: Float, by: Float, length: Int) = if (length == 0) share else (share + by / length).coerceIn(0f, 1f)
        return Offset(along(spot.x, by.x, room.width), along(spot.y, by.y, room.height))
    }

    /** Letak akhir video kecil yang dilepas di [spot]. Yang kurang dari [near] piksel dari tepi menempel ke sana. */
    fun rest(spot: Offset, near: Float): Offset {
        fun along(share: Float, length: Int) = when {
            share * length < near.coerceAtMost(length / 2f) -> 0f
            (1 - share) * length < near -> 1f
            else -> share
        }
        return Offset(along(spot.x, room.width), along(spot.y, room.height))
    }

    /** Kotak video saat halamannya terbuka sebagian. [open] nol berarti kecil di [spot]. */
    fun box(open: Float, aspect: Float, spot: Offset): IntRect {
        if (filled) return open(aspect)
        val small = card(spot).let { IntRect(it.left, it.top, it.right, it.top + it.width * 9 / 16) }
        return lerp(small, open(aspect), open)
    }

    /** Ruang Shorts di [box] selama lembarnya terbuka sebanyak [slide]: sampai di atas lembarnya. */
    fun above(box: IntRect, slide: Float): IntRect = if (slide <= 0f) box else lerp(box, IntRect(0, top, width, height - sheet), slide)

    companion object {
        private const val NEAR = 0.988f

        /** Video yang lebih lebar dari ini tidak dibesarkan melebihi layarnya. */
        private const val SLIM = 0.62f

        /** Shorts dibesarkan paling banyak sekian, supaya garis hitamnya menyempit tanpa banyak yang terpotong. */
        private const val MOST = 1.15f

        /**
         * Letak Shorts dengan perbandingan [aspect] di [area]. Gambar tegak dibesarkan sedikit supaya
         * layarnya lebih penuh, jadi tepinya bisa keluar dari [area]. Sisa ruangnya di bawah, setelah
         * bilah status setinggi [status] di tepi atas jendela.
         */
        fun upright(area: IntRect, aspect: Float, status: Int): IntRect {
            val wide = area.width.toFloat() / area.height.coerceAtLeast(1)
            val ratio = if (aspect >= wide) aspect / wide else wide / aspect
            val zoom = when {
                aspect > SLIM -> 1f
                aspect >= wide || ratio <= MOST -> ratio.coerceAtMost(MOST)
                // Ruangnya jauh lebih lebar dari videonya: pembesarannya berkurang sampai habis.
                else -> (2 * MOST - ratio).coerceAtLeast(1f)
            }
            val h = (if (aspect >= wide) area.width / aspect else area.height.toFloat()) * zoom
            val w = h * aspect
            val rest = area.height - h
            val top = if (aspect <= SLIM && rest > 0) rest.coerceAtMost((status - area.top).coerceAtLeast(0).toFloat()) else rest / 2
            return IntRect(IntOffset(area.left + ((area.width - w) / 2).roundToInt(), area.top + top.roundToInt()), IntSize(w.roundToInt(), h.roundToInt()))
        }

        /** Kotak dengan perbandingan [aspect] di tengah [box], sebesar mungkin. */
        fun fit(box: IntRect, aspect: Float): IntRect {
            val wide = box.height * aspect
            val (w, h) = if (wide <= box.width) wide to box.height.toFloat() else box.width.toFloat() to box.width / aspect
            // Ukuran video sering dibulatkan, misalnya 846 x 480. Selisih sekecil itu tidak menyisakan garis hitam.
            if (w > box.width * NEAR && h > box.height * NEAR) return box
            val left = box.left + ((box.width - w) / 2).roundToInt()
            val top = box.top + ((box.height - h) / 2).roundToInt()
            return IntRect(left, top, left + w.roundToInt(), top + h.roundToInt())
        }

        /** Berapa kali [fit] dibesarkan supaya menutupi seluruh [box]. */
        fun room(box: IntRect, aspect: Float): Float {
            val whole = fit(box, aspect)
            return maxOf(box.width / whole.width.toFloat(), box.height / whole.height.toFloat())
        }

        /**
         * Letak gambar di tengah [box]. Utuh kalau [fill] nol, dan menutupi seluruhnya kalau satu, jadi
         * sebagian tepinya di luar [box]. Hasilnya dibesarkan lagi [stretch] kali.
         */
        fun picture(box: IntRect, aspect: Float, fill: Float, stretch: Float): IntRect {
            val whole = fit(box, aspect)
            val by = (1 + (room(box, aspect) - 1) * fill) * stretch
            if (by == 1f) return whole
            val (w, h) = (whole.width * by).roundToInt() to (whole.height * by).roundToInt()
            return IntRect(IntOffset(box.left + ((box.width - w) / 2f).roundToInt(), box.top + ((box.height - h) / 2f).roundToInt()), IntSize(w, h))
        }
    }
}

/**
 * Menempatkan isinya tepat di [rect]. Letaknya dibaca saat menata, jadi gerakannya tidak menyusun
 * ulang isinya. Permukaan video tidak boleh di dalam lapisan yang tembus pandang atau digeser saat
 * menggambar, jadi semua yang bergerak bersamanya memakai ini.
 */
fun Modifier.at(rect: () -> IntRect): Modifier = layout { measurable, constraints ->
    val place = rect()
    val placeable = measurable.measure(Constraints.fixed(place.width.coerceAtLeast(1), place.height.coerceAtLeast(1)))
    layout(constraints.maxWidth, constraints.maxHeight) { placeable.place(place.left, place.top) }
}

/** Halaman tonton beserta video kecilnya, di atas halaman yang lain. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun WatchLayer(vm: AppVm, play: PlayState, video: Video, opened: Opened?, lembar: Lembar, inPicture: Boolean) {
    val watch = vm.watch
    val full = watch.stage(play) == Stage.FULL
    val filled = watch.fullscreen || inPicture
    // Di gambar kecil sistem, Shorts sama saja dengan video biasa.
    val deck = if (inPicture) null else watch.deck(play)
    val density = LocalDensity.current
    val top = WindowInsets.statusBarsIgnoringVisibility.getTop(density)
    val bottom = WindowInsets.navigationBarsIgnoringVisibility.getBottom(density)

    val bacaan = remember(video.id) { Bacaan() }
    val kendali = remember(video.id) { Kendali() }
    val cubitan = remember { Cubitan(vm.settings.fill) }
    LaunchedEffect(full) {
        lembar.settle(full)
        // Lemparan yang terpotong karena videonya dibesarkan diselesaikan tanpa terlihat.
        if (full) lembar.spot.snapTo(vm.settings.mini.let { Offset(it.x, it.y) })
    }
    // Terbukanya lembar di bawah Shorts, dari nol sampai satu.
    val slide = remember { Animatable(0f) }
    LaunchedEffect(watch.sheet != null) { slide.animateTo(if (watch.sheet != null) 1f else 0f, spring(Spring.DampingRatioNoBouncy, 420f)) }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= DUA_KOLOM && deck == null
        val side = with(density) { if (wide) (maxWidth * 0.34f).coerceIn(330.dp, 470.dp).roundToPx() else 0 }
        val shape = with(density) {
            val mini = miniSize(maxWidth, maxHeight).let { IntSize(it.width.roundToPx(), it.height.roundToPx()) }
            Bentuk(constraints.maxWidth, constraints.maxHeight, top, bottom + MENU.roundToPx(), mini, JARAK_KECIL.roundToPx(), side, filled, bottom.takeIf { deck != null })
        }
        if (!filled) {
            SideEffect {
                lembar.height = shape.card(Offset.Zero).height
                lembar.strip = shape.strip
            }
        }
        // Video yang belum terbuka memakai bentuk biasa dulu, lalu menyesuaikan perlahan.
        val aspect = if (watch.pending != null) (if (video.short) PlayState.TALL else PlayState.WIDE) else play.aspect
        val smooth = animateFloatAsState(aspect.coerceIn(0.4f, 3f), tween(Gerak.HALAMAN), label = "bentuk video")
        // Shorts berikutnya digambar di letaknya sendiri, jadi bentuknya langsung berganti.
        val exact = rememberUpdatedState(aspect.coerceIn(0.4f, 3f))
        val shaped = if (deck == null) smooth else exact
        val now by rememberUpdatedState(shape)
        val captions = maxWidth * 0.86f
        val box = { now.box(if (now.filled) 1f else lembar.open.value, shaped.value, lembar.spot.value) }
        val corner = with(density) { LENGKUNG.toPx() }
        // Pojok atas gambarnya membulat selama masih kecil, sama dengan keterangannya di bawah.
        val rounded = { inside: IntRect? ->
            if (now.filled || (inside != null && inside != box())) 0f else corner * (1 - lembar.open.value)
        }

        val pages = if (deck != null && deck.videos.isNotEmpty() && full && lembar.covers) rememberPages(vm, deck) else null
        val area = { now.above(box(), slide.value) }
        val inside = if (deck == null) {
            { cubitan.picture(box(), shaped.value, fullscreen = now.filled && !inPicture) }
        } else {
            {
                // Videonya ikut bergeser bersama halamannya.
                val away = if (pages == null) 0f else deck.index - pages.currentPage - pages.currentPageOffsetFraction
                Bentuk.upright(area(), shaped.value, now.top).translate(0, (away * box().height).roundToInt())
            }
        }

        if (!filled) {
            val back = if (deck == null) Warna.Latar else Color.Black
            Box(Modifier.fillMaxSize().drawBehind { if (lembar.open.value > 0f) drawRect(back, alpha = (lembar.open.value * 1.6f).coerceAtMost(1f)) })
            if (full) Box(Modifier.fillMaxSize().penahan())
            if (!lembar.small && deck == null) WatchPage(vm, play, video, opened, shape, lembar, shaped, bacaan)
            MiniCard(vm, play, video, full, lembar, Modifier.at { now.card(lembar.spot.value) }.geser(vm, lembar, shape))
        }

        val noted = Modifier.onGloballyPositioned { watch.bounds = it.boundsInWindow() }
        Box(Modifier.at(box).bulat { rounded(null) }.background(Color.Black).then(if (deck == null) noted else Modifier))
        VideoSurface(vm, play, video, Modifier.at(inside).bulat { rounded(inside()) }.then(if (deck == null) Modifier else noted))
        // Sampulnya menutupi sisa gambar video sebelumnya sampai gambar yang baru tampil. Di halaman
        // Shorts yang sudah terbuka, tiap Shorts punya gambar diamnya sendiri.
        val upright = remember(lembar) { Tegak { (now.top - now.box(lembar.open.value, PlayState.TALL, lembar.spot.value).top).coerceAtLeast(0) } }
        AnimatedVisibility(
            visible = pages == null && (watch.pending != null || !play.drawn),
            modifier = Modifier.at(box).bulat { rounded(null) },
            enter = EnterTransition.None,
            exit = fadeOut(tween(Gerak.HILANG)),
        ) {
            Box(Modifier.fillMaxSize().background(Color.Black)) {
                when {
                    deck != null -> Picture(watch.still(video.id), Modifier.fillMaxSize(), upright, upright)
                    video.short -> Picture(Images.upright(video.id), Modifier.fillMaxSize(), ContentScale.Fit)
                    else -> Picture(Images.video(video.id, SAMPUL), Modifier.fillMaxSize())
                }
            }
        }

        if (deck == null) {
            if (full && !inPicture) Shade(vm, video, kendali, Modifier.at(box))
            if (opened != null && play.drawn && (inPicture || lembar.covers || filled)) {
                Captions(vm, video, opened, kendali.takeIf { !inPicture }, captions, Modifier.at(box))
            }
        }

        if (inPicture) return@BoxWithConstraints
        if (!filled && !lembar.covers) {
            Box(
                Modifier.at { now.card(lembar.spot.value) }.graphicsLayer { alpha = if (full && lembar.fresh) 0f else lembar.cardAlpha }
                    .border(1.dp, Color.White.copy(alpha = 0.1f), RoundedCornerShape(LENGKUNG)),
            )
        }
        if (full && deck != null) {
            if (pages != null) ShortsLayer(vm, play, deck, pages, kendali, bacaan, shape, slide, area) else if (deck.videos.isEmpty()) ShortsWaiting(vm, shape)
        } else if (full) {
            val touched = Modifier.at(box).cubit(vm, cubitan, kendali) { Bentuk.room(box(), shaped.value) }.seret(vm, lembar, shape)
            Controls(vm, play, video, opened, kendali, touched)
        } else {
            // Permukaan video menangkap sentuhan, jadi gambarnya punya lapisan sendiri di atasnya. Pembaca
            // layar memakai keterangannya, yang fungsinya sama.
            Box(
                Modifier.at(box).geser(vm, lembar, shape).clearAndSetSemantics {}
                    .clickable(interactionSource = null, indication = null) { watch.expand() },
                contentAlignment = Alignment.TopCenter,
            ) {
                // Garis pegangan, tanda videonya bisa digeser.
                Box(
                    Modifier.graphicsLayer { alpha = lembar.cardAlpha }.padding(top = 7.dp)
                        .background(Color.Black.copy(alpha = 0.35f), CircleShape).padding(1.dp)
                        .size(32.dp, 3.dp).background(Color.White.copy(alpha = 0.8f), CircleShape),
                )
            }
        }
    }
}

/** Lebar sampul yang diminta: berkas yang sama dengan kartu besar, supaya biasanya sudah tersimpan. */
private const val SAMPUL = 720

/** Keterangan video kecil memudar begitu halamannya mulai terbuka. */
private val Lembar.cardAlpha: Float get() = (1f - open.value * 4f).coerceIn(0f, 1f)

/** Membulatkan pojok atasnya sebesar [radius] piksel, yang dibaca saat menggambar. */
private fun Modifier.bulat(radius: () -> Float): Modifier = graphicsLayer {
    val round = radius()
    clip = round > 0.5f
    if (clip) shape = RoundedCornerShape(round, round, 0f, 0f)
}

/** Menahan sentuhan supaya tidak sampai ke halaman di belakangnya. */
private fun Modifier.penahan(): Modifier = pointerInput(Unit) {
    awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } }
}

/**
 * Menyeret videonya ke bawah mengecilkan halaman tonton. Di layar penuh, seretan ke bawah keluar
 * dari layar penuh, dan seretan ke atas dari halaman biasa masuk ke sana.
 */
@Composable
private fun Modifier.seret(vm: AppVm, lembar: Lembar, shape: Bentuk): Modifier {
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    var dragged by remember { mutableFloatStateOf(0f) }
    // Videonya mengikuti jari kalau tempat kecilnya di bawah. Yang di atas tetap butuh geseran yang cukup jauh.
    val range = { (shape.card(lembar.spot.value).top - shape.top).toFloat().coerceAtLeast(shape.height * 0.4f) }
    val far = with(LocalDensity.current) { 56.dp.toPx() }
    return draggable(
        orientation = Orientation.Vertical,
        state = rememberDraggableState { delta ->
            dragged += delta
            if (!shape.filled) scope.launch { lembar.open.snapTo((lembar.open.value - delta / range()).coerceIn(0f, 1f)) }
        },
        onDragStarted = { dragged = 0f },
        onDragStopped = { velocity ->
            when {
                shape.filled -> if (dragged > far) vm.watch.showFullscreen(false)
                dragged < -far && lembar.covers -> {
                    haptic.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                    vm.watch.showFullscreen(true)
                }
                velocity > FLING || (velocity > -FLING && lembar.open.value < 0.72f) -> {
                    vm.watch.shrink()
                    lembar.settle(false)
                }
                else -> lembar.settle(true)
            }
        },
    )
}

/** Kecepatan sapuan yang dihitung sebagai lemparan, dalam piksel per detik. */
private const val FLING = 900f

/**
 * Menggeser video kecil dari mana saja. Letaknya mengikuti jari, diteruskan sedikit searah
 * lemparannya, lalu diingat untuk video berikutnya.
 */
@Composable
private fun Modifier.geser(vm: AppVm, lembar: Lembar, shape: Bentuk): Modifier {
    val scope = rememberCoroutineScope()
    val near = with(LocalDensity.current) { MENEMPEL.toPx() }
    val now by rememberUpdatedState(shape)
    val layer = remember { arrayOfNulls<LayoutCoordinates>(1) }
    // Kartunya dekat dengan tepi layar. Tanpa pengecualian ini, geseran dari sana dibaca sebagai gerakan kembali.
    return systemGestureExclusion().onPlaced { layer[0] = it }.pointerInput(Unit) {
        // Lapisannya bergerak bersama jari, jadi letak jarinya dihitung di layar. Di lapisan ini
        // jarinya seperti diam, dan gerakan yang tidak mengubah letaknya tidak dikirim Compose.
        fun finger(change: PointerInputChange) = layer[0]?.localToRoot(change.position) ?: change.position
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            var past = Offset.Zero
            val first = awaitTouchSlopOrCancellation(down.id) { change, over ->
                change.consume()
                past = over
            } ?: return@awaitEachGesture
            val speed = VelocityTracker()
            val from = lembar.spot.value
            val start = finger(first) - past
            var moved = first.uptimeMillis
            fun follow(change: PointerInputChange) {
                val here = finger(change)
                moved = change.uptimeMillis
                speed.addPosition(moved, here)
                scope.launch { lembar.spot.snapTo(now.moved(from, here - start)) }
            }
            follow(first)
            val lifted = drag(first.id) { change ->
                follow(change)
                change.consume()
            }
            // Jari yang berhenti dulu sebelum diangkat menaruh kartunya di situ.
            val up = currentEvent.changes.firstOrNull { it.id == first.id }
            val thrown = lifted && up != null && up.uptimeMillis - moved < DIAM
            val velocity = if (thrown) speed.calculateVelocity().let { Offset(it.x, it.y) } else Offset.Zero
            scope.launch {
                val rest = now.rest(now.moved(lembar.spot.value, velocity * LEMPARAN), near)
                vm.store.update { it.copy(mini = MiniPlace(rest.x, rest.y)) }
                lembar.spot.animateTo(rest, spring(Spring.DampingRatioNoBouncy, 500f))
            }
        }
    }
}

/** Jari yang tidak bergerak selama ini dianggap berhenti, dalam milidetik. */
private const val DIAM = 40L

/** Ukuran lapisan videonya. Bentuk videonya tidak berpengaruh, karena lebar dan tingginya diskalakan sendiri-sendiri. */
private val LAPISAN = IntSize(1920, 1080)

/** Kartu video kecil. Gambarnya di bagian atas, lalu judul, kanal, tombol jeda, dan tombol tutup. */
@Composable
private fun MiniCard(vm: AppVm, play: PlayState, video: Video, full: Boolean, lembar: Lembar, modifier: Modifier) {
    val shown by remember(lembar) { derivedStateOf { lembar.open.value < 0.3f } }
    // Selama masih kecil kartunya tidak dilepas, karena seretan yang dimulai di sini belum selesai.
    if (full && (!shown || lembar.fresh)) return
    val round = RoundedCornerShape(LENGKUNG)
    Box(
        modifier.graphicsLayer { alpha = lembar.cardAlpha }
            .shadow(18.dp, round, ambientColor = Color.Black, spotColor = Color.Black)
            .background(Warna.Panel)
            .clickable(onClickLabel = "Besarkan") { vm.watch.expand() },
    ) {
        Column(Modifier.align(Alignment.BottomStart).height(KAKI)) {
            MiniProgress(vm)
            Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(start = 12.dp)) {
                    Text(video.title, style = gaya(13.sp, FontWeight.SemiBold), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(video.owner.name, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (play.loading || vm.watch.pending != null) {
                    Box(Modifier.size(44.dp), contentAlignment = Alignment.Center) { Spinner(20.dp) }
                } else {
                    val label = if (play.wanted) "Jeda" else "Putar"
                    IconTap(if (play.wanted) Ikon.Jeda else Ikon.Putar, label, Modifier.size(44.dp), Warna.Kuat, 24.dp) { vm.hub.togglePause() }
                }
                IconTap(Ikon.Tutup, "Tutup video", Modifier.size(44.dp), Warna.Redup, 22.dp) { vm.watch.close() }
            }
        }
    }
}

@Composable
private fun MiniProgress(vm: AppVm) {
    val time by vm.hub.time.collectAsStateWithLifecycle()
    val share = if (time.lengthMs > 0) (time.positionMs.toFloat() / time.lengthMs).coerceIn(0f, 1f) else 0f
    Box(Modifier.fillMaxWidth().height(3.dp).background(Color.White.copy(alpha = 0.16f))) {
        Box(Modifier.fillMaxWidth(share).fillMaxHeight().background(Warna.Aksen))
    }
}

/**
 * Permukaan tempat pemutar menggambar videonya. Lapisannya berukuran tetap dan diskalakan sistem ke
 * ukuran tampilannya. Lapisan yang ukurannya ikut berganti di tiap langkah gerakan kadang tertinggal
 * di ukuran lama, misalnya saat gambar kecilnya dibesarkan ke layar penuh.
 */
@Composable
private fun VideoSurface(vm: AppVm, play: PlayState, video: Video, modifier: Modifier) {
    val stand = LocalPengisiLayar.current
    if (stand != null) {
        Box(modifier) { stand(video.id) }
        return
    }
    AndroidView(
        factory = { context ->
            SurfaceView(context).apply {
                holder.setFixedSize(LAPISAN.width, LAPISAN.height)
                holder.addCallback(object : SurfaceHolder.Callback {
                    override fun surfaceCreated(holder: SurfaceHolder) {}

                    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}

                    override fun surfaceDestroyed(holder: SurfaceHolder) = vm.hub.surfaceLost()
                })
                contentDescription = "Video"
                vm.hub.attach(this)
            }
        },
        update = { it.keepScreenOn = play.wanted },
        onRelease = { vm.hub.detach(it) },
        modifier = modifier.semantics { contentDescription = "Video" },
    )
}
