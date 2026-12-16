; Per-user Windows installer (ADR-0028). Built by `cargo xtask installer`, which passes
; AppVersion and SourceDir. Unsigned: SmartScreen warns on first run.
[Setup]
AppId={{6B0E2F0A-3C55-4B8F-9D7E-2A1C5E9F4B21}
AppName=Alpana
AppVersion={#AppVersion}
DefaultDirName={autopf}\Alpana
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
ChangesAssociations=yes
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\Alpana.exe
OutputBaseFilename=Alpana-{#AppVersion}-win-x64-setup
Compression=lzma2
SolidCompression=yes

[Tasks]
Name: "associate"; Description: "Open .mmd, .mermaid and .alpdiag files with Alpana"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Alpana"; Filename: "{app}\Alpana.exe"

[Registry]
Root: HKA; Subkey: "Software\Classes\Alpana.Diagram"; ValueType: string; ValueData: "Alpana Diagram"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Alpana.Diagram\DefaultIcon"; ValueType: string; ValueData: "{app}\Alpana.exe,0"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Alpana.Diagram\shell\open\command"; ValueType: string; ValueData: """{app}\Alpana.exe"" ""%1"""; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mmd\OpenWithProgids"; ValueType: string; ValueName: "Alpana.Diagram"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.mermaid\OpenWithProgids"; ValueType: string; ValueName: "Alpana.Diagram"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.alpdiag\OpenWithProgids"; ValueType: string; ValueName: "Alpana.Diagram"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate

[Run]
Filename: "{app}\Alpana.exe"; Description: "Start Alpana"; Flags: nowait postinstall skipifsilent
