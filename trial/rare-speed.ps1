# Times things the recording for the compiler leaves out, with the engine next to -Exe (see train\rare.html).
param([string]$Exe = '', [int]$Port = 7491, [string]$Out = 'rare-speed.json')
if ($Exe) { $env:TRIAL_CRISP_EXE = $Exe }
node (Join-Path $PSScriptRoot 'rare-speed.js') $Port (Join-Path $PSScriptRoot "results\$Out")
exit $LASTEXITCODE
