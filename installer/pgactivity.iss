#ifndef AppVersion
  #error AppVersion must be passed by scripts/build-installer.ps1
#endif
#define AppName "PGActivity-RS"
#define AppExe "pgactivity.exe"

[Setup]
AppId={{EA3D194A-1C3E-4A93-A861-C8652A971E68}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=PGActivity-RS
AppPublisherURL=https://github.com/pastrello/pg_atividade
AppSupportURL=https://github.com/pastrello/pg_atividade/issues
DefaultDirName={localappdata}\Programs\PGActivity-RS
DefaultGroupName=PGActivity-RS
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\installer-dist
OutputBaseFilename=PGActivity-RS-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\{#AppExe}
CloseApplications=yes
RestartApplications=no
UsePreviousAppDir=yes
UsePreviousTasks=yes

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\dist\pgactivity.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\PGActivity-RS"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"
Name: "{autodesktop}\PGActivity-RS"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,PGActivity-RS}"; Flags: nowait postinstall skipifsilent unchecked

; User data in %LOCALAPPDATA%\PGActivity-RS and Credential Manager are deliberately
; not installed, modified or removed. No service, scheduled task or firewall rule.
