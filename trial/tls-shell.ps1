# Checks how the Crisp shell (target\release\crisp.exe) handles broken HTTPS, using the public
# test site badssl.com. Each URL opens in a fresh launch with a throwaway profile; a page that
# loads sets the window title to its host name, a refused page leaves the title empty.
# Prints one row per URL and writes results\tls-shell.json plus a screenshot of the first
# refused page (results\tls-shell-refused.png).
param([int]$WaitSeconds = 8)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$profile = Join-Path $root "profiles\tls-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null

# expect: load = a browser should show it; refuse = a browser should not load it silently.
$cases = @(
    @{ url = 'https://badssl.com/'; expect = 'load' },
    @{ url = 'https://sha256.badssl.com/'; expect = 'load' },
    @{ url = 'https://expired.badssl.com/'; expect = 'refuse' },
    @{ url = 'https://wrong.host.badssl.com/'; expect = 'refuse' },
    @{ url = 'https://self-signed.badssl.com/'; expect = 'refuse' },
    @{ url = 'https://untrusted-root.badssl.com/'; expect = 'refuse' },
    @{ url = 'https://revoked.badssl.com/'; expect = 'refuse' },
    @{ url = 'https://tls-v1-0.badssl.com:1010/'; expect = 'refuse' },
    @{ url = 'https://rc4.badssl.com/'; expect = 'refuse' },
    @{ url = 'https://dh512.badssl.com/'; expect = 'refuse' },
    @{ url = 'http://http.badssl.com/'; expect = 'load' }
)

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class T {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
[T]::SetProcessDPIAware() | Out-Null
$shot = $false

$rows = foreach ($c in $cases) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$($c.url)`" --profile `"$profile\Crisp`" --no-block"
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['USERPROFILE'] = $profile
    $psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
    $psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
    $psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
    $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
    $p = [Diagnostics.Process]::Start($psi)
    Start-Sleep -Seconds $WaitSeconds
    $p.Refresh()
    $title = $p.MainWindowTitle -replace '( - )?Crisp$', ''
    $result = if ($title) { 'load' } else { 'refuse' }
    if ($result -eq 'refuse' -and $c.expect -eq 'refuse' -and -not $shot) {
        # PrintWindow captures only this window, never other windows or the desktop.
        $r = New-Object T+R
        [T]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
        $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
        $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc()
        [T]::PrintWindow($p.MainWindowHandle, $dc, 2) | Out-Null
        $g.ReleaseHdc($dc); $g.Dispose()
        $bmp.Save((Join-Path $root 'results\tls-shell-refused.png')); $bmp.Dispose()
        $shot = $true
    }
    taskkill /PID $p.Id /T /F | Out-Null
    Start-Sleep -Milliseconds 500
    [pscustomobject]@{ url = $c.url; expected = $c.expect; result = $result; ok = ($result -eq $c.expect); title = $title }
}
$rows | Format-Table -AutoSize | Out-String -Width 200
$rows | ConvertTo-Json | Set-Content (Join-Path $root 'results\tls-shell.json')
"$(@($rows | Where-Object ok).Count) of $($rows.Count) as expected"
