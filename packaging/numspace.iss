#define MyAppName "NumSpace"
#define MyAppVersion "4.3.0"
#define MyAppPublisher "NumSpace"
#define MyAppExeName "numspace.exe"

[Setup]
SetupIconFile=..\assets\numspace-icon.ico
AppId={{8F2C1A7B-3E4D-4F5A-9B6C-7D8E9F0A1B2C}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
OutputBaseFilename=NumSpace-Setup-{#MyAppVersion}
Compression=lzma
SolidCompression=yes
ArchitecturesInstallIn64BitMode=x64

[Files]
Source: "..\assets\numspace-icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\\target\\release\\numspace.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\\dist\\NumSpace\\python\\*"; DestDir: "{app}\\python"; Flags: ignoreversion recursesubdirs
Source: "..\\dist\\NumSpace\\samples\\*"; DestDir: "{app}\\samples"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\numspace-icon.ico"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\numspace-icon.ico"

[Run]
Filename: "{app}\\{#MyAppExeName}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent
