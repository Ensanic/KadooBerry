param([string]$Compiler = 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe')
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
New-Item build -ItemType Directory -Force | Out-Null
function Fetch-VerifiedBinary($Url, $File, $Hash) {
    if (!(Test-Path $File) -or (Get-FileHash $File).Hash -ne $Hash) {
        curl.exe -fsSL --retry 4 --output $File $Url
        if ($LASTEXITCODE -ne 0 -or (Get-FileHash $File).Hash -ne $Hash) { throw "Verification failed for $File" }
    }
}
$core = Get-Content scripts/core.env | Where-Object { $_ -match '^\w+=' } | ConvertFrom-StringData
Fetch-VerifiedBinary "https://github.com/XTLS/Xray-core/releases/download/$($core.XRAY_VERSION)/Xray-windows-64.zip" 'build/xray.zip' $core.XRAY_WINDOWS_SHA256
Expand-Archive build/xray.zip build/xray -Force
$env:GOTOOLCHAIN = "auto"
go -C transport build -mod=mod -trimpath -tags with_quic -ldflags="-s -w" -o ../build/xray/kb-transport.exe .
if ($LASTEXITCODE -ne 0) { throw "TUIC transport build failed" }
Fetch-VerifiedBinary 'https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/d12b912b-206f-4527-a4ae-0133f69b69e6/MicrosoftEdgeWebView2RuntimeInstallerX64.exe' 'build/WebView2-x64.exe' '6cc7c2c8b4b220aac1d593aa80b1bec425933cfc5c57f2a0156409fc13580e01'
Fetch-VerifiedBinary 'https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/4bc20d94-f9f6-4fe1-bc75-0d3a6987e74e/MicrosoftEdgeWebview2Setup.exe' 'build/WebView2-bootstrap.exe' '8d44f412d5e751fa5b8c894c4454897f575a9be2872d6a50a50df41bf9639309'
foreach ($runtime in 'build/WebView2-x64.exe','build/WebView2-bootstrap.exe') {
    $signature = Get-AuthenticodeSignature $runtime
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'CN=Microsoft Corporation,') { throw 'Invalid WebView2 runtime signature' }
}
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
$env:KASRANG_TEST_XRAY = (Resolve-Path build/xray/xray.exe).Path
cargo test --locked --release --manifest-path windows/Cargo.toml
if ($LASTEXITCODE -ne 0) { throw "Rust tests failed" }
cargo build --locked --release --manifest-path windows/Cargo.toml
if ($LASTEXITCODE -ne 0) { throw "Rust build failed" }
if (!(Test-Path $Compiler)) { $Compiler = (Get-Command ISCC.exe).Source }
& $Compiler windows/setup.iss
if ($LASTEXITCODE -ne 0) { throw "Packaging failed" }

& $Compiler /DOffline windows/setup.iss
if ($LASTEXITCODE -ne 0) { throw "Offline packaging failed" }

$portable = Join-Path (Resolve-Path build) ("portable-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path "$portable/licenses" -Force | Out-Null
Copy-Item windows/target/release/kadooberry.exe,build/xray/xray.exe,build/xray/kb-transport.exe,build/xray/wintun.dll -Destination $portable
if (Test-Path windows/target/release/WebView2Loader.dll) { Copy-Item windows/target/release/WebView2Loader.dll $portable }
Copy-Item LICENSE,IP-DATA.md,build/xray/LICENSE*,licenses/SING-BOX.txt,licenses/FONT-LICENSE-*.txt -Destination "$portable/licenses"
Copy-Item LICENSE "$portable/licenses/KadooBerry-GPL.txt"
New-Item -ItemType File "$portable/portable.flag" | Out-Null
Compress-Archive -Path "$portable/*" -DestinationPath build/dist/KadooBerry-Windows-x64-Portable.zip -Force
