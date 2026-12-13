; Installeur Windows de SilverDoc (Inno Setup 6).
; Installation par utilisateur, sans droits administrateur. Les données restent dans %APPDATA%\SilverDoc
; et ne sont jamais supprimées par la désinstallation.
#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{6E0C9F4A-3B57-4C1E-9D2A-5C8B7F1A2D30}
AppName=SilverDoc
AppVersion={#Version}
AppVerName=SilverDoc {#Version}
AppPublisher=SilverDoc
DefaultDirName={localappdata}\Programs\SilverDoc
DisableProgramGroupPage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
OutputDir=..\..
OutputBaseFilename=SilverDoc-setup
SetupIconFile=silverdoc.ico
UninstallDisplayIcon={app}\silverdoc.exe
UninstallDisplayName=SilverDoc
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "Créer une icône sur le bureau"; GroupDescription: "Raccourcis :"

[Files]
Source: "..\..\target\release\silverdoc.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\SilverDoc"; Filename: "{app}\silverdoc.exe"
Name: "{autodesktop}\SilverDoc"; Filename: "{app}\silverdoc.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\silverdoc.exe"; Description: "Lancer SilverDoc"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{cmd}"; Parameters: "/C taskkill /IM silverdoc.exe /F"; Flags: runhidden; RunOnceId: "StopSilverDoc"
