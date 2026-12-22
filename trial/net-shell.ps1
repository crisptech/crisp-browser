# Checks that everything a server sends reaches the page, whole and in order: small and large answers,
# packed ones, answers in pieces, cut off, stopped by the page, or without a length. Run it hidden:
#   powershell -File trial\quiet.ps1 -Script trial\net-shell.ps1
# 12 checks, about 15 seconds. -Exe runs another build as a baseline. Writes results\net-shell.json.
param([string]$Exe, [string]$Out = 'net-shell.json')

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'shell-lib.ps1')
if (-not $Exe) { $Exe = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\crisp.exe' }
$server = Start-Node 'net-server.js' ''
$port = $server.StandardOutput.ReadLine()
try {
  Start-Crisp $Exe "http://127.0.0.1:$port/" (Join-Path $PSScriptRoot "profiles\net-$(Get-Date -Format yyyyMMddHHmmss)")
  $title = Wait { $t = Title; if ($t -like 'Net done*') { $t } } 90
  if (-not $title) { $title = Title }
  $r = ($title -replace '^Net( done)? ' -replace ' - Crisp$') | ConvertFrom-Json
  $names = [ordered]@{ small = '300 small files at once'; big = 'three 20 MB files at once'; packed = 'gzip'; pieces = 'answers in pieces'; noLength = 'no length, ended by closing'; trailers = 'headers after the body'
    redirect = 'redirect with a body'; empty = 'empty answers'; cutEarly = 'cut off after 10 bytes'; cutLate = 'cut off after 300 kB'; abort = '80 stopped by the page'; multipart = 'multipart image' }
  foreach ($k in $names.Keys) { $v = "$($r.$k)"; Check $names[$k] ($v -like 'ok *') $(if ($v) { "$v ms" } else { 'no result' }) }
} finally { Stop-All $server }
$good = @($results.Values | Where-Object { $_ }).Count
"$good of $($results.Count) checks passed"
[IO.File]::WriteAllText((Join-Path $PSScriptRoot "results\$Out"), (([ordered]@{ checks = $results } | ConvertTo-Json) -replace "`r", '') + "`n")
if ($good -ne $results.Count) { exit 1 }
