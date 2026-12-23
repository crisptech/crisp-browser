# What Crisp says when a connection fails: a site that hangs up is not a site with outdated encryption.
# tls-fail-server.js plays 8 sites on 127.0.0.1. Writes results\drop-shell.json. About 15 seconds.
# Usage: powershell -File drop-shell.ps1 [-Exe crisp.exe]
param([string]$Exe)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
$results = [ordered]@{}
function Check($name, $ok, $detail) { $script:results[$name] = [bool]$ok; "$(if ($ok) { 'PASS' } else { 'FAIL' })  $name  ($detail)" }
$profile = Join-Path $PSScriptRoot "profiles\drop-$PID"; New-Item -ItemType Directory -Force $profile | Out-Null
$server = Start-Node 'tls-fail-server.js' ''
$ports = $server.StandardOutput.ReadLine() | ConvertFrom-Json
$dropped = 'Not loaded: connection dropped'; $insecure = 'Not loaded: insecure connection refused'
$cases = @(
  @('reset', 'https', $dropped), @('closed', 'https', $dropped), @('closed at once', 'https', $dropped), @('cut off in its answer', 'https', $dropped),
  @('refuses the version', 'https', $insecure), @('no cipher in common', 'https', $insecure), @('offers TLS 1.0', 'https', $insecure), @('answers without encryption', 'https', $insecure),
  @('reset', 'http', $dropped), @('closed', 'http', $dropped))
try {
  Start-Crisp $(if ($Exe) { $Exe } else { Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }) 'about:blank' $profile
  Wait { View } 30 | Out-Null; Start-Sleep 2
  foreach ($c in $cases) {
    # A page in between, so that the title of the last case cannot count for this one.
    Go 'about:blank'; Wait { (Title) -notlike 'Not loaded*' -and [U]::Text([U]::GetDlgItem($script:main, 110)) -notlike 'http*' } 10 | Out-Null
    Start-Sleep -Milliseconds 500  # the blank page may still put its own address in the box
    Go "$($c[1])://127.0.0.1:$($ports.($c[0]))/"; Wait { (Title) -like 'Not loaded*' } 20 | Out-Null
    $title = (Title) -replace ' - Crisp$', ''
    Check "$($c[1]), $($c[0])" ($title -eq $c[2]) $title
    if ($c[0] -eq 'reset' -and $c[1] -eq 'https') { Shot $script:main 'drop-shell' }
  }
} finally { Stop-All $server }
$failed = @($results.GetEnumerator() | Where-Object { -not $_.Value }).Count
"$($results.Count - $failed) of $($results.Count) checks passed"
[ordered]@{ date = (Get-Date -Format s); passed = $results.Count - $failed; total = $results.Count; checks = $results } | ConvertTo-Json | ForEach-Object { [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'results\drop-shell.json'), $_) }
