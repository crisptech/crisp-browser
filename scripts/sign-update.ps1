# Signs a release zip for Crisp's updater: writes crisp-update.txt (version, address, size,
# SHA-256 and folder of the zip, and the time of signing) and crisp-update.sig (ECDSA P-256 signature of that file, hex)
# next to the zip. Upload all three to the GitHub release. Crisp asks for
# releases/latest/download/crisp-update.txt, so the release must be the latest full release
# (GitHub's "latest" skips drafts and pre-releases).
#
# The signature is checked against update-key.pub before the script ends, so a file signed with
# the wrong key is never written out as finished.
#
# Usage: powershell -File scripts\sign-update.ps1 [-Zip dist\crisp-0.9.0-win64.zip]
#        [-BaseUrl https://...] [-KeyFile keys\crisp-update.key] [-PublicKey ...update-key.pub]
#        [-OutDir dist]
#
# With -RevokedList it signs a list of revoked certificates instead (crisp-revoked.txt and .sig, which
# name the list's date, address, size and SHA-256). Upload those two and the list to the release
# "revoked-list", a pre-release, so that it never becomes "latest":
#        powershell -File scripts\sign-update.ps1 -RevokedList third_party\revoked\crisp-revoked.bin
# -DangerousList does the same for the list of dangerous sites (crisp-dangerous.txt and .sig, release
# "dangerous-sites", also a pre-release):
#        powershell -File scripts\sign-update.ps1 -DangerousList third_party\sites\crisp-dangerous.bin
# -YouTubeList does it for the names of YouTube's ad fields (crisp-youtube.txt and .sig, release "youtube-ads"):
#        powershell -File scripts\sign-update.ps1 -YouTubeList data\crisp-youtube.bin
param(
    [string]$Zip = '',
    [string]$RevokedList = '',
    [string]$DangerousList = '',
    [string]$YouTubeList = '',
    [string]$BaseUrl = '',
    [string]$KeyFile = '',
    [string]$PublicKey = '',
    [string]$OutDir = ''
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Core, System.Security
$repo = Split-Path $PSScriptRoot -Parent
if (@($RevokedList, $DangerousList, $YouTubeList | Where-Object { $_ }).Count -gt 1) { throw 'one list at a time' }
$ListFile = "$RevokedList$DangerousList$YouTubeList"
if (-not $Zip -and -not $ListFile) { $Zip = (Get-ChildItem (Join-Path $repo 'dist') -Filter 'crisp-*-win64.zip' | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName }
if (-not $ListFile -and (-not $Zip -or -not (Test-Path $Zip))) { throw 'no zip: run scripts\package.ps1 first' }
if (-not $KeyFile) { $KeyFile = Join-Path $repo 'keys\crisp-update.key' }
if (-not $PublicKey) { $PublicKey = Join-Path $repo 'crates\crisp-shell\update-key.pub' }
if (-not $OutDir) { $OutDir = if ($ListFile) { Join-Path $repo 'dist' } else { Split-Path $Zip -Parent } }
if ($ListFile) {
    $name, $magic, $release = if ($RevokedList) { 'crisp-revoked', 'CRISPREV', 'revoked-list' } elseif ($YouTubeList) { 'crisp-youtube', 'CRISPYTB', 'youtube-ads' } else { 'crisp-dangerous', 'CRISPSIT', 'dangerous-sites' }
    $list = [IO.File]::ReadAllBytes((Resolve-Path $ListFile).Path)
    # The two lists of sites differ in the number after the format: 1 is the dangerous ones.
    if ([Text.Encoding]::ASCII.GetString($list, 0, 8) -ne $magic -or ($DangerousList -and [BitConverter]::ToInt32($list, 12) -ne 1)) { throw "$ListFile is not the kind of list you said" }
    $made = [BitConverter]::ToInt64($list, 16)
    if (-not $BaseUrl) { $BaseUrl = "https://github.com/crisptech/crisp-browser/releases/download/$release" }
    $size = $list.Length
    $hash = (Get-FileHash $ListFile -Algorithm SHA256).Hash.ToLower()
    $text = "$name 1`nmade $made`nurl $BaseUrl/$name.bin`nsize $size`nsha256 $hash`n"
    $what = "$name.bin (made $([DateTimeOffset]::FromUnixTimeSeconds($made).ToString('yyyy-MM-dd')))"
    $where = "Upload $name.txt, $name.sig and $name.bin to the release ""$release"" (a pre-release)."
} else {
    $name = 'crisp-update'
    $zipName = Split-Path $Zip -Leaf
    if ($zipName -notmatch '^(crisp-(\d+\.\d+\.\d+)-win64)\.zip$') { throw "expected a zip named crisp-<version>-win64.zip, not $zipName" }
    $folder = $Matches[1]; $version = $Matches[2]
    if (-not $BaseUrl) { $BaseUrl = "https://github.com/crisptech/crisp-browser/releases/download/v$version" }

    # The zip must hold one folder named like the zip, with crisp.exe in it.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($Zip)
    try {
        $names = $archive.Entries | ForEach-Object FullName
    } finally { $archive.Dispose() }
    $outside = $names | Where-Object { -not ($_ -eq "$folder/" -or $_.StartsWith("$folder/")) -or $_ -match '\\|(^|/)\.\.?(/|$)' }
    if ($outside) { throw "the zip has entries outside $folder/: $($outside | Select-Object -First 3)" }
    if ($names -notcontains "$folder/crisp.exe") { throw "the zip has no $folder/crisp.exe" }

    $hash = (Get-FileHash $Zip -Algorithm SHA256).Hash.ToLower()
    $size = (Get-Item $Zip).Length
    $text = "crisp-update 1`nversion $version`nurl $BaseUrl/$zipName`nsize $size`nsha256 $hash`nfolder $folder`nsigned $([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())`n"
    $what = "$zipName ($version)"
    $where = "Upload crisp-update.txt, crisp-update.sig and the zip to the v$version release (as the latest release)."
}
$bytes = [Text.Encoding]::UTF8.GetBytes($text)

$entropy = [Text.Encoding]::ASCII.GetBytes('Crisp update key 1')
if (-not (Test-Path $KeyFile)) { throw "no key at $KeyFile (scripts\update-key.ps1 creates or restores it)" }
$blob = [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($KeyFile), $entropy, 'CurrentUser')
$key = [Security.Cryptography.CngKey]::Import($blob, [Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
$signer = New-Object Security.Cryptography.ECDsaCng $key
$signer.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
$sig = $signer.SignData($bytes)
$signer.Dispose(); $key.Dispose()

# Check with the public key crisp.exe is built with.
$pubHex = (Get-Content $PublicKey | Where-Object { $_ -and -not $_.StartsWith('#') } | Select-Object -First 1).Trim()
if ($pubHex -notmatch '^[0-9a-f]{128}$') { throw "$PublicKey holds no public key (it says '$pubHex')" }
$pub = [byte[]](0x45, 0x43, 0x53, 0x31, 32, 0, 0, 0) + [byte[]]($pubHex -split '(..)' -ne '' | ForEach-Object { [Convert]::ToByte($_, 16) })
$vkey = [Security.Cryptography.CngKey]::Import($pub, [Security.Cryptography.CngKeyBlobFormat]::EccPublicBlob)
$verifier = New-Object Security.Cryptography.ECDsaCng $vkey
$verifier.HashAlgorithm = [Security.Cryptography.CngAlgorithm]::Sha256
if (-not $verifier.VerifyData($bytes, $sig)) { throw "the key in $KeyFile does not match ${PublicKey}: nothing written" }

New-Item -ItemType Directory -Force $OutDir | Out-Null
[IO.File]::WriteAllBytes((Join-Path $OutDir "$name.txt"), $bytes)
[IO.File]::WriteAllText((Join-Path $OutDir "$name.sig"), (-join ($sig | ForEach-Object { $_.ToString('x2') })))
"Signed $what, $([Math]::Round($size / 1MB, 1)) MB, sha256 $($hash.Substring(0, 12))..."
$where
