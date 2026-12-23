package site.bftx.video.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsIgnoringVisibility
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsIgnoringVisibility
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.SaveableStateHolder
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import site.bftx.video.play.Openings

/**
 * Seluruh aplikasi: halaman utama dengan menu bawah, dan halaman tonton di atasnya. [onLeave]
 * dijalankan saat tombol kembali akan keluar dari aplikasi. Null berarti cara biasa.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AppRoot(vm: AppVm, inPicture: Boolean = false, onLeave: (() -> Unit)? = null) {
    val play by vm.hub.state.collectAsStateWithLifecycle()
    val watch = vm.watch
    val video = watch.shown(play)
    val stage = watch.stage(play)
    val known by Openings.known.collectAsStateWithLifecycle()
    val opened = video?.let { known[it.id] }
    val lembar = remember { Lembar(vm.settings.mini) }
    LaunchedEffect(stage == Stage.HIDDEN) { if (stage == Stage.HIDDEN) lembar.reset() }

    val filled = stage == Stage.FULL && watch.fullscreen
    val shorts = stage == Stage.FULL && watch.deck(play) != null
    ScreenTurning(vm, play, stage, shorts, inPicture)
    SystemBars(hidden = filled && !inPicture)

    // Papan ketik ditutup begitu halaman tonton atau Pengaturan menutupi kolom carinya.
    val focus = LocalFocusManager.current
    LaunchedEffect(stage == Stage.FULL, vm.inSettings) { if (stage == Stage.FULL || vm.inSettings) focus.clearFocus() }
    // Video yang dibuka dari luar aplikasi tampil di atas halaman, jadi Pengaturannya ditutup.
    LaunchedEffect(stage == Stage.FULL) { if (stage == Stage.FULL) vm.closeSettings() }

    // Hitungan video barunya habis setelah daftarnya dilihat.
    if (vm.screen == Screen.Root(Tab.FOLLOWING) && stage != Stage.FULL && !inPicture && !vm.signingIn && !vm.inSettings) {
        LifecycleResumeEffect(vm.news.unseen, vm.uploads) {
            vm.sawUploads()
            onPauseOrDispose {}
        }
    }

    // Letak gulungan tiap halaman diingat sampai halamannya keluar dari tumpukan.
    val kept = rememberSaveableStateHolder()
    BackHandler(enabled = vm.signingIn || stage == Stage.FULL || vm.canGoBack || onLeave != null) {
        when {
            vm.signingIn -> vm.cancelSignIn()
            stage == Stage.FULL && watch.panel != null -> watch.panel = watch.panel?.back
            stage == Stage.FULL && watch.sheet != null -> watch.sheet = null
            stage == Stage.FULL && watch.fullscreen -> watch.showFullscreen(false)
            shorts -> watch.close()
            stage == Stage.FULL -> watch.shrink()
            vm.canGoBack -> vm.back()
            else -> onLeave?.invoke()
        }
    }

    Box(Modifier.fillMaxSize().background(Warna.Latar)) {
        val sides = if (filled || inPicture) Modifier else Modifier.windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))
        val covered = vm.signingIn || vm.inSettings
        if (!inPicture) {
            val hidden = stage == Stage.FULL || covered
            val card = with(LocalDensity.current) { lembar.height.toDp() }
            Main(
                vm,
                kept,
                // Baris terakhir daftarnya bisa digulung sampai di atas video kecilnya.
                end = if (stage == Stage.HIDDEN) 24.dp else card + JARAK_KECIL + 24.dp,
                // Halaman yang tertutup seluruhnya tidak perlu digambar, dan tidak dibacakan pembaca layar.
                sides.drawWithContent { if (stage != Stage.FULL || !lembar.covers) drawContent() }.then(if (hidden) Modifier.clearAndSetSemantics {} else Modifier),
            )
        }
        // Halaman di belakang Shorts yang ditutup muncul perlahan.
        AnimatedVisibility(shorts && lembar.covers && !inPicture, enter = EnterTransition.None, exit = fadeOut(tween(Gerak.HALAMAN))) {
            Box(Modifier.fillMaxSize().background(Color.Black))
        }
        if (video != null) {
            Box(Modifier.fillMaxSize().then(sides).then(if (covered) Modifier.clearAndSetSemantics {} else Modifier)) {
                WatchLayer(vm, play, video, opened, lembar, inPicture)
            }
        }
        if (inPicture) return@Box
        if (stage == Stage.FULL) PlayerSheet(vm, play, opened)
        SettingsLayer(vm)
        AnimatedVisibility(vm.signingIn, enter = fadeIn(tween(Gerak.HALAMAN)), exit = fadeOut(tween(Gerak.HILANG))) {
            LoginScreen(onCookies = vm::signedIn, onClose = vm::cancelSignIn)
        }
        val above = when {
            vm.inSettings -> 20.dp
            // Di atas kanal dan judul Shorts-nya.
            shorts -> 132.dp + with(LocalDensity.current) { lembar.strip.toDp() }
            stage == Stage.FULL -> if (filled) 64.dp else 14.dp
            stage == Stage.MINI && lembar.low -> MENU + JARAK_KECIL + with(LocalDensity.current) { lembar.height.toDp() } + 12.dp
            else -> MENU + 12.dp
        }
        Notice(vm.notice, Modifier.align(Alignment.BottomCenter).padding(bottom = above))
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Main(vm: AppVm, kept: SaveableStateHolder, end: Dp, modifier: Modifier) {
    val places = vm.places
    val seen = remember { HashSet<Place>() }
    LaunchedEffect(places) {
        seen.filter { it !in places }.forEach { kept.removeState(it.toString()) }
        seen.clear()
        seen.addAll(places)
    }
    val status = WindowInsets.statusBarsIgnoringVisibility.asPaddingValues().calculateTopPadding()
    val navigation = WindowInsets.navigationBarsIgnoringVisibility.asPaddingValues().calculateBottomPadding()
    Column(modifier.fillMaxSize().padding(top = status)) {
        // Papan ketik menutupi menu bawahnya, jadi yang ditambahkan hanya selisih tingginya.
        Box(Modifier.weight(1f).fillMaxWidth().consumeWindowInsets(PaddingValues(bottom = MENU + navigation)).imePadding()) {
            CompositionLocalProvider(LocalUjung provides PaddingValues(bottom = end)) {
                AnimatedContent(
                    targetState = vm.place,
                    transitionSpec = {
                        (fadeIn(tween(Gerak.HALAMAN)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 40 }) togetherWith fadeOut(tween(Gerak.HILANG))
                    },
                    label = "halaman",
                ) { place ->
                    kept.SaveableStateProvider(place.toString()) { Page(vm, place.screen) }
                }
            }
        }
        BottomBar(vm, navigation)
    }
}

@Composable
private fun Page(vm: AppVm, screen: Screen) {
    when (screen) {
        is Screen.Root -> when (screen.tab) {
            Tab.HOME -> HomeScreen(vm)
            Tab.SEARCH -> SearchScreen(vm)
            Tab.FOLLOWING -> FollowingScreen(vm)
            Tab.LIBRARY -> LibraryScreen(vm)
        }
        is Screen.OfTopic -> TopicScreen(vm, screen.topic)
        is Screen.OfChannel -> ChannelScreen(vm, screen)
        is Screen.OfPlaylist -> PlaylistScreen(vm, screen)
        is Screen.OfList -> KeptScreen(vm, screen.list)
    }
}

private val Tab.icon: ImageVector
    get() = when (this) {
        Tab.HOME -> Ikon.Beranda
        Tab.SEARCH -> Ikon.Cari
        Tab.FOLLOWING -> Ikon.Langganan
        Tab.LIBRARY -> Ikon.Koleksi
    }

@Composable
private fun BottomBar(vm: AppVm, navigation: Dp) {
    Box(Modifier.fillMaxWidth().background(Warna.Panel).padding(bottom = navigation), contentAlignment = Alignment.Center) {
        Row(Modifier.widthIn(max = 620.dp).fillMaxWidth().height(MENU)) {
            for (tab in Tab.entries) {
                val on = tab == vm.tab
                val ink by animateColorAsState(if (on) Warna.AksenTeks else Warna.Redup, tween(Gerak.WARNA), label = "warna tab")
                val news = if (tab == Tab.FOLLOWING) vm.news.unseen.size else 0
                Button(tab.icon, tab.label, ink, Modifier.selectable(selected = on, role = Role.Tab) { vm.select(tab) }, news)
                // Shorts langsung menonton, jadi tidak punya halaman sendiri di menu ini.
                if (tab == Tab.HOME) Button(Ikon.Shorts, "Shorts", Warna.Redup, Modifier.clickable(role = Role.Button) { vm.watch.browse() })
            }
        }
    }
}

/** Satu tombol di menu bawah. [news] jumlah video baru di baliknya. */
@Composable
private fun RowScope.Button(icon: ImageVector, label: String, ink: Color, modifier: Modifier, news: Int = 0) {
    Column(
        Modifier.weight(1f).fillMaxHeight().then(modifier),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Box {
            Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(24.dp))
            if (news > 0) Count(news, Modifier.align(Alignment.TopEnd).offset(x = 11.dp, y = (-5).dp))
        }
        Spacer(Modifier.height(3.dp))
        Text(label, style = gaya(11.5.sp, FontWeight.SemiBold, ink), maxLines = 1)
    }
}

/** Jumlah video baru, di sudut ikonnya. */
@Composable
private fun Count(news: Int, modifier: Modifier) {
    val shape = RoundedCornerShape(50)
    Text(
        if (news > 9) "9+" else "$news",
        style = gaya(10.sp, FontWeight.Bold, Color.White, 14.sp),
        textAlign = TextAlign.Center,
        modifier = modifier
            .border(2.dp, Warna.Panel, shape)
            .padding(2.dp)
            .clip(shape)
            .background(Warna.Aksen)
            .defaultMinSize(minWidth = 15.dp)
            .padding(horizontal = 4.dp)
            .clearAndSetSemantics { contentDescription = "$news video baru" },
    )
}

/** Keterangan singkat di atas menu bawah. Tulisan terakhirnya diingat supaya bisa memudar keluar. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Notice(text: String?, modifier: Modifier) {
    var last by remember { mutableStateOf("") }
    SideEffect { if (text != null) last = text }
    val navigation = WindowInsets.navigationBarsIgnoringVisibility.asPaddingValues().calculateBottomPadding()
    AnimatedVisibility(
        visible = text != null,
        modifier = modifier.padding(bottom = navigation),
        enter = fadeIn(tween(Gerak.WARNA)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 2 },
        exit = fadeOut(tween(Gerak.HILANG)) + slideOutVertically(tween(Gerak.HILANG)) { it / 2 },
    ) {
        val shape = RoundedCornerShape(50)
        Text(
            text ?: last,
            style = gaya(13.5.sp, FontWeight.SemiBold),
            modifier = Modifier
                .padding(horizontal = 24.dp)
                .clip(shape)
                .background(Warna.PermukaanTinggi)
                .border(1.dp, Warna.Garis, shape)
                .padding(horizontal = 18.dp, vertical = 10.dp)
                .semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
}
