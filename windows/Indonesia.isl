; Teks penginstal BFTX Video dalam bahasa Indonesia. Dibaca setelah Default.isl
; bawaan Inno Setup, jadi yang tidak ada di sini tetap berbahasa Inggris: kata
; sandi, lisensi, komponen, unduhan, dan halaman lain yang tidak dipakai.

[LangOptions]
LanguageName=Bahasa Indonesia
LanguageID=$0421
LanguageCodePage=1252

[Messages]
SetupAppTitle=Pasang
SetupWindowTitle=Pasang %1
UninstallAppTitle=Hapus
UninstallAppFullTitle=Hapus %1

InformationTitle=Informasi
ConfirmTitle=Konfirmasi
ErrorTitle=Kesalahan

SetupLdrStartupMessage=%1 akan dipasang. Lanjutkan?
LdrCannotCreateTemp=Berkas sementara tidak bisa dibuat. Pemasangan dihentikan
LdrCannotExecTemp=Berkas di folder sementara tidak bisa dijalankan. Pemasangan dihentikan

LastErrorMessage=%1.%n%nKesalahan %2: %3
SetupFileMissing=Berkas %1 tidak ada di folder penginstal. Unduh penginstalnya sekali lagi.
SetupFileCorrupt=Berkas penginstalnya rusak. Unduh sekali lagi.
SetupFileCorruptOrWrongVer=Berkas penginstalnya rusak atau berasal dari versi lain. Unduh sekali lagi.
InvalidParameter=Parameter di baris perintah tidak dikenal:%n%n%1
SetupAlreadyRunning=Penginstal BFTX Video sudah terbuka.
WindowsVersionNotSupported=Versi Windows di komputer ini tidak didukung.
WindowsServicePackRequired=Program ini butuh %1 Service Pack %2 atau yang lebih baru.
NotOnThisPlatform=Program ini tidak bisa dijalankan di %1.
OnlyOnThisPlatform=Program ini hanya bisa dijalankan di %1.
OnlyOnTheseArchitectures=Program ini hanya bisa dipasang di Windows untuk prosesor berikut:%n%n%1
WinVersionTooLowError=Program ini butuh %1 versi %2 atau yang lebih baru.
WinVersionTooHighError=Program ini tidak bisa dipasang di %1 versi %2 atau yang lebih baru.
SetupAppRunningError=%1 masih terbuka.%n%nTutup dulu jendelanya, lalu pilih OK. Pilih Batal untuk keluar.
UninstallAppRunningError=%1 masih terbuka.%n%nTutup dulu jendelanya, lalu pilih OK. Pilih Batal untuk keluar.

ErrorCreatingDir=Folder "%1" tidak bisa dibuat
ErrorTooManyFilesInDir=Berkas baru tidak bisa dibuat di folder "%1" karena isinya sudah terlalu banyak

ExitSetupTitle=Keluar
ExitSetupMessage=Pemasangannya belum selesai. Kalau keluar sekarang, programnya tidak terpasang.%n%nKeluar?
AboutSetupMenuItem=Tentang &penginstal ini...
AboutSetupTitle=Tentang penginstal ini
AboutSetupMessage=%1 %2%n%3%n%nHalaman %1:%n%4

ButtonBack=< &Kembali
ButtonNext=&Lanjut >
ButtonInstall=&Pasang
ButtonCancel=Batal
ButtonYes=&Ya
ButtonYesToAll=Y&a untuk semua
ButtonNo=&Tidak
ButtonNoToAll=T&idak untuk semua
ButtonFinish=&Selesai
ButtonBrowse=&Cari folder...
ButtonWizardBrowse=&Cari folder...
ButtonNewFolder=&Buat folder baru

ClickNext=Pilih Lanjut untuk meneruskan, atau Batal untuk keluar.
BrowseDialogTitle=Pilih folder
BrowseDialogLabel=Pilih folder di daftar ini, lalu pilih OK.
NewFolderName=Folder baru

WizardPreparing=Bersiap memasang
PreparingDesc=[name] akan dipasang di komputer ini.
PreviousInstallNotCompleted=Pemasangan atau penghapusan program sebelumnya belum selesai, jadi komputernya perlu dimulai ulang.%n%nSetelah itu, buka lagi penginstal ini untuk memasang [name].
CannotContinue=Pemasangannya tidak bisa dilanjutkan. Pilih Batal untuk keluar.
ApplicationsFound=Aplikasi ini memakai berkas yang akan diganti, jadi perlu ditutup dulu.
ApplicationsFound2=Aplikasi ini memakai berkas yang akan diganti, jadi perlu ditutup dulu. Setelah pemasangannya selesai, aplikasinya dibuka lagi.
CloseApplications=&Tutup aplikasinya sekarang
DontCloseApplications=&Jangan ditutup
ErrorCloseApplications=Aplikasinya tidak bisa ditutup dari sini. Tutup dulu sebelum melanjutkan.
PrepareToInstallNeedsRestart=Komputernya perlu dimulai ulang. Setelah itu, buka lagi penginstal ini untuk memasang [name].%n%nMulai ulang sekarang?

WizardInstalling=Memasang
InstallingLabel=[name] sedang dipasang di komputer ini.

FinishedHeadingLabel=[name] sudah terpasang
FinishedLabelNoIcons=Programnya sudah bisa dibuka.
FinishedLabel=Buka lewat menu Start, atau langsung dari sini.
FinishedRestartLabel=Komputernya perlu dimulai ulang untuk menyelesaikan pemasangan [name]. Mulai ulang sekarang?
FinishedRestartMessage=Komputernya perlu dimulai ulang untuk menyelesaikan pemasangan [name].%n%nMulai ulang sekarang?
YesRadio=&Ya, mulai ulang sekarang
NoRadio=&Tidak, nanti saja
RunEntryExec=Buka %1
RunEntryShellExec=Lihat %1

SetupAborted=Pemasangannya tidak selesai.%n%nPerbaiki dulu masalahnya, lalu buka lagi penginstal ini.
AbortRetryIgnoreSelectAction=Pilih tindakan
AbortRetryIgnoreRetry=&Coba lagi
AbortRetryIgnoreIgnore=&Abaikan dan lanjutkan
AbortRetryIgnoreCancel=Batalkan pemasangan
RetryCancelSelectAction=Pilih tindakan
RetryCancelRetry=&Coba lagi
RetryCancelCancel=Batal

StatusClosingApplications=Menutup aplikasi...
StatusCreateDirs=Membuat folder...
StatusExtractFiles=Menyalin berkas...
StatusCreateIcons=Membuat pintasan...
StatusCreateIniEntries=Menulis berkas INI...
StatusCreateRegistryEntries=Menulis registri...
StatusRegisterFiles=Mendaftarkan berkas...
StatusSavingUninstall=Menyimpan catatan untuk penghapusan...
StatusRunProgram=Menyelesaikan pemasangan...
StatusRestartingApplications=Membuka lagi aplikasi...
StatusRollback=Mengembalikan perubahan...

ErrorInternal2=Kesalahan internal: %1
ErrorFunctionFailedNoCode=%1 gagal
ErrorFunctionFailed=%1 gagal, kode %2
ErrorFunctionFailedWithMessage=%1 gagal, kode %2.%n%3
ErrorExecutingProgram=Berkas ini tidak bisa dijalankan:%n%1
ErrorRegOpenKey=Kunci registri ini tidak bisa dibuka:%n%1\%2
ErrorRegCreateKey=Kunci registri ini tidak bisa dibuat:%n%1\%2
ErrorRegWriteKey=Kunci registri ini tidak bisa ditulis:%n%1\%2

FileAbortRetryIgnoreSkipNotRecommended=&Lewati berkas ini (tidak disarankan)
FileAbortRetryIgnoreIgnoreNotRecommended=&Abaikan dan lanjutkan (tidak disarankan)
SourceIsCorrupted=Berkas di dalam penginstalnya rusak
SourceDoesntExist=Berkas "%1" tidak ada di dalam penginstal
ExistingFileReadOnly2=Berkas yang lama tidak bisa diganti karena hanya bisa dibaca.
ExistingFileReadOnlyRetry=&Hapus tanda hanya baca, lalu coba lagi
ExistingFileReadOnlyKeepExisting=&Biarkan berkas yang lama
ErrorReadingExistingDest=Berkas yang lama tidak bisa dibaca:
ErrorChangingAttr=Atribut berkas yang lama tidak bisa diubah:
ErrorCreatingTemp=Berkas baru tidak bisa dibuat di folder tujuan:
ErrorReadingSource=Berkas di dalam penginstal tidak bisa dibaca:
ErrorCopying=Berkas ini tidak bisa disalin:
ErrorReplacingExistingFile=Berkas yang lama tidak bisa diganti:
ErrorRestartReplace=RestartReplace gagal:
ErrorRenamingTemp=Berkas di folder tujuan tidak bisa diganti namanya:

UninstallDisplayNameMark32Bit=32-bit
UninstallDisplayNameMark64Bit=64-bit
UninstallDisplayNameMarkAllUsers=Semua pengguna
UninstallDisplayNameMarkCurrentUser=Pengguna ini

ErrorRestartingComputer=Komputernya tidak bisa dimulai ulang dari sini. Mulai ulang lewat menu Start.

UninstallNotFound=Berkas "%1" tidak ada, jadi penghapusannya tidak bisa dijalankan.
UninstallOpenError=Berkas "%1" tidak bisa dibuka, jadi penghapusannya tidak bisa dijalankan
UninstallUnsupportedVer=Catatan "%1" dibuat oleh versi lain, jadi penghapusannya tidak bisa dijalankan
UninstallUnknownEntry=Ada isi yang tidak dikenal (%1) di catatan penghapusan
ConfirmUninstall=Hapus %1 dari komputer ini?
UninstallOnlyOnWin64=Program ini hanya bisa dihapus di Windows 64-bit.
OnlyAdminCanUninstall=Program ini hanya bisa dihapus oleh administrator.
UninstallStatusLabel=%1 sedang dihapus dari komputer ini.
UninstalledAll=%1 sudah dihapus dari komputer ini.
UninstalledMost=%1 sudah dihapus.%n%nSebagian berkasnya masih dipakai Windows dan bisa dihapus sendiri nanti.
UninstalledAndNeedsRestart=Komputernya perlu dimulai ulang untuk menyelesaikan penghapusan %1.%n%nMulai ulang sekarang?
UninstallDataCorrupted=Berkas "%1" rusak, jadi penghapusannya tidak bisa dijalankan
WizardUninstalling=Menghapus
StatusUninstalling=Menghapus %1...

ShutdownBlockReasonInstallingApp=Memasang %1.
ShutdownBlockReasonUninstallingApp=Menghapus %1.
