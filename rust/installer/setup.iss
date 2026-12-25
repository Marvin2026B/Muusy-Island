[Setup]
AppId=MuusyIslandRust2
AppName=Muusy Island
AppVersion=2.0.0 Alpha 14
VersionInfoVersion=2.0.0.14
AppPublisher=Marvin2026B
AppPublisherURL=https://github.com/Marvin2026B/Muusy-Island
AppSupportURL=https://github.com/Marvin2026B/Muusy-Island/issues
DefaultDirName={localappdata}\Programs\Muusy Island 2
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
MinVersion=10.0.22000
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableWelcomePage=yes
DisableReadyPage=no
DisableReadyMemo=yes
WizardStyle=modern
SetupIconFile=..\assets\muusy-island-icon.ico
UninstallDisplayIcon={app}\MuusyIsland2.exe
OutputDir=..\release
OutputBaseFilename=Muusy-Island-Setup
Compression=lzma2
SolidCompression=yes
AppMutex=Local\MuusyIslandRust2
CloseApplications=no
RestartApplications=no
ShowLanguageDialog=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
de.Guide=YouTube Music einrichten
en.Guide=Set up YouTube Music
de.Launch=Muusy Island starten
en.Launch=Launch Muusy Island

[Files]
Source: "..\portable\MuusyIsland2.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\portable\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\portable\bridges\*"; DestDir: "{app}\bridges"; Flags: ignoreversion recursesubdirs
Source: "connect.html"; DestDir: "{app}"; Flags: ignoreversion
Source: "Muusy-Firefox-1.5.9.xpi"; DestDir: "{app}\bridges"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Muusy Island\Muusy Island"; Filename: "{app}\MuusyIsland2.exe"; WorkingDir: "{app}"
Name: "{userprograms}\Muusy Island\{cm:Guide}"; Filename: "{app}\connect.html"; IconFilename: "{app}\MuusyIsland2.exe"
Name: "{userdesktop}\Muusy Island"; Filename: "{app}\MuusyIsland2.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\MuusyIsland2.exe"; Description: "{cm:Launch}"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\connect.html"; Description: "{cm:Guide}"; Flags: shellexec nowait postinstall skipifsilent unchecked

[Code]
const
  RunPath = 'Software\Microsoft\Windows\CurrentVersion\Run';

procedure CurStepChanged(CurStep: TSetupStep);
var
  Value: String;
begin
  if CurStep = ssPostInstall then
    if RegQueryStringValue(HKCU, RunPath, 'MuusyIsland2', Value) then
      if CompareText(ExtractFileName(RemoveQuotes(Value)), 'MuusyIsland2.exe') = 0 then
        RegWriteStringValue(HKCU, RunPath, 'MuusyIsland2', AddQuotes(ExpandConstant('{app}\MuusyIsland2.exe')));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Value: String;
begin
  if CurUninstallStep = usUninstall then
    if RegQueryStringValue(HKCU, RunPath, 'MuusyIsland2', Value) then
      if CompareText(RemoveQuotes(Value), ExpandConstant('{app}\MuusyIsland2.exe')) = 0 then
        RegDeleteValue(HKCU, RunPath, 'MuusyIsland2');
end;
