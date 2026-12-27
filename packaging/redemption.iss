; Optional Inno Setup script to package Redemption 2.0 into a clean, signed Redemption-2.0-Setup.exe.
; Redemption 2.0 also works 100% portably by running Redemption.exe directly with zero installation.

#define MyAppName "Redemption 2.0"
#define MyAppVersion "2.0.0"
#define MyAppPublisher "Redemption 2.0"
#define MyAppExeName "Redemption.exe"

[Setup]
AppId={{8F54A3E9-B102-4E4F-9C35-942E6D7E5C01}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\Programs\Redemption
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
SetupIconFile=assets\redemption.ico
OutputDir=..\target\packaging
OutputBaseFilename=Redemption-2.0-Setup
Compression=lzma2
SolidCompression=no
WizardStyle=modern
; SignTool=redemption $f   ; Enable when signing with Authenticode / Azure Trusted Signing

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"

[Tasks]
Name: "autostart"; Description: "Run Redemption 2.0 automatically when Windows starts"; Flags: unchecked

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "RedemptionShell"; ValueData: """{app}\{#MyAppExeName}"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#MyAppExeName}"; Parameters: "--try"; Description: "Launch Redemption 2.0"; Flags: nowait postinstall skipifsilent
