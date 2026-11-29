#ifndef MyAppVersion
  #define MyAppVersion "0.4.0"
#endif

#ifndef MyAppBaseVersion
  #define MyAppBaseVersion "0.4.0.0"
#endif

#ifndef SourceDir
  #define SourceDir "..\target\inno-source"
#endif

#ifndef OutputDir
  #define OutputDir "..\target\release-assets"
#endif

#ifndef OutputBaseFilename
  #define OutputBaseFilename "PackCraft-v" + MyAppVersion + "-windows-x64-setup"
#endif

#ifndef AppIcon
  #define AppIcon "..\src-tauri\icons\icon.ico"
#endif

[Setup]
AppId={{F7BEB4E0-4B7B-48D3-ADBA-66EE25655759}
AppName=PackCraft
AppVersion={#MyAppVersion}
AppVerName=PackCraft {#MyAppVersion}
AppPublisher=Evan0148
AppPublisherURL=https://github.com/Evan0148/PackCraft
AppSupportURL=https://github.com/Evan0148/PackCraft/issues
AppUpdatesURL=https://github.com/Evan0148/PackCraft/releases
DefaultDirName={autopf}\PackCraft
DefaultGroupName=PackCraft
AllowNoIcons=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile={#AppIcon}
UninstallDisplayIcon={app}\PackCraft.exe
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
VersionInfoVersion={#MyAppBaseVersion}
VersionInfoDescription=PackCraft Setup
VersionInfoCopyright=Copyright (C) 2026 Evan0148

[Languages]
Name: "chinesesimplified"; MessagesFile: "Languages\ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceDir}\PackCraft.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\PackCraft"; Filename: "{app}\PackCraft.exe"
Name: "{autodesktop}\PackCraft"; Filename: "{app}\PackCraft.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\PackCraft.exe"; Description: "{cm:LaunchProgram,PackCraft}"; Flags: nowait postinstall skipifsilent

[Registry]
Root: HKCU64; Subkey: "Software\PackCraft\Install"; ValueType: string; ValueName: "InstallRoot"; ValueData: "{app}"; Flags: uninsdeletekey
Root: HKCU64; Subkey: "Software\PackCraft\Install"; ValueType: string; ValueName: "Version"; ValueData: "{#MyAppVersion}"; Flags: uninsdeletevalue
