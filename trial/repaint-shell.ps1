# Stale-pixel check for animations (about 1 minute). Each case animates a box with a transform
# (rotate, scale, translate, skew; some inside offset, padded and bordered boxes) for 2 seconds,
# then removes the animation. The window (PrintWindow, window only) must then match, pixel for
# pixel below the toolbar, a page where the box never moved. Repaint areas that are too small or
# in the wrong place leave pieces of the old frames behind.
# Self-check: a page with a 1 px outline added must differ, or the capture could not see a
# leftover and the run fails. Writes results\repaint-shell.json.
param([string]$Exe = '')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$work = Join-Path ([IO.Path]::GetTempPath()) "crisp-repaint-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force "$work\srv", "$work\user\AppData\Local", "$work\user\AppData\Roaming", "$work\user\Temp" | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Runtime.InteropServices; using System.Drawing; using System.Drawing.Imaging;
public static class RepaintShell {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public static int Diff(Bitmap a, Bitmap b, int top) {
    if (a.Width != b.Width || a.Height != b.Height) return -1;
    int w = a.Width, h = a.Height, n = 0;
    var ra = a.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var rb = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    int[] pa = new int[w], pb = new int[w];
    for (int y = top; y < h; y++) {
      Marshal.Copy(ra.Scan0 + y * ra.Stride, pa, 0, w); Marshal.Copy(rb.Scan0 + y * rb.Stride, pb, 0, w);
      for (int x = 0; x < w; x++) if (pa[x] != pb[x]) n++;
    }
    a.UnlockBits(ra); b.UnlockBits(rb); return n;
  }
}
'@
[RepaintShell]::SetProcessDPIAware() | Out-Null

$text = -join (1..40 | ForEach-Object { "<p>Paragraph $_ with some ordinary text.</p>" })
$box = 'width:40px;height:40px;background:#00f'
# anim: the animation the box runs for 2 s. probe: the box never animates but gains a 1 px outline.
$cases = [ordered]@{
  'rotate-body'      = @{ css = '@keyframes a{to{transform:rotate(360deg)}}'; wrap = ''; anim = 'a 0.7s linear infinite' }
  'scale-nested'     = @{ css = '@keyframes a{50%{transform:scale(3)}}'; wrap = 'margin:60px 0 0 90px;padding:30px;border:5px solid #888'; anim = 'a 0.9s linear infinite' }
  'translate-nested' = @{ css = '@keyframes a{50%{transform:translate(300px,80px)}}'; wrap = 'margin:40px 0 0 120px;padding:20px;border:3px solid #c33;position:relative;left:15px'; anim = 'a 0.8s linear infinite' }
  'skew-deep'        = @{ css = '@keyframes a{50%{transform:skew(40deg,10deg) scale(2)}}'; wrap = 'margin:100px 200px;padding:10px'; anim = 'a 0.6s linear infinite' }
  'self-check'       = @{ css = ''; wrap = ''; probe = $true }
}
foreach ($k in $cases.Keys) {
  $c = $cases[$k]
  $html = "<!doctype html><title>t</title><style>body{font:15px Segoe UI}$($c.css)</style><div style='$($c.wrap)'><div style='border:2px solid #0a0;padding:8px'><div id=s style='$box'></div></div></div>$text"
  [IO.File]::WriteAllText("$work\srv\$k-still.html", $html.Replace('<title>t</title>', '<title>ready</title>'))
  if ($c.probe) {
    $moved = $html.Replace('<title>t</title>', '<title>ready</title>').Replace("id=s style='$box'", "id=s style='$box;outline:1px solid #ff0;outline-offset:-1px'")
  } else {
    $moved = $html.Replace("id=s style='$box'", "id=s style='$box;animation:$($c.anim)'").Replace('</style>', "</style><script>setTimeout(()=>{document.getElementById('s').style.animation='none';requestAnimationFrame(()=>requestAnimationFrame(()=>document.title='ready'))},2000)</script>")
  }
  [IO.File]::WriteAllText("$work\srv\$k-moved.html", $moved)
}

$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$work\srv`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$port = $server.StandardOutput.ReadLine()

function Get-Shot([string]$page) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe, "`"http://127.0.0.1:$port/$page.html`" --profile `"$work\profile-$page`""
  $psi.UseShellExecute = $false
  foreach ($k in @($psi.EnvironmentVariables.Keys)) { if ($k -match '^CRISP_') { $psi.EnvironmentVariables.Remove($k) } }
  $psi.EnvironmentVariables['USERPROFILE'] = "$work\user"
  $psi.EnvironmentVariables['LOCALAPPDATA'] = "$work\user\AppData\Local"
  $psi.EnvironmentVariables['APPDATA'] = "$work\user\AppData\Roaming"
  $psi.EnvironmentVariables['TEMP'] = "$work\user\Temp"
  $psi.EnvironmentVariables['TMP'] = "$work\user\Temp"
  $p = [Diagnostics.Process]::Start($psi)
  try {
    for ($i = 0; $i -lt 40 -and -not $p.MainWindowHandle; $i++) { Start-Sleep -Milliseconds 250; $p.Refresh() }
    [RepaintShell]::MoveWindow($p.MainWindowHandle, 0, 0, 1000, 700, $true) | Out-Null
    for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Milliseconds 250; $p.Refresh(); if ($p.MainWindowTitle -like 'ready*') { break } }
    $ready = $p.MainWindowTitle -like 'ready*'
    Start-Sleep -Milliseconds 700
    $h = $p.MainWindowHandle; $r = New-Object RepaintShell+R; [RepaintShell]::GetWindowRect($h, [ref]$r) | Out-Null
    $bmp = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T)
    $g = [Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc(); [RepaintShell]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose()
    return @{ bmp = $bmp; ready = $ready }
  } finally {
    taskkill /PID $p.Id /T /F | Out-Null
    Start-Sleep -Seconds 1
  }
}

$results = [ordered]@{}
$passed = 0
try {
  foreach ($k in $cases.Keys) {
    $a = Get-Shot "$k-still"
    $b = Get-Shot "$k-moved"
    # Below the toolbar and tab strip: the address bar shows each page's own URL.
    $n = [RepaintShell]::Diff($a.bmp, $b.bmp, 90)
    $a.bmp.Dispose(); $b.bmp.Dispose()
    $ok = $a.ready -and $b.ready -and $(if ($cases[$k].probe) { $n -gt 0 } else { $n -eq 0 })
    if ($ok) { $passed++ }
    $results[$k] = [ordered]@{ differingPixels = $n; pagesReady = ($a.ready -and $b.ready); pass = [bool]$ok }
    "{0}  {1,-17} differing pixels: {2}{3}" -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $k, $n, $(if ($cases[$k].probe) { ' (must be more than 0)' } else { '' })
  }
} finally {
  try { $server.StandardInput.Close(); $server.Kill() } catch {}
  Get-CimInstance Win32_Process -Property ProcessId, ExecutablePath | Where-Object { $_.ExecutablePath -eq $Exe } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 1
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}

"$passed of $($cases.Count) checks passed"
[ordered]@{ date = (Get-Date -Format s); checks = $results; passed = $passed; total = $cases.Count } | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 (Join-Path $root 'results\repaint-shell.json')
if ($passed -ne $cases.Count) { exit 1 }
