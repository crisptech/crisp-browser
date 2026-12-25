# Two things that must hold however Crisp is started (~10 s):
#   ports     WEBKIT_INSPECTOR_SERVER is set, as another program could: Crisp must listen on no port, so nobody can look into its pages
#   weaker    with -Fallback (needs an engine built with engine-hooks.py on): the AppContainers are refused, and the status bar must
#             say that pages run with less protection; without the refusal it must say nothing
# Writes results\guards-shell.json. Run through quiet.ps1.
param([string]$Exe = '', [switch]$Fallback)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\shell-lib.ps1"
if (-not $Exe) { $Exe = "$repo\target\release\crisp.exe" }
$server = Start-Node 'cross-server.js' ''; $page = "http://a.localhost:$($server.StandardOutput.ReadLine())/plain"
function Own { @($script:p.Id) + @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($script:p.Id)" | ForEach-Object ProcessId) }
function Round($name) {
  Start-Crisp $Exe $page "$repo\trial\profiles\guards-$name-$(Get-Date -Format HHmmss)-$PID" '--no-block'
  Wait { (Title) -like 'plain page*' } 10 | Out-Null
}
try {
  # A free port, asked from Windows.
  $free = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), 0; $free.Start(); $port = $free.LocalEndpoint.Port; $free.Stop()
  $env:WEBKIT_INSPECTOR_SERVER = "127.0.0.1:$port"
  Round 'ports'; Start-Sleep -Milliseconds 1500
  $own = Own; $listens = @(Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { $own -contains $_.OwningProcess })
  Check 'no port is open, even when asked for a remote inspector' ($own.Count -ge 3 -and -not $listens.Count) "$($listens.Count) ports of $($own.Count) processes"
  $env:WEBKIT_INSPECTOR_SERVER = $null
  Start-Sleep -Milliseconds 1500; $status = Note
  Check 'no warning when every sandbox is there' ($status -notlike '*less protection*') "'$status'"
  if ($Fallback) {
    taskkill /PID $script:p.Id /T /F | Out-Null
    $env:CRISP_TEST_NOCONTAINER = '1'
    Round 'weaker'; $status = Wait { $s = Note; if ($s -like '*less protection*') { $s } } 8
    Check 'the status bar says when pages have less protection' ([bool]$status) "'$status'"
  }
} finally { $env:WEBKIT_INSPECTOR_SERVER = $null; $env:CRISP_TEST_NOCONTAINER = $null; Stop-All $server }
$ok = @($results.Values | Where-Object { $_ }).Count
"$ok of $($results.Count) checks passed"
[ordered]@{ date = (Get-Date -Format s); checks = $results; passed = $ok; total = $results.Count } | ConvertTo-Json | Set-Content -Encoding utf8 "$PSScriptRoot\results\guards-shell.json"
if ($ok -ne $results.Count) { exit 1 }
