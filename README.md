# BFTX Video

Aplikasi menonton YouTube untuk Windows dan Android. Mesinnya ditulis dengan Rust. Bisa dipakai tanpa akun, atau masuk dengan akun Google.

Versi 0.5.2, 27 Desember 2026.

## Unduh

Unduh di [video.bftx.site](https://video.bftx.site) atau di halaman [Releases](https://github.com/mihdan15/bftx-video/releases).

Untuk Windows 10 dan 11:

- `bftx-video-0.5.2-windows-x64-setup.exe`: installer. Aplikasinya dipasang untuk akun Windows yang sedang dipakai, tanpa izin administrator. Koleksi dan pengaturan disimpan di `%APPDATA%\BFTX Video`.
- `bftx-video-0.5.2-windows-x64-portabel.zip`: versi portabel, tidak perlu dipasang. Ekstrak lalu jalankan `bftx-video.exe`. Koleksi dan pengaturan disimpan di folder `data` di sebelah exe, jadi bisa dibawa di flashdisk.

Untuk Android 8.0 ke atas:

- `bftx-video-0.5.2-android-arm64.apk`: untuk hampir semua HP.
- `bftx-video-0.5.2-android-armv7.apk`: untuk HP lama atau HP 32 bit.
- `bftx-video-0.5.2-android-x86_64.apk`: untuk emulator dan sebagian Chromebook.

Installer dan exe-nya belum ditandatangani sertifikat penerbit, jadi Windows SmartScreen bisa memperingatkan saat pertama dibuka. Di luar mode portabel, aplikasi membuat pintasan BFTX Video di menu Start supaya kontrol media Windows mengenali namanya dan notifikasinya bisa tampil. Pintasan itu bisa dimatikan di Pengaturan. APK-nya tidak dari Play Store, jadi Android meminta izin memasang aplikasi dari browser atau pengelola berkas. `SHA256SUMS.txt` berisi sidik SHA-256 berkas rilis.

## Fitur

- Beranda dengan spanduk dan rak bergambar: video yang belum selesai ditonton, unggahan terbaru dari kanal langganan, saran dari tontonan terakhir, video klip, game, berita, Shorts, live, olahraga, dan playlist musik.
- Setelah masuk dengan akun Google, berandanya berisi rekomendasi akun itu, dan langganan, Tonton nanti, video disukai, playlist, serta riwayat YouTube tampil di aplikasi. Tombol suka, langganan, dan simpan ikut mengubah akunnya.
- Halaman Musik, Game, Berita, Olahraga, dan Live, dan halaman kanal dengan tab Video, Shorts, Live, dan Playlist.
- Pencarian video, kanal, dan playlist dengan saran, riwayat cari, dan saringan. Tautan YouTube yang ditempel di kolom cari langsung dibuka.
- Halaman tonton dengan bab, pratinjau di batang posisi, keterangan, komentar, dan video terkait. Kualitasnya sampai 1080p, dipilih otomatis menurut internet dan kemampuan komputernya atau dikunci, dan kecepatan putarnya bisa diubah.
- Shorts diputar satu per satu di halamannya sendiri. Geser ke atas di HP, atau putar roda tetikus di Windows, untuk pindah ke Shorts berikutnya.
- Video yang punya dub diputar dengan suara aslinya. Bahasa lain dipilih di menu setelan video atau di Pengaturan.
- Subtitle dengan ukuran, warna, latar, tepi huruf, dan letak yang bisa diatur.
- Antrean, playlist yang bisa diputar berurutan atau diacak, video berikutnya yang terputar sendiri, dan satu video yang diulang terus.
- Timer tidur 15 menit sampai 2 jam, atau sampai videonya selesai.
- Video baru dari kanal langganan bisa diberitahukan, untuk semua kanal atau yang loncengnya dinyalakan. Di Windows kanalnya diperiksa selama aplikasinya terbuka, di Android juga saat aplikasinya ditutup.
- Video mengecil ke pojok saat halaman lain dibuka, bisa digeser ke mana saja di dalam jendela, dan tetap jalan saat jendela dikecilkan ke bilah tugas.
- Di Android, video kecilnya pindah ke atas aplikasi lain saat aplikasinya ditinggalkan. Tombol headset di sana menutup gambarnya tanpa menghentikan suaranya, dan suaranya juga tetap jalan saat layar dimatikan. Di Pengaturan bisa dipilih supaya langsung suaranya saja, atau dijeda. Layar penuhnya juga bisa dibuka dengan merenggangkan dua jari di video.
- Tanpa akun, langganan, Tonton nanti, video disukai, dan playlist tersimpan disimpan di komputer atau HP. Video dilanjutkan dari posisi terakhirnya.
- Tombol media di papan ketik, kontrol media Windows, kontrol di notifikasi Android, dan pintasan papan ketik seperti di situs YouTube. Daftar pintasannya ada di Pengaturan.

## Membangun

Versi Windows butuh Rust stable untuk `x86_64-pc-windows-msvc` dan Microsoft C++ Build Tools. Hasilnya `target\release\bftx-video.exe`, satu berkas yang bisa disalin ke komputer lain tanpa memasang apa pun.

```powershell
cargo build --release -p bftx-video-app
```

Installer dibuat dari exe itu dengan [Inno Setup](https://jrsoftware.org/isinfo.php) 7, juga ke `target\release`:

```powershell
ISCC.exe windows\pasang.iss
```

Versi Android (8.0 ke atas) butuh JDK 17, Android SDK 36 dengan NDK r29, Gradle 8.14, dan Rust dengan target Android serta cargo-ndk. Skrip `android\bangun.ps1` mencari alat itu di folder `.tools` di sebelah folder repo, lalu membangun satu APK rilis per jenis prosesor ke `android\app\build\outputs\apk\release`. APK ditandatangani dengan kunci yang disebut di `android\keystore.properties`, yang tidak masuk git. Tanpa berkas itu dipakai kunci debug.

```powershell
cd android; .\bangun.ps1
```

Uji otomatis, tanpa jaringan dan tanpa suara:

```powershell
cargo test --workspace
```

```powershell
cd android; .\bangun.ps1 ":app:testDebugUnitTest"
```

Tiga program kecil memeriksa bagian yang butuh YouTube, juga tanpa suara. `intip` menulis apa yang terbaca dari halaman YouTube, `putar` memeriksa pemutarnya, dan `jendela` menjalankan aplikasi lengkap di luar layar lalu memotretnya. Cara pakainya tertulis di awal berkas masing-masing.

```powershell
cargo run -p bftx-video-core --example intip -- topik
```

## Cara kerja

- `crates/core` membaca halaman, pencarian, dan komentar dari API yang juga dipakai situs YouTube, dan meminta alamat video sebagai klien visionOS, atau klien YouTube Create untuk video anak. Jawabannya berupa daftar HLS, yang ditulis ulang supaya diterima pemutar bawaan Windows.
- `crates/app` adalah jendela Windows, disusun dengan egui dan digambar lewat Direct3D 11, juga di kartu grafis lama yang hanya mengenal DirectX 10. Pemutar Windows mendekode H.264, lalu gambarnya dipindahkan ke jendela lewat tekstur bersama.
- `android/` adalah aplikasi Android dengan Jetpack Compose dan Media3. Ia memakai mesin yang sama lewat `crates/android`.
- Masuknya di halaman Google sendiri, lewat WebView2 di Windows dan WebView di Android. Yang disimpan hanya kuki sesi YouTube, dan dihapus saat keluar. Di Windows kukinya dienkripsi untuk akun yang sedang dipakai, di Android dengan kunci dari Android Keystore. Pencarian dan pemutaran video selalu tanpa akun.
- `windows` berisi skrip installer dan gambarnya.
- `web` adalah situs unduhannya, berkas statis tanpa langkah pembangunan. Gambar layarnya dibuat uji `potret_situs`, dan yang di HP oleh adegan `situs` di `PotretTest`.

## Lisensi

BFTX Video berlisensi GNU GPL versi 3 atau yang lebih baru (GPL-3.0-or-later). Teksnya ada di `LICENSE`. Sebagian kodenya diambil dari BFTX Musik, yang berlisensi sama. Angka pengenal klien YouTube dibaca dari kode sumber yt-dlp (Unlicense). Font Plus Jakarta Sans berlisensi SIL Open Font License 1.1. Film di gambar layar situsnya dibuat Blender Foundation (studio.blender.org) dan berlisensi CC BY 4.0 atau CC BY 3.0. Judul per lisensi ada di kaki halaman `web/index.html`.

BFTX Video bukan buatan YouTube atau Google.
