; Penginstal BFTX Video untuk Windows, dibuat dengan Inno Setup 7:
;
;   ISCC.exe /DExe=..\target\release\bftx-video.exe windows\pasang.iss
;
; Programnya dipasang untuk akun Windows yang sedang dipakai, tanpa izin
; administrator. Koleksi, pengaturan, dan sesi akun ada di %APPDATA%\BFTX Video,
; jadi tidak tersentuh saat versinya diganti. Saat programnya dihapus, pemakainya
; ditanya apakah data itu dihapus juga.

#ifndef Exe
  #define Exe "..\target\release\bftx-video.exe"
#endif
; Nama dan Id lain dipakai untuk mencoba penginstalnya tanpa menyentuh yang asli.
#ifndef Nama
  #define Nama "BFTX Video"
#endif
#ifndef Id
  #define Id "0CFDEE23-6462-4701-961F-1829A5E823CC"
#endif
#define Versi GetStringFileInfo(Exe, "ProductVersion")
#if Versi == ""
  #error Exe-nya tidak ditemukan
#endif

[Setup]
AppId={{{#Id}}
AppName={#Nama}
AppVersion={#Versi}
AppVerName={#Nama} {#Versi}
AppPublisher=BFTX
AppPublisherURL=https://video.bftx.site
AppSupportURL=https://github.com/mihdan15/bftx-video
AppUpdatesURL=https://video.bftx.site
VersionInfoVersion={#Versi}
VersionInfoDescription=Penginstal BFTX Video
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={autopf}\{#Nama}
UninstallDisplayName={#Nama}
UninstallDisplayIcon={app}\bftx-video.exe
SetupMutex={#Id}
; Yang ditanyakan hanya pintasan di desktop.
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
; Aplikasi yang masih terbuka ditutup dulu. Membukanya lagi ada di halaman
; terakhir.
CloseApplications=yes
RestartApplications=no
Compression=lzma2/ultra64
SolidCompression=yes
SetupIconFile=..\crates\app\assets\bftx-video.ico
; latar.png digambar dari latar.svg, dua gambar lainnya dari ikon aplikasinya
; dengan contoh `ikon` di crates/app/examples.
WizardStyle=modern dark hidebevels
WizardBackColor=#0d1027
WizardBackImageFile=latar.png
WizardImageFile=samping.png
WizardSmallImageFile=ikon.png
WizardSizePercent=100
OutputDir=..\target\release
OutputBaseFilename=bftx-video-{#Versi}-windows-x64-setup

[Languages]
Name: "id"; MessagesFile: "compiler:Default.isl,Indonesia.isl"

[Messages]
WizardSelectTasks={#Nama} {#Versi}
SelectTasksDesc=Dipasang untuk akun Windows ini, tanpa izin administrator.
SelectTasksLabel2=Pintasannya dibuat di menu Start.
ClickFinish=

[Tasks]
Name: "desktop"; Description: "Buat juga di &desktop"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "bftx-video.exe"; Flags: ignoreversion

[Icons]
; Pengenalnya sama dengan yang ditulis aplikasinya sendiri di crates/app/src/identity.rs.
Name: "{autoprograms}\{#Nama}"; Filename: "{app}\bftx-video.exe"; Comment: "Menonton video YouTube"; AppUserModelID: "BFTX.Video"; AppUserModelToastActivatorCLSID: "cd06e985-8498-490a-86d6-cd440749b9d2"; Check: MenuStart
Name: "{autodesktop}\{#Nama}"; Filename: "{app}\bftx-video.exe"; Comment: "Menonton video YouTube"; AppUserModelID: "BFTX.Video"; Tasks: desktop

[Run]
Filename: "{app}\bftx-video.exe"; Description: "Buka {#Nama}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Foto kanal untuk notifikasi, ditulis aplikasinya di folder sementara.
Type: filesandordirs; Name: "{%TEMP}\bftx-video-notifikasi"

[Code]
const
  Lepas = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{{#Id}}_is1';

var
  { Versi yang sudah terpasang, kosong kalau belum ada. }
  Lama: String;
  DataDihapus: Boolean;

function InitializeSetup: Boolean;
begin
  if not RegQueryStringValue(HKCU, Lepas, 'DisplayVersion', Lama) then
    Lama := '';
  Result := True;
end;

{ Pintasan di menu Start bisa dimatikan di Pengaturan aplikasinya. Saat versinya
  diganti, pintasan yang sudah dihapus itu tidak dibuat lagi. }
function MenuStart: Boolean;
begin
  Result := (Lama = '') or FileExists(ExpandConstant('{autoprograms}\{#Nama}.lnk'));
end;

procedure CurPageChanged(Halaman: Integer);
begin
  if Halaman = wpSelectTasks then begin
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
    if Lama <> '' then
      WizardForm.PageDescriptionLabel.Caption :=
        FmtMessage('Menggantikan versi %1. Koleksi dan pengaturannya tetap ada.', [Lama]);
    if not MenuStart then
      WizardForm.SelectTasksLabel.Caption := 'Pintasan di menu Start sudah dihapus, jadi tidak dibuat lagi.';
  end else if Halaman = wpFinished then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonFinish)
  else
    WizardForm.NextButton.Caption := SetupMessage(msgButtonNext);
end;

{ Exe yang sedang berjalan tidak bisa dibuka untuk ditulis. }
function MasihTerbuka: Boolean;
var
  Letak: String;
  Berkas: TFileStream;
begin
  Result := False;
  Letak := ExpandConstant('{app}\bftx-video.exe');
  if FileExists(Letak) then
    try
      Berkas := TFileStream.Create(Letak, fmOpenReadWrite or fmShareExclusive);
      Berkas.Free;
    except
      Result := True;
    end;
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  while Result and MasihTerbuka do
    Result := SuppressibleMsgBox(FmtMessage(SetupMessage(msgUninstallAppRunningError), ['{#Nama}']),
      mbError, MB_OKCANCEL, IDCANCEL) = IDOK;
end;

procedure CurUninstallStepChanged(Langkah: TUninstallStep);
var
  Data: String;
begin
  Data := ExpandConstant('{userappdata}\{#Nama}');
  if (Langkah = usUninstall) and DirExists(Data) then
    DataDihapus := SuppressibleMsgBox('Hapus juga koleksi, riwayat, pengaturan, dan akun yang tersimpan di komputer ini?',
      mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES;
  if (Langkah = usPostUninstall) and DataDihapus then
    DelTree(Data, True, True, True);
end;
