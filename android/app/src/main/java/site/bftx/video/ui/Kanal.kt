package site.bftx.video.ui

import androidx.compose.animation.AnimatedVisibility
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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.video.data.ChannelPage
import site.bftx.video.data.From
import site.bftx.video.data.Item
import site.bftx.video.data.Mark
import site.bftx.video.data.Onward
import site.bftx.video.data.Video
import site.bftx.video.data.videos

@Composable
fun ChannelScreen(vm: AppVm, screen: Screen.OfChannel) {
    val list = rememberLazyListState()
    val kolom = kolom()
    val context = LocalContext.current
    val view = vm.channel(screen.id)
    val page = view.page.value
    val content = view.tabs[view.tab]
    MoreAtEnd(list, content?.list.value?.more) { vm.moreOfTab(screen.id, view.tab) }
    LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = LocalUjung.current) {
        item(key = "bilah") {
            TopBar(vm, page?.channel?.name ?: screen.name) {
                if (page != null) IconTap(Ikon.Bagikan, "Bagikan kanal ini", tint = Warna.Redup) { vm.share(context, page.channel.name, page.channel.address) }
            }
        }
        when (val load = view.page) {
            Load.Loading -> item(key = "tunggu") { Busy() }
            is Load.Failed -> item(key = "gagal") { Failure("Kanal ini tidak bisa dimuat.", load) { vm.loadChannel(screen.id) } }
            is Load.Ready -> {
                item(key = "kepala") { Header(vm, load.value, kolom) }
                if (load.value.tabs.size > 1) item(key = "tab") { Tabs(vm, screen.id, view, load.value) }
                if (view.tab == ChannelView.HOME) home(vm, load.value) else content(vm, screen.id, view, load.value, kolom)
            }
        }
    }
}

@Composable
private fun Header(vm: AppVm, page: ChannelPage, kolom: Kolom) {
    Column(Modifier.padding(horizontal = TEPI)) {
        if (page.banner != null) {
            Box(Modifier.fillMaxWidth().aspectRatio(5.4f).clip(RoundedCornerShape(16.dp)).background(Warna.Permukaan)) {
                Picture(Images.wide(page.banner, pixels(kolom.lebar)), Modifier.fillMaxSize())
            }
        }
        Row(Modifier.padding(top = 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Avatar(page.channel.avatar, page.channel.name, 76.dp)
            Column(Modifier.weight(1f).padding(start = 15.dp)) {
                Text(page.channel.name, style = gaya(22.sp, FontWeight.Bold, Warna.Kuat, 27.sp), maxLines = 2, overflow = TextOverflow.Ellipsis)
                val facts = listOfNotNull(page.channel.handle, page.channel.subscribers, page.videos).joinToString(" \u00B7 ")
                if (facts.isNotEmpty()) Text(facts, style = Gaya.Kecil, modifier = Modifier.padding(top = 4.dp))
            }
        }
        page.channel.about?.let { About(it) }
        Row(Modifier.padding(top = 14.dp).height(48.dp), verticalAlignment = Alignment.CenterVertically) {
            FollowButton(vm, page.channel, if (kolom.lebar < 600.dp) Modifier.weight(1f) else Modifier.width(220.dp))
            AnimatedVisibility(vm.isOn(Mark.Following(page.channel))) { BellButton(vm, page.channel, Modifier.padding(start = 6.dp)) }
        }
    }
}

/** Keterangan kanal, dua baris sampai diketuk. */
@Composable
private fun About(text: String) {
    var open by remember { mutableStateOf(false) }
    Text(
        text,
        style = Gaya.Biasa,
        maxLines = if (open) Int.MAX_VALUE else 2,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.padding(top = 12.dp).ketuk(if (open) "Ringkas" else "Selengkapnya") { open = !open },
    )
}

@Composable
private fun Tabs(vm: AppVm, id: String, view: ChannelView, page: ChannelPage) {
    LazyRow(contentPadding = PaddingValues(start = TEPI, end = TEPI, top = 16.dp, bottom = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(page.tabs) { tab -> Chip(tab.name, on = tab.key == view.tab) { vm.openTab(id, tab) } }
    }
}

private fun LazyListScope.home(vm: AppVm, page: ChannelPage) {
    if (page.shelves.isEmpty()) item(key = "kosong") { Note("Beranda kanal ini kosong. Pilih tab lain di atas.") }
    page.shelves.forEachIndexed { index, shelf -> shelf(vm, shelf, "rak-$index", big = index == 0) }
}

private fun LazyListScope.content(vm: AppVm, id: String, view: ChannelView, page: ChannelPage, kolom: Kolom) {
    val tab = page.tabs.firstOrNull { it.key == view.tab } ?: return
    val content = view.tabs[tab.key]
    if (content != null && content.sorts.size > 1) {
        item(key = "urutan") {
            LazyRow(contentPadding = PaddingValues(horizontal = TEPI, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                items(content.sorts) { sort ->
                    val on = content.sort == sort.name || (content.sort == null && sort == content.sorts.first())
                    TextButton(sort.name, color = if (on) Warna.AksenTeks else Warna.Redup) { if (!on) vm.sortTab(id, tab, sort) }
                }
            }
        }
    }
    when (val list = content?.list) {
        null, Load.Loading -> item(key = "tunggu") { Busy() }
        is Load.Failed -> item(key = "gagal") { Failure("Isi tab ini tidak bisa dimuat.", list) { vm.openTab(id, tab) } }
        is Load.Ready -> {
            val items = list.value.items
            if (items.isEmpty()) item(key = "kosong") { Note("Belum ada isinya.") }
            if (items.videos.isNotEmpty() && items.videos.all { it.short }) {
                shorts(vm, items.videos, list.value.more, kolom, tab.key)
            } else if (kolom.kartu == 1) {
                rows(vm, items, kolom, tab.key)
            } else {
                mixed(vm, items, kolom, tab.key)
            }
            if (list.value.more != null) item(key = "lanjutan") { Busy() }
        }
    }
}

/** Kisi Shorts bergambar tegak. Yang dibuka bisa digeser ke Shorts lain di kanal ini. [more] lanjutan daftarnya. */
private fun LazyListScope.shorts(vm: AppVm, videos: List<Video>, more: String?, kolom: Kolom, key: String) {
    val columns = (kolom.lebar / 130.dp).toInt().coerceIn(2, 8)
    val all = videos.distinctBy { it.id }
    items(all.chunked(columns), key = { "$key-${it.first().id}" }, contentType = { "shorts" }) { row ->
        Row(Modifier.padding(horizontal = TEPI, vertical = 7.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            val width = (kolom.lebar - TEPI * 2 - 12.dp * (columns - 1)) / columns
            for (video in row) {
                ShortCard(vm, video, width) { vm.shorts(all, all.indexOf(video), more?.let { Onward(From.CHANNEL, it) }) }
            }
        }
    }
}

/** Daftar baris bergambar kecil, untuk daftar yang panjang. Yang kembar tampil sekali. */
fun LazyListScope.rows(vm: AppVm, items: List<Item>, kolom: Kolom, key: String) {
    items(items.distinctBy { it.key }.chunked(kolom.baris), key = { "$key-${it.first().key}" }, contentType = { "baris" }) { row ->
        Row(Modifier.fillMaxWidth()) {
            for (item in row) {
                Box(Modifier.weight(1f)) {
                    when (item) {
                        is Item.OfVideo -> VideoRow(vm, item.video)
                        is Item.OfPlaylist -> PlaylistRow(vm, item.playlist)
                        is Item.OfChannel -> ChannelRow(vm, item.channel)
                    }
                }
            }
            repeat(kolom.baris - row.size) { Spacer(Modifier.weight(1f)) }
        }
    }
    item(key = "$key-akhir") { Spacer(Modifier.height(4.dp)) }
}
