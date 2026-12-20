# Checks local pages in the Crisp shell (about 20 s). The pages are in a folder that only this user
# may open (%TEMP%), so the sandboxed network process cannot open them itself and the browser
# process has to. Checks:
#   local page       loads, with a script, an image, a style sheet and a 5 MB script from its folder
#   odd names        a page whose name holds spaces, '#', '%' and non-English letters
#   video            a local MP4 plays
#   missing file     gives an error page, not a blank tab
#   folder           a folder address gives an error page
#   web page         a page from a web server cannot load a script from a local file
# Prints each check and writes results\file-shell.json.
#   powershell -File trial\quiet.ps1 -Script trial\file-shell.ps1 [-Arguments '-Exe <crisp.exe> -Out x.json']
param([string]$Exe = '', [string]$Out = 'file-shell.json', [int]$TimeoutSeconds = 12)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$work = Join-Path ([IO.Path]::GetTempPath()) "crisp-file-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $work 'private'
$web = Join-Path $work 'web'
New-Item -ItemType Directory -Force $site, $web, "$work\user\AppData\Local", "$work\user\AppData\Roaming", "$work\user\Temp" | Out-Null
$utf8 = New-Object Text.UTF8Encoding $false

# The folder must really be private, or the test proves nothing.
$open = @((Get-Acl $site).Access | Where-Object { $_.IdentityReference.Value -match '\\Users$|Everyone|Authenticated Users|RESTRICTED' })
if ($open) { throw "the test folder is open to $($open[0].IdentityReference.Value)" }

[IO.File]::WriteAllText("$site\small.js", 'window.small = true;', $utf8)
# 5 MB: many reads. The last line runs only if every byte before it arrived (the comment must end).
[IO.File]::WriteAllText("$site\big.js", "/*" + ('0123456789abcdef' * 327680) + "*/`nwindow.big = true;", $utf8)
[IO.File]::WriteAllText("$site\style.css", 'p { margin-left: 123px }', $utf8)
[IO.File]::WriteAllText("$site\pic.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="37" height="19"><rect width="37" height="19" fill="red"/></svg>', $utf8)
Copy-Item (Join-Path $root 'media\colors.mp4') "$site\clip.mp4"
[IO.File]::WriteAllText("$site\index.html", @'
<!doctype html><meta charset="utf-8"><title>waiting</title><link rel="stylesheet" href="style.css"><p>Local page</p><img id="pic" src="pic.svg">
<script src="small.js"></script><script src="big.js"></script>
<script>onload = () => document.title = 'result small:' + !!window.small + ' big:' + !!window.big + ' picture:' + pic.naturalWidth
 + ' style:' + getComputedStyle(document.querySelector('p')).marginLeft;</script>
'@, $utf8)
$odd = "page #1 100% " + [char]0x00E9 + [char]0x4E2D + ".html"
[IO.File]::WriteAllText("$site\$odd", '<!doctype html><title>result odd</title>', $utf8)
[IO.File]::WriteAllText("$site\video.html", @'
<!doctype html><title>waiting</title><video id="v" src="clip.mp4" muted></video>
<script>v.onerror = () => document.title = 'result error ' + v.error.code; v.ontimeupdate = () => { if (v.currentTime > 0.5) document.title = 'result plays'; }; v.play();</script>
'@, $utf8)
$fileUrl = { param($name) ([Uri]"$site\").AbsoluteUri + [Uri]::EscapeDataString($name) }
[IO.File]::WriteAllText("$web\index.html", "<!doctype html><title>waiting</title><script src=`"$(& $fileUrl 'small.js')`" onload=`"document.title='result LOADED'`" onerror=`"document.title='result refused'`"></script>", $utf8)

$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$web`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$webUrl = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

$cases = @(
    @{ name = 'local page'; url = (& $fileUrl 'index.html'); want = 'result small:true big:true picture:37 style:123px' }
    @{ name = 'odd names'; url = (& $fileUrl $odd); want = 'result odd' }
    @{ name = 'video'; url = (& $fileUrl 'video.html'); want = 'result plays' }
    @{ name = 'missing file'; url = (& $fileUrl 'missing.html'); want = 'Not loaded: *' }
    @{ name = 'folder'; url = ([Uri]"$site\").AbsoluteUri; want = 'Not loaded: *' }
    @{ name = 'web page'; url = $webUrl; want = 'result refused' }
)
$results = [ordered]@{}; $passed = 0
try {
    foreach ($c in $cases) {
        $psi = New-Object System.Diagnostics.ProcessStartInfo $Exe, "`"$($c.url)`" --profile `"$work\Crisp`" --no-block"
        $psi.UseShellExecute = $false
        foreach ($k in @($psi.EnvironmentVariables.Keys)) { if ($k -match '^CRISP_') { $psi.EnvironmentVariables.Remove($k) } }
        $psi.EnvironmentVariables['USERPROFILE'] = "$work\user"
        $psi.EnvironmentVariables['LOCALAPPDATA'] = "$work\user\AppData\Local"
        $psi.EnvironmentVariables['APPDATA'] = "$work\user\AppData\Roaming"
        $psi.EnvironmentVariables['TEMP'] = "$work\user\Temp"; $psi.EnvironmentVariables['TMP'] = "$work\user\Temp"
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $p = [Diagnostics.Process]::Start($psi)
        do { Start-Sleep -Milliseconds 25; $p.Refresh(); $title = $p.MainWindowTitle } while ($title -notlike 'result*' -and $title -notlike 'Not loaded*' -and $clock.Elapsed.TotalSeconds -lt $TimeoutSeconds)
        $ms = $clock.ElapsedMilliseconds
        Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id)" -Property ProcessId | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        $null = $p.WaitForExit(5000)
        $title = $title -replace '( - )?Crisp$', ''
        $ok = $title -like $c.want
        if ($ok) { $passed++ }
        $results[$c.name] = [ordered]@{ pass = $ok; title = $title; ms = $ms }
        '{0}  {1,-13} {2} ({3} ms)' -f $(if ($ok) { 'PASS' } else { 'FAIL' }), $c.name, $title, $ms
    }
} finally {
    $server.StandardInput.Close(); $null = $server.WaitForExit(2000)
    Start-Sleep -Milliseconds 500
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
"$passed of $($cases.Count) checks passed"
[ordered]@{ date = (Get-Date -Format s); checks = $results; passed = $passed; total = $cases.Count } | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 (Join-Path $root "results\$Out")
if ($passed -ne $cases.Count) { exit 1 }
