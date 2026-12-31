# Records what the engine does while it runs Speedometer, ordinary sites and trial\train\index.html, and merges that into
# the profile the compiler tunes the engine with (third_party\pgo\<WebKit commit>.profdata, about 6 minutes). Needs the
# recording engine (scripts\build-webkit.ps1 -Record) and the test build of crisp.exe (see run-compat.js in the README).
# Run it through quiet.ps1. Afterwards scripts\build-webkit.ps1 uses the new profile by itself.
param([string[]]$Parts = @('speedometer', 'page', 'sites-1', 'sites-2', 'sites-3'), [switch]$NoMerge)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$Parts = $Parts | ForEach-Object { $_ -split ',' }
$app = Join-Path $PSScriptRoot 'tmp\record'
$bin = Join-Path $repo 'third_party\WebKit\WebKitBuild\P\Release\bin'
$raw = Join-Path $PSScriptRoot 'tmp\recordings'
if (-not (Test-Path "$bin\WebKit2.dll")) { throw 'no recording engine: scripts\build-webkit.ps1 -Record' }
New-Item -ItemType Directory -Force $app, $raw, (Join-Path $repo 'third_party\pgo') | Out-Null
robocopy $bin $app /MIR /XF *.pdb *.lib *.exp crisp*.* /NFL /NDL /NJH /NJS | Out-Null
Copy-Item (Join-Path $repo 'target\automation\release\crisp.exe') $app -Force
foreach ($list in 'third_party\revoked\crisp-revoked.bin', 'third_party\sites\crisp-dangerous.bin', 'third_party\sites\crisp-known.bin') { Copy-Item (Join-Path $repo $list) $app -Force }
$env:TRIAL_CRISP_EXE = Join-Path $app 'crisp.exe'
$jobs = foreach ($part in $Parts) {
    $folder = Join-Path $raw $part
    if (Test-Path $folder) { Get-ChildItem $folder -File | ForEach-Object { [IO.File]::Delete($_.FullName) } }
    New-Item -ItemType Directory -Force $folder | Out-Null
    # The sandboxed processes save here themselves: page and GPU process (AppContainer), network process (low, restricted).
    icacls $folder /grant '*S-1-15-2-1:(OI)(CI)M' '*S-1-1-0:(OI)(CI)M' /setintegritylevel '(OI)(CI)L' | Out-Null
    Start-Process node "`"$PSScriptRoot\train-webkit.js`" `"$folder`" $part" -PassThru -NoNewWindow
    Start-Sleep 2
}
$jobs | ForEach-Object { $_.WaitForExit() }
if ($NoMerge) { exit 0 }
$files = Get-ChildItem $raw -Recurse -Filter *.profraw | Where-Object Length -gt 0
# Speedometer counts double: it stands for scripts that change pages, the most common work.
$list = Join-Path $raw 'files.txt'
[IO.File]::WriteAllLines($list, [string[]]($files | ForEach-Object { "$(if ($_.Directory.Name -eq 'speedometer') { 2 } else { 1 }),$($_.FullName)" }))
$commit = ((Get-Content (Join-Path $repo 'patches\webkit\BASE') -TotalCount 1) -split ' ')[0].Substring(0, 9)
$out = Join-Path $repo "third_party\pgo\$(Get-Date -Format yyyyMMdd-HHmm)-$commit.profdata"
& "$env:ProgramFiles\LLVM\bin\llvm-profdata.exe" merge --failure-mode=all --num-threads=4 --sparse -o $out -f $list
if ($LASTEXITCODE -ne 0) { throw 'merge failed' }
"$($files.Count) recordings, {0:N0} MB -> $(Split-Path $out -Leaf), {1:N1} MB" -f (($files | Measure-Object Length -Sum).Sum / 1e6), ((Get-Item $out).Length / 1e6)
