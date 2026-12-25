# Can the process of one page get at the process of another? Two tabs with different sites, then:
#   open     crisp-guard starts a copy of itself with the first page's rights and tries to open the second page's process
#   hello    the second page's process says it is the first one when it connects
#   handles  the second page's process says that the handles it sends are one of the first one's
# -To browser lies to the browser process, -To others to the network and the drawing process.
# Before the lie an honest tab opens, to show what is normal. hello and handles need an engine built with engine-hooks.py on
# (-Exe). Run through quiet.ps1, about 20 s per run; several can run side by side. Writes results\apart-shell-<part>.json.
param([string]$Exe = '', [ValidateSet('open', 'hello', 'handles')][string]$Part = 'open', [ValidateSet('browser', 'others')][string]$To = 'browser')
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
. "$PSScriptRoot\shell-lib.ps1"
if (-not $Exe) { $Exe = "$repo\target\release\crisp.exe" }
$label = if ($Part -eq 'open') { $Part } else { "$Part-$To" }
$profile = "$repo\trial\profiles\apart-$label-$(Get-Date -Format HHmmss)-$PID"
New-Item -ItemType Directory -Force $profile | Out-Null
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Hd {
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, uint pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern bool GetProcessHandleCount(IntPtr p, out uint n);
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32.dll")] static extern bool DuplicateHandle(IntPtr from, IntPtr h, IntPtr to, out IntPtr copy, uint access, bool inherit, uint options);
  [DllImport("kernelbase.dll")] static extern bool CompareObjectHandles(IntPtr a, IntPtr b);
  static IntPtr process, kept;
  public static bool Open(uint pid) { process = OpenProcess(0x0440, false, pid); return process != IntPtr.Zero; }
  public static uint Count() { uint n; return GetProcessHandleCount(process, out n) ? n : 0; }
  static IntPtr Copy(uint h) { IntPtr c; return DuplicateHandle(process, (IntPtr)h, GetCurrentProcess(), out c, 0, false, 2) ? c : IntPtr.Zero; }
  // Keeps a copy of one of the process's handles, to see later whether the process still has it.
  public static uint Keep(int skip) { for (uint h = 4; h < 4000; h += 4) { IntPtr c = Copy(h); if (c == IntPtr.Zero) continue; if (skip-- == 0) { kept = c; return h; } CloseHandle(c); } return 0; }
  [DllImport("ntdll.dll")] static extern int NtQueryObject(IntPtr h, int what, byte[] buffer, int size, out int need);
  // How many handles the process has of the kinds that processes pass to each other: pipes and files, shared memory, processes.
  // The number of all handles says nothing: a page starts threads of its own after a while.
  public static int Passed() { int n = 0; string k = ""; for (uint h = 4; h < 6000; h += 4) { IntPtr c = Copy(h); if (c == IntPtr.Zero) continue; string s = Kind(c); CloseHandle(c); if (s == "File" || s == "Section" || s == "Process") { n++; k += s[0]; } else k += "."; } Kinds = k; return n; }
  public static string Kinds;
  static string Kind(IntPtr h) { byte[] b = new byte[1024]; int need; if (NtQueryObject(h, 2, b, b.Length, out need) != 0) return ""; int len = BitConverter.ToUInt16(b, 0); return System.Text.Encoding.Unicode.GetString(b, 104, len); }
  public static bool Has(uint h) { IntPtr c = Copy(h); if (c == IntPtr.Zero) return false; bool same = CompareObjectHandles(c, kept); CloseHandle(c); return same; }
}
'@
function Pages { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($script:p.Id) AND Name='WebKitWebProcess.exe'" | ForEach-Object { [uint32]$_.ProcessId }) }
# Opens a site in a new tab and returns the page processes that came with it.
function Tab($site, [switch]$quiet) {
  $had = Pages; $n = TabCount; Command 105; Wait { (TabCount) -gt $n } 5 | Out-Null; Start-Sleep -Milliseconds 700
  Go "http://$site.localhost:$port/steps"
  if ($quiet) { $seen = @(); $end = (Get-Date).AddSeconds(5); while ((Get-Date) -lt $end) { $seen += @(Pages | Where-Object { $had -notcontains $_ -and $seen -notcontains $_ }); Start-Sleep -Milliseconds 60 }; return $seen }  # it may be ended at once
  else { Wait { (Title) -like 'step 0*' } 8 | Out-Null; Start-Sleep -Milliseconds 1500 }
  @(Pages | Where-Object { $had -notcontains $_ })
}
$server = Start-Node 'frames-server.js' ''
$port = $server.StandardOutput.ReadLine()
try {
  if ($Part -ne 'open') {
    $lie = Join-Path $profile 'lie.txt'; [IO.File]::WriteAllText($lie, '0 0 0 0')
    icacls $lie /grant '*S-1-15-2-1:(R)' | Out-Null
    $env:CRISP_TEST_LIE = $lie
  }
  Start-Crisp $Exe "http://a.localhost:$port/steps" $profile
  Wait { (Title) -like 'step 0*' } 10 | Out-Null; Start-Sleep -Milliseconds 1500
  $first = @(Pages)[0]
  if ($Part -eq 'open') {
    $second = @(Tab 'b')[0]
    Check 'each site has a process of its own' ($second -and $second -ne $first) "$((Pages).Count) page processes"
    $json = "$profile\probe.json"
    foreach ($way in @($first, $second), @($second, $first)) {
      & "$repo\target\release\crisp-guard.exe" probe --pid $way[0] --browser $way[1] --json $json | Out-Null
      $r = @{}; (Get-Content $json -Raw | ConvertFrom-Json).results | ForEach-Object { $r[$_.check] = $_ }
      $which = if ($way[0] -eq $first) { 'the first page cannot' } else { 'the second page cannot' }
      foreach ($c in @('writeBrowserMemory', "change the other one's memory"), @('takeBrowserHandles', "take the other one's handles")) {
        $x = $r[$c[0]]; Check "$which $($c[1])" ($x.allowed -eq $false -and $x.allowedForCrispGuard -eq $true) "allowed: $($x.allowed); for an ordinary program: $($x.allowedForCrispGuard)"
      }
    }
  } else {
    [Hd]::Open($first) | Out-Null; $handle = [Hd]::Keep(12)
    $before = [Hd]::Passed(); $honest = @(Tab 'b').Count; Start-Sleep -Seconds 5; $normal = [Hd]::Passed()  # as long as the lie gets
    Check 'an honest page opens and leaves the first one alone' ($honest -ge 1 -and (Title) -like 'step 0*' -and [Hd]::Has($handle)) "'$(Title)'; pipes, files and shared memory: $before, then $normal"
    [IO.File]::WriteAllText($lie, "$(@{ hello = 1; handles = 2 }[$Part]) $([int]($To -eq 'browser')) $first $handle")
    $liar = @(Tab 'c' -quiet); $after = [Hd]::Passed(); $has = [Hd]::Has($handle)
    $shown = (Title) -like 'step 0*'
    # The browser process can end it before a look at the process list finds it. Then its page stays away, which honest ones never do.
    Check 'the lying page started, or was stopped at once' ($liar.Count -ge 1 -or -not $shown) "$($liar.Count) new page processes seen; its page $(if ($shown) { 'opened' } else { 'did not open' })"
    if ($Part -eq 'hello') { Check 'nothing was put into the first page''s process' ($after -le $normal) "pipes, files and shared memory: $normal, then $after" }
    else { Check 'nothing was taken out of the first page''s process' $has "handle $handle is $(if ($has) { 'still there' } else { 'gone' })" }
    [IO.File]::WriteAllText($lie, '0 0 0 0')
    Check 'the browser and the first page live on' (-not $script:p.HasExited -and (Pages) -contains $first) "$((Pages).Count) page processes, $(TabCount) tabs"
    Tab 'd' | Out-Null
    Check 'an honest page still opens afterwards' ((Title) -like 'step 0*') "'$(Title)'"
  }
} finally { Stop-All $server; $env:CRISP_TEST_LIE = $null }
$ok = @($results.Values | Where-Object { $_ }).Count
"$ok of $($results.Count) checks passed"
if ($Exe -eq "$repo\target\release\crisp.exe") { [IO.File]::WriteAllText("$PSScriptRoot\results\apart-shell-$label.json", (([ordered]@{ checks = $results } | ConvertTo-Json) -replace "`r", '') + "`n") }
if ($ok -ne $results.Count) { exit 1 }
