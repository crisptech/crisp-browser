# Runs crisp-guard against the Crisp shell: sandboxing, exploit protections, Google contact and
# memory for crisp.exe and the WebKit processes it starts. Opens a local page (served on
# 127.0.0.1 by serve.js) with a throwaway profile, so nothing goes to the internet.
# Writes results\security-shell.json (crisp-guard's full report) and prints a summary.
param([string]$Out = 'security-shell.json', [int]$WaitSeconds = 8)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$guard = Join-Path $repo 'target\release\crisp-guard.exe'
$profile = Join-Path $root "profiles\security-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force $site, "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null
Set-Content -Encoding utf8 (Join-Path $site 'index.html') '<!DOCTYPE html><title>security check</title><p>Crisp security check page.</p>'

$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$url = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$url`" --profile `"$profile\Crisp`" --no-block"
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
$psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$p = [Diagnostics.Process]::Start($psi)
Start-Sleep -Seconds $WaitSeconds

$json = Join-Path $root "results\$Out"
& $guard inspect --pid $p.Id --json $json
taskkill /PID $p.Id /T /F | Out-Null
$server.StandardInput.Close(); $server.WaitForExit(2000) | Out-Null

$r = Get-Content $json -Raw | ConvertFrom-Json
""
"score: $($r.score) of 100"
$r.categories | ForEach-Object { "  {0,-24} {1,2}/{2,-2}  {3}" -f $_.name, $_.points, $_.max, $_.detail }
