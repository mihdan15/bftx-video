package site.bftx.video.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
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

// Judul tiap pengaturan. Dipakai di barisnya dan di hasil pencarian.
private const val GOOGLE = "Akun Google"
private const val QUALITY = "Kualitas video"
private const val MOBILE = "Batas di data seluler"
private const val SOUND = "Bahasa audio"
private const val LEAVING = "Saat aplikasi ditinggalkan"
private const val AUTOPLAY = "Lanjut ke video berikutnya"
private const val SUBTITLE = "Tampilkan subtitle"
private const val LOOK = "Tampilan subtitle"
private const val NEW_VIDEOS = "Beri tahu video baru"
private const val KEEP_HISTORY = "Catat video yang ditonton"
private const val WATCH_HISTORY = "Riwayat tontonan"
private const val SEARCH_HISTORY = "Riwayat pencarian"
private const val VERSION = "Versi"
private const val CHECK_UPDATES = "Beri tahu kalau ada versi baru"
private const val SOURCE = "Kode sumber dan lisensi"

/** Satu bagian Pengaturan. Nama dan urutannya sama dengan versi Windows. */
enum class Bagian(val title: String) {
    ACCOUNT(GOOGLE),
    PLAYBACK("Pemutaran"),
    CAPTIONS("Subtitle"),
    NOTIFY("Notifikasi"),
    DATA("Data"),
    ABOUT("Tentang"),
    ;

    val icon: ImageVector
        get() = when (this) {
            ACCOUNT -> Ikon.Orang
            PLAYBACK -> Ikon.Putar
            CAPTIONS -> Ikon.Subtitel
            NOTIFY -> Ikon.Lonceng
            DATA -> Ikon.Folder
            ABOUT -> Ikon.Info
        }

    companion object {
        /** Bagian-bagian di daftar Pengaturan, menurut kelompoknya. */
        val GROUPS = listOf(
            "Akun" to listOf(ACCOUNT),
            "Menonton" to listOf(PLAYBACK, CAPTIONS, NOTIFY),
            "Aplikasi" to listOf(DATA, ABOUT),
        )
    }
}

/**
 * Pengaturan yang bisa dicari. [title] judul barisnya, dan [more] kata lain yang mungkin diketik
 * orang untuk mencarinya.
 */
data class SettingEntry(val section: Bagian, val title: String, val more: String)

private val ENTRIES = listOf(
    SettingEntry(Bagian.ACCOUNT, GOOGLE, "masuk login keluar logout youtube"),
    SettingEntry(Bagian.PLAYBACK, QUALITY, "resolusi otomatis 1080p 720p 480p 360p 240p hd"),
    SettingEntry(Bagian.PLAYBACK, MOBILE, "kuota hemat paket internet"),
    SettingEntry(Bagian.PLAYBACK, SOUND, "suara dub asli indonesia inggris"),
    SettingEntry(Bagian.PLAYBACK, LEAVING, "gambar kecil latar belakang layar mati suara popup headset"),
    SettingEntry(Bagian.PLAYBACK, AUTOPLAY, "autoplay otomatis"),
    SettingEntry(Bagian.CAPTIONS, SUBTITLE, "cc teks"),
    SettingEntry(Bagian.CAPTIONS, LOOK, "ukuran huruf font warna latar tepi letak"),
    SettingEntry(Bagian.NOTIFY, NEW_VIDEOS, "langganan kanal lonceng unggahan"),
    SettingEntry(Bagian.DATA, KEEP_HISTORY, "riwayat"),
    SettingEntry(Bagian.DATA, WATCH_HISTORY, "hapus"),
    SettingEntry(Bagian.DATA, SEARCH_HISTORY, "hapus cari"),
    SettingEntry(Bagian.ABOUT, VERSION, "update pembaruan unduh cek baru"),
    SettingEntry(Bagian.ABOUT, CHECK_UPDATES, "update pembaruan notifikasi"),
    SettingEntry(Bagian.ABOUT, SOURCE, "github gpl situs"),
)

/** Pengaturan yang cocok dengan [query]: semua katanya ada di judul, kata lain, atau nama bagiannya. */
fun findSettings(query: String): List<SettingEntry> {
    val words = query.lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
    if (words.isEmpty()) return emptyList()
    return ENTRIES.filter { entry ->
        val all = "${entry.title} ${entry.more} ${entry.section.title}".lowercase()
        words.all { it in all }
    }
}

/** Isi kolom cari, dan judul baris yang dipilih dari hasilnya. Tepi baris itu menyala sebentar. */
@Stable
private class Finder {
    var query by mutableStateOf("")
    var marked by mutableStateOf<String?>(null)
}

private val SUDUT = 16.dp

/** Lama tepi baris hasil pencarian menyala, dalam milidetik. */
private const val MARK_SHOWN = 1_800

/** Mulai dari lebar ini Pengaturan berupa jendela di tengah, dengan daftar bagian di kirinya. */
private val LEBAR = 640.dp

/**
 * Pengaturan di atas halaman yang sedang dibuka: lembar yang naik dari bawah di HP, dan jendela di
 * tengah di layar lebar. Tertutup dengan tombol kembali, tombol silang, atau ketukan di luarnya.
 * Tiap pengaturan langsung berlaku.
 */
@Composable
fun SettingsLayer(vm: AppVm) {
    val open = vm.inSettings
    val finder = remember { Finder() }
    LaunchedEffect(open) {
        if (open) return@LaunchedEffect
        delay(Gerak.LEMBAR.toLong())
        finder.query = ""
        finder.marked = null
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val wide = maxWidth >= LEBAR
        BackHandler(enabled = open && !vm.signingIn) {
            when {
                finder.query.isNotEmpty() && (wide || vm.section == null) -> finder.query = ""
                // Di jendela lebar daftarnya selalu terlihat.
                vm.section != null && !wide -> vm.openSection(null)
                else -> vm.closeSettings()
            }
        }
        AnimatedVisibility(open, enter = fadeIn(tween(Gerak.HALAMAN)), exit = fadeOut(tween(Gerak.LEMBAR))) {
            Box(
                Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.6f))
                    .clickable(interactionSource = null, indication = null, onClickLabel = "Tutup pengaturan", onClick = vm::closeSettings),
            )
        }
        AnimatedVisibility(
            open,
            modifier = Modifier.align(if (wide) Alignment.Center else Alignment.BottomCenter),
            enter = fadeIn(tween(Gerak.HILANG)) + slideInVertically(tween(Gerak.LEMBAR)) { if (wide) it / 12 else it },
            exit = fadeOut(tween(if (wide) Gerak.HILANG else Gerak.LEMBAR)) + slideOutVertically(tween(Gerak.LEMBAR)) { if (wide) it / 12 else it },
        ) {
            CompositionLocalProvider(LocalAlas provides Warna.PermukaanTinggi) {
                if (wide) Dialog(vm, vm.section ?: Bagian.ACCOUNT, finder) else Sheet(vm, finder)
            }
        }
    }
}

/** Ketukan di sela-sela isinya tidak menembus ke halaman di bawahnya. */
private fun Modifier.tahan(): Modifier = pointerInput(Unit) { detectTapGestures {} }

/** Lembar untuk layar HP: daftar bagian, lalu isi bagian yang dipilih menggantikannya. */
@Composable
private fun Sheet(vm: AppVm, finder: Finder) {
    // Lembar bisa ditutup dengan menarik kepalanya ke bawah.
    var pulled by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(vm.inSettings) { if (vm.inSettings) pulled = 0f }
    val list = rememberScrollState()
    Column(
        Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .padding(top = 10.dp)
            .graphicsLayer { translationY = pulled }
            .clip(RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp))
            .background(Warna.Panel)
            .tahan()
            .semantics { paneTitle = "Pengaturan" },
    ) {
        Column(
            Modifier.fillMaxWidth().draggable(
                state = rememberDraggableState { pulled = (pulled + it).coerceAtLeast(0f) },
                orientation = Orientation.Vertical,
                onDragStopped = { speed ->
                    if (speed > 1_400f || (pulled > 320f && speed > -200f)) {
                        vm.closeSettings()
                    } else {
                        animate(pulled, 0f, animationSpec = tween(Gerak.HILANG)) { value, _ -> pulled = value }
                    }
                },
            ),
        ) {
            Box(
                Modifier.align(Alignment.CenterHorizontally).padding(top = 9.dp).size(36.dp, 4.dp)
                    .clip(RoundedCornerShape(50)).background(Warna.Samar.copy(alpha = 0.6f)),
            )
            Header(vm, vm.section, onUp = { vm.openSection(null) })
        }
        AnimatedContent(
            targetState = vm.section,
            transitionSpec = {
                val side = if (targetState == null) -1 else 1
                (fadeIn(tween(Gerak.HALAMAN)) + slideInHorizontally(tween(Gerak.HALAMAN)) { side * it / 8 }) togetherWith
                    (fadeOut(tween(Gerak.HILANG)) + slideOutHorizontally(tween(Gerak.HILANG)) { -side * it / 8 })
            },
            label = "bagian pengaturan",
            modifier = Modifier.weight(1f).fillMaxWidth(),
        ) { shown ->
            Column(
                Modifier
                    .fillMaxSize()
                    .imePadding()
                    .verticalScroll(if (shown == null) list else rememberScrollState())
                    .padding(start = TEPI, end = TEPI, top = 4.dp, bottom = 20.dp)
                    .navigationBarsPadding(),
            ) {
                if (shown == null) Sections(vm, finder) else Body(vm, shown, finder)
            }
        }
    }
}

/** Jendela untuk layar lebar: daftar bagian di kiri, isinya di kanan. */
@Composable
private fun Dialog(vm: AppVm, section: Bagian, finder: Finder) {
    val shape = RoundedCornerShape(22.dp)
    Row(
        Modifier
            .safeDrawingPadding()
            .padding(horizontal = 24.dp, vertical = 16.dp)
            .size(880.dp, 640.dp)
            .clip(shape)
            .background(Warna.Panel)
            .border(1.dp, Warna.Garis, shape)
            .tahan()
            .semantics { paneTitle = "Pengaturan" },
    ) {
        Column(
            Modifier.width(264.dp).fillMaxHeight().background(Warna.Latar).verticalScroll(rememberScrollState()).padding(14.dp),
        ) { SideList(vm, section, finder) }
        Column(Modifier.weight(1f).fillMaxHeight()) {
            Header(vm, section, onUp = null)
            AnimatedContent(
                targetState = section,
                transitionSpec = {
                    (fadeIn(tween(Gerak.HALAMAN)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 40 }) togetherWith fadeOut(tween(Gerak.HILANG))
                },
                label = "bagian pengaturan",
                modifier = Modifier.weight(1f).fillMaxWidth(),
            ) { shown ->
                Column(
                    Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 20.dp),
                ) { Body(vm, shown, finder) }
            }
        }
    }
}

/** Nama bagian yang terbuka, tombol ke daftarnya kalau [onUp] ada, dan tombol tutup. */
@Composable
private fun Header(vm: AppVm, section: Bagian?, onUp: (() -> Unit)?) {
    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (section != null && onUp != null) {
            IconTap(Ikon.Kembali, "Kembali ke daftar pengaturan", tint = Warna.Kuat, onClick = onUp)
        } else {
            Spacer(Modifier.width(if (onUp == null) 14.dp else 12.dp))
        }
        Text(
            section?.title ?: "Pengaturan",
            style = Gaya.JudulBagian,
            modifier = Modifier.weight(1f).padding(start = 4.dp).semantics { heading() },
        )
        IconTap(Ikon.Tutup, "Tutup pengaturan", tint = Warna.Redup) { vm.closeSettings() }
    }
}

/** Kolom untuk mencari pengaturan. Enter membuka hasil pertama. */
@Composable
private fun SearchField(finder: Finder, onFirst: () -> Unit) {
    BasicTextField(
        value = finder.query,
        onValueChange = { finder.query = it },
        singleLine = true,
        textStyle = gaya(15.sp),
        cursorBrush = SolidColor(Warna.AksenTeks),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { onFirst() }),
        modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Cari pengaturan" },
        decorationBox = { field ->
            Row(
                Modifier.height(48.dp).clip(RoundedCornerShape(14.dp)).background(Warna.Permukaan).padding(start = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Ikon.Cari, contentDescription = null, tint = Warna.Redup, modifier = Modifier.size(20.dp))
                Box(Modifier.weight(1f).padding(horizontal = 10.dp)) {
                    if (finder.query.isEmpty()) Text("Cari pengaturan", style = gaya(15.sp, color = Warna.Samar))
                    field()
                }
                if (finder.query.isNotEmpty()) IconTap(Ikon.Tutup, "Kosongkan pencarian", tint = Warna.Redup, size = 20.dp) { finder.query = "" }
            }
        },
    )
}

/** Kolom cari dan hasilnya. [content] tampil selama belum ada yang dicari. */
@Composable
private fun Searchable(vm: AppVm, finder: Finder, content: @Composable () -> Unit) {
    val focus = LocalFocusManager.current
    val found = findSettings(finder.query)
    val pick = { entry: SettingEntry ->
        focus.clearFocus()
        finder.marked = entry.title
        vm.openSection(entry.section)
    }
    SearchField(finder) { found.firstOrNull()?.let(pick) }
    if (finder.query.isBlank()) return content()
    Spacer(Modifier.height(10.dp))
    if (found.isEmpty()) {
        Text(
            "Tidak ada pengaturan yang cocok dengan \"${finder.query.trim()}\".",
            style = Gaya.Biasa,
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 8.dp),
        )
    }
    for (entry in found) {
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { pick(entry) }
                .padding(horizontal = 10.dp, vertical = 9.dp),
        ) {
            Text(entry.title, style = Gaya.Utama)
            Text(entry.section.title, style = Gaya.Kecil)
        }
    }
}

/** Daftar bagian di lembar HP. Tiap baris menyebut setelannya sekarang. */
@Composable
private fun Sections(vm: AppVm, finder: Finder) {
    Searchable(vm, finder) {
        for ((group, sections) in Bagian.GROUPS) {
            Text(
                group,
                style = gaya(13.sp, FontWeight.SemiBold, Warna.Redup),
                modifier = Modifier.padding(start = 6.dp, top = 18.dp, bottom = 8.dp).semantics { heading() },
            )
            Column(Modifier.kartu()) {
                sections.forEachIndexed { index, section ->
                    if (index > 0) Box(Modifier.fillMaxWidth().padding(start = 54.dp).height(1.dp).background(Warna.PermukaanTinggi))
                    Row(
                        Modifier.fillMaxWidth().clickable(role = Role.Button) { vm.openSection(section) }.padding(horizontal = 16.dp, vertical = 13.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(section.icon, contentDescription = null, tint = Warna.AksenTeks, modifier = Modifier.size(22.dp))
                        Column(Modifier.weight(1f).padding(horizontal = 16.dp)) {
                            Text(section.title, style = Gaya.Utama)
                            Text(summary(vm, section), style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Icon(Ikon.Kanan, contentDescription = null, tint = Warna.Samar, modifier = Modifier.size(20.dp))
                    }
                }
            }
        }
    }
}

/** Daftar bagian di sisi kiri jendela lebar. */
@Composable
private fun SideList(vm: AppVm, active: Bagian, finder: Finder) {
    Searchable(vm, finder) {
        for ((group, sections) in Bagian.GROUPS) {
            Text(group, style = gaya(12.sp, FontWeight.SemiBold, Warna.Samar), modifier = Modifier.padding(start = 10.dp, top = 14.dp, bottom = 4.dp))
            for (section in sections) {
                val on = section == active
                val ink = if (on) Warna.Kuat else Warna.Redup
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(11.dp))
                        .background(if (on) Warna.Aksen.copy(alpha = 0.2f) else Color.Transparent)
                        .selectable(selected = on, role = Role.Tab) {
                            finder.marked = null
                            vm.openSection(section)
                        }
                        .heightIn(min = 44.dp)
                        .padding(horizontal = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(section.icon, contentDescription = null, tint = ink, modifier = Modifier.size(19.dp))
                    Text(
                        section.title,
                        style = gaya(14.sp, if (on) FontWeight.SemiBold else FontWeight.Normal, ink),
                        modifier = Modifier.padding(start = 12.dp),
                    )
                }
            }
        }
    }
}

/** Setelan sebuah bagian sekarang, dalam beberapa kata. */
@Composable
private fun summary(vm: AppVm, section: Bagian): String {
    val settings = vm.settings
    return when (section) {
        Bagian.ACCOUNT -> when (val state = vm.akun.state) {
            is AccountState.SignedIn -> state.personal.account.name
            AccountState.Opening, AccountState.Checking -> "Memeriksa akun"
            AccountState.SignedOut -> "Belum masuk"
            AccountState.Expired -> "Sesi akunnya sudah habis"
            is AccountState.Failed -> "Masuk belum berhasil"
        }
        Bagian.PLAYBACK -> {
            val quality = settings.quality?.let { "Kualitas ${it}p" } ?: "Kualitas otomatis"
            "$quality, audio ${settings.sound?.name ?: "asli"}"
        }
        Bagian.CAPTIONS -> if (settings.captions) "Tampil kalau videonya punya" else "Mati"
        Bagian.NOTIFY -> {
            val ringing = vm.lists.channels.distinctBy { it.id }.count { settings.rings(it.id) }
            when {
                settings.notify -> "Menyala untuk kanal langganan"
                ringing > 0 -> "Menyala untuk $ringing kanal"
                else -> "Mati"
            }
        }
        Bagian.DATA -> {
            val count = vm.library.history.size
            when {
                !settings.keepHistory -> "Riwayat tidak dicatat"
                count == 0 -> "Riwayat masih kosong"
                else -> "$count video di riwayat"
            }
        }
        Bagian.ABOUT -> when (val update = vm.update) {
            is UpdateState.Newer -> "Versi ${update.version} sudah bisa diunduh"
            else -> "$VERSION ${VideoApp.version(LocalContext.current)}"
        }
    }
}

@Composable
private fun Body(vm: AppVm, section: Bagian, finder: Finder) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        when (section) {
            Bagian.ACCOUNT -> Column(Modifier.fillMaxWidth().mark(GOOGLE, finder).padding(6.dp)) { AccountAbout(vm) }
            Bagian.PLAYBACK -> Playback(vm, finder)
            Bagian.CAPTIONS -> Captions(vm, finder)
            Bagian.NOTIFY -> {
                val settings = vm.settings
                SwitchRow(NEW_VIDEOS, notifyAbout(settings, vm.lists.channels), settings.notify, finder, rememberRinging(vm, vm::setNotify))
                if (settings.notify || settings.bells.containsValue(true)) NotAllowed(vm, Modifier.padding(horizontal = 4.dp))
            }
            Bagian.DATA -> Data(vm, finder)
            Bagian.ABOUT -> About(vm, finder)
        }
    }
}

/** Baris [title] yang baru dipilih dari pencarian: digulung sampai terlihat, dan tepinya menyala sebentar. */
@Composable
private fun Modifier.mark(title: String, finder: Finder): Modifier {
    if (finder.marked != title) return this
    val view = remember { BringIntoViewRequester() }
    val glow = remember { Animatable(1f) }
    LaunchedEffect(Unit) {
        // Isi bagiannya masuk dulu.
        delay(Gerak.HALAMAN.toLong())
        view.bringIntoView()
        glow.animateTo(0f, tween(MARK_SHOWN, easing = LinearEasing))
        finder.marked = null
    }
    return bringIntoViewRequester(view).drawWithContent {
        drawContent()
        val alpha = (glow.value * 2f).coerceAtMost(1f)
        drawRoundRect(Warna.AksenTeks.copy(alpha = alpha), cornerRadius = CornerRadius(SUDUT.toPx()), style = Stroke(2.dp.toPx()))
    }
}

/** Kotak sebuah pengaturan. */
private fun Modifier.kartu(): Modifier = clip(RoundedCornerShape(SUDUT)).background(Warna.Permukaan)

/** Judul dan keterangan sebuah pengaturan di kiri, [control] di kanan. */
@Composable
private fun Setting(title: String, detail: String, modifier: Modifier, control: @Composable () -> Unit) {
    Row(
        modifier.fillMaxWidth().heightIn(min = 60.dp).padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, style = Gaya.Utama)
            Text(detail, style = Gaya.Kecil, modifier = Modifier.padding(top = 2.dp))
        }
        control()
    }
}

@Composable
private fun SwitchRow(title: String, detail: String, on: Boolean, finder: Finder, onChange: (Boolean) -> Unit) {
    Setting(title, detail, Modifier.mark(title, finder).kartu().toggleable(on, role = Role.Switch, onValueChange = onChange)) {
        Switch(
            checked = on,
            onCheckedChange = null,
            colors = SwitchDefaults.colors(
                checkedThumbColor = Color.White,
                checkedTrackColor = Warna.Aksen,
                checkedBorderColor = Warna.Aksen,
                uncheckedThumbColor = Warna.Redup,
                uncheckedTrackColor = Warna.Panel,
                uncheckedBorderColor = Warna.Samar,
            ),
        )
    }
}

/** Kotak pengaturan yang isinya lebih dari satu baris. */
@Composable
private fun Card(title: String, finder: Finder, content: @Composable () -> Unit) {
    Column(Modifier.mark(title, finder).kartu().fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp)) {
        Text(title, style = Gaya.Utama)
        content()
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T> Choice(title: String, detail: String, choices: List<Pair<T, String>>, chosen: T, finder: Finder, onChoose: (T) -> Unit) {
    Card(title, finder) {
        Text(detail, style = Gaya.Kecil, modifier = Modifier.padding(top = 2.dp, bottom = 12.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for ((value, label) in choices) Chip(label, on = value == chosen) { onChoose(value) }
        }
    }
}

@Composable
private fun Playback(vm: AppVm, finder: Finder) {
    val settings = vm.settings
    Choice(
        QUALITY,
        "Otomatis mengikuti kecepatan internet dan besar gambar di layar. Paling tinggi 1080p.",
        listOf(null to "Otomatis") + Quality.CHOICES.map { it to "${it}p" },
        settings.quality,
        finder,
    ) { choice -> vm.store.update { it.copy(quality = choice) } }
    Choice(
        MOBILE,
        "Berlaku untuk kualitas otomatis.",
        listOf(null to "Tanpa batas") + listOf(720, 480, 360, 240).map { it to "${it}p" },
        settings.mobileCap,
        finder,
    ) { choice -> vm.store.update { it.copy(mobileCap = choice) } }
    val dub = settings.sound?.let { Bahasa.base(it.language) }
    val sounds = listOf("id" to "Indonesia", "en" to "Inggris")
    // Bahasa lain yang pernah dipilih saat menonton ikut ditawarkan.
    val own = settings.sound?.let { dub to it.name }.takeIf { sounds.none { (code) -> code == dub } }
    Choice(
        SOUND,
        "Dub dalam bahasa ini diputar kalau videonya punya. Video lain tetap memakai suara asli.",
        listOf(null to "Asli") + sounds + listOfNotNull(own),
        dub,
        finder,
    ) { choice ->
        val name = sounds.firstOrNull { (code) -> code == choice }?.second
        vm.store.update { if (choice == dub) it else it.copy(sound = name?.let { SoundChoice(choice.orEmpty(), name) }) }
    }
    Choice(
        LEAVING,
        when (settings.leaving) {
            Leaving.PICTURE -> "Videonya mengecil di atas aplikasi lain. Ketuk lalu pilih ikon headset untuk suaranya saja. " +
                "Kalau layarnya dimatikan, suaranya tetap berjalan."
            Leaving.SOUND -> "Suaranya tetap berjalan tanpa gambar."
            Leaving.PAUSE -> "Videonya berhenti sampai aplikasi dibuka lagi."
        },
        Leaving.entries.map { it to it.label },
        settings.leaving,
        finder,
    ) { choice -> vm.store.update { it.copy(leaving = choice) } }
    SwitchRow(AUTOPLAY, "Setelah video selesai, video berikutnya di antrean atau video terkait diputar.", settings.autoplay, finder) { on ->
        vm.store.update { it.copy(autoplay = on) }
    }
}

@Composable
private fun Captions(vm: AppVm, finder: Finder) {
    val settings = vm.settings
    SwitchRow(SUBTITLE, "Dipakai kalau videonya punya subtitle. Bahasanya bisa dipilih saat menonton.", settings.captions, finder) { on ->
        vm.store.update { it.copy(captions = on) }
    }
    Card(LOOK, finder) {
        LookPreview(settings.captionLook, Modifier.padding(top = 12.dp).height(150.dp))
        LookOptions(settings.captionLook, Modifier.padding(top = 8.dp)) { look -> vm.store.update { it.copy(captionLook = look) } }
        if (settings.captionLook != CaptionLook()) {
            Pill("Kembalikan seperti semula", Modifier.padding(top = 10.dp), icon = Ikon.Ulangi, look = PillLook.QUIET) {
                vm.store.update { it.copy(captionLook = CaptionLook()) }
            }
        }
    }
}

@Composable
private fun Data(vm: AppVm, finder: Finder) {
    var asking by remember { mutableStateOf(false) }
    val settings = vm.settings
    SwitchRow(
        KEEP_HISTORY,
        "Dipakai untuk melanjutkan video yang belum selesai dan untuk saran di beranda. Hanya disimpan di HP ini.",
        settings.keepHistory,
        finder,
    ) { on -> vm.store.update { it.copy(keepHistory = on) } }
    val videos = vm.library.history.size
    Setting(
        WATCH_HISTORY,
        if (videos > 0) "$videos video di HP ini." else "Belum ada video yang dicatat.",
        Modifier.mark(WATCH_HISTORY, finder).kartu(),
    ) { if (videos > 0) Pill("Hapus", look = PillLook.QUIET, description = "Hapus riwayat tontonan") { asking = true } }
    val words = vm.library.searches.size
    Setting(
        SEARCH_HISTORY,
        if (words > 0) "$words pencarian terakhir, tampil di bawah kolom cari." else "Belum ada pencarian yang dicatat.",
        Modifier.mark(SEARCH_HISTORY, finder).kartu(),
    ) {
        if (words > 0) {
            Pill("Hapus", look = PillLook.QUIET, description = "Hapus riwayat pencarian") {
                vm.store.clearSearches()
                vm.say("Riwayat pencarian dihapus")
            }
        }
    }
    Text(
        "Koleksi, pengaturan, dan sesi akun disimpan di HP ini. Tidak ada yang dikirim ke BFTX.",
        style = Gaya.Kecil,
        modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp),
    )
    if (asking) ClearHistory(vm) { asking = false }
}

@Composable
private fun About(vm: AppVm, finder: Finder) {
    val context = LocalContext.current
    Row(Modifier.padding(start = 2.dp, top = 4.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Logo(52.dp)
        Column(Modifier.padding(start = 14.dp)) {
            Text("BFTX Video", style = Gaya.JudulBagian)
            Text("Aplikasi menonton YouTube untuk Windows dan Android.", style = Gaya.Kecil)
        }
    }
    Version(vm, finder)
    SwitchRow(CHECK_UPDATES, "Sekali sehari aplikasi melihat nomor versi terbaru di GitHub.", vm.settings.checkUpdates, finder) { on ->
        vm.store.update { it.copy(checkUpdates = on) }
    }
    Text(
        SOURCE,
        style = gaya(15.sp, FontWeight.SemiBold, Warna.Kuat),
        modifier = Modifier.padding(top = 8.dp).mark(SOURCE, finder).padding(horizontal = 4.dp, vertical = 2.dp).semantics { heading() },
    )
    Text(
        "Kode sumbernya terbuka dengan lisensi GNU GPL versi 3 atau yang lebih baru. BFTX Video dibuat sendiri dan tidak didukung YouTube atau Google.",
        style = Gaya.Biasa,
        modifier = Modifier.padding(horizontal = 4.dp),
    )
    Row(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Pill("Buka GitHub", look = PillLook.QUIET, description = "Buka halaman BFTX Video di GitHub") { vm.openOutside(context, KODE) }
        Pill("Buka situs", look = PillLook.QUIET, description = "Buka situs BFTX Video") { vm.openOutside(context, SITUS) }
    }
}

/** Versi yang terpasang, dan apakah ada yang lebih baru. */
@Composable
private fun Version(vm: AppVm, finder: Finder) {
    val context = LocalContext.current
    val (text, button) = when (val update = vm.update) {
        UpdateState.Unknown -> {
            val checked = vm.settings.updateChecked
            val ago = relative(checked, AppVm.now()).lowercase()
            (if (checked == 0L) "Versi baru belum pernah dicek." else "Versi baru terakhir dicek $ago.") to "Cek versi baru"
        }
        UpdateState.Checking -> "Mencari versi baru di GitHub." to "Cek versi baru"
        UpdateState.Latest -> "Ini versi terbaru." to "Cek lagi"
        UpdateState.Failed -> "Versi baru tidak bisa dicek. Periksa sambungan internet." to "Cek lagi"
        is UpdateState.Newer -> "Versi ${update.version} sudah bisa diunduh." to "Buka halaman unduhan"
    }
    val newer = vm.update is UpdateState.Newer
    Column(Modifier.mark(VERSION, finder).kartu().fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp)) {
        Text("$VERSION ${VideoApp.version(context)}", style = Gaya.Utama)
        Text(text, style = Gaya.Kecil, modifier = Modifier.padding(top = 2.dp, bottom = 12.dp))
        Pill(button, look = if (newer) PillLook.FULL else PillLook.QUIET) {
            if (newer) vm.openOutside(context, SITUS) else vm.checkUpdate()
        }
    }
}
