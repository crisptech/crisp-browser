# Starts speedometer.js, so that quiet.ps1 can run it. -Exe picks another test build of Crisp (with the WebKit next
# to it) as a baseline. Crisp needs the test build: see run-compat.js in the README.
param([string]$Engine = 'crisp', [int]$Iterations = 10, [string]$Label = $Engine, [string]$Suites = '', [string]$Exe = '')
if ($Exe) { $env:TRIAL_CRISP_EXE = $Exe }
node (Join-Path $PSScriptRoot 'speedometer.js') $Engine $Iterations $Label $Suites
exit $LASTEXITCODE
