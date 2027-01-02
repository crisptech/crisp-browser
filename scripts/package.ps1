# Builds the Crisp zip: dist\crisp-<version>-win64.zip, a folder you unpack and run.
#
# Contents: crisp.exe and crisp-guard.exe (cargo build --release first), the WebKit files they
# need from third_party\WebKit\WebKitBuild\Release\bin (found by reading each file's import
# table, starting from WebKit2.dll and WebKit's three process programs), the Visual C++ runtime
# DLLs those import (copied from this machine's Visual Studio redistributable folder, which
# Microsoft allows apps to ship), WebKit's page resources (media controls, icons, site quirks;
# not the Web Inspector, which Crisp does not use), the list of revoked certificates
# (third_party\revoked, at most 7 days old), the lists of dangerous sites (at most 7 days old too) and
# well-known ones (third_party\sites), the names of YouTube's ad fields (data), the filter lists in third_party\filters if present,
# README, CHANGELOG, LICENSE and the licences of everything bundled.
#
# Usage: powershell -File scripts\package.ps1 [-NoFilters] [-NoRevokedList] [-NoSiteLists]
param([switch]$NoFilters, [switch]$NoRevokedList, [switch]$NoSiteLists)

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$bin = Join-Path $repo 'third_party\WebKit\WebKitBuild\Release\bin'
$webkit = Join-Path $repo 'third_party\WebKit'
$vcpkgShare = Join-Path $repo 'third_party\WebKit\WebKitBuild\Release\vcpkg_installed\x64-windows-webkit\share'
$release = Join-Path $repo 'target\release'
$webkitDate = ((Get-Content (Join-Path $repo 'patches\webkit\BASE') -TotalCount 1) -split ' ')[1]
$webkitDays = [int]((Get-Date) - [datetime]$webkitDate).TotalDays
"WebKit of $webkitDate, $webkitDays days old"
if ($webkitDays -gt 14) { Write-Warning "WebKit is more than 14 days old, so it misses security fixes: python scripts\webkit-update.py check" }
$version = (Select-String -Path (Join-Path $repo 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$name = "crisp-$version-win64"
$dist = Join-Path $repo 'dist'
$stage = Join-Path $dist $name
$zip = Join-Path $dist "$name.zip"

foreach ($f in "$release\crisp.exe", "$release\crisp-guard.exe", "$bin\WebKit2.dll") {
    if (-not (Test-Path $f)) { throw "missing $f (build crisp with cargo build --release and WebKit with scripts\build-webkit.ps1)" }
}

# DLL names a PE file imports, normal and delay-loaded.
function Get-Imports([string]$path) {
    $b = [IO.File]::ReadAllBytes($path)
    $pe = [BitConverter]::ToInt32($b, 0x3C)
    $nsec = [BitConverter]::ToUInt16($b, $pe + 6)
    $optSize = [BitConverter]::ToUInt16($b, $pe + 20)
    $opt = $pe + 24
    $dd = $opt + $(if ([BitConverter]::ToUInt16($b, $opt) -eq 0x20B) { 112 } else { 96 })
    $secs = for ($i = 0; $i -lt $nsec; $i++) {
        $s = $opt + $optSize + $i * 40
        [pscustomobject]@{ Va = [BitConverter]::ToUInt32($b, $s + 12); Size = [Math]::Max([BitConverter]::ToUInt32($b, $s + 8), [BitConverter]::ToUInt32($b, $s + 16)); Raw = [BitConverter]::ToUInt32($b, $s + 20) }
    }
    $off = { param($rva) foreach ($s in $secs) { if ($rva -ge $s.Va -and $rva -lt $s.Va + $s.Size) { return [int]($rva - $s.Va + $s.Raw) } }; -1 }
    $str = { param($o) $e = [Array]::IndexOf($b, [byte]0, $o); [Text.Encoding]::ASCII.GetString($b, $o, $e - $o) }
    $names = @()
    # Import directory (entry 1): 20-byte descriptors, name RVA at +12. Delay imports (entry 13):
    # 32-byte descriptors, name RVA at +4.
    foreach ($d in @(@(1, 20, 12), @(13, 32, 4))) {
        $rva = [BitConverter]::ToUInt32($b, $dd + $d[0] * 8)
        if ($rva -eq 0) { continue }
        $o = & $off $rva
        while ($o -ge 0) {
            $n = [BitConverter]::ToUInt32($b, $o + $d[2])
            if ($n -eq 0) { break }
            $names += & $str (& $off $n)
            $o += $d[1]
        }
    }
    $names
}

# The Visual C++ runtime: the newest x64 redistributable folder of any Visual Studio install.
$crt = Get-ChildItem 'C:\Program Files\Microsoft Visual Studio', 'C:\Program Files (x86)\Microsoft Visual Studio' -Recurse -Directory -Filter 'Microsoft.VC14*.CRT' -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match '\\Redist\\MSVC\\[\d.]+\\x64\\' -and $_.FullName -notmatch 'debug|onecore' } |
    Sort-Object { [version]($_.FullName -replace '.*\\MSVC\\([\d.]+)\\.*', '$1') } -Descending | Select-Object -First 1
if (-not $crt) { throw 'no Visual C++ redistributable folder found (Visual Studio installs one)' }

# Walk the imports from crisp's executables and WebKit's entry points. A DLL is taken from the
# WebKit folder or the runtime folder; anything else must be part of Windows.
$sources = @{}
foreach ($dir in $bin, $crt.FullName) { Get-ChildItem $dir -File | ForEach-Object { if (-not $sources.ContainsKey($_.Name.ToLower())) { $sources[$_.Name.ToLower()] = $_.FullName } } }
$take = [ordered]@{}
$windows = New-Object System.Collections.Generic.SortedSet[string]
$todo = New-Object System.Collections.Generic.Stack[string]
foreach ($s in "$release\crisp.exe", "$release\crisp-guard.exe", "$bin\WebKit2.dll", "$bin\WebKitWebProcess.exe", "$bin\WebKitNetworkProcess.exe", "$bin\WebKitGPUProcess.exe") { $todo.Push($s) }
while ($todo.Count) {
    $path = $todo.Pop()
    $key = [IO.Path]::GetFileName($path).ToLower()
    if ($take.Contains($key)) { continue }
    $take[$key] = $path
    foreach ($dll in Get-Imports $path) {
        $d = $dll.ToLower()
        if ($d -match '^(api|ext)-ms-') { continue }
        if ($sources.ContainsKey($d)) { $todo.Push($sources[$d]) }
        elseif (Test-Path (Join-Path $env:SystemRoot "System32\$dll")) { [void]$windows.Add($d) }
        else { throw "$([IO.Path]::GetFileName($path)) needs $dll, which is not in the WebKit build, the runtime or Windows" }
    }
}

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
if (Test-Path $zip) { Remove-Item -Force $zip }
New-Item -ItemType Directory -Force $stage | Out-Null
foreach ($p in $take.Values) { Copy-Item $p $stage }

# The build records its own folder in the binaries (debug symbol paths, assertion messages,
# library config paths), and that folder holds the builder's Windows user name. Each copy is
# rewritten with a path of the same length, C:\src\crisp-browser padded with "\." (this
# folder), so nothing in the file moves and the path means the same place. Backslashes,
# doubled backslashes (C string literals) and forward slashes, 8-bit and UTF-16, any letter
# case. The files in the build folder are not changed.
$latin1 = [Text.Encoding]::GetEncoding(28591)
$scrubbed = 0
$forms = foreach ($sep in '\\', '\', '/') {
    $from = $repo.Replace('\', $sep)
    $to = "C:${sep}src${sep}crisp-browser"
    while ($to.Length + $sep.Length + 1 -le $from.Length) { $to += "$sep." }
    while ($to.Length -lt $from.Length) { $to += '_' }
    if ($to.Length -ne $from.Length) { throw 'the repo path is shorter than the replacement; shorten the replacement' }
    [pscustomobject]@{ Find = [regex]::Escape($from); Put = $to }
    [pscustomobject]@{ Find = (($from.ToCharArray() | ForEach-Object { [regex]::Escape([string]$_) }) -join '\x00'); Put = (($to.ToCharArray() | ForEach-Object { [string]$_ }) -join "`0") }
}
foreach ($f in Get-ChildItem $stage -File | Where-Object Extension -in '.dll', '.exe') {
    $text = $latin1.GetString([IO.File]::ReadAllBytes($f.FullName))
    $n = 0
    foreach ($form in $forms) {
        $re = [regex]::new($form.Find, 'IgnoreCase')
        $n += $re.Matches($text).Count
        $text = $re.Replace($text, $form.Put.Replace('$', '$$'))
    }
    if ($n) { [IO.File]::WriteAllBytes($f.FullName, $latin1.GetBytes($text)); $scrubbed += $n }
}
$user = [regex]::Escape((Split-Path $env:USERPROFILE -Leaf))
$left = foreach ($f in Get-ChildItem $stage -File | Where-Object Extension -in '.dll', '.exe') {
    $text = $latin1.GetString([IO.File]::ReadAllBytes($f.FullName))
    $n = [regex]::Matches($text, "Users[\\/]+$user|U\x00s\x00e\x00r\x00s\x00[\\/]\x00(?:[\\/]\x00)?$(($user.ToCharArray() | ForEach-Object { [string]$_ }) -join '\x00')", 'IgnoreCase').Count
    if ($n) { "$($f.Name) ($n)" }
}
if ($left) { throw "the user folder is still named in: $($left -join ', ')" }

# The PDF reader and its viewer, as they are in this repository now.
& (Join-Path $PSScriptRoot 'build-pdf.ps1') -To $bin

# WebKit's resources, without the Web Inspector.
$res = Join-Path $stage 'WebKit.resources'
New-Item -ItemType Directory -Force $res | Out-Null
Get-ChildItem (Join-Path $bin 'WebKit.resources') -Directory | Where-Object Name -ne 'WebInspectorUI' | ForEach-Object { Copy-Item $_.FullName $res -Recurse }

# The list of revoked certificates (scripts\revoked-list.py fetch, then build). It must be fresh: an
# old one misses many of the revocations that matter most.
$list = Join-Path $repo 'third_party\revoked\crisp-revoked.bin'
if (-not $NoRevokedList) {
    if (-not (Test-Path $list)) { throw 'no list of revoked certificates: run scripts\revoked-list.py fetch and build, or pass -NoRevokedList' }
    $made = [DateTimeOffset]::FromUnixTimeSeconds([BitConverter]::ToInt64([IO.File]::ReadAllBytes($list), 16))
    $age = ([DateTimeOffset]::UtcNow - $made).TotalDays
    if ($age -gt 7) { throw "the list of revoked certificates is $([int]$age) days old: fetch and build a new one" }
    Copy-Item $list $stage
    "revoked certificates as of $($made.ToString('yyyy-MM-dd'))"
}
# The lists of sites (scripts\site-lists.py fetch, then build). New phishing sites live for days, so the list of
# dangerous ones must be fresh as well.
$sites = Join-Path $repo 'third_party\sites'
if (-not $NoSiteLists) {
    foreach ($f in 'crisp-dangerous.bin', 'crisp-known.bin') { if (-not (Test-Path "$sites\$f")) { throw "no $f`: run scripts\site-lists.py fetch and build, or pass -NoSiteLists" } }
    $sitesMade = foreach ($f in 'crisp-dangerous.bin', 'crisp-known.bin') { [DateTimeOffset]::FromUnixTimeSeconds([BitConverter]::ToInt64([IO.File]::ReadAllBytes("$sites\$f"), 16)) }
    $age = ([DateTimeOffset]::UtcNow - $sitesMade[0]).TotalDays
    if ($age -gt 7) { throw "the list of dangerous sites is $([int]$age) days old: fetch and build a new one" }
    Copy-Item "$sites\crisp-dangerous.bin", "$sites\crisp-known.bin" $stage
    "dangerous sites as of $($sitesMade[0].ToString('yyyy-MM-dd')), well-known sites as of $($sitesMade[1].ToString('yyyy-MM-dd'))"
}
# The names of YouTube's ad fields (scripts\youtube-fields.py): part of this repository, and good until YouTube changes them.
Copy-Item (Join-Path $repo 'data\crisp-youtube.bin') $stage
$filters = Get-ChildItem (Join-Path $repo 'third_party\filters') -Filter *.txt -ErrorAction SilentlyContinue
if ($filters -and -not $NoFilters) {
    New-Item -ItemType Directory -Force (Join-Path $stage 'filters') | Out-Null
    $filters | ForEach-Object { Copy-Item $_.FullName (Join-Path $stage 'filters') }
}

# Documents and licences.
foreach ($f in 'README.md', 'CHANGELOG.md', 'LICENSE') { Copy-Item (Join-Path $repo $f) $stage }
$lic = Join-Path $stage 'licenses'
New-Item -ItemType Directory -Force $lic | Out-Null
$webkitLicenses = @{
    'WebKit-LICENSE-APPLE.txt' = 'Source\WebCore\LICENSE-APPLE'
    'WebKit-LICENSE-LGPL-2.txt' = 'Source\WebCore\LICENSE-LGPL-2'
    'WebKit-LICENSE-LGPL-2.1.txt' = 'Source\WebCore\LICENSE-LGPL-2.1'
    'JavaScriptCore-COPYING.LIB.txt' = 'Source\JavaScriptCore\COPYING.LIB'
    'ANGLE-LICENSE.txt' = 'Source\ThirdParty\ANGLE\LICENSE'
}
foreach ($k in $webkitLicenses.Keys) { Copy-Item (Join-Path $webkit $webkitLicenses[$k]) (Join-Path $lic $k) }
Get-ChildItem $vcpkgShare -Directory | ForEach-Object {
    $c = Join-Path $_.FullName 'copyright'
    if (Test-Path $c) { Copy-Item $c (Join-Path $lic "$($_.Name).txt") }
}
Copy-Item (Join-Path $repo 'target\crisp-pdf\licences.txt') (Join-Path $lic 'pdf-reader.txt')
$webkitCommit = (git -C $webkit rev-parse --short=9 HEAD).Trim()
$notice = @"
Crisp $version
Copyright (c) 2026 Crisp Tech. MIT License (LICENSE).

This folder also contains software by others, unchanged unless noted:

- WebKit (WebKit2.dll, JavaScriptCore.dll, WebKitWebProcess.exe, WebKitNetworkProcess.exe,
  WebKitGPUProcess.exe, WebKit.resources): BSD-style and LGPL 2 / 2.1 licences
  (licenses\WebKit-*, licenses\JavaScriptCore-COPYING.LIB.txt). Built from WebKit commit
  $webkitCommit (https://github.com/WebKit/WebKit) with Crisp's changes, which are in the
  Crisp source repository under patches\webkit, together with scripts\build-webkit.ps1 to
  rebuild it: https://github.com/crisptech/crisp-browser
- ANGLE (libEGL.dll, libGLESv2.dll), part of WebKit's source: BSD licence (licenses\ANGLE-LICENSE.txt).
- Libraries WebKit is built with, through vcpkg (curl, LibreSSL, SQLite, libxml2, libxslt, ICU,
  cairo, pixman, HarfBuzz, zlib, brotli, nghttp2, nghttp3, ngtcp2, libpsl, libjpeg-turbo,
  libpng, libspng, libwebp, libjxl, highway, lcms2, woff2, sfparse, pthreads4w): each under its
  own licence, in licenses\<name>.txt.
- The PDF reader (WebKit.resources\pdf\crisp-pdf.wasm): hayro by Laurenz Stampfl
  (https://github.com/LaurenzV/hayro), MIT licence, and the parts it is built from, each under its
  own licence, in licenses\pdf-reader.txt. The viewer around it (the other files in that folder) is Crisp's.
- Microsoft Visual C++ runtime ($(( $take.Keys | Where-Object { $_ -match '^(msvcp|vcruntime|concrt)' }) -join ', ')),
  version $($crt.FullName -replace '.*\\MSVC\\([\d.]+)\\.*', '$1'), redistributed under the
  Visual Studio licence terms for redistributable code.
"@
if ($filters -and -not $NoFilters) {
    $notice += @"

- Filter lists in filters\: EasyList and EasyPrivacy by the EasyList authors
  (https://easylist.to/), unchanged, dual licensed under GPL 3.0 or later and Creative Commons
  Attribution-ShareAlike 3.0 or later (https://easylist.to/pages/licence.html). Crisp uses
  them under CC BY-SA. Versions: $(( $filters | ForEach-Object { $v = (Select-String -Path $_.FullName -Pattern '^! Version: (\d+)' | Select-Object -First 1).Matches[0].Groups[1].Value; "$($_.BaseName) $v" }) -join ', ').
"@
}
if (-not $NoRevokedList) {
    $notice += @"

- crisp-revoked.bin: a list of revoked certificates computed by scripts\revoked-list.py from the
  revocation lists certificate companies publish. Their addresses and certificates come from the
  Common CA Database (CCADB, https://www.ccadb.org/), whose data is licensed under the Community
  Data License Agreement, Permissive, Version 2.0 (https://cdla.dev/permissive-2-0/).
"@
}
if (-not $NoSiteLists) {
    $feed = (Get-Content "$sites\hagezi-commit.txt" -Raw).Trim()
    Copy-Item (Join-Path $webkit 'Source\ThirdParty\ANGLE\tools\flex-bison\third_party\skeletons\LICENSE') (Join-Path $lic 'GPL-3.0.txt')
    $notice += @"

- crisp-dangerous.bin: HaGeZi's Threat Intelligence Feeds (https://github.com/hagezi/dns-blocklists,
  commit $feed), GNU General Public License 3.0 (licenses\GPL-3.0.txt).
  Changed by Crisp: every name was replaced with the start of its SHA-256 hash, in the format that
  scripts\site-lists.py in the Crisp source repository describes and builds. The list itself, in that
  commit, is wildcard/tif-onlydomains.txt. This file stays under the GPL 3.0; Crisp only reads it.
- crisp-known.bin: the Majestic Million of $($sitesMade[1].ToString('yyyy-MM-dd')) by Majestic (https://majestic.com/reports/majestic-million),
  Creative Commons Attribution 3.0 (https://creativecommons.org/licenses/by/3.0/). Changed by Crisp:
  only the names are used, replaced with the start of their SHA-256 hashes, and hosts that give
  everyone a site are marked with the Public Suffix List (licenses\libpsl.txt).
"@
}
Set-Content -Encoding utf8 (Join-Path $stage 'THIRD-PARTY-NOTICES.txt') $notice

# Entries are written one by one with forward slashes: .NET Framework's CreateFromDirectory
# stores backslashes, which the zip format does not allow (other unzip tools then make files
# named "crisp-0.9.0-win64\crisp.exe"). Crisp's updater refuses such entries.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$out = [IO.File]::Open($zip, [IO.FileMode]::CreateNew)
$archive = New-Object IO.Compression.ZipArchive($out, [IO.Compression.ZipArchiveMode]::Create)
try {
    foreach ($f in Get-ChildItem $stage -Recurse -File | Sort-Object FullName) {
        $entry = "$name/" + $f.FullName.Substring($stage.Length + 1).Replace('\', '/')
        [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $f.FullName, $entry, [IO.Compression.CompressionLevel]::Optimal)
    }
} finally { $archive.Dispose(); $out.Dispose() }
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
Set-Content -Encoding ascii "$zip.sha256" "$hash  $name.zip"

$files = Get-ChildItem $stage -Recurse -File
'{0}: {1} files, {2:N1} MB unpacked, {3:N1} MB zipped' -f "$name.zip", $files.Count, (($files | Measure-Object Length -Sum).Sum / 1e6), ((Get-Item $zip).Length / 1e6)
"SHA-256 $hash"
"build paths rewritten: $scrubbed"
"from Windows: $($windows -join ', ')"
