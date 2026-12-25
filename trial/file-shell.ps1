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
# -Part ask (needs an engine built with engine-hooks.py on, ~15 s): the network process asks the browser process for a private
# file in the name of every page process, as a taken over one could. Allowed only while a local page is open.
param([string]$Exe = '', [string]$Out = 'file-shell.json', [int]$TimeoutSeconds = 12, [ValidateSet('open', 'ask')][string]$Part = 'open')

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
if (-not $Exe) { $Exe = Join-Path $repo 'target\release\crisp.exe' }
$work = Join-Path ([IO.Path]::GetTempPath()) "crisp-file-$(Get-Date -Format yyyyMMddHHmmss)-$PID"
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

if ($Part -eq 'ask') {
    . "$root\shell-lib.ps1"
    $asks = "$work\asks"; New-Item -ItemType Directory -Force $asks | Out-Null
    icacls $asks /grant '*S-1-15-2-1:(OI)(CI)(M)' '*S-1-5-12:(OI)(CI)(M)' /setintegritylevel '(OI)(CI)L' | Out-Null
    [IO.File]::WriteAllText("$site\secret.txt", 'private', $utf8); [IO.File]::WriteAllText("$site\plain.html", '<!doctype html><title>result plain</title><img src="pic.svg">', $utf8)
    [IO.File]::WriteAllText("$web\plain.html", '<!doctype html><title>web plain</title>', $utf8)
    $webPlain = $webUrl -replace 'index.html', 'plain.html'
    $script:number = 0
    # How many page processes got a handle for the file, of how many.
    function Handles {
        $script:number++; $file = "$asks\files-$($script:number).txt"
        [IO.File]::WriteAllText("$asks\next.txt", "$($script:number) $site\secret.txt"); Move-Item -Force "$asks\next.txt" "$asks\files.txt"
        Wait { Test-Path $file } 3 | Out-Null; Start-Sleep -Milliseconds 400
        $lines = @(if (Test-Path $file) { Get-Content $file }); $script:seen = "$(@($lines -match 'HANDLE').Count) of $($lines.Count) processes got the file; $(@($lines -match ' listed').Count) may name it in a request"
        if ($lines.Count) { @($lines -match 'HANDLE').Count } else { -1 }
    }
    function Arrive($title) { $ok = Wait { (Title) -like $title } 8; Start-Sleep -Milliseconds 500; $ok }
    $env:CRISP_TEST_ASK = $asks
    try {
        Start-Crisp $Exe $webPlain "$work\Crisp" '--no-block'
        Arrive 'web plain*' | Out-Null; Check 'a web page alone cannot get a local file' ((Handles) -eq 0) $script:seen
        Go (& $fileUrl 'plain.html'); $ok = Arrive 'result plain*'; Check 'an open local page can' ($ok -and (Handles) -ge 1) $script:seen
        Go $webPlain; $ok = Arrive 'web plain*'; Check 'after leaving it nobody can' ($ok -and (Handles) -eq 0) $script:seen
        Command 101; $ok = Arrive 'result plain*'; Check 'Back shows the local page again' $ok (Title); Check 'and it may read again' ((Handles) -ge 1) $script:seen
        Go (& $fileUrl 'index.html'); $ok = Arrive 'result small:true big:true picture:37 style:123px*'; Check 'the next local page has all its parts' $ok (Title)
        $tabs = TabCount; Command 105; Wait { (TabCount) -gt $tabs } 5 | Out-Null; Start-Sleep -Milliseconds 700
        Go $webPlain; $ok = Arrive 'web plain*'; Check 'a local page in another tab keeps its access' ($ok -and (Handles) -ge 1) $script:seen
        $count = Handles; Check 'and the web page beside it has none' ($count -eq 1) $script:seen
    } finally {
        Stop-All $server; $env:CRISP_TEST_ASK = $null; Start-Sleep -Milliseconds 500; Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
    }
    $ok = @($results.Values | Where-Object { $_ }).Count
    "$ok of $($results.Count) checks passed"
    [ordered]@{ date = (Get-Date -Format s); checks = $results; passed = $ok; total = $results.Count } | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 (Join-Path $root 'results\file-shell-ask.json')
    if ($ok -ne $results.Count) { exit 1 }
    exit 0
}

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
