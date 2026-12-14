param(
    [Parameter(Mandatory = $true)][int]$RootPid,
    [string]$OutJson
)

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class TokInfo {
    const uint PROCESS_QUERY_LIMITED_INFORMATION = 0x1000;
    const uint TOKEN_QUERY = 0x0008;
    const int TokenIntegrityLevel = 25;
    const int TokenIsAppContainer = 29;

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool CloseHandle(IntPtr h);
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool OpenProcessToken(IntPtr proc, uint access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool GetTokenInformation(IntPtr token, int cls, IntPtr buf, int len, out int ret);
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool IsTokenRestricted(IntPtr token);
    [DllImport("advapi32.dll")]
    static extern IntPtr GetSidSubAuthorityCount(IntPtr sid);
    [DllImport("advapi32.dll")]
    static extern IntPtr GetSidSubAuthority(IntPtr sid, uint n);

    // Returns "" on success, else an error string.
    public static string Query(int pid, out int rid, out bool appContainer, out bool restricted) {
        rid = -1; appContainer = false; restricted = false;
        IntPtr hp = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid);
        if (hp == IntPtr.Zero) return "OpenProcess failed: " + Marshal.GetLastWin32Error();
        IntPtr ht = IntPtr.Zero;
        try {
            if (!OpenProcessToken(hp, TOKEN_QUERY, out ht)) return "OpenProcessToken failed: " + Marshal.GetLastWin32Error();
            // integrity level
            int len;
            GetTokenInformation(ht, TokenIntegrityLevel, IntPtr.Zero, 0, out len);
            if (len > 0) {
                IntPtr buf = Marshal.AllocHGlobal(len);
                try {
                    if (GetTokenInformation(ht, TokenIntegrityLevel, buf, len, out len)) {
                        IntPtr sid = Marshal.ReadIntPtr(buf); // TOKEN_MANDATORY_LABEL.Label.Sid
                        byte cnt = Marshal.ReadByte(GetSidSubAuthorityCount(sid));
                        IntPtr sa = GetSidSubAuthority(sid, (uint)(cnt - 1));
                        rid = Marshal.ReadInt32(sa);
                    }
                } finally { Marshal.FreeHGlobal(buf); }
            }
            // app container
            IntPtr b2 = Marshal.AllocHGlobal(4);
            try {
                int r2;
                if (GetTokenInformation(ht, TokenIsAppContainer, b2, 4, out r2))
                    appContainer = Marshal.ReadInt32(b2) != 0;
            } finally { Marshal.FreeHGlobal(b2); }
            restricted = IsTokenRestricted(ht);
            return "";
        } finally {
            if (ht != IntPtr.Zero) CloseHandle(ht);
            CloseHandle(hp);
        }
    }
}
'@

function Get-IntegrityName([int]$rid) {
    if ($rid -lt 0) { return 'Unknown' }
    if ($rid -lt 0x1000) { return 'Untrusted' }
    if ($rid -lt 0x2000) { return 'Low' }
    if ($rid -lt 0x3000) { return 'Medium' }
    if ($rid -lt 0x4000) { return 'High' }
    return 'System'
}

$all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine)
$byPid = @{}
$children = @{}
foreach ($p in $all) {
    $byPid[[int]$p.ProcessId] = $p
    $pp = [int]$p.ParentProcessId
    if (-not $children.ContainsKey($pp)) { $children[$pp] = New-Object System.Collections.Generic.List[int] }
    $children[$pp].Add([int]$p.ProcessId)
}

$seen = New-Object System.Collections.Generic.HashSet[int]
$queue = New-Object System.Collections.Generic.Queue[int]
[void]$seen.Add($RootPid)
$queue.Enqueue($RootPid)
while ($queue.Count -gt 0) {
    $cur = $queue.Dequeue()
    if ($children.ContainsKey($cur)) {
        foreach ($c in $children[$cur]) { if ($seen.Add($c)) { $queue.Enqueue($c) } }
    }
}

$rows = @()
foreach ($procId in $seen) {
    $info = $byPid[$procId]
    $cmd = ''
    $name = ''
    if ($info) {
        $name = [string]$info.Name
        if ($info.CommandLine) {
            # Local paths (the home folder name is often the user's real name) stay out of
            # saved results: the repo becomes <repo>, the home folder %USERPROFILE%.
            $repoRoot = Split-Path $PSScriptRoot -Parent
            $cmd = ([string]$info.CommandLine).Replace($repoRoot, '<repo>').Replace($env:USERPROFILE, '%USERPROFILE%')
            if ($cmd.Length -gt 300) { $cmd = $cmd.Substring(0, 300) }
        }
    }
    $rid = -1; $ac = $false; $rs = $false; $err = $null
    try {
        $e = [TokInfo]::Query($procId, [ref]$rid, [ref]$ac, [ref]$rs)
        if ($e) { $err = $e }
    } catch {
        $err = $_.Exception.Message
    }
    $row = [ordered]@{
        pid         = $procId
        name        = $name
        integrity   = (Get-IntegrityName $rid)
        rid         = $rid
        appContainer = $ac
        restricted  = $rs
        commandLine = $cmd
    }
    if ($err) { $row['error'] = $err }
    $rows += [pscustomobject]$row
}

$sandboxed = @($rows | Where-Object { -not $_.error -and ($_.rid -lt 0x2000 -or $_.appContainer) }).Count
$result = [pscustomobject]@{
    rootPid = $RootPid
    processes = @($rows)
    summary = [pscustomobject]@{
        totalProcesses = $rows.Count
        belowMediumOrAppContainer = $sandboxed
        errors = @($rows | Where-Object { $_.error }).Count
    }
}
$json = $result | ConvertTo-Json -Depth 5
if ($OutJson) { Set-Content -Path $OutJson -Value $json -Encoding UTF8 }
$json
