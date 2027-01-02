# [AudioMeter]::Peaks(): what Windows' volume mixer shows for every program, without listening to it. Shared by
# audio-shell.ps1 and webaudio-shell.ps1.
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
