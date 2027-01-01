# Ads in YouTube's videos, in one or two builds of Crisp at the same moment (~2.5 min). It contacts YouTube, so not often. Through quiet.ps1:
#   powershell -File trial\quiet.ps1 -Script trial\run-youtube.ps1 -Cpu 45 -Arguments "-Old <automation exe> -New <automation exe>"
param([string]$Old, [string]$New, [int]$Lanes = 4, [string]$Videos = '', [int]$Watch = 20, [string]$Tag = '')
$more = "--watch $Watch"; if ($Videos) { $more += " --videos $Videos" }
function Start-One([string]$Label, [string]$Args2, [string]$Exe) {
  $env:TRIAL_CRISP_EXE = $Exe
  $i = New-Object Diagnostics.ProcessStartInfo 'node', "`"$PSScriptRoot\run-youtube.js`" $Label $Args2 $more"
  $i.UseShellExecute = $false; $i.RedirectStandardOutput = $true; $i.RedirectStandardError = $true
  $p = [Diagnostics.Process]::Start($i)
  [pscustomobject]@{ P = $p; Out = $p.StandardOutput.ReadToEndAsync(); Err = $p.StandardError.ReadToEndAsync() }
}
$runs = foreach ($part in 1..$Lanes) {
  if ($Old) { Start-One "old$Tag" "--part $part/$Lanes --port $(7400 + $part)" $Old }
  if ($New) { Start-One "new$Tag" "--part $part/$Lanes --port $(7410 + $part)" $New }
}
foreach ($r in $runs) { $r.P.WaitForExit(); $r.Out.Result.TrimEnd(); $r.Err.Result.TrimEnd() }
exit 0
