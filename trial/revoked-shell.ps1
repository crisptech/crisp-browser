# Checks that Crisp refuses revoked certificates (about 90 seconds, uses the internet):
#  1. revoked.badssl.com loads with a list that does not name it (so the next check means something);
#  2. with the real list it is refused, with the error page for revoked certificates;
#  3. the same site cannot be reached from inside another page either (script, picture);
#  4. ordinary sites still load with the real list;
#  5. a site is refused when a list names its certificate, or its certificate company's as stolen;
#  6. it loads when its certificate company's certificate was only replaced.
# Lists for 1, 5 and 6 are made on the spot by scripts\revoked-list.py test-list (needs Python with
# cryptography and numpy, and openssl). Writes results\revoked-shell.json.
# -List: the real list (default third_party\revoked\crisp-revoked.bin).
param([string]$Exe = '', [string]$List = '', [string]$Out = 'revoked-shell.json')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'window.ps1')
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
if (-not $List) { $List = Join-Path $repo 'third_party\revoked\crisp-revoked.bin' }
$work = Join-Path $root "profiles\revoked-$(Get-Date -Format yyyyMMddHHmmss)"
New-Item -ItemType Directory -Force "$work\AppData\Local", "$work\AppData\Roaming", "$work\Temp", "$work\www" | Out-Null

function New-List([string]$name, [string[]]$hosts) {
    python -I (Join-Path $repo 'scripts\revoked-list.py') test-list "$work\$name.bin" @hosts | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "could not make the list $name" }
    "$work\$name.bin"
}
$other = New-List 'other' 'www.w3.org'
$leaf = New-List 'leaf' 'example.com'
$stolen = New-List 'stolen' 'en.wikipedia.org:ca'
$replaced = New-List 'replaced' 'en.wikipedia.org:ca-replaced'

[IO.File]::WriteAllText("$work\www\index.html", @'
<!doctype html><title>waiting</title><script>
const tries = [
  fetch('https://revoked.badssl.com/', { mode: 'no-cors' }).then(() => 'loaded', () => 'refused'),
  fetch('https://example.com/', { mode: 'no-cors' }).then(() => 'loaded', () => 'refused'),
];
Promise.all(tries).then(r => { document.title = 'revoked ' + r[0] + ', good ' + r[1]; });
</script>
'@)
$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$work\www`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$page = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

$run = 0
function Open-Page([string]$url, [string]$list, [string]$wait) {
    $script:run++
    $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe, "`"$url`" --profile `"$work\p$($script:run)`" --no-block --revoked-list `"$list`""
    $psi.UseShellExecute = $false
    $psi.EnvironmentVariables['USERPROFILE'] = $work
    $psi.EnvironmentVariables['LOCALAPPDATA'] = "$work\AppData\Local"
    $psi.EnvironmentVariables['APPDATA'] = "$work\AppData\Roaming"
    $psi.EnvironmentVariables['TEMP'] = "$work\Temp"; $psi.EnvironmentVariables['TMP'] = "$work\Temp"
    $p = [Diagnostics.Process]::Start($psi)
    $t0 = Get-Date
    while (-not (Test-BrowserWindow $p) -and ((Get-Date) - $t0).TotalSeconds -lt 20) { Start-Sleep -Milliseconds 50 }
    do { Start-Sleep -Milliseconds 100; $p.Refresh(); $title = $p.MainWindowTitle } while ($title -notmatch $wait -and ((Get-Date) - $t0).TotalSeconds -lt 30)
    Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400
    $title
}
$any = '\w.* - Crisp$'
$refused = '^Not loaded: certificate revoked - Crisp$'
$cases = @(
    @{ name = 'revoked site, list does not name it'; url = 'https://revoked.badssl.com/'; list = $other; want = '^revoked\.badssl\.com - Crisp$' },
    @{ name = 'revoked site, real list'; url = 'https://revoked.badssl.com/'; list = $List; want = $refused },
    @{ name = 'revoked site inside a page'; url = $page; list = $List; want = '^revoked refused, good loaded'; wait = '^revoked' },
    @{ name = 'good site, real list (example.com)'; url = 'https://example.com/'; list = $List; want = '^Example Domain' },
    @{ name = 'good site, real list (wikipedia.org)'; url = 'https://en.wikipedia.org/wiki/Web_browser'; list = $List; want = '^Web browser' },
    @{ name = 'own certificate on the list'; url = 'https://example.com/'; list = $leaf; want = $refused },
    @{ name = 'company''s certificate stolen'; url = 'https://en.wikipedia.org/wiki/Web_browser'; list = $stolen; want = $refused },
    @{ name = 'company''s certificate replaced'; url = 'https://en.wikipedia.org/wiki/Web_browser'; list = $replaced; want = '^Web browser' }
)
$rows = foreach ($c in $cases) {
    $title = Open-Page $c.url $c.list $(if ($c.wait) { $c.wait } else { $any })
    $ok = $title -match $c.want
    '{0}  {1,-38} {2}' -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $c.name, $title | Out-Host
    [pscustomobject]@{ name = $c.name; pass = $ok; title = $title }
}
$server.StandardInput.Close(); $server.WaitForExit(3000) | Out-Null
$passed = @($rows | Where-Object pass).Count
Set-Content -Encoding utf8 (Join-Path $root "results\$Out") (([ordered]@{ passed = $passed; of = $cases.Count; checks = $rows } | ConvertTo-Json -Depth 4))
"$passed of $($cases.Count) checks passed"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
if ($passed -ne $cases.Count) { exit 1 }
