# Runs every browser check on target\release\crisp.exe, off the screen (through quiet.ps1), in four lanes
# side by side, then the speed test alone because it measures time. About 11 minutes; each lane may use
# 15% of the processor. Prints one line per check, writes results\check-all.json, and ends with
# exit code 1 if anything failed. The full output of each check is in tmp\check-all\.
# The print, PDF, import and YouTube checks, the two mixed and the two sites checks need the test build as well (see mixed-shell.ps1).
# Usage: powershell -File trial\check-all.ps1 [-Only theme,tls] [-Package] [-NoSpeed] [-Cpus 4-11] [-NormalPriority]
#   -Only     just the checks whose name contains one of these words; results\check-all.json then marks them as rerun
#   -Package  also the packaged zip in dist\ (scripts\package.ps1 first)
#   -Cpus     the logical processors to use (see quiet.ps1): the fast ones, when other programs keep the slow ones busy
#   -NormalPriority  as a user's browser runs: on a busy PC the low priority starves the checks, and they fail for it
param([string[]]$Only = @(), [switch]$Package, [switch]$NoSpeed, [string]$Cpus = '', [switch]$NormalPriority)

$root = $PSScriptRoot
$out = Join-Path $root 'tmp\check-all'
New-Item -ItemType Directory -Force $out | Out-Null
$counted = '(?m)^\s*(\d+) of \1 checks passed'
$passLine = '(?m)^PASS'
# name, script, arguments, what the output must contain
$lanes = @(
    @(  @('theme', 'theme-shell', '', $counted), @('downloads', 'downloads-shell', '', $counted), @('sleep', 'sleep-shell', '', $counted), @('mixed-asks', 'mixed-shell', '-Part asks', $counted),
        @('print', 'print-shell', '', $counted), @('pdf-view', 'pdf-shell', '-Part view', $counted), @('mitigations', 'mitigations-shell', '', '(?m)^WebKitNetworkProcess\.exe\s+True\s+True\s+True\s+True\s+True'),
        @('session-closed', 'session-shell', '-Part closed', $counted), @('session-crash', 'session-shell', '-Part crash', $counted),
        @('security', 'security-shell', '', '(?m)^score: (9\d|100) of 100')),
    @(  @('upload', 'upload-shell', '', $counted), @('library', 'library-shell', '', $counted), @('page', 'page-shell', '', $counted), @('sites-password', 'sites-shell', '-Part password', $counted), @('net', 'net-shell', '', $counted), @('drop', 'drop-shell', '', $counted), @('save', 'save-shell', '', $counted), @('timer', 'timer-shell', '', $counted),
        @('tabs', 'tabs-shell', '', $counted), @('repaint', 'repaint-shell', '', $counted), @('scaled-video', 'scaled-video-shell', '', $counted), @('video', 'video-shell', '', '(?s)(\d+) of \1 videos played.*Media Source[^\n]*frames drawn: RBR'),
        @('audio', 'audio-shell', '', $passLine), @('audio-many', 'audio-shell', '-Clip many', $passLine), @('webaudio', 'webaudio-shell', '', $counted), @('webaudio-quiet', 'webaudio-shell', '-Part quiet', $counted), @('gpu', 'gpu-shell', '', $counted), @('smoke', 'smoke-shell', '', 'score (9\d|100)/100')),
    @(  @('revoked', 'revoked-shell', '', $counted), @('mixed-parts', 'mixed-shell', '-Part parts', $counted), @('sites-danger', 'sites-shell', '-Part danger', $counted), @('probe-page', 'probe-shell', '', 'this process: 7 of 7 blocked'),
        @('probe-gpu', 'probe-shell', '-Process gpu', 'this process: 7 of 7 blocked'), @('probe-network', 'probe-shell', '-Process network', 'this process: 6 of 7 blocked'),
        @('file', 'file-shell', '', $counted), @('block', 'block-shell', '', $passLine), @('hide', 'hide-shell', '', $counted), @('youtube', 'youtube-shell', '', $counted), @('fonts', 'fonts-shell', '', $counted), @('text', 'text-shell', '', $counted), @('blur', 'blur-shell', '', $passLine), @('frames-draw', 'frames-shell', '-Part draw', $counted),
        @('fullscreen-page', 'fullscreen-shell', '-Part page', $counted), @('pdf-harm', 'pdf-shell', '-Part harm', $counted), @('session-many', 'session-shell', '-Part many', $counted),
        @('cookie', 'cookie-shell', '', 'on disk: no; read back after restart: yes')),
    @(  @('passwords', 'passwords-shell', '', $counted), @('import', 'import-shell', '', $counted), @('dashboard', 'dashboard-shell', '', $counted), @('tls', 'tls-shell', '', '(?m)^(\d+) of \1 as expected'), @('update', 'update-shell', '', $counted), @('frames-change', 'frames-shell', '-Part change', $counted), @('apart', 'apart-shell', '-Part open', $counted),
        @('fullscreen-ends', 'fullscreen-shell', '-Part ends', $counted), @('pdf-paper', 'pdf-shell', '-Part paper', $counted), @('clear', 'clear-shell', '', $counted),
        @('cross-cookies', 'cross-shell', '-Part cookies', $counted), @('guards', 'guards-shell', '', $counted))
)
if ($Package) { $lanes[3] += , @('package', 'package-shell', '', $counted) }

$one = {
    param($root, $out, $checks, $cpus, $normal)
    Set-Location (Split-Path $root -Parent)  # jobs start in Documents
    foreach ($c in $checks) {
        $t = Get-Date
        $file = Join-Path $out "$($c[0]).txt"
        $more = @(if ($c[2]) { '-Arguments', $c[2] }; if ($cpus) { '-Cpus', $cpus }; if ($normal) { '-NormalPriority' })  # PowerShell drops an empty argument
        & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'quiet.ps1') -Script (Join-Path $root "$($c[1]).ps1") -TimeoutSeconds 420 @more *> $file
        $text = [IO.File]::ReadAllText($file) -replace "`r", ''
        $failed = @($text -split "`n" | Where-Object { $_ -match '^FAIL\b|\bFAIL$' } | ForEach-Object { $_.Trim() })
        [pscustomobject]@{ name = $c[0]; pass = ($text -match $c[3]) -and $failed.Count -eq 0; seconds = [int]((Get-Date) - $t).TotalSeconds; failed = $failed }
    }
}
# The checks leave their test profiles behind, so a failure can be looked at. Those of the days before are not needed.
$old = @(Get-ChildItem -LiteralPath (Join-Path $root 'profiles') -Directory -ErrorAction SilentlyContinue | Where-Object { $_.LastWriteTime -lt (Get-Date).AddDays(-1) })
foreach ($o in $old) { cmd /c rd /s /q "\\?\$($o.FullName)" }
if ($old.Count) { "deleted $($old.Count) test profiles of the days before" }
$t0 = Get-Date
$jobs = foreach ($lane in $lanes) {
    $mine = @($lane | Where-Object { $n = $_[0]; -not $Only -or @($Only -split ',' | Where-Object { $n -like "*$_*" }).Count })
    if ($mine.Count) { Start-Job -ScriptBlock $one -ArgumentList $root, $out, $mine, $Cpus, ([bool]$NormalPriority) }
}
$results = @($jobs | Wait-Job | Receive-Job)
$jobs | Remove-Job
foreach ($r in $results | Sort-Object name) {
    '{0}  {1,-14} {2,4} s{3}' -f $(if ($r.pass) { 'PASS' } else { 'FAIL' }), $r.name, $r.seconds, $(if ($r.failed) { '  ' + ($r.failed -join ' | ') } elseif (-not $r.pass) { "  no pass line: see tmp\check-all\$($r.name).txt" })
}
$speed = $null
if (-not $NoSpeed -and -not $Only) {
    $more = @(if ($Cpus) { '-Cpus', $Cpus }; if ($NormalPriority) { '-NormalPriority' })
    $speed = (& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root 'quiet.ps1') -Script (Join-Path $root 'speed-shell.ps1') -Arguments '-Runs 5 -Out check-all-speed.json' -TimeoutSeconds 300 @more | Where-Object { $_ -match '^median' }) -replace '^median: ', ''
    "speed: $speed"
}
$passed = @($results | Where-Object pass).Count
[ordered]@{ date = (Get-Date -Format s); minutes = [math]::Round(((Get-Date) - $t0).TotalMinutes, 1); passed = $passed; total = $results.Count; speed = $speed
    checks = @($results | Sort-Object name | ForEach-Object { [ordered]@{ name = $_.name; pass = $_.pass; seconds = $_.seconds } }) } |
    ConvertTo-Json -Depth 5 | ForEach-Object { if (-not $Only) { [IO.File]::WriteAllText((Join-Path $root 'results\check-all.json'), $_) } }
"$passed of $($results.Count) checks passed in {0:n1} minutes" -f ((Get-Date) - $t0).TotalMinutes
# A rerun of a few checks takes its place in the results of the last full run, marked as one.
$file = Join-Path $root 'results\check-all.json'
if ($Only -and (Test-Path $file)) {
    $all = Get-Content $file -Raw | ConvertFrom-Json
    foreach ($c in $all.checks) { $r = @($results | Where-Object name -eq $c.name)[0]; if ($r) { $c.pass = $r.pass; $c.seconds = $r.seconds; $c | Add-Member rerun $true -Force } }
    $all.passed = @($all.checks | Where-Object pass).Count
    [IO.File]::WriteAllText($file, ($all | ConvertTo-Json -Depth 5))
    "with the last full run: $($all.passed) of $($all.total)"
}
if ($passed -ne $results.Count) { exit 1 }
