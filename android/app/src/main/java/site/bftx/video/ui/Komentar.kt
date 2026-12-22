package site.bftx.video.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.video.data.Comment
import site.bftx.video.data.Sort
import site.bftx.video.data.Video

/** Judul bagian komentar di halaman dua kolom, dengan jumlahnya kalau sudah diketahui. */
@Composable
fun CommentTitle(view: WatchView, live: Boolean) {
    val total = view.comments?.page.value?.total
    // Dari YouTube jumlahnya sudah berupa "5.284 Komentar".
    SectionTitle(total?.lowercase() ?: if (live && view.details.value?.comments == null) "Chat" else "Komentar")
}

/** Komentar sebuah video, dimuat begitu bagian ini terlihat. */
fun LazyListScope.comments(vm: AppVm, video: Video, view: WatchView, live: Boolean, length: Long, bacaan: Bacaan) {
    val id = video.id
    val details = view.details.value
    if (details == null) {
        if (view.details == Load.Loading) item(key = "komentar-tunggu") { CommentsWaiting() }
        return
    }
    if (details.comments == null) {
        item(key = "komentar-mati") { NoComments(vm, video, live) }
        return
    }
    val comments = view.comments
    if (comments != null && comments.sorts.size > 1) item(key = "urutan") { Sorts(vm, id, comments) }
    when (val page = comments?.page) {
        null, Load.Loading -> item(key = "komentar-tunggu") {
            LaunchedEffect(id) { vm.watch.openComments(id) }
            CommentsWaiting()
        }
        is Load.Failed -> item(key = "komentar-gagal") { Failure("Komentar tidak bisa dimuat.", page) { vm.watch.openComments(id) } }
        is Load.Ready -> {
            val list = page.value.list
            if (list.isEmpty()) item(key = "komentar-kosong") { Note("Belum ada komentar.") }
            items(list.size, key = { "komentar-$it" }, contentType = { "komentar" }) { index ->
                Block(vm, id, list[index], comments.replies, "$index", length, bacaan)
            }
            if (page.value.more != null) item(key = "komentar-lanjutan") { Busy() }
        }
    }
}

@Composable
private fun NoComments(vm: AppVm, video: Video, live: Boolean) {
    val context = LocalContext.current
    if (live) {
        Note("Chat siaran langsung hanya bisa dibaca di YouTube.", action = "Buka di YouTube") { vm.openOutside(context, video.address) }
    } else {
        Note("Komentar video ini dimatikan.")
    }
}

@Composable
private fun Sorts(vm: AppVm, id: String, comments: CommentsView) {
    LazyRow(contentPadding = PaddingValues(start = TEPI, end = TEPI, bottom = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(comments.sorts) { sort: Sort ->
            val on = sort.name == (comments.sort ?: comments.sorts.first().name)
            Chip(sort.name, on) { if (!on) vm.watch.sortComments(id, sort.name, sort.token) }
        }
    }
}

/** Satu komentar beserta balasannya. [place] letaknya, untuk mengingat yang dibentangkan. */
@Composable
private fun Block(vm: AppVm, id: String, comment: Comment, replies: Map<String, RepliesView>, place: String, length: Long, bacaan: Bacaan) {
    Column(Modifier.fillMaxWidth().padding(horizontal = TEPI, vertical = 8.dp)) {
        One(vm, comment, 36.dp, place, length, bacaan)
        val key = comment.replies ?: return@Column
        val view = replies[key]
        Column(Modifier.padding(start = 40.dp)) {
            TextButton(repliesLabel(view?.open == true, comment.replyCount)) { vm.watch.toggleReplies(id, key) }
            if (view == null || !view.open) return@Column
            when (val page = view.page) {
                Load.Loading -> Spinner(22.dp)
                is Load.Failed -> Text("Balasannya tidak bisa dimuat.", style = Gaya.Kecil, modifier = Modifier.padding(start = 12.dp))
                is Load.Ready -> Column(Modifier.padding(start = 12.dp)) {
                    page.value.list.forEachIndexed { index, reply ->
                        One(vm, reply, 26.dp, "$place/$index", length, bacaan, Modifier.padding(vertical = 7.dp))
                    }
                    if (view.busy) {
                        Spinner(22.dp)
                    } else if (page.value.more != null) {
                        TextButton("Balasan lainnya") { vm.watch.moreReplies(id, key) }
                    }
                }
            }
        }
    }
}

/** Sebagian video menuliskan jumlahnya "3 balasan", sebagian hanya "3". */
fun repliesLabel(open: Boolean, count: String?): String = when {
    open -> "Sembunyikan balasan"
    count.isNullOrEmpty() -> "Lihat balasan"
    count.any(Char::isLetter) && !count.endsWith("rb") -> count
    else -> "$count balasan"
}

@Composable
private fun One(vm: AppVm, comment: Comment, photo: Dp, place: String, length: Long, bacaan: Bacaan, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val open = Modifier.clickable(enabled = comment.authorId != null, onClickLabel = "Buka kanal ${comment.author}") {
        vm.openChannel(comment.authorId, comment.author)
    }
    Row(modifier.fillMaxWidth()) {
        Avatar(comment.avatar, comment.author, photo, Modifier.clip(CircleShape).then(open))
        Column(Modifier.weight(1f).padding(start = 12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                // Pemilik kanalnya diberi latar.
                val look = if (comment.byOwner) {
                    Modifier.clip(RoundedCornerShape(50)).background(Warna.PermukaanTinggi).then(open).padding(horizontal = 9.dp, vertical = 3.dp)
                } else {
                    open
                }
                Text(
                    comment.author,
                    style = gaya(13.sp, FontWeight.SemiBold, if (comment.byOwner) Warna.Kuat else Warna.Teks),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false).then(look),
                )
                Text(comment.published, style = gaya(12.sp, color = Warna.Samar), maxLines = 1)
            }
            if (comment.pinned) {
                Row(Modifier.padding(top = 3.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(Ikon.Sematan, contentDescription = null, tint = Warna.AksenTeks, modifier = Modifier.size(14.dp))
                    Text("Disematkan", style = gaya(12.sp, color = Warna.AksenTeks), modifier = Modifier.padding(start = 4.dp))
                }
            }
            val long = place in bacaan.long
            var cut by remember(comment.text) { mutableStateOf(false) }
            RichText(
                comment.text.trim(),
                gaya(14.sp, line = 20.sp),
                Modifier.padding(top = 4.dp),
                length,
                lines = if (long) Int.MAX_VALUE else 5,
                onCut = { if (!long) cut = it },
            ) { vm.follow(context, it) }
            if (cut || long) {
                val label = if (long) "Ringkas" else "Selengkapnya"
                Text(
                    label,
                    style = gaya(13.sp, FontWeight.SemiBold, Warna.Redup),
                    modifier = Modifier.ketuk(label) { if (long) bacaan.long.remove(place) else bacaan.long.add(place) }.padding(vertical = 5.dp),
                )
            }
            comment.likes?.let { likes ->
                Row(Modifier.padding(top = 5.dp).semantics(mergeDescendants = true) { contentDescription = "Disukai $likes" }, verticalAlignment = Alignment.CenterVertically) {
                    Icon(Ikon.SukaKosong, contentDescription = null, tint = Warna.Samar, modifier = Modifier.size(14.dp))
                    Text(likes, style = gaya(12.sp, color = Warna.Redup), modifier = Modifier.padding(start = 5.dp))
                }
            }
        }
    }
}

@Composable
private fun CommentsWaiting() {
    Column(Modifier.padding(horizontal = TEPI, vertical = 8.dp)) {
        repeat(4) {
            Row(Modifier.padding(bottom = 20.dp)) {
                Blank(Modifier.size(36.dp), 18.dp)
                Spacer(Modifier.width(12.dp))
                Column {
                    Blank(Modifier.size(130.dp, 12.dp), 6.dp)
                    Spacer(Modifier.height(9.dp))
                    Blank(Modifier.fillMaxWidth(0.92f).height(13.dp), 6.dp)
                    Spacer(Modifier.height(7.dp))
                    Blank(Modifier.fillMaxWidth(0.6f).height(13.dp), 6.dp)
                }
            }
        }
    }
}
