# Builds the PDF reader (crates\crisp-pdf, WebAssembly) and puts it and its viewer where the engine looks for them:
# WebKit.resources\pdf next to WebKit2.dll. Takes about half a minute the first time.
#   powershell -File scripts\build-pdf.ps1 [-To <folder with WebKit2.dll>] [-Jobs 4]
# Needs Rust's WebAssembly part once: rustup target add wasm32-unknown-unknown
param([string]$To = '', [int]$Jobs = 4)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$crate = Join-Path $root 'crates\crisp-pdf'
if (-not $To) { $To = Join-Path $root 'third_party\WebKit\WebKitBuild\Release\bin' }
if (-not (Test-Path (Join-Path $To 'WebKit2.dll'))) { throw "There is no WebKit2.dll in $To." }

# The folder names of this PC stay out of the file.
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS = (@('-Ctarget-feature=+simd128', '-Clink-arg=--max-memory=1073741824', '-Clink-arg=-zstack-size=8388608') +
    @("--remap-path-prefix=$cargo=cargo", "--remap-path-prefix=$root=crisp")) -join ' '
Push-Location $crate
try {
    $before = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    & cargo build --release --locked --target wasm32-unknown-unknown -j $Jobs
    $failed = $LASTEXITCODE; $ErrorActionPreference = $before
    if ($failed) { throw "cargo ended with $failed." }
    # The licences of its parts, for the zip (licenses\pdf-reader.txt).
    $vendor = Join-Path $root 'target\crisp-pdf\vendor'
    $ErrorActionPreference = 'Continue'
    & cargo vendor --locked --offline -q $vendor | Out-Null
    $failed = $LASTEXITCODE
    if (-not $failed) { & python (Join-Path $PSScriptRoot 'pdf-licences.py') $vendor (Join-Path $root 'target\crisp-pdf\licences.txt'); $failed = $LASTEXITCODE }
    $ErrorActionPreference = $before
    if ($failed) { throw 'The licences of the PDF reader could not be collected.' }
} finally { Pop-Location }

$folder = Join-Path $To 'WebKit.resources\pdf'
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item (Join-Path $root 'target\crisp-pdf\wasm32-unknown-unknown\release\crisp_pdf.wasm') (Join-Path $folder 'crisp-pdf.wasm') -Force
foreach ($f in 'viewer.html', 'viewer.css', 'viewer.js', 'worker.js') { Copy-Item (Join-Path $crate "viewer\$f") $folder -Force }
$size = (Get-ChildItem $folder | Measure-Object Length -Sum).Sum
"PDF viewer in place: {0} files, {1:N2} MB" -f @(Get-ChildItem $folder).Count, ($size / 1e6)
