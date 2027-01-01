# Visible ads in two builds of Crisp and in Brave, all at the same moment (~2 min). Through quiet.ps1:
#   powershell -File trial\quiet.ps1 -Script trial\run-ads.ps1 -Cpu 45 -Arguments "-Old <automation exe> -New <automation exe>"
# Brave uses a throwaway profile. It fetches its own block lists into it first (-Warmup seconds).
param([string]$Old, [string]$New, [int]$Warmup = 0, [string]$Sites = '', [switch]$NoBrave)
$out = Join-Path $PSScriptRoot 'tmp\ads'; New-Item -ItemType Directory -Force $out | Out-Null
$brave = Join-Path $PSScriptRoot 'profiles\ads-brave'
$only = if ($Sites) { " --sites $Sites" } else { '' }
function Start-One([string]$Engine, [string]$Label, [string]$More, [string]$Exe) {
  $env:TRIAL_CRISP_EXE = $Exe
  $i = New-Object Diagnostics.ProcessStartInfo 'node', "`"$PSScriptRoot\run-ads.js`" $Engine $Label $More$only"
  $i.UseShellExecute = $false; $i.RedirectStandardOutput = $true; $i.RedirectStandardError = $true
  $p = [Diagnostics.Process]::Start($i)
  [pscustomobject]@{ P = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
}
if ($Warmup) {
  $w = Start-One 'brave' 'warmup' "--profile `"$brave`" --warmup $Warmup" ''; $w.P.WaitForExit(); $w.Err.Result
}
$runs = foreach ($part in 1, 2) {
  if ($Old) { Start-One 'crisp' 'old' "--part $part/2 --port $(7300 + $part)" $Old }
  if ($New) { Start-One 'crisp' 'new' "--part $part/2 --port $(7310 + $part)" $New }
  if (-not $NoBrave) {
    $copy = "$brave-$part-$PID"; robocopy $brave $copy /E /NFL /NDL /NJH /NJS | Out-Null
    Start-One 'brave' 'brave' "--part $part/2 --profile `"$copy`"" ''
  }
}
foreach ($r in $runs) { $r.P.WaitForExit(); $r.Out.Result.TrimEnd(); $r.Err.Result.TrimEnd() }
exit 0
