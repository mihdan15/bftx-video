package site.bftx.video.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

/** Kotak keterangan akun dengan tombolnya. [text] mengganti penjelasannya selama belum masuk. */
@Composable
fun AccountCard(vm: AppVm, modifier: Modifier = Modifier, text: String? = null) {
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(Warna.Panel).padding(16.dp)) { AccountAbout(vm, text) }
}

/** Keadaan akunnya dan tombolnya, tanpa kotak. */
@Composable
fun AccountAbout(vm: AppVm, text: String? = null) {
    when (val state = vm.akun.state) {
        AccountState.Opening -> Spinner(22.dp)
        is AccountState.SignedIn -> SignedIn(vm, state.personal)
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

@Composable
private fun Invitation(vm: AppVm, title: String?, text: String, button: String) {
    if (title != null) Text(title, style = Gaya.Utama, modifier = Modifier.padding(bottom = 4.dp))
    Text(text, style = Gaya.Biasa)
    Spacer(Modifier.height(14.dp))
    Pill(button, icon = Ikon.Akun) { vm.startSignIn() }
}

@Composable
private fun SignedIn(vm: AppVm, personal: Personal) {
    val account = personal.account
    Row(verticalAlignment = Alignment.CenterVertically) {
        Avatar(account.photo, account.name, 52.dp)
        Column(Modifier.weight(1f).padding(start = 14.dp)) {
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
    Pill("Keluar", look = PillLook.QUIET, description = "Keluar dari akun Google") {
        vm.akun.leave()
        vm.say("Sudah keluar dari akun Google")
    }
}
