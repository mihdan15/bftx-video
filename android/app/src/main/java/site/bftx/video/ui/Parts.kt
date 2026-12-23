package site.bftx.video.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import site.bftx.video.play.OFFLINE

/** Jarak isi halaman dari tepi layar. */
val TEPI = 16.dp

/** Ruang di ujung bawah halaman. Lebih tinggi selama ada video kecil, supaya tidak ada isi yang tertutup terus. */
val LocalUjung = compositionLocalOf { PaddingValues(bottom = 24.dp) }

/** Latar tombol dan pilihan yang tidak menyala. Lebih terang di atas kartu, supaya tetap terlihat. */
val LocalAlas = compositionLocalOf { Warna.Permukaan }

/** Waktu seperti 3:07 atau 1:02:03. */
fun clock(seconds: Long): String {
    val s = seconds.coerceAtLeast(0)
    val hours = s / 3600
    val minutes = (s % 3600) / 60
    val rest = (s % 60).toString().padStart(2, '0')
    return if (hours > 0) "$hours:${minutes.toString().padStart(2, '0')}:$rest" else "$minutes:$rest"
}

/** Banyaknya kolom di lebar layar ini. */
class Kolom(val lebar: Dp) {
    /** Kartu dengan gambar besar. */
    val kartu: Int get() = if (lebar < 600.dp) 1 else (lebar / 300.dp).toInt().coerceIn(2, 5)

    /** Baris dengan gambar kecil di kirinya. */
    val baris: Int get() = (lebar / 520.dp).toInt().coerceIn(1, 3)

    /** Lebar satu kartu kalau layarnya dibagi [count]. */
    fun lebarKartu(count: Int): Dp = (lebar - TEPI * 2 - JARAK * (count - 1)) / count

    companion object {
        val JARAK = 14.dp
    }
}

@Composable
fun kolom(): Kolom {
    val width = LocalConfiguration.current.screenWidthDp
    return remember(width) { Kolom(width.dp) }
}

/** Lebar gambar yang diminta, dibulatkan ke kelipatan 32 piksel supaya simpanannya terpakai ulang. */
@Composable
fun pixels(side: Dp): Int {
    val px = with(LocalDensity.current) { side.roundToPx() }
    return ((px + 31) / 32 * 32).coerceIn(64, 2048)
}

/** Gambar dari YouTube yang memenuhi tempatnya. */
@Composable
fun Picture(url: String?, modifier: Modifier = Modifier, scale: ContentScale = ContentScale.Crop, alignment: Alignment = Alignment.Center) {
    if (url != null) AsyncImage(model = url, contentDescription = null, contentScale = scale, alignment = alignment, modifier = modifier)
}

/** Foto kanal atau akun. Tanpa foto, huruf pertama namanya. */
@Composable
fun Avatar(url: String?, name: String, side: Dp, modifier: Modifier = Modifier) {
    Box(modifier.size(side).clip(CircleShape).background(Warna.PermukaanTinggi), contentAlignment = Alignment.Center) {
        if (url != null) {
            Picture(Images.sized(url, pixels(side)), Modifier.fillMaxSize())
        } else {
            val letter = name.firstOrNull { it.isLetterOrDigit() }?.uppercase()
            if (letter != null) Text(letter, style = gaya((side.value * 0.42f).sp, FontWeight.Bold, Warna.Redup))
        }
    }
}

/** Logo BFTX Video: layar putih dengan segitiga putar, sama dengan ikon aplikasinya. */
@Composable
fun Logo(side: Dp) {
    Box(Modifier.size(side).clip(RoundedCornerShape(side * 0.28f)).background(Warna.Aksen), contentAlignment = Alignment.Center) {
        Box(
            Modifier.size(side * 0.6f, side * 0.44f).clip(RoundedCornerShape(side * 0.11f)).background(Color.White),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Ikon.Putar, contentDescription = null, tint = Warna.Aksen, modifier = Modifier.size(side * 0.36f))
        }
    }
}

@Composable
fun Spinner(size: Dp = 28.dp, color: Color = Warna.Aksen) {
    CircularProgressIndicator(color = color, strokeWidth = if (size > 22.dp) 3.dp else 2.dp, modifier = Modifier.size(size))
}

/** Lingkaran berputar di tengah halaman yang belum ada isinya. */
@Composable
fun Busy(modifier: Modifier = Modifier) {
    Box(modifier.fillMaxWidth().padding(vertical = 56.dp), contentAlignment = Alignment.Center) { Spinner() }
}

/** Keterangan di tengah halaman, dengan judul dan tombol kalau perlu. */
@Composable
fun Note(
    text: String,
    modifier: Modifier = Modifier,
    title: String? = null,
    icon: ImageVector? = null,
    action: String? = null,
    onAction: () -> Unit = {},
) {
    Column(modifier.fillMaxWidth().padding(horizontal = 32.dp, vertical = 48.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = Warna.Samar, modifier = Modifier.size(44.dp))
            Spacer(Modifier.height(14.dp))
        }
        if (title != null) {
            Text(title, style = Gaya.JudulBagian, textAlign = TextAlign.Center)
            Spacer(Modifier.height(8.dp))
        }
        Text(text, style = Gaya.Biasa, textAlign = TextAlign.Center)
        if (action != null) {
            Spacer(Modifier.height(18.dp))
            Pill(action, onClick = onAction)
        }
    }
}

/** Isi yang gagal dimuat, dengan tombol untuk mencoba lagi. */
@Composable
fun Failure(text: String, failed: Load.Failed, modifier: Modifier = Modifier, onRetry: () -> Unit) {
    Note(if (failed.offline) OFFLINE else text, modifier, action = "Coba lagi", onAction = onRetry)
}

/** Judul bagian di dalam halaman. [action] tombol kecil di kanannya, atau [end] untuk isi yang lain. */
@Composable
fun SectionTitle(
    text: String,
    modifier: Modifier = Modifier,
    action: String? = null,
    end: @Composable () -> Unit = {},
    onAction: () -> Unit = {},
) {
    Row(
        modifier.fillMaxWidth().padding(start = TEPI, end = 6.dp, top = 24.dp, bottom = 4.dp).heightIn(min = 40.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text,
            style = Gaya.JudulBagian,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        if (action != null) TextButton(action, onClick = onAction)
        end()
    }
}

/** Tombol berupa tulisan saja. */
@Composable
fun TextButton(label: String, modifier: Modifier = Modifier, color: Color = Warna.AksenTeks, description: String = label, onClick: () -> Unit) {
    Box(
        modifier.clip(RoundedCornerShape(50)).clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = description }
            .heightIn(min = 40.dp).padding(horizontal = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(label, style = gaya(13.5.sp, FontWeight.SemiBold, color), maxLines = 1)
    }
}

enum class PillLook {
    /** Tombol utama, berwarna aksen. */
    FULL,

    /** Tombol biasa. */
    QUIET,

    /** Tombol biasa yang sedang menyala. */
    ON,
}

@Composable
fun Pill(
    label: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    look: PillLook = PillLook.FULL,
    description: String = label,
    bounce: Boolean = false,
    onClick: () -> Unit,
) {
    val back by animateColorAsState(
        when (look) {
            PillLook.FULL -> Warna.Aksen
            PillLook.QUIET -> LocalAlas.current
            PillLook.ON -> Warna.Aksen.copy(alpha = 0.18f)
        },
        tween(Gerak.WARNA),
        label = "latar tombol",
    )
    val ink = when (look) {
        PillLook.FULL -> Color.White
        PillLook.QUIET -> Warna.Teks
        PillLook.ON -> Warna.AksenTeks
    }
    Row(
        modifier
            .height(40.dp)
            .clip(RoundedCornerShape(50))
            .background(back)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = description }
            .padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            if (bounce) BouncyIcon(look == PillLook.ON, icon, null, ink, 19.dp) else Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(19.dp))
            Spacer(Modifier.width(7.dp))
        }
        Text(label, style = gaya(14.sp, FontWeight.SemiBold, ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Salah satu dari beberapa pilihan, berbentuk lonjong. */
@Composable
fun Chip(label: String, on: Boolean, modifier: Modifier = Modifier, icon: ImageVector? = null, onClick: () -> Unit) {
    val back by animateColorAsState(if (on) Warna.Aksen else LocalAlas.current, tween(Gerak.WARNA), label = "latar pilihan")
    val ink = if (on) Color.White else Warna.Teks
    Row(
        modifier
            .height(36.dp)
            .clip(RoundedCornerShape(50))
            .background(back)
            .selectable(selected = on, role = Role.Tab, onClick = onClick)
            .padding(horizontal = 15.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(17.dp))
            Spacer(Modifier.width(6.dp))
        }
        Text(label, style = gaya(13.5.sp, FontWeight.SemiBold, ink), maxLines = 1)
    }
}

/** Tombol bergambar ikon. Tempat sentuhnya selalu 48 dp. */
@Composable
fun IconTap(icon: ImageVector, description: String, modifier: Modifier = Modifier, tint: Color = Warna.Teks, size: Dp = 24.dp, onClick: () -> Unit) {
    IconButton(onClick = onClick, modifier = modifier) {
        Icon(icon, contentDescription = description, tint = tint, modifier = Modifier.size(size))
    }
}

/** Bilah atas halaman yang bukan halaman awal tab. */
@Composable
fun TopBar(vm: AppVm, title: String, modifier: Modifier = Modifier, actions: @Composable () -> Unit = {}) {
    Row(modifier.fillMaxWidth().height(56.dp).padding(start = 4.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconTap(Ikon.Kembali, "Kembali", tint = Warna.Kuat) { vm.back() }
        Text(
            title,
            style = gaya(19.sp, FontWeight.Bold, Warna.Kuat),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).padding(start = 4.dp).semantics { heading() },
        )
        actions()
    }
}

/** Bilah atas halaman awal tab: judulnya, dan foto akun atau tombol masuk di kanan. */
@Composable
fun RootBar(vm: AppVm, title: String, modifier: Modifier = Modifier, logo: Boolean = false) {
    Row(modifier.fillMaxWidth().height(60.dp).padding(start = TEPI, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (logo) {
            Logo(32.dp)
            Spacer(Modifier.width(10.dp))
        }
        Text(
            title,
            style = if (logo) gaya(20.sp, FontWeight.Bold, Warna.Kuat) else Gaya.Judul,
            maxLines = 1,
            modifier = Modifier.weight(1f).semantics { heading() },
        )
        AccountButton(vm)
    }
}

/** Foto akun, atau tombol gerigi selama belum masuk. Keduanya membuka Pengaturan. */
@Composable
private fun AccountButton(vm: AppVm) {
    val personal = vm.akun.personal
    IconButton(onClick = { vm.openSettings() }) {
        when {
            vm.akun.state == AccountState.Checking -> Spinner(22.dp)
            personal != null -> Avatar(
                personal.account.photo,
                personal.account.name,
                32.dp,
                Modifier.semantics { contentDescription = "Pengaturan dan akun ${personal.account.name}" },
            )
            else -> Icon(Ikon.Pengaturan, contentDescription = "Pengaturan dan akun", tint = Warna.Redup)
        }
    }
}

/** Menggulung [list] ke atas setiap kali tab yang sedang terbuka diketuk lagi. */
@Composable
fun TopOnTap(vm: AppVm, list: LazyListState) {
    var seen by remember { mutableIntStateOf(vm.tapped) }
    LaunchedEffect(vm.tapped) {
        if (seen != vm.tapped) {
            seen = vm.tapped
            list.animateScrollToItem(0)
        }
    }
}

/** Memanggil [onEnd] setiap kali gulungan mendekati akhir daftarnya, selama [more] masih ada. */
@Composable
fun MoreAtEnd(list: LazyListState, more: String?, onEnd: () -> Unit) {
    if (more == null) return
    LaunchedEffect(list, more) {
        snapshotFlow {
            val info = list.layoutInfo
            val last = info.visibleItemsInfo.lastOrNull()?.index ?: -1
            last >= 0 && last >= info.totalItemsCount - NEAR_END
        }.collect { if (it) onEnd() }
    }
}

/** Lanjutannya diminta saat tersisa sebanyak ini baris. */
private const val NEAR_END = 6

/** Menu yang terbuka dari tombol titik tiga. */
@Composable
fun Menu(expanded: Boolean, onDismiss: () -> Unit, content: @Composable () -> Unit) {
    DropdownMenu(expanded = expanded, onDismissRequest = onDismiss, shape = RoundedCornerShape(14.dp), containerColor = Warna.PermukaanTinggi) {
        content()
    }
}

@Composable
fun MenuItem(text: String, icon: ImageVector? = null, on: Boolean = false, onClick: () -> Unit) {
    DropdownMenuItem(
        text = { Text(text, style = gaya(14.5.sp, color = if (on) Warna.AksenTeks else Warna.Teks), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = icon?.let { { Icon(it, contentDescription = null, tint = if (on) Warna.AksenTeks else Warna.Redup, modifier = Modifier.size(20.dp)) } },
        trailingIcon = if (on && icon == null) ({ Icon(Ikon.Centang, contentDescription = "Dipilih", tint = Warna.AksenTeks, modifier = Modifier.size(18.dp)) }) else null,
        onClick = onClick,
    )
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

@Composable
fun Line(modifier: Modifier = Modifier) {
    HorizontalDivider(modifier, color = Warna.Garis)
}

/** Bisa diketuk, dengan [label] untuk pembaca layar. */
fun Modifier.ketuk(label: String, onClick: () -> Unit): Modifier = clip(RoundedCornerShape(6.dp)).clickable(onClickLabel = label, onClick = onClick)

/** Garis tipis di sekeliling sebuah kotak. */
fun Modifier.garis(corner: Dp): Modifier = border(1.dp, Warna.Garis, RoundedCornerShape(corner))
