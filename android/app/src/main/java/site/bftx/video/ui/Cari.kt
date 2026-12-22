package site.bftx.video.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.video.data.Filter
import site.bftx.video.data.Item

@Composable
fun SearchScreen(vm: AppVm) {
    val focus = remember { FocusRequester() }
    // Tempat fokus setelah kolomnya ditinggalkan. Kalau hanya dilepas, dengan papan ketik fisik Android
    // langsung mengembalikan fokusnya ke kolom cari.
    val rest = remember { FocusRequester() }
    var focused by remember { mutableStateOf(false) }
    val search = vm.search
    // Isian kolomnya disamakan setiap kali diganti dari luar, misalnya dari saran.
    var field by remember { mutableStateOf(TextFieldValue(vm.typed)) }
    if (field.text != vm.typed) field = TextFieldValue(vm.typed, TextRange(vm.typed.length))

    // Tab Cari yang diketuk lagi langsung siap diketik.
    var seen by remember { mutableIntStateOf(vm.tapped) }
    LaunchedEffect(vm.tapped) {
        if (seen != vm.tapped) {
            seen = vm.tapped
            focus.requestFocus()
        }
    }
    BackHandler(enabled = focused) { rest.requestFocus() }

    fun submit(text: String) {
        rest.requestFocus()
        vm.lookFor(text)
    }

    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(start = TEPI, end = TEPI, top = 10.dp, bottom = 6.dp).height(50.dp)
                .clip(RoundedCornerShape(50)).background(Warna.Permukaan).padding(start = 15.dp, end = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Ikon.Cari, contentDescription = null, tint = if (focused) Warna.AksenTeks else Warna.Redup, modifier = Modifier.size(22.dp))
            BasicTextField(
                value = field,
                onValueChange = {
                    val changed = it.text != field.text
                    field = it
                    if (changed) vm.type(it.text)
                },
                singleLine = true,
                textStyle = gaya(15.5.sp),
                cursorBrush = SolidColor(Warna.Aksen),
                keyboardOptions = KeyboardOptions(KeyboardCapitalization.None, autoCorrectEnabled = false, KeyboardType.Text, ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = { submit(field.text) }),
                modifier = Modifier.weight(1f).padding(horizontal = 11.dp).focusRequester(focus)
                    .onFocusChanged {
                        if (it.isFocused && !focused) vm.suggestAgain()
                        focused = it.isFocused
                    }
                    .semantics { contentDescription = "Cari video, kanal, atau tempel tautan YouTube" },
                decorationBox = { inner ->
                    Box(contentAlignment = Alignment.CenterStart) {
                        if (field.text.isEmpty()) Text("Cari atau tempel tautan YouTube", style = gaya(15.5.sp, color = Warna.Samar), maxLines = 1)
                        inner()
                    }
                },
            )
            if (field.text.isNotEmpty()) {
                IconTap(Ikon.Tutup, "Hapus tulisan", tint = Warna.Redup, size = 20.dp) {
                    vm.clearSearch()
                    focus.requestFocus()
                }
            }
        }
        Box(Modifier.fillMaxSize().focusRequester(rest).focusable()) {
            // Hasil yang sudah ada tetap tampil sampai sarannya datang.
            val offered = search == null || focused && (vm.typed.isBlank() || vm.suggestions.isNotEmpty())
            if (offered) Suggestions(vm, ::submit) else Results(vm, search)
        }
    }
}

/** Saran untuk yang sedang diketik, atau kata yang terakhir dicari. */
@Composable
private fun Suggestions(vm: AppVm, onPick: (String) -> Unit) {
    val recent = vm.typed.isBlank()
    val words = if (recent) vm.library.searches else vm.suggestions
    LazyColumn(Modifier.fillMaxSize(), contentPadding = LocalUjung.current) {
        if (recent && words.isEmpty()) {
            item { Note("Ketik judul video, nama kanal, atau tempel tautan YouTube di kolom cari.", icon = Ikon.Cari) }
        }
        items(words) { word ->
            Row(Modifier.fillMaxWidth().clickable { onPick(word) }.padding(start = TEPI, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Icon(if (recent) Ikon.Riwayat else Ikon.Cari, contentDescription = null, tint = Warna.Samar, modifier = Modifier.size(20.dp))
                Text(word, style = gaya(15.sp), maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 16.dp))
                IconTap(Ikon.Isikan, "Isikan $word ke kolom cari", tint = Warna.Samar, size = 20.dp) { vm.type(word) }
            }
        }
        if (recent && words.isNotEmpty()) {
            item { TextButton("Hapus riwayat pencarian", Modifier.padding(start = 4.dp, top = 6.dp)) { vm.store.clearSearches() } }
        }
    }
}

@Composable
private fun Results(vm: AppVm, search: SearchView) {
    val list = rememberLazyListState()
    val kolom = kolom()
    // Hasil yang baru selalu dibaca dari atas.
    LaunchedEffect(search.query, search.filter) { list.scrollToItem(0) }
    MoreAtEnd(list, search.list.more) { vm.moreResults() }
    LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = LocalUjung.current) {
        item(key = "saringan") {
            LazyRow(contentPadding = PaddingValues(horizontal = TEPI, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                items(Filter.entries) { filter -> Chip(filter.label, on = filter == search.filter) { vm.filter(filter) } }
            }
        }
        when (val page = search.page) {
            Load.Loading -> item(key = "tunggu") { CardsWaiting(kolom) }
            is Load.Failed -> item(key = "gagal") { Failure("Pencarian tidak berhasil.", page) { vm.retrySearch() } }
            is Load.Ready -> {
                page.value.corrected?.let { corrected ->
                    item(key = "ralat") {
                        Text("Yang ditampilkan hasil untuk \"$corrected\".", style = Gaya.Biasa, modifier = Modifier.padding(horizontal = TEPI, vertical = 6.dp))
                    }
                }
                if (search.list.items.isEmpty()) {
                    val place = if (search.filter == Filter.ALL) "" else " di pilihan ${search.filter.label}"
                    item(key = "kosong") { Note("Tidak ada hasil untuk \"${search.query}\"$place.") }
                }
                val shorts = page.value.shorts
                mixed(vm, search.list.items, kolom, "hasil", after = 4) {
                    if (shorts.size >= 3) {
                        item(key = "shorts-judul") { SectionTitle("Shorts") }
                        item(key = "shorts") {
                            ShortStrip(vm, shorts)
                            Spacer(Modifier.height(10.dp))
                        }
                    }
                }
                if (search.list.more != null) item(key = "lanjutan") { Busy() }
            }
        }
    }
}

/** Kartu kosong selama daftarnya dimuat. */
@Composable
fun CardsWaiting(kolom: Kolom) {
    Column {
        repeat(3) {
            Row(Modifier.padding(horizontal = TEPI, vertical = 7.dp), horizontalArrangement = Arrangement.spacedBy(Kolom.JARAK)) {
                repeat(kolom.kartu) {
                    val width = kolom.lebarKartu(kolom.kartu)
                    Column {
                        Blank(Modifier.size(width, width * 9 / 16))
                        Row(Modifier.padding(top = 11.dp, bottom = 10.dp)) {
                            Blank(Modifier.size(36.dp), 18.dp)
                            Spacer(Modifier.width(11.dp))
                            Column {
                                Blank(Modifier.size(width * 0.62f, 14.dp), 6.dp)
                                Spacer(Modifier.height(8.dp))
                                Blank(Modifier.size(width * 0.4f, 12.dp), 6.dp)
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * Daftar campuran: video jadi kartu, kanal dan playlist jadi baris. [between] diselipkan setelah
 * [after] isi pertama.
 */
fun LazyListScope.mixed(vm: AppVm, items: List<Item>, kolom: Kolom, key: String, after: Int = 0, between: (LazyListScope.() -> Unit)? = null) {
    val first = if (between == null) items else items.take(after)
    blocks(vm, first, kolom, key)
    if (between == null) return
    if (items.isNotEmpty()) between()
    blocks(vm, items.drop(after), kolom, key)
}

private fun LazyListScope.blocks(vm: AppVm, items: List<Item>, kolom: Kolom, key: String) {
    var at = 0
    while (at < items.size) {
        val run = items.drop(at).takeWhile { it is Item.OfVideo }.map { (it as Item.OfVideo).video }
        if (run.isNotEmpty()) {
            cards(vm, run, kolom, key)
            at += run.size
            continue
        }
        when (val item = items[at]) {
            is Item.OfChannel -> item(key = "$key-${item.key}", contentType = "kanal") { ChannelRow(vm, item.channel) }
            is Item.OfPlaylist -> item(key = "$key-${item.key}", contentType = "playlist") { PlaylistRow(vm, item.playlist) }
            is Item.OfVideo -> {}
        }
        at++
    }
}
