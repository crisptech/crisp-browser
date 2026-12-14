# Opens our WebKit build's MiniBrowser on a page with a throwaway profile (its app data
# is redirected into trial\profiles), screenshots its window, runs crisp-guard on it,
# then closes it. Writes results\smoke-minibrowser.png and results\smoke-minibrowser.json.
param([string]$Url = 'https://en.wikipedia.org/wiki/Web_browser', [int]$WaitSeconds = 15, [switch]$NoCompositing, [string]$Name = 'smoke-minibrowser')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'third_party\WebKit\WebKitBuild\Release\bin\MiniBrowser.exe'
$guard = Join-Path $repo 'target\release\crisp-guard.exe'
$profile = Join-Path $root "profiles\minibrowser-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null

$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$Url`""
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
$psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$t0 = Get-Date
$p = [Diagnostics.Process]::Start($psi)
while ($p.MainWindowHandle -eq 0 -and ((Get-Date) - $t0).TotalSeconds -lt 30) { Start-Sleep -Milliseconds 100; $p.Refresh() }
$windowMs = [int]((Get-Date) - $t0).TotalMilliseconds

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
}
'@
# MiniBrowser menu command 111 = Debug > Use Accelerated Compositing (toggles it off).
if ($NoCompositing) { [W]::SendMessage($p.MainWindowHandle, 0x0111, [IntPtr]111, [IntPtr]::Zero) | Out-Null; [W]::SendMessage($p.MainWindowHandle, 0x0111, [IntPtr]32779, [IntPtr]::Zero) | Out-Null }
Start-Sleep -Seconds $WaitSeconds
$r = New-Object W+R
[W]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
# PrintWindow captures only this window, never other windows or the desktop.
# (With GPU compositing on it returns black, which is itself that bug's symptom.)
$bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
$g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
[W]::PrintWindow($p.MainWindowHandle, $dc, 2) | Out-Null   # PW_RENDERFULLCONTENT
$g.ReleaseHdc($dc); $g.Dispose()
$png = Join-Path $root "results\$Name.png"; $bmp.Save($png); $bmp.Dispose()

$json = Join-Path $root "results\$Name.json"
& $guard inspect --pid $p.Id --json $json

taskkill /PID $p.Id /T /F | Out-Null
"window appeared after $windowMs ms; screenshot: $png"
