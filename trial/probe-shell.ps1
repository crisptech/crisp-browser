# Tests the page process's sandbox: opens a local page (served on 127.0.0.1 by serve.js) in the
# Crisp shell with a throwaway profile, then runs `crisp-guard probe` on WebKitWebProcess.exe
# (-Process web, the default), WebKitNetworkProcess.exe (-Process network) or WebKitGPUProcess.exe
# (-Process gpu).
# The probe starts a test copy with the page process's own access token and tries what an
# exploited page could try (write your files and registry, open crisp.exe, start a program,
# connect out), then the same with crisp-guard's own token for comparison.
# Writes results\probe-shell.json and prints the table. About 15 seconds.
param([string]$Out = '', [int]$WaitSeconds = 8, [ValidateSet('web', 'network', 'gpu')][string]$Process = 'web')
if (-not $Out) { $Out = if ($Process -eq 'web') { 'probe-shell.json' } else { "probe-shell-$Process.json" } }
$target = @{ web = 'WebKitWebProcess.exe'; network = 'WebKitNetworkProcess.exe'; gpu = 'WebKitGPUProcess.exe' }[$Process]

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$guard = Join-Path $repo 'target\release\crisp-guard.exe'
$profile = Join-Path $root "profiles\probe-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force $site, "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null
Set-Content -Encoding utf8 (Join-Path $site 'index.html') '<!DOCTYPE html><title>probe check</title><p>Crisp sandbox probe page.</p>'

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
try {
    Start-Sleep -Seconds $WaitSeconds
    $web = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='$target'" | Select-Object -First 1
    if (-not $web) { throw "no $target under crisp.exe" }
    $title = (Get-Process -Id $p.Id).MainWindowTitle
    "page: $title"
    & $guard probe --pid $web.ProcessId --browser $p.Id --json (Join-Path $root "results\$Out")
} finally {
    taskkill /PID $p.Id /T /F | Out-Null
    $server.StandardInput.Close(); $server.WaitForExit(2000) | Out-Null
}
