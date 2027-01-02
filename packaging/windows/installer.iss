; The Windows installer. It always runs as administrator, and the folder can be chosen.
; A copy installed for one user only, as up to 0.3.2, is taken over where it is. The
; updates from inside the app run this installer again when they can't write in the
; folder: see crates/am-ui/src/update/setup.rs.
;
;   iscc /DArch=x64 /DAppVersion=0.3.0 /DProgram=C:\path\apple-music-rust.exe ^
;        /DOutput=C:\path\dist packaging\windows\installer.iss
;
; Needs Inno Setup 6.3 or later.

#ifndef Arch
  #error Arch is x64 or arm64
#endif
#ifndef AppVersion
  #error AppVersion is missing
#endif
#ifndef Program
  #error Program is missing
#endif
#ifndef Output
  #define Output "."
#endif

#define Name "Apple Music Rust"
#define Exe "apple-music-rust.exe"
#define Page "https://github.com/cheditx/apple-music-rust"
#define HasLanguage(str File) FileExists(AddBackslash(CompilerPath) + "Languages\" + File + ".isl")

[Setup]
; Never change it: updates and the entry in Installed apps are found by it, also by
; crates/am-ui/src/installed.rs.
AppId={{7C0E5B0B-3F0A-4B55-9E1C-5B8A2F6D41A7}
AppName={#Name}
AppVersion={#AppVersion}
AppVerName={#Name} {#AppVersion}
AppPublisherURL={#Page}
AppSupportURL={#Page}/issues
AppUpdatesURL={#Page}/releases
UninstallDisplayName={#Name}
UninstallDisplayIcon={app}\{#Exe}
PrivilegesRequired=admin
DefaultDirName={code:DefaultFolder}
DisableProgramGroupPage=yes
DisableDirPage=no
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
#endif
MinVersion=10.0
; The registry of the user who runs the app is looked for below, also when the
; administrator is somebody else.
UsedUserAreasWarning=no
RestartApplications=no
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\..\crates\am-app\app-icon.ico
OutputDir={#Output}
OutputBaseFilename=apple-music-rust-windows-{#Arch}-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
#if HasLanguage("Italian")
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
#endif
#if HasLanguage("ChineseSimplified")
Name: "zhhans"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
#endif
#if HasLanguage("ChineseTraditional")
Name: "zhhant"; MessagesFile: "compiler:Languages\ChineseTraditional.isl"
#endif
#if HasLanguage("Japanese")
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
#endif
#if HasLanguage("Spanish")
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
#endif
#if HasLanguage("French")
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
#endif
#if HasLanguage("German")
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
#endif
#if HasLanguage("Russian")
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
#endif
#if HasLanguage("BrazilianPortuguese")
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
#endif
#if HasLanguage("Korean")
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"
#endif
#if HasLanguage("Turkish")
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; The program may have updated itself since: what the installer brings always wins.
Source: "{#Program}"; DestDir: "{app}"; DestName: "{#Exe}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Exe}"; Tasks: desktopicon
; One that is already there follows the program to its folder.
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Exe}"; Tasks: not desktopicon; Check: OnDesktop

[Run]
; Through the desktop, which doesn't run as administrator, even if this was started so.
Filename: "{win}\explorer.exe"; Parameters: """{app}\{#Exe}"""; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent runasoriginaluser
; After an update from inside the app, which has closed itself. Never as administrator.
Filename: "{app}\{#Exe}"; Flags: nowait runasoriginaluser; Check: Updating

[UninstallDelete]
; What updates from inside the app leave beside it. Settings, session and downloads
; are in other folders and stay.
Type: files; Name: "{app}\{#Exe}.old"
Type: files; Name: "{app}\{#Exe}.*new"

[Code]
const
  Entry = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C0E5B0B-3F0A-4B55-9E1C-5B8A2F6D41A7}_is1';
  ShellFolders = 'Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders';
  LinkClass = 'Software\Classes\AppleMusicRust.Link';
  LinkApp = 'Software\AppleMusicRust';
  RegisteredApps = 'Software\RegisteredApplications';
  { The program holds it while it is open: see `mark_running` in link_handler.rs. }
  Running = 'AppleMusicRust.Running';
  { Tells the app that the installer has its rights and waits for it to close. }
  Waiting = 'AppleMusicRust.Setup';

var
  { The registry of each user signed in to Windows, as a key of HKEY_USERS. }
  Users: TArrayOfString;
  { The user with a copy of their own, or -1, and the folder of that copy. }
  Owner: Integer;
  OwnFolder: String;
  { Where the last installation for everyone was. }
  LastFolder: String;

function Updating: Boolean;
begin
  Result := ExpandConstant('{param:UPDATE|0}') = '1';
end;

procedure FindUsers;
var
  All: TArrayOfString;
  I: Integer;
begin
  SetArrayLength(Users, 0);
  if not RegGetSubkeyNames(HKEY_USERS, '', All) then
    Exit;
  for I := 0 to GetArrayLength(All) - 1 do
    { Accounts of people, without the second key each of them has for its classes. }
    if ((Pos('S-1-5-21-', All[I]) = 1) or (Pos('S-1-12-1-', All[I]) = 1))
      and (Pos('_Classes', All[I]) = 0) then
    begin
      SetArrayLength(Users, GetArrayLength(Users) + 1);
      Users[GetArrayLength(Users) - 1] := All[I] + '\';
    end;
end;

function Same(A, B: String): Boolean;
begin
  Result := CompareText(RemoveBackslashUnlessRoot(A), RemoveBackslashUnlessRoot(B)) = 0;
end;

function InitializeSetup: Boolean;
var
  I: Integer;
begin
  FindUsers;
  Owner := -1;
  for I := 0 to GetArrayLength(Users) - 1 do
    if (Owner < 0)
      and RegQueryStringValue(HKEY_USERS, Users[I] + Entry, 'InstallLocation', OwnFolder)
      and FileExists(AddBackslash(OwnFolder) + '{#Exe}') then
      Owner := I;
  if Owner < 0 then
    OwnFolder := '';
  if not RegQueryStringValue(HKLM, Entry, 'InstallLocation', LastFolder) then
    LastFolder := '';

  Result := True;
  if Updating then
  begin
    CreateMutex(Waiting);
    for I := 1 to 120 do
      if CheckForMutexes(Running) then
        Sleep(500);
  end;
  while Result and CheckForMutexes(Running) do
    Result := SuppressibleMsgBox(FmtMessage(SetupMessage(msgSetupAppRunningError), ['{#Name}']),
      mbError, MB_OKCANCEL, IDCANCEL) = IDOK;
end;

function InitializeUninstall: Boolean;
begin
  FindUsers;
  Result := True;
  while Result and CheckForMutexes(Running) do
    Result := SuppressibleMsgBox(FmtMessage(SetupMessage(msgUninstallAppRunningError), ['{#Name}']),
      mbError, MB_OKCANCEL, IDCANCEL) = IDOK;
end;

{ A copy of one user stays where it is unless another folder is chosen: what is
  pinned to the taskbar goes on opening it. }
function DefaultFolder(Param: String): String;
begin
  if OwnFolder <> '' then
    Result := OwnFolder
  else
    Result := ExpandConstant('{autopf}\{#Name}');
end;

function ShortcutOf(Folder: String): String;
begin
  Result := '';
  if (Owner >= 0)
    and RegQueryStringValue(HKEY_USERS, Users[Owner] + ShellFolders, Folder, Result)
    and (Result <> '') then
    Result := AddBackslash(Result) + '{#Name}.lnk';
end;

function OnDesktop: Boolean;
var
  Shortcut: String;
begin
  Shortcut := ShortcutOf('Desktop');
  Result := FileExists(ExpandConstant('{autodesktop}\{#Name}.lnk'))
    or ((Shortcut <> '') and FileExists(Shortcut));
end;

{ The uninstaller that an earlier installer left in `Folder`, and the program too
  when it is no longer the one in use. }
procedure CleanFolder(Folder: String);
var
  Found: TFindRec;
  Kept: String;
begin
  Folder := AddBackslash(Folder);
  Kept := ExtractFileName(ExpandConstant('{uninstallexe}'));
  if not Same(Folder, ExpandConstant('{app}')) then
  begin
    Kept := '';
    DeleteFile(Folder + '{#Exe}');
    DeleteFile(Folder + '{#Exe}.old');
  end;
  if FindFirst(Folder + 'unins0*.*', Found) then
  try
    repeat
      if (Kept = '') or (CompareText(ChangeFileExt(Found.Name, ''), ChangeFileExt(Kept, '')) <> 0) then
        DeleteFile(Folder + Found.Name);
    until not FindNext(Found);
  finally
    FindClose(Found);
  end;
  if Kept = '' then
    { Only when nothing else is in it. }
    RemoveDir(RemoveBackslashUnlessRoot(Folder));
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Shortcut: String;
begin
  if Step <> ssPostInstall then
    Exit;
  if Owner >= 0 then
  begin
    Shortcut := ShortcutOf('Programs');
    if Shortcut <> '' then
      DeleteFile(Shortcut);
    Shortcut := ShortcutOf('Desktop');
    if Shortcut <> '' then
      DeleteFile(Shortcut);
    RegDeleteKeyIncludingSubkeys(HKEY_USERS, Users[Owner] + Entry);
    CleanFolder(OwnFolder);
  end;
  if (LastFolder <> '') and not Same(LastFolder, ExpandConstant('{app}'))
    and not Same(LastFolder, OwnFolder) then
    CleanFolder(LastFolder);
end;

{ What `register` in link_handler.rs wrote for a user, unless the links open in
  another copy of the program. }
procedure RemoveLinks(User: String);
var
  Command, Program_: String;
begin
  Program_ := '"' + ExpandConstant('{app}\{#Exe}') + '"';
  if not RegQueryStringValue(HKEY_USERS, User + LinkClass + '\shell\open\command', '', Command) then
    Exit;
  if CompareText(Copy(Command, 1, Length(Program_)), Program_) <> 0 then
    Exit;
  RegDeleteKeyIncludingSubkeys(HKEY_USERS, User + LinkClass);
  RegDeleteKeyIncludingSubkeys(HKEY_USERS, User + LinkApp + '\Capabilities');
  RegDeleteKeyIfEmpty(HKEY_USERS, User + LinkApp);
  RegDeleteValue(HKEY_USERS, User + RegisteredApps, '{#Name}');
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  I: Integer;
begin
  if Step = usUninstall then
    for I := 0 to GetArrayLength(Users) - 1 do
      RemoveLinks(Users[I]);
end;
