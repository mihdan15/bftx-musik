; Pemasang BFTX Musik untuk Windows, ditulis untuk Inno Setup 7. Dibangun lewat
; bangun.ps1 di folder ini.
;
; Aplikasinya dipasang untuk satu pengguna di %LOCALAPPDATA%\Programs, jadi
; tidak butuh izin administrator. Isinya exe yang sama dengan di versi portabel.

#ifndef Exe
  #define Exe "..\target\release\bftx-musik.exe"
#endif
#define AppVersion GetStringFileInfo(Exe, PRODUCT_VERSION)

; Pemasang uji punya nama, folder, dan pengenal sendiri, supaya bisa dicoba di
; komputer yang memakai BFTX Musik sungguhan.
#ifdef Test
  #define AppName "BFTX Musik Uji"
  #define AppId "BFTX.Musik.Uji"
#else
  #define AppName "BFTX Musik"
  ; Sama dengan APP_ID di crates/app/src/identity.rs.
  #define AppId "BFTX.Musik"
#endif

[Setup]
AppId={#AppId}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=BFTX
AppPublisherURL=https://musik.bftx.site
AppUpdatesURL=https://musik.bftx.site
AppSupportURL=https://github.com/mihdan15/bftx-musik/issues
VersionInfoVersion={#AppVersion}
VersionInfoDescription=Pemasang {#AppName}
SetupMutex={#AppId}.Pemasang
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DefaultDirName={autopf}\{#AppName}
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\bftx-musik.exe
; Semua yang perlu ditanyakan ada di halaman pertama. Halaman folder hanya
; tampil kalau diminta.
DisableWelcomePage=no
DisableProgramGroupPage=yes
DisableReadyPage=yes
; Pemasangannya di bawah satu detik.
AllowCancelDuringInstall=no
RestartApplications=no
; Aplikasi yang dibuka dari halaman terakhir mewarisi pembatasan ini, dan lalu
; tidak bisa membuka folder data yang dipindah lewat junction. Gunanya untuk
; pemasang yang berjalan sebagai administrator.
RedirectionGuard=no
Compression=lzma2/ultra
; Cukup untuk seluruh isi exe. Ingatan sebanyak ini dipakai saat memasang.
LZMADictionarySize=16384
SolidCompression=yes
SetupIconFile=..\crates\app\assets\bftx-musik.ico
WizardStyle=modern dark polar hidebevels
WizardBackColor=#0d1027
WizardImageFile=gambar\kiri-*.png
WizardImageBackColor=#ec4899
WizardSmallImageFile=gambar\pojok-*.png
WizardSmallImageBackColor=none
OutputDir=..\target\installer
OutputBaseFilename=bftx-musik-{#AppVersion}-windows-x64-installer

[Languages]
Name: "id"; MessagesFile: "Indonesian.isl"

[Messages]
SelectDirBrowseLabel=Untuk memakai folder lain, klik Telusuri.
ConfirmUninstall=Hapus %1 dari komputer ini?

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "bftx-musik.exe"; Flags: ignoreversion

[Icons]
; Isinya sama dengan pintasan yang dibuat aplikasinya sendiri di
; crates/app/src/identity.rs, supaya tidak ditulis ulang saat dibuka.
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\bftx-musik.exe"; IconFilename: "{app}\bftx-musik.exe"; IconIndex: -2; Comment: "Pemutar YouTube Music"; AppUserModelID: "{#AppId}"; Check: WantsShortcut(ExpandConstant('{autoprograms}'))
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\bftx-musik.exe"; IconFilename: "{app}\bftx-musik.exe"; IconIndex: -2; Comment: "Pemutar YouTube Music"; AppUserModelID: "{#AppId}"; Tasks: desktopicon; Check: WantsShortcut(ExpandConstant('{autodesktop}'))

[Run]
Filename: "{app}\bftx-musik.exe"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: postinstall nowait skipifsilent

[Code]
const
  EVENT_MODIFY_STATE = $0002;
  PROCESS_TERMINATE = $0001;
  SYNCHRONIZE = $00100000;
  WAIT_OBJECT_0 = 0;
  // Selama ini aplikasi yang diminta keluar ditunggu, dalam milidetik.
  Patience = 8000;

var
  // Versi yang sudah terpasang. Kosong kalau belum ada.
  OldVersion: String;
  // Kurang dari 0 kalau yang terpasang lebih lama dari isi pemasang ini, 0
  // kalau sama, dan lebih dari 0 kalau lebih baru.
  OldAge: Integer;
  DesktopCheck: TNewCheckBox;
  FolderButton: TNewButton;
  FolderNote, RunningNote: TNewStaticText;
  // Halaman folder diminta lewat FolderButton.
  WantsFolder: Boolean;
  DeleteData: Boolean;

function OpenEvent(Access: DWORD; Inherit: BOOL; Name: String): THandle;
external 'OpenEventW@kernel32.dll stdcall';

function SetEvent(Event: THandle): BOOL;
external 'SetEvent@kernel32.dll stdcall';

function OpenProcess(Access: DWORD; Inherit: BOOL; Pid: DWORD): THandle;
external 'OpenProcess@kernel32.dll stdcall';

function TerminateProcess(Process: THandle; ExitCode: UINT): BOOL;
external 'TerminateProcess@kernel32.dll stdcall';

function WaitForSingleObject(Handle: THandle; Milliseconds: DWORD): DWORD;
external 'WaitForSingleObject@kernel32.dll stdcall';

function CloseHandle(Handle: THandle): BOOL;
external 'CloseHandle@kernel32.dll stdcall';

function DwmSetWindowAttribute(Window: HWND; Attribute: DWORD; var Value: DWORD; Size: DWORD): HResult;
external 'DwmSetWindowAttribute@dwmapi.dll stdcall';

#ifdef Test
function SetWindowLong(Window: HWND; Index: Integer; Value: LONG): LONG;
external 'SetWindowLongW@user32.dll stdcall';
#endif

// Folder data aplikasi yang ada di folder App, menurut aturan yang sama dengan
// crates/app/src/store.rs.
function DataFolder(const App: String): String;
begin
  Result := GetEnv('BFTX_MUSIK_DATA');
  if Result = '' then begin
    if FileExists(AddBackslash(App) + 'portabel.txt') then
      Result := AddBackslash(App) + 'data'
    else
      Result := ExpandConstant('{userappdata}\{#AppName}');
  end;
end;

// Nilai Key di Note, catatan JSON sebaris yang ditulis aplikasinya.
function Noted(const Note, Key: String): String;
var
  Start, Stop: Integer;
begin
  Result := '';
  Start := Pos('"' + Key + '":', Note);
  if Start = 0 then
    Exit;
  Start := Start + Length(Key) + 3;
  Stop := Start;
  while (Stop <= Length(Note)) and (Note[Stop] <> ',') and (Note[Stop] <> '}') do
    Stop := Stop + 1;
  Result := RemoveQuotes(Copy(Note, Start, Stop - Start));
end;

// Event yang membuat aplikasi yang sedang berjalan keluar, dan nomor
// prosesnya. Nol kalau tidak ada yang berjalan. Aplikasinya menulis keduanya di
// berjalan.json (lihat crates/app/src/single.rs). Event-nya hilang bersama
// aplikasinya, jadi catatan yang tertinggal tidak dikira masih berlaku.
function QuitEvent(const App: String; var Pid: Integer): THandle;
var
  Raw: AnsiString;
begin
  Result := 0;
  if LoadStringFromLockedFile(AddBackslash(DataFolder(App)) + 'berjalan.json', Raw) then begin
    Pid := StrToIntDef(Noted(String(Raw), 'pid'), 0);
    Result := OpenEvent(EVENT_MODIFY_STATE, False, 'Local\' + Noted(String(Raw), 'line') + '.keluar');
  end;
end;

function IsRunning(const App: String): Boolean;
var
  Quit: THandle;
  Pid: Integer;
begin
  Quit := QuitEvent(App, Pid);
  Result := Quit <> 0;
  if Result then
    CloseHandle(Quit);
end;

// Meminta aplikasi yang sedang berjalan keluar dan menunggunya, seperti yang
// dilakukan versi baru saat dibuka. Salah kalau aplikasinya masih berjalan.
function CloseApp(const App: String): Boolean;
var
  Quit, Process: THandle;
  Pid: Integer;
begin
  Result := True;
  Quit := QuitEvent(App, Pid);
  if Quit = 0 then
    Exit;
  Process := OpenProcess(PROCESS_TERMINATE or SYNCHRONIZE, False, Pid);
  SetEvent(Quit);
  CloseHandle(Quit);
  Result := WaitForSingleObject(Process, Patience) = WAIT_OBJECT_0;
  if not Result then
    if SuppressibleTaskDialogMsgBox('{#AppName} tidak menanggapi',
      'Aplikasinya harus ditutup sebelum dilanjutkan. Isi Koleksi tidak hilang.',
      mbConfirmation, MB_OKCANCEL, ['Tutup paksa', SetupMessage(msgButtonCancel)], 0, IDOK) = IDOK then begin
      TerminateProcess(Process, 1);
      Result := WaitForSingleObject(Process, Patience) = WAIT_OBJECT_0;
    end;
  CloseHandle(Process);
end;

function InitializeSetup: Boolean;
var
  Old, New: Int64;
begin
  Result := True;
  if not RegQueryStringValue(HKA, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#AppId}_is1',
    'DisplayVersion', OldVersion) then
    Exit;
  if StrToVersion(OldVersion, Old) and StrToVersion('{#AppVersion}', New) then
    OldAge := ComparePackedVersion(Old, New);
end;

// Bilah judul berwarna sama dengan isi jendelanya. Windows 10 mengabaikannya.
procedure PaintCaption(Window: HWND);
var
  Color: DWORD;
begin
  Color := $27100D;
  DwmSetWindowAttribute(Window, 35, Color, 4);
end;

procedure ChooseFolder(Sender: TObject);
begin
  WantsFolder := True;
  WizardForm.NextButton.OnClick(WizardForm.NextButton);
end;

// Label di bawah Above pada halaman pertama.
function AddNote(Above: TControl): TNewStaticText;
begin
  Result := TNewStaticText.Create(WizardForm);
  Result.Parent := WizardForm.WelcomePage;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.Left := WizardForm.WelcomeLabel2.Left;
  Result.Top := Above.Top + Above.Height + ScaleY(16);
  Result.Width := WizardForm.WelcomeLabel2.Width;
end;

procedure InitializeWizard;
var
  About: String;
begin
#ifdef Test
  // Di luar layar dan tidak ada di bilah tugas, supaya pengujian tidak
  // mengganggu yang sedang bekerja.
  WizardForm.CenterOnShow := False;
  WizardForm.Left := -20000;
  SetWindowLong(WizardForm.Handle, -20, $08000080);
#endif
  PaintCaption(WizardForm.Handle);

  About := 'Versi {#AppVersion} dipasang hanya untuk akun Windows Anda, tanpa izin administrator.';
  if OldAge < 0 then begin
    WizardForm.WelcomeLabel1.Caption := 'Perbarui {#AppName}';
    About := 'Versi ' + OldVersion + ' akan diganti dengan {#AppVersion}.';
  end else if OldAge > 0 then begin
    WizardForm.WelcomeLabel1.Caption := 'Pasang versi lama';
    About := 'Versi ' + OldVersion + ' akan diganti dengan {#AppVersion}, yang lebih lama.';
  end else if OldVersion <> '' then
    About := 'Versi {#AppVersion} sudah ada dan akan dipasang lagi.';
  if OldVersion <> '' then
    About := About + ' Koleksi, playlist, dan pengaturan tetap ada.';
  WizardForm.WelcomeLabel2.Caption := About;
  WizardForm.WelcomeLabel2.AdjustHeight;

  DesktopCheck := TNewCheckBox.Create(WizardForm);
  DesktopCheck.Parent := WizardForm.WelcomePage;
  DesktopCheck.Left := WizardForm.WelcomeLabel2.Left;
  DesktopCheck.Top := WizardForm.WelcomeLabel2.Top + WizardForm.WelcomeLabel2.Height + ScaleY(16);
  DesktopCheck.Width := WizardForm.WelcomeLabel2.Width;
  DesktopCheck.Height := ScaleY(17);
  DesktopCheck.Caption := CustomMessage('CreateDesktopIcon');
  DesktopCheck.Checked := True;
  DesktopCheck.Visible := OldVersion = '';

  if OldVersion = '' then
    RunningNote := AddNote(DesktopCheck)
  else
    RunningNote := AddNote(WizardForm.WelcomeLabel2);
  RunningNote.Caption := '{#AppName} sedang berjalan dan akan ditutup dulu.';
  RunningNote.AdjustHeight;

  // Sejajar dengan dasar gambarnya.
  FolderNote := AddNote(DesktopCheck);
  FolderNote.Caption := ' ';
  FolderNote.AdjustHeight;
  FolderNote.Top := WizardForm.WizardBitmapImage.Top + WizardForm.WizardBitmapImage.Height - FolderNote.Height - ScaleY(16);
  FolderNote.Visible := OldVersion = '';

  FolderButton := TNewButton.Create(WizardForm);
  FolderButton.Parent := WizardForm;
  FolderButton.Caption := 'Pilih &folder...';
  FolderButton.Width := WizardForm.CalculateButtonWidth([FolderButton.Caption]);
  FolderButton.Height := WizardForm.CancelButton.Height;
  FolderButton.Left := WizardForm.ClientWidth - WizardForm.CancelButton.Left - WizardForm.CancelButton.Width;
  FolderButton.Top := WizardForm.CancelButton.Top;
  FolderButton.OnClick := @ChooseFolder;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := False;
  case PageID of
    wpSelectDir:
      Result := not WantsFolder and not WizardSilent;
    wpSelectTasks: begin
      Result := True;
      // Pilihannya sudah ada di halaman pertama. Tanpa jendela, yang berlaku
      // pilihan di baris perintah. Saat memperbarui, pilihan yang lama.
      if not WizardSilent and (OldVersion = '') then
        if DesktopCheck.Checked then
          WizardSelectTasks('desktopicon')
        else
          WizardSelectTasks('!desktopicon');
    end;
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  FolderButton.Visible := (CurPageID = wpWelcome) and (OldVersion = '');
  case CurPageID of
    wpWelcome: begin
      WantsFolder := False;
      RunningNote.Visible := IsRunning(WizardDirValue);
      FolderNote.Caption := 'Folder: ' + MinimizePathName(WizardDirValue, FolderNote.Font, FolderNote.Width - ScaleX(60));
      if OldAge < 0 then
        WizardForm.NextButton.Caption := '&Perbarui'
      else
        WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
      WizardForm.ActiveControl := WizardForm.NextButton;
    end;
    wpSelectDir:
      WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
    wpFinished: begin
      if OldAge < 0 then begin
        WizardForm.FinishedHeadingLabel.Caption := '{#AppName} sudah diperbarui';
        WizardForm.FinishedLabel.Caption := 'Versi {#AppVersion} sudah terpasang.';
      end else
        WizardForm.FinishedLabel.Caption := '{#AppName} bisa dibuka kapan saja dari menu Start.';
      WizardForm.FinishedLabel.AdjustHeight;
      WizardForm.RunList.Top := WizardForm.FinishedLabel.Top + WizardForm.FinishedLabel.Height + ScaleY(16);
      WizardForm.NextButton.Left := WizardForm.CancelButton.Left;
    end;
  end;
end;

// Sebelum memasang belum ada yang perlu dibatalkan, jadi tidak perlu ditanya.
procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  Confirm := False;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not CloseApp(ExpandConstant('{app}')) then
    Result := '{#AppName} masih berjalan. Tutup dulu aplikasinya, lalu klik Kembali untuk mencoba lagi.';
end;

// Saat memperbarui, pintasan di Folder yang sudah dihapus pengguna tidak
// dibuat lagi.
function WantsShortcut(const Folder: String): Boolean;
begin
  Result := (OldAge = 0) or FileExists(AddBackslash(Folder) + '{#AppName}.lnk');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Data: String;
begin
  Data := ExpandConstant('{userappdata}\{#AppName}');
  case CurUninstallStep of
    usUninstall: begin
      if not CloseApp(ExpandConstant('{app}')) then
        Abort;
      if DirExists(Data) and not UninstallSilent then
        DeleteData := SuppressibleTaskDialogMsgBox('Simpan koleksi dan pengaturan?',
          'Lagu yang disukai, playlist buatan sendiri, riwayat, pengaturan, dan login Google ada di folder ini:'#13#10#13#10 +
          Data + #13#10#13#10'Kalau disimpan, semuanya dipakai lagi saat {#AppName} dipasang lagi.',
          mbConfirmation, MB_YESNO, ['&Simpan', '&Hapus juga'], 0, IDYES) = IDNO;
    end;
    usPostUninstall:
      if DeleteData then
        DelTree(Data, True, True, True);
  end;
end;
