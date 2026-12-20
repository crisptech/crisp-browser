# Opens the Crisp shell (target\release\crisp.exe) on a page with a throwaway profile in
# trial\profiles, screenshots its window, runs crisp-guard on it, then closes it.
# Writes results\<Name>.png and results\<Name>.json.
param([string]$Url = 'https://en.wikipedia.org/wiki/Web_browser', [int]$WaitSeconds = 15, [string]$Name = 'smoke-shell')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$guard = Join-Path $repo 'target\release\crisp-guard.exe'
$profile = Join-Path $root "profiles\shell-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null

$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$Url`" --profile `"$profile\Crisp`""
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
$psi.EnvironmentVariables['TMP'] = "$profile\Temp"

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
# Real pixel sizes for the screenshot (Crisp is per-monitor DPI aware).
[W]::SetProcessDPIAware() | Out-Null

$t0 = Get-Date
$p = [Diagnostics.Process]::Start($psi)
while (-not (Test-BrowserWindow $p) -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 20; $p.Refresh() }
$windowMs = [int]((Get-Date) - $t0).TotalMilliseconds
Start-Sleep -Seconds $WaitSeconds

$r = New-Object W+R
[W]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
# PrintWindow captures only this window, never other windows or the desktop.
$bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
$g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
[W]::PrintWindow($p.MainWindowHandle, $dc, 2) | Out-Null   # PW_RENDERFULLCONTENT
$g.ReleaseHdc($dc); $g.Dispose()
$png = Join-Path $root "results\$Name.png"; $bmp.Save($png); $bmp.Dispose()

$json = Join-Path $root "results\$Name.json"
& $guard inspect --pid $p.Id --json $json

taskkill /PID $p.Id /T /F | Out-Null
"window appeared after $windowMs ms; screenshot: $png"
