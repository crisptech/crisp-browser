# Lists the Windows exploit mitigations that are on in crisp.exe and each WebKit process, as
# Windows reports them (Get-ProcessMitigation), for the policies Crisp sets: Arbitrary Code
# Guard, Control Flow Guard, disabled extension points, and image-load limits. Opens a local page with a throwaway profile. Writes
# results\mitigations-shell.json.
param([int]$WaitSeconds = 8)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$profile = Join-Path $root "profiles\mitigations-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force $site, "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null
Set-Content -Encoding utf8 (Join-Path $site 'index.html') '<!DOCTYPE html><title>mitigation check</title><p>Crisp mitigation check page.</p>'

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
$title = (Get-Process -Id $p.Id).MainWindowTitle

$children = Get-CimInstance Win32_Process -Filter "ParentProcessId = $($p.Id)" | Where-Object { $_.Name -like 'WebKit*' }
$rows = foreach ($proc in @([pscustomobject]@{ ProcessId = $p.Id; Name = 'crisp.exe' }) + @($children)) {
    $m = Get-ProcessMitigation -Id $proc.ProcessId
    $on = { param($v) "$v" -eq 'ON' }
    [pscustomobject]@{
        process = $proc.Name
        arbitraryCodeGuard = & $on $m.DynamicCode.BlockDynamicCode
        controlFlowGuard = & $on $m.CFG.Enable
        extensionPointsOff = & $on $m.ExtensionPoint.DisableExtensionPoints
        noRemoteImages = & $on $m.ImageLoad.BlockRemoteImageLoads
        noLowLabelImages = & $on $m.ImageLoad.BlockLowLabelImageLoads
    }
}
taskkill /PID $p.Id /T /F | Out-Null
$server.StandardInput.Close(); $server.WaitForExit(2000) | Out-Null

$rows | Format-Table -AutoSize | Out-String -Width 200
"page title: $title"
[pscustomobject]@{ pageTitle = $title; processes = $rows } | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $root 'results\mitigations-shell.json')
