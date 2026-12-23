; Inno Setup script: iscc installer\spotflamer.iss  ->  dist\SpotFlamer-Setup-<version>.exe
; BinDir must contain spotflamer.exe, yt-dlp.exe, ffmpeg.exe and ffmpeg-LICENSE.txt

#ifndef BinDir
  #define BinDir "..\target\release"
#endif
#define AppName "SpotFlamer"
#define AppExe "spotflamer.exe"
#define AppVersion GetVersionNumbersString(BinDir + "\" + AppExe)
#if AppVersion == ""
  #error spotflamer.exe is missing or has no version information
#endif
#define AppVersion Copy(AppVersion, 1, RPos(".", AppVersion) - 1)

[Setup]
AppId={{8B0E5C0A-6D0B-4C55-9C1E-5B7F2D3A9E41}
AppName={#AppName}
AppVersion={#AppVersion}
; Per-user install: no admin rights, and the built-in updater can replace the exe
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
OutputDir=..\dist
OutputBaseFilename=SpotFlamer-Setup-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#BinDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\yt-dlp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\ffmpeg-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
