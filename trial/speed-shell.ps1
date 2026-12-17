# Times a fixed local workload in the Crisp shell: JavaScript (numbers, objects, strings, method
# calls through many shapes), DOM building and layout. The page times itself and puts the
# result in its title. Each run is a fresh launch; prints the median of -Runs runs and writes
# results\<Out>. Used for before/after comparisons of engine build changes: -Exe runs another
# crisp.exe, such as an unpacked release in dist\ (it uses the WebKit next to it).
param([int]$Runs = 5, [string]$Out = 'speed-shell.json', [string]$Exe = '')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = if ($Exe) { (Resolve-Path $Exe).Path } else { Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $root "profiles\speed-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force $site, "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp" | Out-Null
Set-Content -Encoding utf8 (Join-Path $site 'index.html') @'
<!DOCTYPE html><title>running</title><body><div id="box"></div><script>
function js() {
  var t = performance.now(), sum = 0;
  for (var i = 0; i < 3e6; i++) sum += Math.sqrt(i) * (i & 7);
  var shapes = [];
  for (var k = 0; k < 8; k++) { var o = { v: k }; o['p' + k] = k; o.f = new Function('x', 'return x + ' + k); shapes.push(o); }
  for (var j = 0; j < 2e6; j++) { var s = shapes[j & 7]; sum += s.f(s.v); }
  var parts = [];
  for (var m = 0; m < 2e5; m++) parts.push('item' + m);
  sum += parts.join(',').split(',').length;
  var arr = []; for (var n = 0; n < 2e5; n++) arr.push((n * 7919) % 10007);
  arr.sort(function (a, b) { return a - b; });
  return [performance.now() - t, sum + arr[5]];
}
function dom() {
  var t = performance.now(), box = document.getElementById('box'), h = 0;
  for (var r = 0; r < 20; r++) {
    box.textContent = '';
    for (var i = 0; i < 1000; i++) { var d = document.createElement('div'); d.className = 'c' + (i % 5); d.textContent = 'row ' + i; box.appendChild(d); }
    h += box.offsetHeight;
  }
  return [performance.now() - t, h];
}
setTimeout(function () {
  var a = js(), b = dom();
  document.title = 'speed:' + a[0].toFixed(1) + ':' + b[0].toFixed(1);
}, 500);
</script>
'@

$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$url = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

$rows = foreach ($i in 1..$Runs) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$url`" --profile `"$profile\Crisp`" --no-block"
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['USERPROFILE'] = $profile
    $psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
    $psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
    $psi.EnvironmentVariables['TEMP'] = "$profile\Temp"
    $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
    $p = [Diagnostics.Process]::Start($psi)
    $sw = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        $title = $p.MainWindowTitle -replace '( - )?Crisp$', ''
    } while ($title -notlike 'speed:*' -and $sw.Elapsed.TotalSeconds -lt 60)
    taskkill /PID $p.Id /T /F | Out-Null
    Start-Sleep -Seconds 1
    $t = $title -split ':'
    [pscustomobject]@{ run = $i; jsMs = [double]$t[1]; domMs = [double]$t[2] }
}
$server.StandardInput.Close(); $server.WaitForExit(2000) | Out-Null
$mid = [int][math]::Floor($Runs / 2)
$r = [pscustomobject]@{
    runs = $rows
    jsMsMedian = ($rows.jsMs | Sort-Object)[$mid]
    domMsMedian = ($rows.domMs | Sort-Object)[$mid]
}
$r | ConvertTo-Json -Depth 3 | Set-Content (Join-Path $root "results\$Out")
$rows | Format-Table -AutoSize | Out-String
"median: JavaScript $($r.jsMsMedian) ms, DOM $($r.domMsMedian) ms"
