# Checks how the Crisp shell (target\release\crisp.exe) stores cookies on disk.
# 1. A local page (served on 127.0.0.1 by serve.js) sets a cookie with a random value.
# 2. Crisp is closed and Cookies.db (plus its journal files) is searched for that value.
# 3. Crisp is started again on the same profile and a second page reads the cookie back,
#    which proves the stored cookie still works.
# Writes results\cookie-shell.json. -Profile reuses an existing profile (to check that cookies
# written by an older build are encrypted when a newer build opens them); -SkipSet then
# only reads.
param([string]$Profile, [switch]$SkipSet, [string]$Secret, [string]$Out = 'cookie-shell.json', [string]$Exe = '')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = if ($Exe) { (Resolve-Path $Exe).Path } else { Join-Path $repo 'target\release\crisp.exe' }
if (-not $Profile) { $Profile = Join-Path $root "profiles\cookie-$(Get-Date -Format yyyyMMddHHmmss)" }
if (-not $Secret) { $Secret = -join ((1..24) | ForEach-Object { '{0:x}' -f (Get-Random -Maximum 16) }) }
$crisp = Join-Path $Profile 'Crisp'
$site = Join-Path $Profile 'site'
New-Item -ItemType Directory -Force $site, "$Profile\AppData\Local", "$Profile\AppData\Roaming", "$Profile\Temp" | Out-Null

Set-Content -Encoding utf8 (Join-Path $site 'set.html') @"
<!DOCTYPE html><title>setting</title><script>
document.cookie = 'crisp_probe=$Secret; max-age=86400; path=/';
document.title = document.cookie.indexOf('$Secret') >= 0 ? 'set' : 'not set';
</script>
"@
Set-Content -Encoding utf8 (Join-Path $site 'read.html') @'
<!DOCTYPE html><title>reading</title><script>
var m = document.cookie.match(/crisp_probe=([0-9a-f]+)/);
document.title = 'read:' + (m ? m[1] : 'none');
</script>
'@

$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$base = "http://127.0.0.1:$($server.StandardOutput.ReadLine())"

function Open-Page($url, $want) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$url`" --profile `"$crisp`" --no-block"
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['USERPROFILE'] = $Profile
    $psi.EnvironmentVariables['LOCALAPPDATA'] = "$Profile\AppData\Local"
    $psi.EnvironmentVariables['APPDATA'] = "$Profile\AppData\Roaming"
    $psi.EnvironmentVariables['TEMP'] = "$Profile\Temp"
    $psi.EnvironmentVariables['TMP'] = "$Profile\Temp"
    $p = [Diagnostics.Process]::Start($psi)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        $title = $p.MainWindowTitle -replace '( - )?Crisp$', ''
    } while ($title -notlike $want -and $sw.Elapsed.TotalSeconds -lt 20)
    Start-Sleep -Seconds 2  # let the network process write the cookie
    taskkill /PID $p.Id /T /F | Out-Null
    Start-Sleep -Seconds 1
    $title
}

$setTitle = ''
if (-not $SkipSet) { $setTitle = Open-Page "$base/set.html" 'set' }

# Search every cookie file (database and SQLite journals) for the value, as raw bytes.
$files = @(Get-ChildItem $crisp -Filter 'Cookies.db*' -File)
$plain = @($files | Where-Object { [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($_.FullName)).Contains($Secret) })
$sealed = @($files | Where-Object { [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($_.FullName)).Contains('crisp1:') })

$readTitle = Open-Page "$base/read.html" 'read:*'
# The read run can rewrite the database (encrypting old values): search again.
$plainAfter = @($files | Where-Object { (Test-Path $_.FullName) -and [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($_.FullName)).Contains($Secret) })
$server.StandardInput.Close(); $server.WaitForExit(2000) | Out-Null

$r = [pscustomobject]@{
    secret = $Secret
    set = $setTitle
    cookieFiles = @($files | ForEach-Object { "$($_.Name) $($_.Length) bytes" })
    keyFile = Test-Path (Join-Path $crisp 'Cookies.db.key')
    plainTextFiles = @($plain | ForEach-Object Name)
    encryptedValueFiles = @($sealed | ForEach-Object Name)
    readBack = $readTitle
    readBackOk = ($readTitle -eq "read:$Secret")
    plainTextFilesAfterRead = @($plainAfter | ForEach-Object Name)
    profile = (Split-Path $Profile -Leaf)
}
$r | ConvertTo-Json | Set-Content (Join-Path $root "results\$Out")
$r | Format-List
"value in plain text on disk: $(if ($plain.Count) { 'YES' } else { 'no' }); read back after restart: $(if ($r.readBackOk) { 'yes' } else { 'NO' })"
