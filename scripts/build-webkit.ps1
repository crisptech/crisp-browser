# Builds the WebKit Windows port from third_party\WebKit with Cairo instead of Skia.
# Caches and downloads stay inside third_party\, vcpkg telemetry is off, and the build
# uses 8 jobs at below-normal priority: 12 left a PC with 32 GB almost without free memory.
# The patches in patches\webkit fit the WebKit commit named in patches\webkit\BASE.
# Usage: powershell -File scripts\build-webkit.ps1 [-Jobs 8] [-Clean] [-AsIs]
# -AsIs builds the source as it is on disk, without applying or checking the patches (while moving to a
# newer WebKit with scripts\webkit-update.py, or while writing a patch).
# -Record builds a second engine in WebKitBuild\P that counts what runs (slow, for training only, see
# trial\train-webkit.ps1). -ProfileFile picks the recording to build with, '' builds without one.
param([int]$Jobs = 8, [switch]$Clean, [switch]$AsIs, [switch]$Record, [string]$ProfileFile = 'default')

$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$src = Join-Path $repo 'third_party\WebKit'
$cache = Join-Path $repo 'third_party\vcpkg-cache'
$log = Join-Path $repo $(if ($Record) { 'third_party\webkit-record.log' } else { 'third_party\webkit-build.log' })
$out = Join-Path $src $(if ($Record) { 'WebKitBuild\P\Release' } else { 'WebKitBuild\Release' })
if ($Record) { $env:WEBKIT_OUTPUTDIR = Join-Path $src 'WebKitBuild\P' }
if ($ProfileFile -eq 'default') {
    $ProfileFile = Get-ChildItem (Join-Path $repo 'third_party\pgo\*.profdata') -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1 -ExpandProperty FullName
}
if (-not (Test-Path "$src\Tools\Scripts\build-webkit")) { throw "WebKit source not found in $src" }

# Our fixes to WebKit live in patches\webkit and are applied in order, once. Later patches may
# change lines of earlier ones, so the whole series is checked at once: git's index is loaded with
# all of them and compared with the checkout (then reset; files on disk are not touched).
$patches = @(Get-ChildItem (Join-Path $repo 'patches\webkit\*.patch') | Sort-Object Name)
if (-not $AsIs) {
$head = git -C $src rev-parse HEAD
$base = ((Get-Content (Join-Path $repo 'patches\webkit\BASE') -TotalCount 1) -split ' ')[0]
if ($head -ne $base) { throw "the source is WebKit $head, the patches are for $base" }
$patched = @($patches | ForEach-Object { Select-String -Path $_.FullName -Pattern '^\+\+\+ b/(.+)$' | ForEach-Object { $_.Matches[0].Groups[1].Value } } | Sort-Object -Unique)
git -C $src reset -q
foreach ($patch in $patches) {
    git -C $src apply --cached $patch.FullName
    if ($LASTEXITCODE -ne 0) { git -C $src reset -q; throw "patch does not apply to this WebKit commit: $($patch.Name)" }
}
git -C $src diff --quiet -- $patched
$allApplied = $LASTEXITCODE -eq 0
git -C $src reset -q
if ($allApplied) {
    "patches already applied: $($patches.Count)"
} else {
    git -C $src diff --quiet HEAD -- $patched
    if ($LASTEXITCODE -ne 0) { throw "WebKit has changes in patched files that are not exactly patches\webkit: undo them or turn them into a patch" }
    foreach ($patch in $patches) {
        git -C $src apply $patch.FullName
        if ($LASTEXITCODE -ne 0) { throw "patch failed: $($patch.Name)" }
        "patch applied: $($patch.Name)"
    }
}
}

function Find-First([string[]]$paths) { foreach ($p in $paths) { if (Test-Path $p) { return $p } }; throw "not found: $($paths -join ', ')" }
$vsRoot = (& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
$vcvars = Find-First @("$vsRoot\VC\Auxiliary\Build\vcvars64.bat")
$vcpkgRoot = Find-First @("$vsRoot\VC\vcpkg")
$llvm = Find-First @("$env:ProgramFiles\LLVM\bin")
$ninja = Split-Path (Find-First @((Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\Ninja-build.Ninja*\ninja.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName), "$env:LOCALAPPDATA\Microsoft\WinGet\Links\ninja.exe"))
$gperf = Find-First @("${env:ProgramFiles(x86)}\GnuWin32\bin")
$python = Split-Path (Find-First @((Get-ChildItem "$env:APPDATA\uv\python\cpython-3.11*\python.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName), "$env:LOCALAPPDATA\Programs\Python\Python311\python.exe"))

# Fresh PATH from the registry (new installs), minus Strawberry's gcc so CMake cannot pick it.
$path = (([Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')) -split ';' |
    Where-Object { $_ -and $_ -notmatch '\\Strawberry\\c\\bin' }) -join ';'
$env:Path = "$python;$python\Scripts;$llvm;$ninja;$gperf;${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer;$path"

New-Item -ItemType Directory -Force "$cache\downloads", "$cache\archives", "$cache\registries", "$cache\buildtrees" | Out-Null
$env:VCPKG_ROOT = $vcpkgRoot
$env:VCPKG_DISABLE_METRICS = '1'
$env:VCPKG_DOWNLOADS = "$cache\downloads"
$env:VCPKG_DEFAULT_BINARY_CACHE = "$cache\archives"
$env:X_VCPKG_REGISTRIES_CACHE = "$cache\registries"
$env:VCPKG_MAX_CONCURRENCY = "$Jobs"
$env:NUMBER_OF_PROCESSORS = "$Jobs"
$env:CC = 'clang-cl'
$env:CXX = 'clang-cl'

# WebKit's script prepares the project; ninja is started here, because that script runs it without any
# options on Windows. -k 0 keeps compiling past failures, so one run reports every broken file.
# Content extensions (WebKit's content rule lists, used by crisp-block), Media Source
# Extensions (YouTube) and MHTML (saved pages) are set explicitly because an older build cache may still hold OFF;
# patches 0006, 0022 and 0040 make ON the Windows default. LTO_MODE=thin lets the compiler optimise across
# files (Speedometer +5%). WebKit's own test programs are not built.
$tuning = if ($Record) { '-DENABLE_LLVM_PROFILE_GENERATION=ON -DUSE_PGO_PROFILE=OFF' }
    elseif ($ProfileFile) { "-DLTO_MODE=thin -DENABLE_LLVM_PROFILE_GENERATION=OFF -DUSE_PGO_PROFILE=ON -DPGO_PROFILE_PATH=$($ProfileFile -replace '\\', '/')" }
    else { '-DLTO_MODE=thin -DENABLE_LLVM_PROFILE_GENERATION=OFF -DUSE_PGO_PROFILE=OFF' }
$buildArgs = "--release --no-skia --skip-library-update --generate-project-only --cmakeargs=`"-DCMAKE_NINJA_FORCE_RESPONSE_FILE=ON -DENABLE_CONTENT_EXTENSIONS=ON -DENABLE_MEDIA_SOURCE=ON -DENABLE_WEB_AUDIO=ON -DENABLE_PDFJS=ON -DENABLE_MHTML=ON $tuning -DENABLE_API_TESTS=OFF -DENABLE_LAYOUT_TESTS=OFF -DVCPKG_INSTALL_OPTIONS=--x-buildtrees-root=$cache\buildtrees`""
$cmd = "call `"$vcvars`" >nul && cd /d `"$src`" && perl Tools\Scripts\build-webkit $buildArgs > `"$log`" 2>&1"
if ($Clean) { $cmd += " && ninja -C `"$out`" -t clean >> `"$log`" 2>&1" }
$cmd += " && ninja -C `"$out`" -k 0 -j $Jobs >> `"$log`" 2>&1"

"Building WebKit (Cairo, $Jobs jobs). Log: $log"
$t0 = Get-Date
$p = Start-Process cmd.exe -ArgumentList '/c', $cmd -PassThru -NoNewWindow
$null = $p.Handle  # keeps the handle open so ExitCode is readable after exit
$p.PriorityClass = 'BelowNormal'
$p.WaitForExit()
$mins = ((Get-Date) - $t0).TotalMinutes
"exit code $($p.ExitCode) after {0:N1} minutes" -f $mins
Get-Content $log -Tail 15
# The linker keeps what it made for a week, 5 GB for each full build: keep only what the last builds used.
if ($p.ExitCode -eq 0 -and -not $Record) { try { & python (Join-Path $PSScriptRoot 'trim-link-cache.py') } catch { "linker cache not trimmed: $_" } }
exit $p.ExitCode
