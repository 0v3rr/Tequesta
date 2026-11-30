#define MyAppName "Tequesta"
#ifndef MyAppVersion
  #define MyAppVersion "0.1.7-pre"
#endif
#define MyAppPublisher "Tequesta"
#define MyAppExeName "Tequesta.exe"

[Setup]
AppId={{8E6B9B4D-2F4A-4C7E-9A1D-5B3E7C8F1A2B}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=Tequesta-Setup-{#MyAppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; The icon is not in the source tree (assets/ is ignored); use it when a local
; copy is present, so a release build with the branding assets still gets it.
#if FileExists(AddBackslash(SourcePath) + "..\assets\tequesta.ico")
SetupIconFile=..\assets\tequesta.ico
#endif
UninstallDisplayIcon={app}\{#MyAppExeName}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\dist\Tequesta-win64\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Tequesta"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"
Name: "{autodesktop}\Tequesta"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"
