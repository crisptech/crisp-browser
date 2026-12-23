# Checks how the Crisp shell (target\release\crisp.exe) handles broken HTTPS, using the public
# test site badssl.com. Each URL opens in a fresh launch with a throwaway profile; a page that
# loads sets the window title to its host name, Crisp's error page sets it to "Not loaded: ...",
# and a silent refusal (0.1.0) leaves it empty. Also reads the connection label in the status bar.
# Prints one row per URL and writes results\tls-shell.json plus a screenshot of the first
# refused page (results\tls-shell-refused.png).
param([int]$WaitSeconds = 35)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = Join-Path $repo 'target\release\crisp.exe'
$profile = Join-Path $root "profiles\tls-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null

# expect: load = a browser should show it; refuse = a browser should not load it silently.
# why: the reason Crisp must give, so that a test site that is down does not count as a refusal.
$cases = @(
    @{ url = 'https://badssl.com/'; expect = 'load' },
    @{ url = 'https://sha256.badssl.com/'; expect = 'load' },
    @{ url = 'https://expired.badssl.com/'; expect = 'refuse'; why = 'certificate refused' },
    @{ url = 'https://wrong.host.badssl.com/'; expect = 'refuse'; why = 'certificate refused' },
    @{ url = 'https://self-signed.badssl.com/'; expect = 'refuse'; why = 'certificate refused' },
    @{ url = 'https://untrusted-root.badssl.com/'; expect = 'refuse'; why = 'certificate refused' },
    @{ url = 'https://revoked.badssl.com/'; expect = 'refuse'; why = 'certificate revoked' },
    @{ url = 'https://tls-v1-0.badssl.com:1010/'; expect = 'refuse'; why = 'insecure connection refused' },
    @{ url = 'https://rc4.badssl.com/'; expect = 'refuse'; why = 'insecure connection refused' },
    @{ url = 'https://dh512.badssl.com/'; expect = 'refuse'; why = 'insecure connection refused' },
    @{ url = 'http://http.badssl.com/'; expect = 'load' },
    @{ url = 'https://does-not-exist.invalid/'; expect = 'refuse'; why = 'site not found' }
)

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class T {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string cls, string name);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, System.Text.StringBuilder l);
  // The status bar's part 0 is the connection label. WM_GETTEXT (0x0D) returns part 0 and,
  // unlike GetWindowText, works on another process's control.
  public static string Status(IntPtr main) {
    IntPtr sb = FindWindowEx(main, IntPtr.Zero, "msctls_statusbar32", null);
    var b = new System.Text.StringBuilder(256);
    if (sb != IntPtr.Zero) SendMessage(sb, 0x0D, (IntPtr)256, b);
    return b.ToString();
  }
}
'@
[T]::SetProcessDPIAware() | Out-Null
$shot = $false

function Open-Case($url) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$url`" --profile `"$profile\Crisp`" --no-block"
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['USERPROFILE'] = $profile
    $psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
    $psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
    $psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
    $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
    $p = [Diagnostics.Process]::Start($psi)
    # Wait for a title (the page or Crisp's error page), up to WaitSeconds; badssl.com is
    # sometimes slow, and curl gives up on a connection after 30 seconds.
    $sw = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        $title = $p.MainWindowTitle -replace '( - )?Crisp$', ''
    } while (-not $title -and $sw.Elapsed.TotalSeconds -lt $WaitSeconds)
    $seconds = [math]::Round($sw.Elapsed.TotalSeconds, 1)
    Start-Sleep -Milliseconds 500
    [pscustomobject]@{ p = $p; title = $title; seconds = $seconds; connection = [T]::Status($p.MainWindowHandle) }
}

$rows = foreach ($c in $cases) {
    $o = Open-Case $c.url
    $attempts = 1
    # No answer or a dropped connection says nothing about Crisp when something else was expected, so try again.
    # A page that loads is never tried again.
    while ($attempts -lt 4 -and $c.url -like '*badssl.com*' -and $o.title -in 'Not loaded: no answer', 'Not loaded: connection dropped', 'Not loaded: insecure connection refused' -and $o.title -ne "Not loaded: $($c.why)") {
        taskkill /PID $o.p.Id /T /F | Out-Null
        Start-Sleep -Seconds 4
        $o = Open-Case $c.url
        $attempts++
    }
    $p = $o.p; $title = $o.title; $connection = $o.connection
    $result = if (-not $title) { 'refuse' } elseif ($title -like 'Not loaded*') { 'refuse' } else { 'load' }
    # How a refusal looked: an error page that explains it, or a blank page (silent).
    $shown = if ($result -eq 'load') { '' } elseif ($title) { 'error page' } else { 'blank' }
    if ($result -eq 'refuse' -and $c.expect -eq 'refuse' -and $title -like '*certificate*' -and -not $shot) {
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
    [pscustomobject]@{ url = $c.url; expected = $c.expect; result = $result; ok = ($result -eq $c.expect -and (-not $c.why -or $title -eq "Not loaded: $($c.why)")); shown = $shown; connection = $connection; seconds = $o.seconds; attempts = $attempts; title = $title }
}
$rows | Format-Table -AutoSize | Out-String -Width 200
$rows | ConvertTo-Json | Set-Content (Join-Path $root 'results\tls-shell.json')
"$(@($rows | Where-Object ok).Count) of $($rows.Count) as expected"
"$(@($rows | Where-Object { $_.shown -eq 'error page' }).Count) of $(@($rows | Where-Object { $_.result -eq 'refuse' }).Count) refusals explained by an error page"
