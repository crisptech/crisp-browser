# Checks ad blocking in the Crisp shell (target\release\crisp.exe) with a local test page.
# The page loads tracker.js (matched by the test filter list) and app.js (not matched) and
# puts the outcome in its title. Three runs share one throwaway profile in trial\profiles:
#   1. first start: filter list compiled
#   2. second start: compiled list reused from the profile
#   3. --no-block: control, both scripts must load
# Prints the outcome and the time to blocking-ready for each run; writes results\block-shell.json.
param([int]$TimeoutSeconds = 30)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$profile = Join-Path $root "profiles\block-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null

$page = @'
<!doctype html><meta charset="utf-8"><title>waiting</title>
<p>Block test: tracker.js matches the test filter list, app.js does not.</p>
<script>var seen = {}; function done(n, s) { seen[n] = s; if (Object.keys(seen).length == 2) document.title = "tracker:" + seen.tracker + " app:" + seen.app; }</script>
<script src="tracker.js" onload="done('tracker','loaded')" onerror="done('tracker','blocked')"></script>
<script src="app.js" onload="done('app','loaded')" onerror="done('app','blocked')"></script>
'@
Set-Content -Encoding ascii "$site\index.html" $page
Set-Content -Encoding ascii "$site\tracker.js" 'window.trackerRan = true;'
Set-Content -Encoding ascii "$site\app.js" 'window.appRan = true;'
Set-Content -Encoding ascii "$site\filters.txt" "! Crisp block test list`n/tracker.js`n||ads.invalid^"
$url = 'file:///' + ("$site\index.html" -replace '\\', '/')

function Invoke-Run([string]$name, [string]$extra) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$url`" --profile `"$profile\Crisp`" $extra"
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['USERPROFILE'] = $profile
    $psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
    $psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
    $psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
    $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
    $stamp = "$profile\Crisp\ContentRules\last-start.txt"
    Remove-Item $stamp -ErrorAction SilentlyContinue
    $t0 = Get-Date
    $p = [Diagnostics.Process]::Start($psi)
    $title = ''
    while (((Get-Date) - $t0).TotalSeconds -lt $TimeoutSeconds) {
        Start-Sleep -Milliseconds 50
        $p.Refresh()
        $title = $p.MainWindowTitle
        if ($title -like 'tracker:*') { break }
    }
    $pageMs = [int]((Get-Date) - $t0).TotalMilliseconds
    taskkill /PID $p.Id /T /F | Out-Null
    Start-Sleep -Milliseconds 500
    $ready = if (Test-Path $stamp) { (Get-Content $stamp -Raw).Trim() } else { '(none)' }
    [pscustomobject]@{ run = $name; title = ($title -replace ' - Crisp$', ''); pageMs = $pageMs; blocking = $ready }
}

$runs = @(
    Invoke-Run 'first start' "--filters `"$site\filters.txt`""
    Invoke-Run 'second start' "--filters `"$site\filters.txt`""
    Invoke-Run 'no-block control' '--no-block'
)
$runs | Format-Table -AutoSize | Out-String -Width 200
$pass = ($runs[0].title -eq 'tracker:blocked app:loaded') -and ($runs[1].title -eq 'tracker:blocked app:loaded') -and ($runs[2].title -eq 'tracker:loaded app:loaded')
$runs | ConvertTo-Json | Set-Content (Join-Path $root 'results\block-shell.json')
if ($pass) { 'PASS: tracker blocked with the list, loaded without it; app.js always loaded' } else { 'FAIL'; exit 1 }
