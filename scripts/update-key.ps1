# The key that signs Crisp updates (ECDSA P-256, made by Windows' CNG).
#
# Crisp only installs an update whose crisp-update.txt is signed by this key: the public half
# is built into crisp.exe (crates\crisp-shell\update-key.pub), the private half stays with whoever
# publishes releases. Lose the private key and existing copies can never be updated again; leak
# it and someone else can sign updates. So:
#   - the private key is kept encrypted with Windows' DPAPI for this Windows account
#     (keys\crisp-update.key, ignored by git), and
#   - -Backup writes a copy encrypted with a passphrase you choose (PBKDF2-SHA256, 600,000
#     rounds; AES-256-CBC + HMAC-SHA256). Keep it offline, away from this PC.
#
# Usage:
#   powershell -File scripts\update-key.ps1                       create the key (once)
#   powershell -File scripts\update-key.ps1 -Backup E:\crisp.bak   passphrase-protected copy
#   powershell -File scripts\update-key.ps1 -Restore E:\crisp.bak  put a backup back on a PC
# -KeyFile and -PublicOut change where the key and the public half go (the tests use these).
param(
    [string]$KeyFile = '',
    [string]$PublicOut = '',
    [string]$Backup = '',
    [string]$Restore = '',
    [Security.SecureString]$Passphrase = $null
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Core, System.Security
$repo = Split-Path $PSScriptRoot -Parent
if (-not $KeyFile) { $KeyFile = Join-Path $repo 'keys\crisp-update.key' }
if (-not $PublicOut) { $PublicOut = Join-Path $repo 'crates\crisp-shell\update-key.pub' }
$entropy = [Text.Encoding]::ASCII.GetBytes('Crisp update key 1')
$rounds = 600000

function Get-Passphrase([string]$prompt, [switch]$Twice) {
    if ($script:Passphrase) { $s = $script:Passphrase } else {
        $s = Read-Host -AsSecureString $prompt
        if ($Twice) {
            $again = Read-Host -AsSecureString 'Type it again'
            $a = [Runtime.InteropServices.Marshal]::PtrToStringUni([Runtime.InteropServices.Marshal]::SecureStringToGlobalAllocUnicode($s))
            $b = [Runtime.InteropServices.Marshal]::PtrToStringUni([Runtime.InteropServices.Marshal]::SecureStringToGlobalAllocUnicode($again))
            if ($a -ne $b) { throw 'the passphrases differ' }
        }
    }
    $plain = [Runtime.InteropServices.Marshal]::PtrToStringUni([Runtime.InteropServices.Marshal]::SecureStringToGlobalAllocUnicode($s))
    if ($plain.Length -lt 12) { throw 'use a passphrase of at least 12 characters' }
    [Text.Encoding]::UTF8.GetBytes($plain)
}

function Get-Keys([byte[]]$pass, [byte[]]$salt) {
    $kdf = New-Object Security.Cryptography.Rfc2898DeriveBytes($pass, $salt, $rounds, [Security.Cryptography.HashAlgorithmName]::SHA256)
    $kdf.GetBytes(64)
}

function Read-PrivateKey {
    if (-not (Test-Path $KeyFile)) { throw "no key at $KeyFile (create one with scripts\update-key.ps1)" }
    [Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($KeyFile), $entropy, 'CurrentUser')
}

function Write-PrivateKey([byte[]]$blob) {
    New-Item -ItemType Directory -Force (Split-Path $KeyFile -Parent) | Out-Null
    [IO.File]::WriteAllBytes($KeyFile, [Security.Cryptography.ProtectedData]::Protect($blob, $entropy, 'CurrentUser'))
}

function Write-Public([byte[]]$blob) {
    # ECCPRIVATEBLOB: magic, length 32, X, Y, d. The public key is X and Y.
    $hex = -join ($blob[8..71] | ForEach-Object { $_.ToString('x2') })
    $text = "# The public key that signs Crisp updates: X and Y of an ECDSA P-256 key, 128 hex digits.`n# Written by scripts\update-key.ps1. `"none`" means this build cannot check for updates.`n$hex`n"
    [IO.File]::WriteAllText($PublicOut, $text, (New-Object Text.UTF8Encoding $false))
    $hex
}

if ($Backup) {
    # Check the target before asking for a passphrase: a missing or empty drive (a CD drive, a USB
    # stick not plugged in) otherwise fails only after the passphrase was typed twice.
    $Backup = [IO.Path]::GetFullPath($Backup)
    $dir = Split-Path $Backup -Parent
    $drive = New-Object IO.DriveInfo ([IO.Path]::GetPathRoot($Backup))
    if (-not $drive.IsReady) { throw "drive $($drive.Name) is not ready (no disc or stick in it?): pick a plugged-in USB stick" }
    if (-not (Test-Path -LiteralPath $dir -PathType Container)) { throw "no folder $dir" }
    if (Test-Path -LiteralPath $Backup) { throw "$Backup already exists: pick a new file name" }
    $blob = Read-PrivateKey
    $pass = Get-Passphrase 'Passphrase for the backup (12+ characters)' -Twice
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    $salt = New-Object byte[] 16; $rng.GetBytes($salt)
    $iv = New-Object byte[] 16; $rng.GetBytes($iv)
    $k = Get-Keys $pass $salt
    $aes = [Security.Cryptography.Aes]::Create(); $aes.Key = $k[0..31]; $aes.IV = $iv
    $ct = $aes.CreateEncryptor().TransformFinalBlock($blob, 0, $blob.Length)
    $body = $salt + $iv + $ct
    $mac = (New-Object Security.Cryptography.HMACSHA256 (, [byte[]]$k[32..63])).ComputeHash([byte[]]$body)
    [IO.File]::WriteAllText($Backup, "crisp-update-key-backup 1`n$([Convert]::ToBase64String([byte[]]($body + $mac)))`n", (New-Object Text.ASCIIEncoding))
    "Backup written to $Backup. Keep it and its passphrase apart, both away from this PC."
    return
}

if ($Restore) {
    if (Test-Path $KeyFile) { throw "a key is already at ${KeyFile}: move it away first" }
    $lines = Get-Content $Restore
    if ($lines[0] -ne 'crisp-update-key-backup 1') { throw 'not a Crisp update key backup' }
    $all = [Convert]::FromBase64String($lines[1])
    $salt = $all[0..15]; $iv = $all[16..31]; $mac = $all[($all.Length - 32)..($all.Length - 1)]; $body = $all[0..($all.Length - 33)]
    $k = Get-Keys (Get-Passphrase 'Passphrase of the backup') $salt
    $check = (New-Object Security.Cryptography.HMACSHA256 (, [byte[]]$k[32..63])).ComputeHash([byte[]]$body)
    if ([Convert]::ToBase64String($check) -ne [Convert]::ToBase64String($mac)) { throw 'wrong passphrase, or the backup is damaged' }
    $aes = [Security.Cryptography.Aes]::Create(); $aes.Key = $k[0..31]; $aes.IV = $iv
    $ct = [byte[]]$all[32..($all.Length - 33)]
    $blob = $aes.CreateDecryptor().TransformFinalBlock($ct, 0, $ct.Length)
    Write-PrivateKey $blob
    $hex = -join ($blob[8..71] | ForEach-Object { $_.ToString('x2') })
    "Key restored to $KeyFile (public key $($hex.Substring(0, 16))...)."
    return
}

if (Test-Path $KeyFile) { throw "a key already exists at ${KeyFile}: Crisp copies in use trust it, so it is never replaced by this script" }
$params = New-Object Security.Cryptography.CngKeyCreationParameters
$params.ExportPolicy = [Security.Cryptography.CngExportPolicies]::AllowPlaintextExport
$params.KeyUsage = [Security.Cryptography.CngKeyUsages]::Signing
# [NullString]::Value, not $null: PowerShell would pass "" and store a named key in this
# Windows account. A null name keeps the key in memory only.
$key = [Security.Cryptography.CngKey]::Create([Security.Cryptography.CngAlgorithm]::ECDsaP256, [NullString]::Value, $params)
if (-not $key.IsEphemeral) { $key.Delete(); throw 'Windows stored the key instead of keeping it in memory: stopped' }
$blob = $key.Export([Security.Cryptography.CngKeyBlobFormat]::EccPrivateBlob)
$key.Dispose()
Write-PrivateKey $blob
$hex = Write-Public $blob
"Key created: $KeyFile (encrypted for this Windows account)."
"Public key written to $PublicOut ($($hex.Substring(0, 16))...). Rebuild crisp.exe to build it in."
"Next: make a backup with -Backup <file on a USB stick>."
