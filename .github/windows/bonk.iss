; SPDX-License-Identifier: MIT
; SPDX-FileCopyrightText: 2026 FantasmaGlad
; Per-user install without administrator rights: elevation is asked only when a disk is written.
#define Version GetEnv("BONK_VERSION")
#define Arch GetEnv("BONK_ARCH")
#define Allowed GetEnv("BONK_ALLOWED")

[Setup]
AppId={{5C7C1D0E-7A3E-4C8B-9B2F-B0A1C0B0C0B1}
AppName=Bonk
AppVersion={#Version}
AppPublisher=FantasmaGlad
AppPublisherURL=https://github.com/FantasmaGlad/Bonk
DefaultDirName={autopf}\Bonk
DefaultGroupName=Bonk
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ChangesEnvironment=yes
OutputBaseFilename=bonk-{#Version}-windows-{#Arch}-setup
OutputDir=..\..\dist
SetupIconFile=..\..\crates\bonk\assets\bonk.ico
UninstallDisplayIcon={app}\bonk.exe
LicenseFile=..\..\LICENSE
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed={#Allowed}
ArchitecturesInstallIn64BitMode={#GetEnv("BONK_64")}

[Files]
Source: "{#GetEnv('BONK_EXE')}"; DestDir: "{app}"; DestName: "bonk.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\Bonk"; Filename: "{app}\bonk.exe"

; A bonk://install/<image> link opens the window on that image; the user still chooses the disk and writes.
[Registry]
Root: HKA; Subkey: "Software\Classes\bonk"; ValueType: string; ValueName: ""; ValueData: "URL:Bonk"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\bonk"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\bonk\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\bonk.exe,0"
Root: HKA; Subkey: "Software\Classes\bonk\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\bonk.exe"" gui --link ""%1"""

[Run]
Filename: "{app}\bonk.exe"; Description: "Bonk"; Flags: nowait postinstall skipifsilent
