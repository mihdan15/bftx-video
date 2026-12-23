package site.bftx.video.ui

import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PageSize
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import site.bftx.video.data.Item
import site.bftx.video.data.Shelf
import site.bftx.video.data.Topic
import site.bftx.video.data.Video
import site.bftx.video.data.videos

/** Isi halaman yang bisa ditarik ke bawah untuk dimuat ulang. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Refreshable(vm: AppVm, content: @Composable () -> Unit) {
    val state = rememberPullToRefreshState()
    PullToRefreshBox(
        isRefreshing = vm.refreshing,
        onRefresh = { vm.refresh() },
        state = state,
        indicator = {
            PullToRefreshDefaults.Indicator(
                state = state,
                isRefreshing = vm.refreshing,
                modifier = Modifier.align(Alignment.TopCenter),
                containerColor = Warna.PermukaanTinggi,
                color = Warna.AksenTeks,
            )
        },
    ) { content() }
}

/** Kartu video berjajar sebanyak kolom di layar ini. Yang kembar tampil sekali. */
fun LazyListScope.cards(vm: AppVm, videos: List<Video>, kolom: Kolom, key: String) {
    val columns = kolom.kartu
    val width = kolom.lebarKartu(columns)
    items(videos.distinctBy { it.id }.chunked(columns), key = { "$key-${it.first().id}" }, contentType = { "kartu" }) { row ->
        Row(Modifier.padding(horizontal = TEPI, vertical = 7.dp), horizontalArrangement = Arrangement.spacedBy(Kolom.JARAK)) {
            for (video in row) VideoCard(vm, video, width)
        }
    }
}

/** Satu rak dari YouTube, digambar menurut jenis isinya yang terbanyak. */
fun LazyListScope.shelf(vm: AppVm, shelf: Shelf, key: String, big: Boolean = false) {
    val (shorts, plain) = shelf.items.videos.partition { it.short }
    val playlists = shelf.items.mapNotNull { (it as? Item.OfPlaylist)?.playlist }
    val channels = shelf.items.mapNotNull { (it as? Item.OfChannel)?.channel }
    val most = maxOf(shorts.size, plain.size, playlists.size, channels.size)
    if (most == 0) return
    if (shelf.title.isNotEmpty()) item(key = "$key-judul", contentType = "judul") { SectionTitle(shelf.title) }
    item(key = "$key-isi", contentType = "rak") {
        when (most) {
            plain.size -> if (shelf.isTrending) RankedStrip(vm, plain) else VideoStrip(vm, plain, if (big) 300.dp else 236.dp)
            shorts.size -> ShortStrip(vm, shorts)
            playlists.size -> PlaylistStrip(vm, playlists)
            else -> ChannelStrip(vm, channels)
        }
    }
}

private fun LazyListScope.strip(title: String, key: String, onAll: (() -> Unit)? = null, content: @Composable () -> Unit) {
    item(key = "$key-judul", contentType = "judul") {
        SectionTitle(title, action = if (onAll != null) "Lihat semua" else null, onAction = onAll ?: {})
    }
    item(key = "$key-isi", contentType = "rak") { content() }
}

@Composable
fun HomeScreen(vm: AppVm) {
    val list = rememberLazyListState()
    val kolom = kolom()
    TopOnTap(vm, list)
    val personal = vm.akun.personal?.takeIf { it.hasHome }
    MoreAtEnd(list, personal?.home?.more) { vm.akun.more(Section.HOME) }
    // Akun tanpa rekomendasi memakai beranda umum, yang baru diminta setelah hal itu diketahui.
    LaunchedEffect(personal == null, vm.akun.state) { if (vm.akun.state != AccountState.Opening) vm.needGeneralHome() }
    Refreshable(vm) {
        LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = LocalUjung.current) {
            item(key = "bilah", contentType = "bilah") { RootBar(vm, "BFTX Video", logo = true) }
            vm.offered?.let { version -> item(key = "versi", contentType = "versi") { UpdateRow(vm, version) } }
            item(key = "topik", contentType = "topik") { TopicChips(vm) }
            if (vm.akun.state is AccountState.Expired || vm.akun.state is AccountState.Failed) {
                item(key = "akun", contentType = "akun") { AccountCard(vm, Modifier.padding(horizontal = TEPI, vertical = 10.dp)) }
            }
            when {
                vm.akun.state == AccountState.Opening -> waiting()
                personal != null -> ownHome(vm, personal, kolom)
                else -> generalHome(vm, kolom)
            }
        }
    }
}

/** Versi baru yang bisa diunduh di situs aplikasi. */
@Composable
private fun UpdateRow(vm: AppVm, version: String) {
    val context = LocalContext.current
    Row(
        Modifier
            .padding(horizontal = TEPI, vertical = 8.dp)
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(Warna.Aksen.copy(alpha = 0.18f))
            .clickable(role = Role.Button, onClickLabel = "Buka halaman unduhan") { vm.openOutside(context, SITUS) }
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(Ikon.Unduh, contentDescription = null, tint = Warna.AksenTeks, modifier = Modifier.size(22.dp))
        Text("Versi $version tersedia", style = Gaya.Utama, modifier = Modifier.weight(1f))
        Icon(Ikon.Buka, contentDescription = null, tint = Warna.Redup, modifier = Modifier.size(18.dp))
    }
}

@Composable
private fun TopicChips(vm: AppVm) {
    LazyRow(contentPadding = PaddingValues(horizontal = TEPI, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(Topic.entries) { topic -> Chip(topic.label, on = false) { vm.go(Screen.OfTopic(topic)) } }
    }
}

private fun LazyListScope.waiting() {
    item(key = "tunggu-besar", contentType = "tunggu") { Blank(Modifier.fillMaxWidth().padding(TEPI).aspectRatio(16f / 9f), 18.dp) }
    items(2, key = { "tunggu-$it" }, contentType = { "tunggu" }) {
        Row(Modifier.padding(start = TEPI, top = 26.dp), horizontalArrangement = Arrangement.spacedBy(Kolom.JARAK)) {
            repeat(2) {
                Column {
                    Blank(Modifier.size(236.dp, 133.dp))
                    Spacer(Modifier.height(11.dp))
                    Blank(Modifier.size(190.dp, 14.dp), 6.dp)
                    Spacer(Modifier.height(7.dp))
                    Blank(Modifier.size(120.dp, 12.dp), 6.dp)
                }
            }
        }
    }
}

/** Yang ditinggalkan di tengah jalan, untuk dilanjutkan. */
private fun LazyListScope.unfinished(vm: AppVm) {
    val left = vm.library.unfinished.take(LANJUTAN).map { it.video }
    if (left.isEmpty()) return
    strip("Lanjutkan menonton", "lanjut") {
        VideoStrip(vm, left, extra = { video -> Extra("Hapus dari riwayat") { vm.store.change { it.forget(video.id) } } })
    }
}

private const val LANJUTAN = 12

private fun LazyListScope.latest(vm: AppVm) {
    val latest = vm.lists.latest.filter { !it.short }.take(HomeParts.SHELF)
    if (latest.isEmpty()) return
    strip("Terbaru dari langganan", "terbaru", onAll = { vm.select(Tab.FOLLOWING) }) { VideoStrip(vm, latest) }
}

/** Beranda tanpa akun, dari rak-rak topik YouTube. */
private fun LazyListScope.generalHome(vm: AppVm, kolom: Kolom) {
    val home = vm.home
    val failed = vm.homeFailed
    if (home != null && home.hero.isNotEmpty()) item(key = "besar", contentType = "besar") { Hero(vm, home.hero, kolom) }
    unfinished(vm)
    latest(vm)
    if (home != null && home.suggested.size >= 3) strip("Mirip dengan yang baru ditonton", "mirip") { VideoStrip(vm, home.suggested) }
    if (failed != null) {
        item(key = "gagal") { Failure("Beranda tidak bisa dimuat.", failed) { vm.refresh() } }
        return
    }
    if (home == null) return waiting()
    fun all(topic: Topic) = { vm.go(Screen.OfTopic(topic)) }
    if (home.clips.isNotEmpty()) strip("Video klip terbaru", "klip", all(Topic.MUSIC)) { VideoStrip(vm, home.clips) }
    if (home.games.isNotEmpty()) strip("Game yang ramai ditonton", "game", all(Topic.GAMING)) { RankedStrip(vm, home.games) }
    if (home.news.isNotEmpty()) strip("Berita", "berita", all(Topic.NEWS)) { VideoStrip(vm, home.news, 300.dp) }
    if (home.shorts.size >= 4) strip("Shorts", "shorts") { ShortStrip(vm, home.shorts) }
    if (home.live.isNotEmpty()) strip("Sedang live", "live", all(Topic.LIVE)) { VideoStrip(vm, home.live) }
    if (home.sports.isNotEmpty()) strip("Olahraga", "olahraga", all(Topic.SPORTS)) { VideoStrip(vm, home.sports) }
    if (home.playlists.isNotEmpty()) strip("Playlist musik", "playlist") { PlaylistStrip(vm, home.playlists) }
}

/** Beranda dari rekomendasi akun, yang terus dilanjutkan selama digulung. */
private fun LazyListScope.ownHome(vm: AppVm, personal: Personal, kolom: Kolom) {
    val top = personal.top(HomeParts.HERO)
    if (top.isEmpty()) {
        unfinished(vm)
        latest(vm)
        return waiting()
    }
    item(key = "besar", contentType = "besar") { Hero(vm, top, kolom) }
    unfinished(vm)
    latest(vm)
    val rest = personal.home.videos.filter { video -> top.none { it.id == video.id } }
    val first = kolom.kartu * if (kolom.kartu == 1) 4 else 2
    item(key = "saran-judul", contentType = "judul") { SectionTitle("Rekomendasi") }
    cards(vm, rest.take(first), kolom, "saran")
    if (personal.home.shorts.size >= 4) strip("Shorts", "shorts") { ShortStrip(vm, personal.home.shorts) }
    if (rest.size > first) {
        item(key = "lain-judul", contentType = "judul") { SectionTitle("Rekomendasi lainnya") }
        cards(vm, rest.drop(first), kolom, "lain")
    }
    if (personal.home.more != null) item(key = "lanjutan") { Busy() }
}

/** Video besar di atas beranda, berganti sendiri setiap beberapa detik. */
@Composable
private fun Hero(vm: AppVm, videos: List<Video>, kolom: Kolom) {
    val wide = kolom.lebar >= 600.dp
    val width = if (wide) 540.dp else kolom.lebar
    // Halamannya dibuat berulang supaya setelah yang terakhir tidak berbalik jauh ke awal.
    val pager = rememberPagerState(initialPage = videos.size * PUTARAN / 2) { videos.size * PUTARAN }
    val play by vm.hub.state.collectAsStateWithLifecycle()
    val covered = vm.watch.stage(play) == Stage.FULL
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(pager.settledPage, covered, owner) {
        if (covered || videos.size < 2) return@LaunchedEffect
        owner.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            delay(BERGANTI_MS)
            pager.animateScrollToPage(pager.currentPage + 1, animationSpec = tween(Gerak.BESAR))
        }
    }
    Column(Modifier.padding(top = 6.dp)) {
        HorizontalPager(
            state = pager,
            pageSize = if (wide) PageSize.Fixed(width) else PageSize.Fill,
            contentPadding = if (wide) PaddingValues(horizontal = TEPI) else PaddingValues(0.dp),
            // Sama lebar dengan tepinya, supaya gambar sebelumnya tidak mengintip di kiri.
            pageSpacing = if (wide) TEPI else 0.dp,
            key = null,
        ) { page ->
            val video = videos[page % videos.size]
            Box(
                Modifier
                    .width(width)
                    .aspectRatio(if (wide) 16f / 9f else 16f / 10.6f)
                    .clip(RoundedCornerShape(if (wide) 18.dp else 0.dp))
                    .background(Warna.Permukaan)
                    .clickable { vm.open(video) }
                    .semantics { contentDescription = "${video.title}, ${video.owner.name}" },
            ) {
                Picture(Images.video(video.id, pixels(width)), Modifier.fillMaxSize())
                // Tepi bawahnya memudar ke warna halaman, supaya judul di atasnya terbaca.
                val fade = if (wide) Warna.Bayang.copy(alpha = 0.9f) else Warna.Latar
                Box(Modifier.fillMaxSize().background(Brush.verticalGradient(0.38f to Color.Transparent, 0.8f to fade.copy(alpha = 0.86f), 1f to fade)))
                Column(Modifier.align(Alignment.BottomStart).padding(horizontal = TEPI, vertical = 12.dp).clearAndSetSemantics {}) {
                    Text(video.title, style = gaya(21.sp, FontWeight.Bold, Color.White, 27.sp), maxLines = 2, overflow = TextOverflow.Ellipsis)
                    val detail = listOfNotNull(video.owner.name.ifEmpty { null }, video.facts.ifEmpty { null }).joinToString(" \u00B7 ")
                    Text(
                        detail,
                        style = gaya(13.sp, color = Color.White.copy(alpha = 0.78f)),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(top = 5.dp),
                    )
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), horizontalArrangement = Arrangement.Center) {
            for (index in videos.indices) {
                val on = pager.currentPage % videos.size == index
                Box(
                    Modifier
                        .padding(horizontal = 3.dp)
                        .size(if (on) 18.dp else 6.dp, 6.dp)
                        .clip(CircleShape)
                        .background(if (on) Warna.Aksen else Warna.PermukaanTinggi),
                )
            }
        }
    }
}

private const val PUTARAN = 400
private const val BERGANTI_MS = 9_000L

@Composable
fun TopicScreen(vm: AppVm, topic: Topic) {
    val list = rememberLazyListState()
    Refreshable(vm) {
        LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = LocalUjung.current) {
            item(key = "bilah") { TopBar(vm, topic.label) }
            when (val load = vm.topic(topic)) {
                Load.Loading -> waiting()
                is Load.Failed -> item(key = "gagal") { Failure("Topik ini tidak bisa dimuat.", load) { vm.refresh() } }
                is Load.Ready -> {
                    if (load.value.isEmpty()) item(key = "kosong") { Note("YouTube tidak mengirim isi topik ini.", action = "Coba lagi") { vm.refresh() } }
                    // Setiap rak keempat bergambar lebih besar, supaya halamannya tidak seragam.
                    load.value.forEachIndexed { index, shelf -> shelf(vm, shelf, "rak-$index", big = topic != Topic.LIVE && index % 4 == 0) }
                }
            }
        }
    }
}
