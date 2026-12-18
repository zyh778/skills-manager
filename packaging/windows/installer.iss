#ifndef MyAppVersion
  #define MyAppVersion "0.2.0"
#endif
#ifndef MyNumericVersion
  #define MyNumericVersion "0.2.0.0"
#endif
#ifndef MyAppTag
  #define MyAppTag "v0.2.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\..\target\x86_64-pc-windows-msvc\release\skills-manager.exe"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif
#ifndef OutputBaseFilename
  #define OutputBaseFilename "skills-manager-v0.2.0-windows-amd64-setup"
#endif

[Setup]
AppId={{8F6C2B9A-4E1D-4C8B-9A3E-7D2F5E1B8C40}
AppName=Skills Manager
AppVersion={#MyAppVersion}
AppVerName=Skills Manager {#MyAppTag}
AppPublisher=Skills Manager Contributors
AppPublisherURL=https://github.com/zyh778/skills-manager
AppSupportURL=https://github.com/zyh778/skills-manager/issues
AppUpdatesURL=https://github.com/zyh778/skills-manager/releases
DefaultDirName={autopf}\Skills Manager
DefaultGroupName=Skills Manager
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
SetupIconFile=app_logo.ico
UninstallDisplayIcon={app}\skills-manager.exe
UninstallDisplayName=Skills Manager
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseFilename}
VersionInfoVersion={#MyNumericVersion}
VersionInfoDescription=Skills Manager Setup
VersionInfoProductName=Skills Manager
VersionInfoProductVersion={#MyNumericVersion}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
#ifdef ChineseIsl
Name: "chinesesimplified"; MessagesFile: "{#ChineseIsl}"
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Skills Manager"; Filename: "{app}\skills-manager.exe"
Name: "{autodesktop}\Skills Manager"; Filename: "{app}\skills-manager.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\skills-manager.exe"; Description: "{cm:LaunchProgram,Skills Manager}"; Flags: nowait postinstall skipifsilent
