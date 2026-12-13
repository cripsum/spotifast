; L'installer per Windows di Spotifast Godo (Inno Setup 6.3 o successivo):
;
;   iscc /DVersion=0.18.0 /DPayload=cartella /DOutputDir=dist godo\windows\installer.iss
;
; Non chiede i permessi di amministratore e convive con lo Spotifast
; ufficiale: cartella, menu Start e disinstallazione sono suoi. I link
; spotify: restano a chi li ha. Le immagini nella cartella "sfondi" accanto
; all'installer vengono copiate insieme al programma.

#ifndef Version
  #error Version must be defined
#endif
#ifndef Payload
  #error Payload must be defined
#endif
#ifndef OutputDir
  #error OutputDir must be defined
#endif
#define AppName "Spotifast Godo"
#define AppExe "spotifast-godo.exe"

[Setup]
; Da non cambiare mai: distingue un aggiornamento da un programma nuovo.
AppId={{6F0B0F6C-6A0E-4C57-9B7F-2D6C1E8A4B93}
AppName={#AppName}
AppVersion={#Version}
AppVerName={#AppName} {#Version}
AppPublisher=Spotifast Godo (non ufficiale)
AppCopyright=© 2026 Carmine Paolino, licenza MIT. Versione modificata.
DefaultDirName={localappdata}\Programs\{#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutputDir}
OutputBaseFilename=Spotifast-Godo-Setup
SetupIconFile=..\icona.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
VersionInfoVersion={#Version}.0

[Languages]
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#Payload}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{src}\sfondi\*"; DestDir: "{app}\sfondi"; Flags: external ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\sfondi"
