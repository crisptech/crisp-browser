param(
  [Parameter(Mandatory=$true)][int]$RootPid,
  [Parameter(Mandatory=$true)][int]$Seconds,
  [Parameter(Mandatory=$true)][string]$OutJson,
  [int]$IntervalMs = 1000
)
$ErrorActionPreference = 'SilentlyContinue'
$start = Get-Date
$remotes = @{}
$udpPorts = New-Object 'System.Collections.Generic.HashSet[int]'
$samples = 0
function Test-Loopback([string]$a) {
  return ($a -like '127.*') -or ($a -eq '::1') -or ($a -eq '0.0.0.0') -or ($a -eq '::')
}
while (((Get-Date) - $start).TotalSeconds -lt $Seconds) {
  $tick = Get-Date
  $all = Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name
  $names = @{}; $kids = @{}
  foreach ($p in $all) {
    $names[[int]$p.ProcessId] = $p.Name
    $pp = [int]$p.ParentProcessId
    if (-not $kids.ContainsKey($pp)) { $kids[$pp] = New-Object System.Collections.Generic.List[int] }
    $kids[$pp].Add([int]$p.ProcessId)
  }
  $tree = New-Object 'System.Collections.Generic.HashSet[int]'
  $queue = New-Object System.Collections.Generic.Queue[int]
  [void]$tree.Add($RootPid); $queue.Enqueue($RootPid)
  while ($queue.Count -gt 0) {
    $c = $queue.Dequeue()
    if ($kids.ContainsKey($c)) { foreach ($k in $kids[$c]) { if ($tree.Add($k)) { $queue.Enqueue($k) } } }
  }
  $nowSec = [math]::Round(((Get-Date) - $start).TotalSeconds, 1)
  foreach ($c in (Get-NetTCPConnection)) {
    if (-not $tree.Contains([int]$c.OwningProcess)) { continue }
    if ($c.State -eq 'Listen' -or $c.State -eq 'Bound') { continue }
    if (Test-Loopback $c.RemoteAddress) { continue }
    $key = "$($c.RemoteAddress):$($c.RemotePort)"
    if (-not $remotes.ContainsKey($key)) {
      $remotes[$key] = [ordered]@{ ip = $c.RemoteAddress; port = [int]$c.RemotePort; firstSeenSec = $nowSec; process = $names[[int]$c.OwningProcess]; state = [string]$c.State; ptr = $null }
    }
  }
  foreach ($u in (Get-NetUDPEndpoint)) {
    if ($tree.Contains([int]$u.OwningProcess)) { [void]$udpPorts.Add([int]$u.LocalPort) }
  }
  $samples++
  $rest = $IntervalMs - ((Get-Date) - $tick).TotalMilliseconds
  if ($rest -gt 0) { Start-Sleep -Milliseconds ([int]$rest) }
}
foreach ($k in @($remotes.Keys)) {
  try {
    $ar = [System.Net.Dns]::BeginGetHostEntry($remotes[$k].ip, $null, $null)
    if ($ar.AsyncWaitHandle.WaitOne(1500)) { $remotes[$k].ptr = [System.Net.Dns]::EndGetHostEntry($ar).HostName }
  } catch {}
}
$result = [ordered]@{
  rootPid = $RootPid; seconds = $Seconds
  uniqueRemotes = @($remotes.Values)
  udpLocalPorts = @($udpPorts | Sort-Object)
  samples = $samples
}
$dir = Split-Path -Parent $OutJson
if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Force $dir | Out-Null }
ConvertTo-Json -InputObject $result -Depth 5 | Set-Content -Encoding UTF8 $OutJson
