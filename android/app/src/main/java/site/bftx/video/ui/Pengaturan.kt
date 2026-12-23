package site.bftx.video.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import site.bftx.video.VideoApp
import site.bftx.video.data.Bahasa
import site.bftx.video.data.CaptionLook
import site.bftx.video.data.Leaving
import site.bftx.video.data.SoundChoice
import site.bftx.video.data.relative
import site.bftx.video.play.Quality

/** Situs aplikasi, tempat versi barunya diunduh. */
const val SITUS = "https://video.bftx.site"
private const val KODE = "https://github.com/mihdan15/bftx-video"

@Composable
fun SettingsScreen(vm: AppVm) {
    val settings = vm.settings
    val context = LocalContext.current
    var asking by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), horizontalAlignment = Alignment.CenterHorizontally) {
        TopBar(vm, "Pengaturan")
        Column(Modifier.widthIn(max = 680.dp).fillMaxWidth().padding(horizontal = TEPI).padding(bottom = 8.dp).padding(LocalUjung.current)) {
            Group("Akun Google")
            AccountCard(vm)

            Group("Memutar video")
            Choice(
                "Kualitas video",
                "Otomatis menyesuaikan dengan kecepatan internet dan besar gambarnya di layar. Paling tinggi 1080p.",
                listOf(null to "Otomatis") + Quality.CHOICES.map { it to "${it}p" },
                settings.quality,
            ) { choice -> vm.store.update { it.copy(quality = choice) } }
            Choice(
                "Batas di data seluler",
                "Berlaku untuk kualitas otomatis.",
                listOf(null to "Tanpa batas") + listOf(720, 480, 360, 240).map { it to "${it}p" },
                settings.mobileCap,
            ) { choice -> vm.store.update { it.copy(mobileCap = choice) } }
            val dub = settings.sound?.let { Bahasa.base(it.language) }
            val sounds = listOf("id" to "Indonesia", "en" to "Inggris")
            Choice(
                "Bahasa audio",
                "Dub dalam bahasa ini diputar kalau videonya punya. Video lain tetap memakai suara asli.",
                listOf(null to "Asli") + sounds + listOfNotNull(settings.sound?.let { dub to it.name }.takeIf { sounds.none { (code) -> code == dub } }),
                dub,
            ) { choice ->
                val name = sounds.firstOrNull { (code) -> code == choice }?.second
                vm.store.update { if (choice == dub) it else it.copy(sound = name?.let { SoundChoice(choice.orEmpty(), name) }) }
            }
            Choice(
                "Saat aplikasi ditinggalkan",
                when (settings.leaving) {
                    Leaving.PICTURE -> "Videonya mengecil di atas aplikasi lain. Kalau layarnya dimatikan, suaranya tetap berjalan."
                    Leaving.SOUND -> "Suaranya tetap berjalan tanpa gambar."
                    Leaving.PAUSE -> "Videonya berhenti sampai aplikasi dibuka lagi."
                },
                Leaving.entries.map { it to it.label },
                settings.leaving,
            ) { choice -> vm.store.update { it.copy(leaving = choice) } }
            Toggle(
                "Lanjut ke video berikutnya",
                "Setelah video selesai, video berikutnya di antrean atau video terkait diputar.",
                settings.autoplay,
            ) { on -> vm.store.update { it.copy(autoplay = on) } }

            Group("Subtitle")
            Toggle(
                "Tampilkan subtitle",
                "Dipakai kalau videonya punya subtitle. Bahasanya bisa dipilih saat menonton.",
                settings.captions,
            ) { on -> vm.store.update { it.copy(captions = on) } }
            Text("Tampilan subtitle", style = Gaya.Utama, modifier = Modifier.padding(top = 10.dp, bottom = 10.dp))
            LookPreview(settings.captionLook, Modifier.height(150.dp))
            LookOptions(settings.captionLook, Modifier.padding(top = 8.dp)) { look -> vm.store.update { it.copy(captionLook = look) } }
            if (settings.captionLook != CaptionLook()) {
                Pill("Kembalikan seperti semula", Modifier.padding(top = 10.dp), icon = Ikon.Ulangi, look = PillLook.QUIET) {
                    vm.store.update { it.copy(captionLook = CaptionLook()) }
                }
            }

            Group("Langganan")
            Toggle("Beri tahu video baru", notifyAbout(settings, vm.lists.channels), settings.notify, rememberRinging(vm, vm::setNotify))
            if (settings.notify || settings.bells.containsValue(true)) NotAllowed(vm)

            Group("Riwayat")
            Toggle(
                "Catat video yang ditonton",
                "Dipakai untuk melanjutkan video yang belum selesai dan untuk saran di beranda. Hanya disimpan di HP ini.",
                settings.keepHistory,
            ) { on -> vm.store.update { it.copy(keepHistory = on) } }
            Row(Modifier.padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                val count = vm.library.history.size
                if (count > 0) Pill("Hapus $count video dari riwayat", look = PillLook.QUIET) { asking = true }
            }

            Group("Aplikasi")
            VersionRow(vm)
            Toggle(
                "Beri tahu kalau ada versi baru",
                "Sekali sehari aplikasi melihat nomor versi terbaru di GitHub.",
                settings.checkUpdates,
            ) { on -> vm.store.update { it.copy(checkUpdates = on) } }

            Group("Tentang")
            Text(
                "Aplikasi ini membaca YouTube seperti peramban, dengan atau tanpa akun. " +
                    "Aplikasi ini bukan buatan YouTube atau Google, dan tidak didukung oleh keduanya.",
                style = Gaya.Biasa,
            )
            Text("Kode programnya berlisensi GPL-3.0-or-later.", style = Gaya.Biasa, modifier = Modifier.padding(top = 8.dp))
            Row(Modifier.padding(top = 14.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Pill("Situs", icon = Ikon.Buka, look = PillLook.QUIET) { vm.openOutside(context, SITUS) }
                Pill("Kode program", icon = Ikon.Buka, look = PillLook.QUIET) { vm.openOutside(context, KODE) }
            }
        }
    }
    if (asking) ClearHistory(vm) { asking = false }
}

/** Versi yang terpasang, dan apakah ada yang lebih baru. */
@Composable
private fun VersionRow(vm: AppVm) {
    val context = LocalContext.current
    val (text, button) = when (val update = vm.update) {
        UpdateState.Unknown -> {
            val checked = vm.settings.updateChecked
            val ago = relative(checked, System.currentTimeMillis() / 1000).lowercase()
            (if (checked == 0L) "Versi baru belum pernah dicek." else "Versi baru terakhir dicek $ago.") to "Cek versi baru"
        }
        UpdateState.Checking -> "Mencari versi baru di GitHub." to "Cek versi baru"
        UpdateState.Latest -> "Ini versi terbaru." to "Cek lagi"
        UpdateState.Failed -> "Versi baru tidak bisa dicek. Periksa sambungan internet." to "Cek lagi"
        is UpdateState.Newer -> "Versi ${update.version} sudah bisa diunduh." to "Buka halaman unduhan"
    }
    val newer = vm.update is UpdateState.Newer
    Column(Modifier.fillMaxWidth().padding(vertical = 10.dp)) {
        Text("Versi ${VideoApp.version(context)}", style = Gaya.Utama)
        Text(text, style = Gaya.Kecil, modifier = Modifier.padding(top = 2.dp, bottom = 10.dp))
        Pill(button, look = if (newer) PillLook.FULL else PillLook.QUIET) {
            if (newer) vm.openOutside(context, SITUS) else vm.checkUpdate()
        }
    }
}

@Composable
private fun Group(title: String) {
    Text(title, style = Gaya.JudulBagian, modifier = Modifier.padding(top = 26.dp, bottom = 8.dp).semantics { heading() })
}

@Composable
private fun Toggle(title: String, text: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).toggleable(on, role = Role.Switch, onValueChange = onChange).padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(end = 16.dp)) {
            Text(title, style = Gaya.Utama)
            Text(text, style = Gaya.Kecil, modifier = Modifier.padding(top = 2.dp))
        }
        Switch(
            checked = on,
            onCheckedChange = null,
            colors = SwitchDefaults.colors(
                checkedThumbColor = Color.White,
                checkedTrackColor = Warna.Aksen,
                uncheckedThumbColor = Warna.Redup,
                uncheckedTrackColor = Warna.Permukaan,
                uncheckedBorderColor = Warna.Samar,
            ),
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T> Choice(title: String, text: String, choices: List<Pair<T, String>>, chosen: T, onChoose: (T) -> Unit) {
    Column(Modifier.fillMaxWidth().padding(vertical = 10.dp)) {
        Text(title, style = Gaya.Utama)
        Text(text, style = Gaya.Kecil, modifier = Modifier.padding(top = 2.dp, bottom = 10.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((value, label) in choices) Chip(label, on = value == chosen) { onChoose(value) }
        }
    }
}

/** Kotak keterangan akun dengan tombolnya. [text] mengganti penjelasannya selama belum masuk. */
@Composable
fun AccountCard(vm: AppVm, modifier: Modifier = Modifier, text: String? = null) {
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Warna.Panel).padding(16.dp)) {
        when (val state = vm.akun.state) {
            AccountState.Opening -> Spinner(22.dp)
            is AccountState.SignedIn -> SignedInCard(vm, state.personal)
            AccountState.Checking -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Spinner(22.dp)
                Text("Memeriksa akun", style = Gaya.Utama)
            }
            AccountState.SignedOut -> Invitation(
                vm,
                "Masuk dengan akun Google".takeIf { text == null },
                text ?: "Rekomendasi, langganan, Tonton nanti, dan playlist dari akun YouTube tampil di aplikasi ini. " +
                    "Masuknya di halaman Google sendiri, jadi aplikasi ini tidak melihat kata sandinya.",
                if (text == null) "Buka halaman Google" else "Masuk dengan akun Google",
            )
            AccountState.Expired -> Invitation(
                vm,
                "Sesi akunnya sudah habis",
                "YouTube tidak mengenali lagi sesi yang tersimpan. Yang tampil sekarang daftar di HP ini.",
                "Masuk lagi",
            )
            is AccountState.Failed -> Invitation(vm, "Masuk belum berhasil", state.text, "Coba lagi")
        }
    }
}

@Composable
private fun Invitation(vm: AppVm, title: String?, text: String, button: String) {
    if (title != null) Text(title, style = Gaya.Utama, modifier = Modifier.padding(bottom = 4.dp))
    Text(text, style = Gaya.Biasa)
    Spacer(Modifier.height(14.dp))
    Pill(button, icon = Ikon.Akun) { vm.startSignIn() }
}

@Composable
private fun SignedInCard(vm: AppVm, personal: Personal) {
    val account = personal.account
    Row(verticalAlignment = Alignment.CenterVertically) {
        Avatar(account.photo, account.name, 48.dp)
        Column(Modifier.weight(1f).padding(start = 13.dp)) {
            Text(account.name, style = Gaya.Utama, maxLines = 1, overflow = TextOverflow.Ellipsis)
            account.handle?.let { Text(it, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
    }
    Text(
        "Beranda, Langganan, Koleksi, dan tombol suka memakai akun ini. Pencarian dan pemutaran video tetap tanpa akun, jadi tidak tercatat di riwayat akunnya.",
        style = Gaya.Biasa,
        modifier = Modifier.padding(top = 12.dp),
    )
    if (!vm.library.lists.isEmpty) {
        Text(
            "Daftar yang dibuat sebelum masuk tetap ada di HP ini, dan tampil lagi setelah keluar.",
            style = Gaya.Biasa,
            modifier = Modifier.padding(top = 8.dp),
        )
    }
    Spacer(Modifier.height(14.dp))
    Pill("Keluar dari akun Google", look = PillLook.QUIET) {
        vm.akun.leave()
        vm.say("Sudah keluar dari akun Google")
    }
}

/** Pertanyaan sebelum sesuatu yang tidak bisa dibatalkan. */
@Composable
fun Confirm(title: String, text: String, yes: String, onNo: () -> Unit, onYes: () -> Unit) {
    AlertDialog(
        onDismissRequest = onNo,
        confirmButton = { TextButton(yes, color = Warna.Peringatan, onClick = onYes) },
        dismissButton = { TextButton("Batal", color = Warna.Teks, onClick = onNo) },
        title = { Text(title, style = Gaya.JudulBagian) },
        text = { Text(text, style = Gaya.Biasa) },
        containerColor = Warna.Permukaan,
        shape = RoundedCornerShape(20.dp),
    )
}
