# Checks that video sound plays while the page process stays in its AppContainer: the page
# process decodes, the browser process (crisp.exe) plays through the default audio device.
# A local page plays media/colors.mp4 (a 440 Hz tone) at volume 0.001 (about -78 dB, inaudible)
# and Windows' per-application audio meter and volume are read while it plays. Passes when
# crisp.exe plays the tone at the volume the page set, no page
# process has one, and the clip plays to its end. -Clip colors.webm plays the same tone in Opus
# (WebM, VP9 video) instead of AAC; -Clip many plays the tone while ten muted videos open and close next to it: the tone
# must stay as quiet as it is and go on, because each video has its own volume; -Clip mse plays the AAC tone through Media Source
# (media/colors-v.mp4 and colors-a.mp4 appended by the page, as YouTube does).
# Throwaway profile. About 20 s. Start it through quiet.ps1, which mutes it for the case that it fails.
param([int]$PlaySeconds = 6, [ValidateSet('colors.mp4', 'colors.webm', 'mse', 'many')][string]$Clip = 'colors.mp4', [string]$Exe)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$exe = if ($Exe) { $Exe } else { Join-Path $repo 'target\release\crisp.exe' }
$profile = Join-Path $root "profiles\audio-$PID-$(Get-Date -Format yyyyMMddHHmmss)"
$site = Join-Path $profile 'site'
New-Item -ItemType Directory -Force "$profile\AppData\Local", "$profile\AppData\Roaming", "$profile\Temp", $site | Out-Null
if ($Clip -eq 'mse') {
  Copy-Item (Join-Path $root 'media\colors-v.mp4'), (Join-Path $root 'media\colors-a.mp4') $site
  $video = '<video id="c" width="320"></video>'
  # Media Source, as YouTube plays: the page appends fragmented MP4 (H.264 and AAC) itself.
  $start = @'
const source = new MediaSource();
c.src = URL.createObjectURL(source);
source.addEventListener('sourceopen', async () => {
  const feed = async (type, url) => {
    const buffer = source.addSourceBuffer(type);
    buffer.appendBuffer(await (await fetch(url)).arrayBuffer());
    await new Promise(resolve => buffer.addEventListener('updateend', resolve, { once: true }));
  };
  await Promise.all([feed('video/mp4; codecs="avc1.4D400D"', 'colors-v.mp4'), feed('audio/mp4; codecs="mp4a.40.2"', 'colors-a.mp4')]);
  source.endOfStream();
  c.play().catch(e => document.title = 'play refused ' + e.name);
}, { once: true });
'@
} elseif ($Clip -eq 'many') {
  Copy-Item (Join-Path $root 'media\colors.mp4') $site
  $video = '<video id="c" src="colors.mp4" width="320"></video>'
  $start = @'
c.play().catch(e => document.title = 'play refused ' + e.name);
c.addEventListener('playing', async () => {
  for (let i = 0; i < 10; i++) {
    const v = document.createElement('video'); v.src = 'colors.mp4?' + i; v.muted = true; v.width = 160; document.body.append(v);
    await v.play().catch(e => document.title = 'play refused ' + e.name);
    await new Promise(resolve => setTimeout(resolve, 200)); v.remove(); v.removeAttribute('src'); v.load();
  }
}, { once: true });
'@
} else {
  Copy-Item (Join-Path $root "media\$Clip") $site
  $video = "<video id=`"c`" src=`"$Clip`" width=`"320`"></video>"
  $start = "c.play().catch(e => document.title = 'play refused ' + e.name);"
}
Set-Content -Encoding ascii "$site\index.html" @"
<!doctype html>
<html><head><title>Audio test</title></head><body>
$video
<script>
c.volume = 0.001;
$start
c.addEventListener('ended', () => document.title = 'ended ' + c.currentTime.toFixed(1));
c.addEventListener('error', () => document.title = 'error' + c.error.code);
</script></body></html>
"@

Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorCom { }
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
  int EnumAudioEndpoints(int dataFlow, int mask, out IntPtr devices);
  int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice device);
}
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
  int Activate(ref Guid iid, int context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object result);
}
[ComImport, Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioSessionManager2 {
  int GetAudioSessionControl(IntPtr a, int b, out IntPtr c);
  int GetSimpleAudioVolume(IntPtr a, int b, out IntPtr c);
  int GetSessionEnumerator(out IAudioSessionEnumerator sessions);
}
[ComImport, Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioSessionEnumerator {
  int GetCount(out int count);
  int GetSession(int index, out IAudioSessionControl2 session);
}
[ComImport, Guid("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioSessionControl2 {
  int GetState(out int state);
  int GetDisplayName(out IntPtr name);
  int SetDisplayName(IntPtr a, IntPtr b);
  int GetIconPath(out IntPtr path);
  int SetIconPath(IntPtr a, IntPtr b);
  int GetGroupingParam(out Guid g);
  int SetGroupingParam(ref Guid g, IntPtr b);
  int RegisterAudioSessionNotification(IntPtr a);
  int UnregisterAudioSessionNotification(IntPtr a);
  int GetSessionIdentifier(out IntPtr id);
  int GetSessionInstanceIdentifier(out IntPtr id);
  int GetProcessId(out uint pid);
}
[ComImport, Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioMeterInformation {
  int GetPeakValue(out float peak);
}
[ComImport, Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ISimpleAudioVolume {
  int SetMasterVolume(float level, IntPtr context);
  int GetMasterVolume(out float level);
}
public static class AudioMeter {
  // The session volume each process set (0..1), from the last Peaks() call.
  public static System.Collections.Generic.Dictionary<uint, float> Volumes = new System.Collections.Generic.Dictionary<uint, float>();
  // Peak (0..1) of every audio session of the default render device, by process id. Windows'
  // session meter reads the stream before the session volume is applied.
  public static System.Collections.Generic.Dictionary<uint, float> Peaks() {
    var result = new System.Collections.Generic.Dictionary<uint, float>();
    var enumerator = (IMMDeviceEnumerator)new MMDeviceEnumeratorCom();
    IMMDevice device;
    if (enumerator.GetDefaultAudioEndpoint(0, 1, out device) != 0) return result;
    Guid iid = typeof(IAudioSessionManager2).GUID; object o;
    if (device.Activate(ref iid, 23, IntPtr.Zero, out o) != 0) return result;
    IAudioSessionEnumerator sessions;
    ((IAudioSessionManager2)o).GetSessionEnumerator(out sessions);
    int count; sessions.GetCount(out count);
    for (int i = 0; i < count; i++) {
      IAudioSessionControl2 session; sessions.GetSession(i, out session);
      uint pid; session.GetProcessId(out pid);
      float peak = 0; ((IAudioMeterInformation)session).GetPeakValue(out peak);
      float old; result[pid] = result.TryGetValue(pid, out old) ? Math.Max(old, peak) : peak;
      float level = -1; ((ISimpleAudioVolume)session).GetMasterVolume(out level); Volumes[pid] = level;
    }
    return result;
  }
}
'@

$spsi = New-Object System.Diagnostics.ProcessStartInfo 'node', "`"$(Join-Path $root 'serve.js')`" `"$site`""
$spsi.UseShellExecute = $false; $spsi.RedirectStandardInput = $true; $spsi.RedirectStandardOutput = $true
$server = [Diagnostics.Process]::Start($spsi)
$page = "http://127.0.0.1:$($server.StandardOutput.ReadLine())/index.html"

$psi = New-Object System.Diagnostics.ProcessStartInfo $exe, "`"$page`" --profile `"$profile\Crisp`" --no-block"
$psi.UseShellExecute = $false
$psi.EnvironmentVariables['USERPROFILE'] = $profile
$psi.EnvironmentVariables['LOCALAPPDATA'] = "$profile\AppData\Local"
$psi.EnvironmentVariables['APPDATA'] = "$profile\AppData\Roaming"
$psi.EnvironmentVariables['TEMP'] = "$profile\Temp"; $psi.EnvironmentVariables['TMP'] = "$profile\Temp"
$p = [Diagnostics.Process]::Start($psi)
$loudest = 0.0; $levels = @(); $round = 0; $pages = @(); $pagePeak = 0.0; $browserSession = $false; $pageSession = $false
try {
  $title = ''
  $t0 = Get-Date
  while (((Get-Date) - $t0).TotalSeconds -lt ($PlaySeconds + 15)) {
    Start-Sleep -Milliseconds 10; if ($round++ % 20 -eq 0) { $p.Refresh(); $title = $p.MainWindowTitle
    $pages = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='WebKitWebProcess.exe'" | ForEach-Object { [uint32]$_.ProcessId }) }
    $peaks = [AudioMeter]::Peaks()
    foreach ($id in $peaks.Keys) {
      if ($id -eq $p.Id) { $browserSession = $true; $levels += $peaks[$id] * [AudioMeter]::Volumes[$id] }
      if ($pages -contains $id) { $pageSession = $true; $pagePeak = [Math]::Max($pagePeak, $peaks[$id]) }
    }
    if ($title -clike 'ended *' -or $title -clike 'error*' -or $title -clike 'play refused*') { break }
  }
} finally {
  taskkill /PID $p.Id /T /F | Out-Null
  $server.StandardInput.Close(); if (-not $server.WaitForExit(3000)) { $server.Kill() }
}
"title: $title"
# What would come out of the speakers: the meter times the program's volume. The tone's own peak is 0.13 to 0.16.
$loudest = ($levels | Measure-Object -Maximum).Maximum
$from = 0; while ($from -lt $levels.Count -and $levels[$from] -le 0) { $from++ }
$to = $levels.Count - 1; while ($to -gt $from -and $levels[$to] -le 0) { $to-- }
$played = @(if ($from -lt $to) { $levels[$from..$to] }); $silent = @($played | Where-Object { $_ -le 0 }).Count
$loud = @($played | Where-Object { $_ -gt 0.0002 }).Count
"browser process (crisp.exe): audio session $browserSession, loudest $([Math]::Round($loudest, 6)) (0.00013 to 0.00016 expected), $($played.Count) readings, $silent silent, $loud too loud"
"page process: audio session $pageSession, peak $([Math]::Round($pagePeak, 6))"
$ok = $browserSession -and $loudest -gt 0.0001 -and -not $loud -and $played.Count -gt 20 -and $silent -le $played.Count / 10 -and -not $pageSession -and $title -clike 'ended *'
if ($ok) { 'PASS: sound played through the browser process' } else { 'FAIL' }
