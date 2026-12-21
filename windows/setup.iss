[Setup]
AppId=ir.kasra.kasrang
AppName=KasraNG
AppVersion=1.2.0
AppPublisher=Kasra-Borjloo
DefaultDirName={autopf}\KasraNG
DisableProgramGroupPage=yes
MinVersion=10.0.17763
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\build\dist
OutputBaseFilename=KasraNG-Windows-x64-Setup
SetupIconFile=icons\icon.ico
UninstallDisplayIcon={app}\kasrang.exe
WizardStyle=modern
Compression=lzma2/fast
PrivilegesRequired=admin
CloseApplications=yes

[Files]
Source: "..\build\WebView2-x64.exe"; Flags: dontcopy nocompression
Source: "target\release\kasrang.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\build\xray\xray.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\build\xray\wintun.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\build\xray\LICENSE*"; DestDir: "{app}\licenses"
Source: "..\IP-DATA.md"; DestDir: "{app}\licenses"

[Icons]
Name: "{autoprograms}\KasraNG"; Filename: "{app}\kasrang.exe"

[Run]
Filename: "{app}\kasrang.exe"; Description: "Open KasraNG"; Flags: nowait postinstall skipifsilent runasoriginaluser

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
    Result := 'WebView2 installation failed. Please check the Windows installation log and retry.';
end;
