[Setup]
AppId=ir.kasra.kasrang
AppName=KadooBerry
AppVersion=2.6.2
AppPublisher=ENSANIC
DefaultDirName={autopf}\KadooBerry
DisableProgramGroupPage=yes
MinVersion=10.0.17763
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\build\dist
#ifdef Offline
OutputBaseFilename=KadooBerry-Windows-x64-Offline
#else
OutputBaseFilename=KadooBerry-Windows-x64-Setup
#endif
SetupIconFile=icons\icon.ico
UninstallDisplayIcon={app}\kadooberry.exe
WizardStyle=modern
Compression=lzma2/ultra64
SolidCompression=yes
PrivilegesRequired=admin
CloseApplications=yes

[Tasks]
Name: "desktopicon"; Description: "Add KadooBerry to the desktop"; GroupDescription: "Shortcuts:"; Flags: unchecked

[InstallDelete]
Type: files; Name: "{autoprograms}\KasraNG.lnk"
Type: files; Name: "{app}\kasrang.exe"

[Files]
Source: "..\LICENSE"; DestDir: "{app}\licenses"; DestName: "KadooBerry-GPL.txt"
#ifdef Offline
Source: "..\build\WebView2-x64.exe"; Flags: dontcopy nocompression
#else
Source: "..\build\WebView2-bootstrap.exe"; DestName: "WebView2-x64.exe"; Flags: dontcopy nocompression
#endif
Source: "target\release\kadooberry.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\build\xray\xray.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\build\xray\kb-transport.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\build\xray\wintun.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\build\xray\LICENSE*"; DestDir: "{app}\licenses"
Source: "..\IP-DATA.md"; DestDir: "{app}\licenses"
Source: "..\licenses\SING-BOX.txt"; DestDir: "{app}\licenses"
Source: "..\licenses\FONT-LICENSE-*.txt"; DestDir: "{app}\licenses"

[Registry]
Root: HKLM; Subkey: "Software\Classes\kadooberry"; ValueType: string; ValueName: ""; ValueData: "URL:KadooBerry Protocol"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Classes\kadooberry"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKLM; Subkey: "Software\Classes\kadooberry\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\kadooberry.exe"",0"
Root: HKLM; Subkey: "Software\Classes\kadooberry\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\kadooberry.exe"" ""%1"""

[Icons]
Name: "{autodesktop}\KadooBerry"; Filename: "{app}\kadooberry.exe"; Tasks: desktopicon
Name: "{autoprograms}\KadooBerry"; Filename: "{app}\kadooberry.exe"

[Run]
Filename: "{app}\kadooberry.exe"; Description: "Open KadooBerry"; Flags: nowait postinstall skipifsilent runasoriginaluser

[Code]
function HasRuntime: Boolean;
var
  Version: String;
begin
  Result := RegQueryStringValue(HKLM32, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}', 'pv', Version)
    and (Version <> '') and (Version <> '0.0.0.0');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  if HasRuntime then exit;
  ExtractTemporaryFile('WebView2-x64.exe');
  if not Exec(ExpandConstant('{tmp}\WebView2-x64.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, Code)
     or not HasRuntime then
#ifdef Offline
    Result := 'WebView2 installation failed. Please check the Windows installation log and retry.';
#else
    Result := 'WebView2 could not be installed. Check your connection or use the offline installer.';
#endif
end;
