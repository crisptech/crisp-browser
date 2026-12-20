# Shared by the shell scripts: whether a crisp.exe process shows its browser window. On the hidden
# desktop of quiet.ps1, Windows also gives the process an input indicator window, which
# MainWindowHandle can return for a moment.
Add-Type 'using System; using System.Text; using System.Runtime.InteropServices; public static class BrowserWindow { [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n); public static string ClassOf(IntPtr h) { var s = new StringBuilder(64); GetClassNameW(h, s, 64); return s.ToString(); } }'
function Test-BrowserWindow($process) {
    if ([BrowserWindow]::ClassOf($process.MainWindowHandle) -eq 'CrispBrowser') { return $true }
    $process.Refresh()
    $false
}
