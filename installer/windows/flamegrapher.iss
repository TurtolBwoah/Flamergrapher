; Flamegrapher installer (Inno Setup 6).
; Build: iscc /DAppVersion=0.1.0 /DBinDir=..\..\target\release installer\windows\flamegrapher.iss
; Silent per-user install: flamegrapher-setup.exe /VERYSILENT /SUPPRESSMSGBOXES /CURRENTUSER

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef BinDir
  #define BinDir "..\..\target\release"
#endif

[Setup]
AppId={{6B0F3C2E-9F7A-4E55-8C7E-0B2C1F1A6D11}
AppName=Flamegrapher
AppVersion={#AppVersion}
AppPublisher=Flamegrapher contributors
AppPublisherURL=https://github.com/TurtolBwoah/Flamergrapher
DefaultDirName={autopf}\Flamegrapher
DefaultGroupName=Flamegrapher
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ChangesAssociations=yes
ChangesEnvironment=yes
OutputDir=..\..\dist
OutputBaseFilename=flamegrapher-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\flamegrapherw.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "path"; Description: "Add flamegrapher to PATH (for the terminal command)"
Name: "assoc"; Description: "Open .flamegraph files with Flamegrapher"

[Files]
; The GUI-subsystem app (no console window on double-click) ...
Source: "{#BinDir}\flamegrapher.exe"; DestDir: "{app}"; DestName: "flamegrapherw.exe"; Flags: ignoreversion
; ... and the tiny console front end used from terminals.
Source: "{#BinDir}\flamegrapher-cli.exe"; DestDir: "{app}"; DestName: "flamegrapher.exe"; Flags: ignoreversion
Source: "..\..\assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\sdk\c\flamegrapher.h"; DestDir: "{app}\sdk\c"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Flamegrapher"; Filename: "{app}\flamegrapherw.exe"

[Registry]
; Per-user (HKCU) or machine (HKLM) depending on install mode: HKA picks the right one.
Root: HKA; Subkey: "Software\Classes\.flamegraph"; ValueType: string; ValueName: ""; ValueData: "Flamegrapher.File"; Flags: uninsdeletevalue; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\.flamegraph"; ValueType: string; ValueName: "Content Type"; ValueData: "application/x-flamegraph"; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Flamegrapher.File"; ValueType: string; ValueName: ""; ValueData: "Flame graph"; Flags: uninsdeletekey; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Flamegrapher.File\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\icon.ico"; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Flamegrapher.File\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\flamegrapherw.exe"" ""%1"""; Tasks: assoc
Root: HKA; Subkey: "Software\Classes\Applications\flamegrapherw.exe\SupportedTypes"; ValueType: string; ValueName: ".flamegraph"; ValueData: ""; Flags: uninsdeletekey; Tasks: assoc

[Code]
function PathKeyRoot: Integer;
begin
  if IsAdminInstallMode then Result := HKEY_LOCAL_MACHINE else Result := HKEY_CURRENT_USER;
end;

function PathKey: String;
begin
  if IsAdminInstallMode then
    Result := 'SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
  else
    Result := 'Environment';
end;

procedure AddToPath(Dir: String);
var
  Paths: String;
begin
  if not RegQueryStringValue(PathKeyRoot, PathKey, 'Path', Paths) then Paths := '';
  if Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';') > 0 then exit;
  if (Paths <> '') and (Copy(Paths, Length(Paths), 1) <> ';') then Paths := Paths + ';';
  RegWriteExpandStringValue(PathKeyRoot, PathKey, 'Path', Paths + Dir);
end;

procedure RemoveFromPath(Dir: String);
var
  Paths: String;
  P: Integer;
begin
  if not RegQueryStringValue(PathKeyRoot, PathKey, 'Path', Paths) then exit;
  P := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Paths) + ';');
  if P = 0 then exit;
  Delete(Paths, P, Length(Dir) + 1);
  if (Length(Paths) > 0) and (Copy(Paths, Length(Paths), 1) = ';') then Delete(Paths, Length(Paths), 1);
  RegWriteExpandStringValue(PathKeyRoot, PathKey, 'Path', Paths);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('path') then
    AddToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath(ExpandConstant('{app}'));
end;
