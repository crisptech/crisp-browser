# Drawing done by WebKit's GPU process: starts the Crisp shell with a throwaway profile on a local
# page that draws with WebGL and the 2D canvas and reads the pixels back, then checks them.
#   powershell -File gpu-shell.ps1 [-Exe <crisp.exe>] [-Out gpu-shell.json]
# 4 checks, about 20 seconds. -Exe runs another build (for example an unpacked release zip) as a
# baseline.
param([string]$Exe = '', [string]$Out = 'gpu-shell.json', [int]$WaitSeconds = 20)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $root "profiles\gpu-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force $site, "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null

$page = @'
<!DOCTYPE html><title>gpu check</title>
<body style="margin:0">
<canvas id="gl" width="64" height="64"></canvas>
<canvas id="c2" width="64" height="64"></canvas>
<script>
function px(d) { return d[0] + ',' + d[1] + ',' + d[2] + ',' + d[3]; }
const r = {};
try {
  const gl = document.getElementById('gl').getContext('webgl', { preserveDrawingBuffer: true });
  if (!gl) r.webgl = 'none';
  else {
    gl.clearColor(1, 0, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT);
    gl.enable(gl.SCISSOR_TEST); gl.scissor(0, 0, 32, 64); gl.clearColor(0, 1, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT);
    const a = new Uint8Array(4), b = new Uint8Array(4);
    gl.readPixels(8, 8, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, a);
    gl.readPixels(56, 8, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, b);
    r.webgl = px(a) + '|' + px(b);
  }
} catch (e) { r.webgl = 'error ' + e.message; }
const c = document.getElementById('c2').getContext('2d');
c.fillStyle = 'rgb(0,0,255)'; c.fillRect(0, 0, 64, 64);
r.fill = px(c.getImageData(10, 10, 1, 1).data);
c.fillStyle = '#fff'; c.fillRect(0, 0, 64, 64);
c.fillStyle = '#000'; c.font = '40px sans-serif'; c.fillText('Wg', 2, 50);
let dark = 0; const t = c.getImageData(0, 0, 64, 64).data;
for (let i = 0; i < t.length; i += 4) if (t[i] < 128) dark++;
r.text = dark;
const src = document.createElement('canvas'); src.width = src.height = 8;
const s = src.getContext('2d'); s.fillStyle = 'rgb(255,128,0)'; s.fillRect(0, 0, 8, 8);
const img = new Image();
img.onload = () => {
  c.clearRect(0, 0, 64, 64); c.drawImage(img, 0, 0, 64, 64);
  r.image = px(c.getImageData(30, 30, 1, 1).data);
  document.title = 'GPU ' + JSON.stringify(r);
};
img.onerror = () => { r.image = 'error'; document.title = 'GPU ' + JSON.stringify(r); };
img.src = src.toDataURL('image/png');
</script>
'@
[IO.File]::WriteAllText((Join-Path $site 'index.html'), $page)

$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$url = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

$psi = New-Object System.Diagnostics.ProcessStartInfo $Exe, "`"$url`" --profile `"$profile\Crisp`" --no-block"
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
$psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$p = [Diagnostics.Process]::Start($psi)
$result = $null
try {
    $deadline = (Get-Date).AddSeconds($WaitSeconds)
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        if ($p.MainWindowTitle -match '^GPU (\{.*\})') { $result = $Matches[1] | ConvertFrom-Json; break }
    }
    $gpu = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='WebKitGPUProcess.exe'" | Select-Object -First 1
} finally {
    taskkill /PID $p.Id /T /F | Out-Null
    $server.StandardInput.Close(); $server.WaitForExit(2000) | Out-Null
}

$checks = [ordered]@{
    webgl_draws_and_reads_back = ($result -and $result.webgl -eq '0,255,0,255|255,0,0,255')
    canvas_fill_reads_back     = ($result -and $result.fill -eq '0,0,255,255')
    canvas_text_drawn          = ($result -and [int]$result.text -gt 100)
    canvas_draws_image         = ($result -and $result.image -eq '255,128,0,255')
}
$passed = @($checks.Values | Where-Object { $_ }).Count
$report = [ordered]@{
    tool = 'gpu-shell.ps1'
    date = (Get-Date -Format s)
    exe = (Split-Path (Split-Path $Exe -Parent) -Leaf) + '\' + (Split-Path $Exe -Leaf)
    gpuProcess = [bool]$gpu
    page = $result
    checks = $checks
    passed = $passed
    total = $checks.Count
}
$report | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 (Join-Path $root "results\$Out")
"page: " + ($result | ConvertTo-Json -Compress)
"GPU process running: " + [bool]$gpu
foreach ($k in $checks.Keys) { "  {0,-28} {1}" -f $k, $(if ($checks[$k]) { 'PASS' } else { 'FAIL' }) }
"$passed of $($checks.Count) checks passed"
