; Inno Setup 6 installer script for Ports Desktop Terminal & Localhost Manager

#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

#ifndef RepoRoot
  #define RepoRoot ".."
#endif

#ifndef ExePath
  #define ExePath RepoRoot + "\target\release\ports-rust.exe"
#endif

#ifndef IconPath
  #define IconPath RepoRoot + "\target\release\ports.ico"
#endif

#ifndef OutputDir
  #define OutputDir RepoRoot + "\dist"
#endif

[Setup]
AppId={{8E9F4E2D-5C71-4B94-9A2E-7D6C8A4B0F10}
AppName=Ports
AppVersion={#AppVersion}
AppVerName=Ports {#AppVersion}
AppPublisher=kenesuino
AppPublisherURL=https://github.com/kenesuino/Ports
AppSupportURL=https://github.com/kenesuino/Ports/issues
AppUpdatesURL=https://github.com/kenesuino/Ports/releases
DefaultDirName={autopf}\Ports
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern dynamic
SetupIconFile={#IconPath}
UninstallDisplayIcon={app}\ports-rust.exe
UninstallDisplayName=Ports
CloseApplications=yes
RestartApplications=yes
Compression=lzma2/ultra64
SolidCompression=yes
OutputDir={#OutputDir}
OutputBaseFilename=Ports-Setup-{#AppVersion}
VersionInfoVersion={#AppVersion}.0
VersionInfoProductName=Ports
VersionInfoDescription=Ports Desktop Terminal & Localhost Manager Setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "Launch Ports automatically when Windows starts"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; DestName: "ports-rust.exe"; Flags: ignoreversion
Source: "{#RepoRoot}\PORTS.svg"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Ports"; Filename: "{app}\ports-rust.exe"; Comment: "Workspace-aware Windows terminal & localhost port manager"
Name: "{autodesktop}\Ports"; Filename: "{app}\ports-rust.exe"; Tasks: desktopicon; Comment: "Workspace-aware Windows terminal & localhost port manager"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Ports"; ValueData: """{app}\ports-rust.exe"" --background"; Tasks: autostart; Flags: uninsdeletevalue
; Ensure uninstall removes the startup Run entry even if enabled later inside Ports Preferences
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Ports"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\ports-rust.exe"; Description: "{cm:LaunchProgram,Ports}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\ports-rust.exe"; Flags: nowait postinstall skipifnotsilent
