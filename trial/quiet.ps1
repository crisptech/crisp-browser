# Runs a trial script without disturbing whoever is using the PC: on a separate desktop that is
# never shown (its windows cannot appear on the screen or take the keyboard), at below-normal
# priority, and with a hard limit on the CPU share of the script and everything it starts.
# If one of its windows does show up on the visible desktop, the whole run is ended.
# Everything the run starts is muted through Windows' volume mixer (hush.cs), and the run is ended if that cannot
# be done. The summary says how often something could be heard: it must be 0.
# Ending this script ends everything it started.
#   powershell -File trial\quiet.ps1 -Script trial\tabs-shell.ps1 [-Arguments '-Name x'] [-Cpu 15]
# -Cpus 4-11 keeps everything on those logical processors. Without it Windows puts hidden work on the slow
# efficiency cores of a hybrid processor, which made a WebKit build three times slower.
# -NormalPriority leaves the priority as a user's browser has it, for measuring frame rates. The CPU limit stays.
# The clipboard is shared between desktops: do not run clipboard-shell.ps1 while the PC is in use.
param([Parameter(Mandatory)][string]$Script, [string]$Arguments = '', [int]$Cpu = 15, [int]$TimeoutSeconds = 1800, [string]$Cpus = '', [switch]$NormalPriority)

$ErrorActionPreference = 'Stop'
$Script = (Resolve-Path $Script).Path
[uint64]$mask = 0
if ($Cpus) { $a, $b = [int[]]($Cpus -split '-'); if ($null -eq $b) { $b = $a }; foreach ($i in $a..$b) { $mask = $mask -bor ([uint64]1 -shl $i) } }

Add-Type ((Get-Content (Join-Path $PSScriptRoot 'hush.cs') -Raw) + (@'
public static class Quiet {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct STARTUPINFO { public int cb; public string r, desktop, title; public int x, y, w, h, cx, cy, fill, flags; public short show, r2; public IntPtr r3, hin, hout, herr; }
  [StructLayout(LayoutKind.Sequential)] struct PROCESS_INFORMATION { public IntPtr process, thread; public int pid, tid; }
  [StructLayout(LayoutKind.Sequential)] struct SECURITY_ATTRIBUTES { public int len; public IntPtr sd; public int inherit; }
  [StructLayout(LayoutKind.Sequential)] struct LIMITS { public long perProcess, perJob; public uint flags; public UIntPtr minWs, maxWs; public uint active; public UIntPtr affinity; public uint priority, scheduling; public ulong i1, i2, i3, i4, i5, i6; public UIntPtr pm, jm, ppm, pjm; }
  [StructLayout(LayoutKind.Sequential)] struct RATE { public uint flags, rate; }
  [StructLayout(LayoutKind.Sequential)] struct ACCOUNTING { public long user, kernel, periodUser, periodKernel; public uint faults, total, active, terminated; }
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateDesktopW(string name, IntPtr dev, IntPtr mode, int flags, uint access, IntPtr sa);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr d);
  [DllImport("kernel32.dll")] static extern uint SetErrorMode(uint mode);
  [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint tid);
  [DllImport("user32.dll", SetLastError = true)] static extern bool GetUserObjectSecurity(IntPtr o, ref uint info, byte[] sd, uint len, out uint need);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetUserObjectSecurity(IntPtr o, ref uint info, byte[] sd);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetThreadDesktop(IntPtr d);
  [DllImport("user32.dll")] static extern bool ShowWindowAsync(IntPtr h, int how);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr CreateJobObjectW(IntPtr sa, IntPtr name);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetInformationJobObject(IntPtr j, int c, ref LIMITS i, int len);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetInformationJobObject(IntPtr j, int c, ref RATE i, int len);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool QueryInformationJobObject(IntPtr j, int c, out ACCOUNTING i, int len, IntPtr r);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool AssignProcessToJobObject(IntPtr j, IntPtr p);
  [DllImport("kernel32.dll")] static extern bool IsProcessInJob(IntPtr p, IntPtr j, out bool r);
  [DllImport("kernel32.dll")] static extern bool TerminateJobObject(IntPtr j, uint code);
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint a, bool i, uint pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern uint ResumeThread(IntPtr t);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out uint code);
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern IntPtr CreateFileW(string f, uint a, uint s, ref SECURITY_ATTRIBUTES sa, uint d, uint fl, IntPtr t);
  [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool CreateProcessW(string app, StringBuilder cmd, IntPtr a, IntPtr b, bool inherit, uint flags, IntPtr env, string dir, ref STARTUPINFO si, out PROCESS_INFORMATION pi);
  static IntPtr job;
  static void Check(bool ok, string what) { if (!ok) throw new Win32Exception(Marshal.GetLastWin32Error(), what + " (error " + Marshal.GetLastWin32Error() + ")"); }
  static bool Ours(IntPtr window) {
    uint pid; GetWindowThreadProcessId(window, out pid); if (pid == 0) return false;
    IntPtr p = OpenProcess(0x1000, false, pid); if (p == IntPtr.Zero) return false;
    bool r; IsProcessInJob(p, job, out r); CloseHandle(p); return r;
  }
  static bool OursById(uint pid) {
    IntPtr p = OpenProcess(0x1000, false, pid); if (p == IntPtr.Zero) return false;
    bool r; IsProcessInJob(p, job, out r); CloseHandle(p); return r;
  }
  // A visible window of the run on the desktop this script runs on.
  // Returns what they are (class, program, size), or null.
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, int[] r);
  static string Leaked() {
    string found = null;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (found == null && IsWindowVisible(h) && Ours(h)) {
        var c = new StringBuilder(64); GetClassNameW(h, c, 64); uint pid; GetWindowThreadProcessId(h, out pid); var r = new int[4]; GetWindowRect(h, r);
        if (r[2] <= r[0] || r[3] <= r[1]) return true; // Nothing to see: console programs have such a window.
        string name = "?"; try { name = System.Diagnostics.Process.GetProcessById((int)pid).ProcessName; } catch (Exception) { }
        found = c + " of " + name + ", " + (r[2] - r[0]) + "x" + (r[3] - r[1]);
      }
      return true; }, IntPtr.Zero);
    return found;
  }

  // On any desktop but the normal one, Windows puts input indicator windows (classes "UAC...") on
  // top of the active program. Scripts that look for a process's main window would find those.
  static volatile bool running;
  static void HideIndicators(object desktop) {
    if (!SetThreadDesktop((IntPtr)desktop)) return;
    while (running) {
      EnumWindows(delegate(IntPtr h, IntPtr l) {
        if (IsWindowVisible(h)) { var c = new StringBuilder(64); GetClassNameW(h, c, 64); if (c.ToString().StartsWith("UAC")) ShowWindowAsync(h, 0); }
        return true; }, IntPtr.Zero);
      System.Threading.Thread.Sleep(5);
    }
  }

  public static string Run(string command, string outFile, int cpu, int timeoutSeconds, ulong cpus, bool normal) {
    string name = "CrispTest-" + System.Diagnostics.Process.GetCurrentProcess().Id;
    IntPtr desktop = CreateDesktopW(name, IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    Check(desktop != IntPtr.Zero, "CreateDesktop");
    Hush hush = null; IntPtr output = IntPtr.Zero; var pi = new PROCESS_INFORMATION();
    try {
      // Same access rules and integrity label as the normal desktop, so sandboxed processes work on it.
      uint info = 4 | 0x10, need; IntPtr here = GetThreadDesktop(GetCurrentThreadId());
      GetUserObjectSecurity(here, ref info, null, 0, out need);
      var sd = new byte[need];
      Check(GetUserObjectSecurity(here, ref info, sd, need, out need), "read desktop access");
      Check(SetUserObjectSecurity(desktop, ref info, sd), "set desktop access");

      job = CreateJobObjectW(IntPtr.Zero, IntPtr.Zero); Check(job != IntPtr.Zero, "CreateJobObject");
      var limits = new LIMITS(); limits.flags = 0x2000 | 0x20 | 0x400; limits.priority = normal ? 0x20u : 0x4000u;  // end with this script, below normal, crash without a word
      if (cpus != 0) { limits.flags |= 0x10; limits.affinity = (UIntPtr)cpus; }
      Check(SetInformationJobObject(job, 9, ref limits, Marshal.SizeOf(limits)), "job limits");
      var rate = new RATE(); rate.flags = 1 | 4; rate.rate = (uint)cpu * 100;
      Check(SetInformationJobObject(job, 15, ref rate, Marshal.SizeOf(rate)), "CPU limit");

      var sa = new SECURITY_ATTRIBUTES(); sa.len = Marshal.SizeOf(sa); sa.inherit = 1;
      output = CreateFileW(outFile, 0x40000000, 7, ref sa, 2, 0x80, IntPtr.Zero); Check(output != new IntPtr(-1), "output file");
      SetErrorMode(0x8003);  // no box about a crashed program: Windows shows it on the visible desktop (window.ps1 sets it again)
      var si = new STARTUPINFO(); si.cb = Marshal.SizeOf(si); si.desktop = "WinSta0\\" + name; si.flags = 0x100; si.hout = output; si.herr = output;
      Check(CreateProcessW(null, new StringBuilder(command), IntPtr.Zero, IntPtr.Zero, true, 0x08000000 | 4, IntPtr.Zero, null, ref si, out pi), "start");
      if (!AssignProcessToJobObject(job, pi.process)) { int e = Marshal.GetLastWin32Error(); TerminateJobObject(job, 1); throw new Win32Exception(e, "job"); }
      running = true;
      var hider = new System.Threading.Thread(HideIndicators); hider.IsBackground = true; hider.Start(desktop);
      hush = new Hush(OursById); hush.Start();
      ResumeThread(pi.thread);

      var clock = System.Diagnostics.Stopwatch.StartNew(); double peak = 0; long lastCpu = 0; double lastAt = 0; int focus = 0; string end = "finished";
      while (WaitForSingleObject(pi.process, 50) != 0) {
        if (Ours(GetForegroundWindow())) focus++;
        string leak = Leaked(); if (leak != null) { end = "ENDED: a test window appeared on the visible desktop (" + leak + ")"; break; }
        if (hush.Problem != null) { end = "ENDED: the run could not be muted (" + hush.Problem + ")"; break; }
        if (clock.Elapsed.TotalSeconds > timeoutSeconds) { end = "ENDED: took longer than " + timeoutSeconds + " s"; break; }
        double now = clock.Elapsed.TotalSeconds;
        if (now - lastAt >= 2) {
          ACCOUNTING a; QueryInformationJobObject(job, 1, out a, Marshal.SizeOf(typeof(ACCOUNTING)), IntPtr.Zero);
          long used = a.user + a.kernel; peak = Math.Max(peak, (used - lastCpu) / 1e7 / (now - lastAt) / Environment.ProcessorCount * 100); lastCpu = used; lastAt = now;
        }
      }
      uint code; GetExitCodeProcess(pi.process, out code);
      ACCOUNTING t; QueryInformationJobObject(job, 1, out t, Marshal.SizeOf(typeof(ACCOUNTING)), IntPtr.Zero);
      double secs = clock.Elapsed.TotalSeconds;
      return String.Format(System.Globalization.CultureInfo.InvariantCulture, "quiet: {0}, exit code {1}, {2:0} s; took the keyboard {3} times; heard {7} times (muted {8}, played up to {9:0.000}); CPU {4:0.0}% average, {5:0.0}% peak of the whole PC (limit {6}%)",
        end, code == 259 ? "none" : code.ToString(), secs, focus, (t.user + t.kernel) / 1e7 / secs / Environment.ProcessorCount * 100, peak, cpu, hush.Heard, hush.Muted, hush.Loudest);
    } finally {
      running = false; System.Threading.Thread.Sleep(50);
      if (job != IntPtr.Zero) TerminateJobObject(job, 1);
      if (hush != null) hush.Stop();
      if (job != IntPtr.Zero) CloseHandle(job);
      if (pi.process != IntPtr.Zero) { CloseHandle(pi.process); CloseHandle(pi.thread); }
      if (output != IntPtr.Zero) CloseHandle(output);
      CloseDesktop(desktop);
    }
  }
}
'@))

$outFile = [IO.Path]::GetTempFileName()
try {
  $summary = [Quiet]::Run("powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$Script`" $Arguments", $outFile, $Cpu, $TimeoutSeconds, $mask, [bool]$NormalPriority)
  Get-Content $outFile
  $summary
} finally { Remove-Item $outFile -Force -ErrorAction SilentlyContinue }
if ($summary -notmatch 'finished, exit code 0') { exit 1 }
