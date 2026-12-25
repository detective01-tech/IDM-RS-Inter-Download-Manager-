#ifndef MyAppVersion
  #define MyAppVersion "0.8.4"
#endif

[Setup]
AppId={{8F3B9C1A-62E4-4A7D-9B18-4D2F0A9C7E11}
AppName=Internet Download Manager (IDM-RS)
AppVersion={#MyAppVersion}
AppPublisher=IDM-RS
AppPublisherURL=https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-
AppSupportURL=https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-/issues
DefaultDirName={localappdata}\Programs\IDM-RS
DefaultGroupName=IDM-RS
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=IDM-RS-{#MyAppVersion}-Setup-x64
SetupIconFile=..\assets\idm-rs.ico
UninstallDisplayIcon={app}\idm-rs.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\dist\.win-staging\idm-rs.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\.win-staging\idm-rs-host.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\.win-staging\bin\*"; DestDir: "{app}\bin"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\assets\idm-rs.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\extension\*"; DestDir: "{app}\extension"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\scripts\setup-browser.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\.win-staging\com.idmrs.host.firefox.json"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Internet Download Manager (IDM-RS)"; Filename: "{app}\idm-rs.exe"; IconFilename: "{app}\idm-rs.ico"
Name: "{group}\Setup Browser Extension (IDM-RS)"; Filename: "powershell.exe"; Parameters: "-ExecutionPolicy Bypass -NoExit -File ""{app}\setup-browser.ps1"""; IconFilename: "{app}\idm-rs.ico"
Name: "{group}\Uninstall IDM-RS"; Filename: "{uninstallexe}"
Name: "{autodesktop}\IDM-RS"; Filename: "{app}\idm-rs.exe"; IconFilename: "{app}\idm-rs.ico"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "SOFTWARE\Mozilla\NativeMessagingHosts\com.idmrs.host"; ValueType: string; ValueName: ""; ValueData: "{app}\com.idmrs.host.firefox.json"; Flags: uninsdeletekey

[Run]
Filename: "{app}\idm-rs.exe"; Description: "Launch IDM-RS now"; Flags: nowait postinstall skipifsilent
