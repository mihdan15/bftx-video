package site.bftx.video.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import site.bftx.video.play.OFFLINE

@Composable
fun FollowingScreen(vm: AppVm) {
    val list = rememberLazyListState()
    val kolom = kolom()
    TopOnTap(vm, list)
    val personal = vm.akun.personal
    val lists = vm.lists
    MoreAtEnd(list, personal?.latest?.more) { vm.akun.more(Section.LATEST) }
    Refreshable(vm) {
        LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = LocalUjung.current) {
            item(key = "bilah") { RootBar(vm, "Langganan") }
            val waiting = personal != null && personal.isWaiting(Section.LATEST) && lists.channels.isEmpty() && lists.latest.isEmpty()
            val failed = personal?.failure(Section.LATEST)
            if (vm.akun.state == AccountState.Opening || waiting) {
                item(key = "tunggu") { CardsWaiting(kolom) }
                return@LazyColumn
            }
            if (lists.channels.isEmpty() && lists.latest.isEmpty()) {
                item(key = "kosong") {
                    if (failed != null) {
                        Failure("Langganan akun ini tidak bisa dimuat.", failed) { vm.refresh() }
                    } else {
                        Note(
                            "Tekan Langganan di halaman sebuah kanal atau di bawah videonya. Unggahan terbaru dari kanal itu dikumpulkan di sini.",
                            title = "Belum ada langganan",
                            icon = Ikon.Langganan,
                        )
                    }
                }
                if (personal == null) item(key = "akun") { AccountCard(vm, Modifier.padding(horizontal = TEPI), "Langganan dari akun YouTube tampil setelah masuk.") }
                return@LazyColumn
            }
            if (lists.channels.isNotEmpty()) {
                item(key = "kanal-judul") {
                    SectionTitle("Kanal langganan", action = "Lihat semua") { vm.go(Screen.OfList(Kept.CHANNELS)) }
                }
                item(key = "kanal") { ChannelStrip(vm, lists.channels.take(KANAL)) }
            }
            item(key = "terbaru-judul") {
                SectionTitle("Unggahan terbaru", end = { if (lists.channels.isNotEmpty()) NotifyPill(vm, Modifier.padding(end = 10.dp)) })
            }
            val checking = if (personal == null) vm.checking else personal.progress[Section.LATEST] == Load.Loading
            val uploads = personal?.latest?.videos ?: lists.latest.filter { !it.short }
            val shorts = personal?.latest?.shorts ?: lists.latest.filter { it.short }
            when {
                uploads.isEmpty() && checking -> item(key = "periksa") {
                    Row(Modifier.padding(horizontal = TEPI, vertical = 12.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                        Spinner(20.dp)
                        Text("Sedang diperiksa", style = Gaya.Biasa)
                    }
                }
                uploads.isEmpty() -> item(key = "belum") {
                    val offline = (failed ?: vm.checkFailed)?.offline == true
                    Note(
                        if (offline) OFFLINE else "Belum ada unggahan yang terbaca dari kanal-kanal ini.",
                        action = "Periksa lagi",
                    ) { vm.refresh() }
                }
            }
            val first = kolom.kartu * if (kolom.kartu == 1) 4 else 2
            cards(vm, uploads.take(first), kolom, "unggahan")
            if (shorts.size >= 3) {
                item(key = "shorts-judul") { SectionTitle("Shorts") }
                item(key = "shorts") { ShortStrip(vm, shorts) }
                if (uploads.size > first) item(key = "sebelumnya") { SectionTitle("Unggahan sebelumnya") }
            }
            cards(vm, uploads.drop(first), kolom, "lain")
            if (personal?.latest?.more != null) item(key = "lanjutan") { Busy() }
        }
    }
}

/** Kanal yang tampil di deretan atas. */
private const val KANAL = 30
