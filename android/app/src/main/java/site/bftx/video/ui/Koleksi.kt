package site.bftx.video.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import site.bftx.video.data.Item
import site.bftx.video.data.Mark
import site.bftx.video.data.Playlist
import site.bftx.video.data.Video
import site.bftx.video.data.Watched

/** Isi satu deretan di Koleksi. Yang lain ada di halamannya sendiri. */
private const val DERETAN = 12

@Composable
fun LibraryScreen(vm: AppVm) {
    val list = rememberLazyListState()
    TopOnTap(vm, list)
    val personal = vm.akun.personal
    val lists = vm.lists
    val history = vm.library.history
    Refreshable(vm) {
        LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = LocalUjung.current) {
            item(key = "bilah") { RootBar(vm, "Koleksi") }
            val empty = history.isEmpty() && lists.later.isEmpty() && lists.liked.isEmpty() && lists.playlists.isEmpty()
            if (empty && personal == null) {
                item(key = "kosong") {
                    Note(
                        "Video yang ditonton, disimpan untuk nanti, atau disukai muncul di halaman ini. Begitu juga playlist yang disimpan.",
                        title = "Koleksi masih kosong",
                        icon = Ikon.Koleksi,
                    )
                }
                item(key = "akun") { AccountCard(vm, Modifier.padding(horizontal = TEPI), "Koleksi dari akun YouTube tampil setelah masuk.") }
                return@LazyColumn
            }
            videos(vm, if (personal == null) "Riwayat" else Kept.HISTORY.title, "riwayat", history.map { it.video }, forgetting(vm)) {
                vm.go(Screen.OfList(Kept.HISTORY))
            }
            if (personal == null) {
                videos(vm, Kept.LATER.title, "nanti", lists.later) { vm.go(Screen.OfList(Kept.LATER)) }
                videos(vm, Kept.LIKED.title, "suka", lists.liked) { vm.go(Screen.OfList(Kept.LIKED)) }
            } else {
                section(vm, personal, Section.HISTORY, Kept.YOUTUBE_HISTORY.title, personal.history.videos) { vm.go(Screen.OfList(Kept.YOUTUBE_HISTORY)) }
                section(vm, personal, Section.LATER, Kept.LATER.title, lists.later) { vm.go(Screen.OfPlaylist(Playlist.LATER, Kept.LATER.title)) }
                section(vm, personal, Section.LIKED, Kept.LIKED.title, lists.liked) { vm.go(Screen.OfPlaylist(Playlist.LIKED, Kept.LIKED.title)) }
            }
            if (lists.playlists.isNotEmpty()) {
                item(key = "playlist-judul") {
                    val more = lists.playlists.size > 2
                    SectionTitle(if (personal == null) "Playlist tersimpan" else "Playlist", action = if (more) "Lihat semua" else null) {
                        vm.go(Screen.OfList(Kept.PLAYLISTS))
                    }
                }
                item(key = "playlist") { PlaylistStrip(vm, lists.playlists.take(DERETAN)) }
            } else if (personal != null) {
                trouble(vm, personal, Section.PLAYLISTS, "Playlist")
            }
        }
    }
}

private fun forgetting(vm: AppVm): (Video) -> Extra = { video -> Extra("Hapus dari riwayat") { vm.store.change { it.forget(video.id) } } }

/** Deretan video dengan judulnya. Tidak tampil kalau kosong. */
private fun LazyListScope.videos(vm: AppVm, title: String, key: String, videos: List<Video>, extra: ((Video) -> Extra)? = null, onAll: () -> Unit) {
    if (videos.isEmpty()) return
    item(key = "$key-judul") { SectionTitle(title, action = "Lihat semua", onAction = onAll) }
    item(key = key) { VideoStrip(vm, videos.take(DERETAN), 200.dp, extra) }
}

/** Deretan dari akun. Selama belum datang tampil penggantinya, dan kalau gagal tampil keterangannya. */
private fun LazyListScope.section(vm: AppVm, personal: Personal, section: Section, title: String, videos: List<Video>, onAll: () -> Unit) {
    if (videos.isNotEmpty()) return videos(vm, title, section.name, videos, onAll = onAll)
    trouble(vm, personal, section, title)
}

private fun LazyListScope.trouble(vm: AppVm, personal: Personal, section: Section, title: String) {
    val waiting = personal.isWaiting(section)
    if (!waiting && personal.failure(section) == null) return
    item(key = "${section.name}-judul") { SectionTitle(title) }
    item(key = section.name) {
        Row(Modifier.padding(start = TEPI, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            if (waiting) {
                Spinner(20.dp)
            } else {
                Text("Bagian ini tidak bisa dimuat.", style = Gaya.Biasa, modifier = Modifier.weight(1f))
                TextButton("Coba lagi") { vm.refresh() }
            }
        }
    }
}

/** Satu daftar dari Koleksi di halamannya sendiri. */
@Composable
fun KeptScreen(vm: AppVm, kept: Kept) {
    val list = rememberLazyListState()
    val kolom = kolom()
    val playing by rememberPlaying(vm)
    val lists = vm.lists
    val personal = vm.akun.personal
    var asking by remember { mutableStateOf(false) }
    if (kept == Kept.YOUTUBE_HISTORY) MoreAtEnd(list, personal?.history?.more) { vm.akun.more(Section.HISTORY) }
    LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = LocalUjung.current) {
        item(key = "bilah") {
            val title = when {
                kept == Kept.HISTORY && personal == null -> "Riwayat"
                kept == Kept.PLAYLISTS && personal == null -> "Playlist tersimpan"
                else -> kept.title
            }
            TopBar(vm, title) {
                if (kept == Kept.HISTORY && vm.library.history.isNotEmpty()) TextButton("Hapus semua") { asking = true }
            }
        }
        when (kept) {
            Kept.HISTORY -> history(vm, vm.library.history, kolom)
            Kept.YOUTUBE_HISTORY -> {
                rows(vm, personal?.history?.videos.orEmpty().map(Item::OfVideo), kolom, "riwayat")
                if (personal?.history?.more != null) item(key = "lanjutan") { Busy() }
            }
            Kept.LATER -> saved(vm, lists.later, kept.title, kolom, playing) { video -> Extra("Hapus dari Tonton nanti") { vm.toggle(Mark.Later(video)) } }
            Kept.LIKED -> saved(vm, lists.liked, kept.title, kolom, playing) { video -> Extra("Batal suka") { vm.toggle(Mark.Liked(video)) } }
            Kept.PLAYLISTS -> rows(vm, lists.playlists.map(Item::OfPlaylist), kolom, "playlist")
            Kept.CHANNELS -> rows(vm, lists.channels.map(Item::OfChannel), kolom, "kanal")
        }
        val empty = when (kept) {
            Kept.HISTORY -> vm.library.history.isEmpty()
            Kept.YOUTUBE_HISTORY -> personal?.history?.videos.isNullOrEmpty()
            Kept.LATER -> lists.later.isEmpty()
            Kept.LIKED -> lists.liked.isEmpty()
            Kept.PLAYLISTS -> lists.playlists.isEmpty()
            Kept.CHANNELS -> lists.channels.isEmpty()
        }
        if (empty) item(key = "kosong") { Note("Belum ada isinya.") }
    }
    if (asking) ClearHistory(vm) { asking = false }
}

private fun LazyListScope.saved(vm: AppVm, videos: List<Video>, title: String, kolom: Kolom, playing: String?, extra: (Video) -> Extra) {
    if (videos.isEmpty()) return
    item(key = "tombol") { PlayButtons(vm, videos, title, Modifier.fillMaxWidth().padding(horizontal = TEPI).padding(bottom = 10.dp)) }
    numbered(vm, videos, kolom, playing, extra) { vm.play(videos, it, title) }
}

/** Riwayat dikelompokkan menurut harinya. */
private fun LazyListScope.history(vm: AppVm, history: List<Watched>, kolom: Kolom) {
    val today = LocalDate.now()
    val zone = ZoneId.systemDefault()
    val forget = forgetting(vm)
    for ((day, watched) in history.groupBy { dayOf(Instant.ofEpochSecond(it.at).atZone(zone).toLocalDate(), today) }) {
        item(key = "hari-$day") { SectionTitle(day) }
        items(watched.chunked(kolom.baris).size, key = { "riwayat-$day-${watched[it * kolom.baris].video.id}" }, contentType = { "baris" }) { at ->
            Row(Modifier.fillMaxWidth()) {
                for (place in 0 until kolom.baris) {
                    val video = watched.getOrNull(at * kolom.baris + place)?.video
                    if (video == null) {
                        Spacer(Modifier.weight(1f))
                    } else {
                        VideoRow(vm, video, Modifier.weight(1f), extra = forget(video))
                    }
                }
            }
        }
    }
}

/** Nama kelompok untuk hari [day] kalau sekarang [today]. */
fun dayOf(day: LocalDate, today: LocalDate): String = when {
    !day.isBefore(today) -> "Hari ini"
    day == today.minusDays(1) -> "Kemarin"
    day.isAfter(today.minusDays(7)) -> "7 hari terakhir"
    day.isAfter(today.minusDays(30)) -> "30 hari terakhir"
    else -> "Sebelumnya"
}

/** Pertanyaan sebelum riwayat tontonannya dihapus. */
@Composable
fun ClearHistory(vm: AppVm, onDone: () -> Unit) {
    Confirm(
        title = "Hapus riwayat tontonan?",
        text = "${vm.library.history.size} video dihapus dari riwayat di HP ini. Yang belum selesai ditonton tidak bisa dilanjutkan lagi dari tempat terakhirnya.",
        yes = "Hapus",
        onNo = onDone,
    ) {
        onDone()
        vm.store.clearHistory()
        vm.say("Riwayat dihapus")
    }
}
