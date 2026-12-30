# 릴리스 빌드와 설치 파일을 만든다. 결과: target\installer\TraceLog-<버전>-setup.exe
#   powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
# NSIS 3이 필요하다. PATH에 없으면 Tauri가 받아 둔 것을 쓴다.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$bin = "$root\target\release"

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $makensis = Get-Item "$env:LOCALAPPDATA\tauri\NSIS*\Bin\makensis.exe" -ErrorAction SilentlyContinue |
        Select-Object -Last 1 -ExpandProperty FullName
}
if (-not $makensis) { throw 'NSIS 3의 makensis.exe를 찾지 못했습니다.' }

# 배포 파일에 빌드한 사람의 폴더 경로가 남지 않게 한다. --config로 넘기면 .cargo/config.toml의 설정에 더해진다.
$remap = "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=$env:USERPROFILE=~', '--remap-path-prefix=$root=tracelog']"
cargo build --release --config $remap --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw '릴리스 빌드에 실패했습니다.' }

# Windows에 기본으로 없는 런타임 DLL이 필요하면 깨끗한 PC에서 실행되지 않는다.
foreach ($name in 'tracelog.exe', 'tracelog-viewer.exe') {
    $text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$bin\$name"))
    if ($text -match '(?i)(vcruntime|msvcp)\d+\w*\.dll') { throw "$name 실행에 $($Matches[0])이 필요합니다." }
    if ($text.Contains($env:USERPROFILE)) { throw "$name 안에 빌드 경로가 남아 있습니다." }
}

$version = (Get-Item "$bin\tracelog.exe").VersionInfo.ProductVersion
$out = "$root\target\installer\TraceLog-$version-setup.exe"
New-Item -ItemType Directory -Force (Split-Path $out) | Out-Null
& $makensis /V2 /WX /INPUTCHARSET UTF8 "/DVERSION=$version" "/DBIN=$bin" "/DOUT=$out" "$root\installer\tracelog.nsi"
if ($LASTEXITCODE) { throw '설치 파일을 만들지 못했습니다.' }

"$out ($([math]::Round((Get-Item $out).Length / 1MB, 2))MB)"
"SHA256 $((Get-FileHash $out).Hash)"
