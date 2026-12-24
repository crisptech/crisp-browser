// Mutes every program of a test run through Windows' own per-program mute (the one in the volume mixer), whatever
// browser it is and whatever a page does. The programs play on and are not told: Windows' sound meter still shows
// what they play, so tests of sound keep working. No other program is touched. Used by quiet.ps1 and hush-test.ps1.
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
using System.ComponentModel; using System.Text;   // for quiet.ps1, which is compiled with this file

[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class HushEnumeratorCom { }
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IHushEnumerator { [PreserveSig] int EnumAudioEndpoints(int flow, int mask, out IHushDevices devices); }
[ComImport, Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IHushDevices { [PreserveSig] int GetCount(out uint count); [PreserveSig] int Item(uint i, out IHushDevice device); }
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IHushDevice {
  [PreserveSig] int Activate(ref Guid iid, int context, IntPtr parameters, [MarshalAs(UnmanagedType.IUnknown)] out object result);
  [PreserveSig] int OpenPropertyStore(int access, out IntPtr store);
  [PreserveSig] int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id);
}
[ComImport, Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IHushManager {
  [PreserveSig] int GetAudioSessionControl(IntPtr a, int b, out IntPtr c);
  [PreserveSig] int GetSimpleAudioVolume(IntPtr a, int b, out IntPtr c);
  [PreserveSig] int GetSessionEnumerator(out IHushSessions sessions);
  [PreserveSig] int RegisterSessionNotification(IHushNotification n);
  [PreserveSig] int UnregisterSessionNotification(IHushNotification n);
}
[ComImport, Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IHushSessions { [PreserveSig] int GetCount(out int count); [PreserveSig] int GetSession(int i, [MarshalAs(UnmanagedType.IUnknown)] out object session); }
[ComImport, Guid("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IHushControl {
  [PreserveSig] int GetState(out int state);
  [PreserveSig] int GetDisplayName(out IntPtr a); [PreserveSig] int SetDisplayName(IntPtr a, IntPtr b);
  [PreserveSig] int GetIconPath(out IntPtr a); [PreserveSig] int SetIconPath(IntPtr a, IntPtr b);
  [PreserveSig] int GetGroupingParam(out Guid g); [PreserveSig] int SetGroupingParam(ref Guid g, IntPtr b);
  [PreserveSig] int RegisterAudioSessionNotification(IntPtr a); [PreserveSig] int UnregisterAudioSessionNotification(IntPtr a);
  [PreserveSig] int GetSessionIdentifier(out IntPtr a); [PreserveSig] int GetSessionInstanceIdentifier(out IntPtr a);
  [PreserveSig] int GetProcessId(out uint pid);
}
[ComImport, Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IHushMeter { [PreserveSig] int GetPeakValue(out float peak); }
[ComImport, Guid("87CE5498-68D6-44E5-9215-6DA47EF883D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IHushVolume {
  [PreserveSig] int SetMasterVolume(float level, IntPtr context); [PreserveSig] int GetMasterVolume(out float level);
  [PreserveSig] int SetMute([MarshalAs(UnmanagedType.Bool)] bool mute, IntPtr context); [PreserveSig] int GetMute([MarshalAs(UnmanagedType.Bool)] out bool mute);
}
[ComVisible(true), Guid("641DD20B-4D41-49CC-ABA3-174B9477BB08"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IHushNotification { [PreserveSig] int OnSessionCreated([MarshalAs(UnmanagedType.IUnknown)] object session); }

[ComVisible(true), ClassInterface(ClassInterfaceType.None)]
public class Hush : IHushNotification {
  readonly Func<uint, bool> ours; readonly object gate = new object();
  readonly Dictionary<string, IHushManager> managers = new Dictionary<string, IHushManager>();
  Thread thread; volatile bool running = true;
  public int Muted;          // sessions of the run that were muted
  public int Heard;          // times one was found playing while not yet muted
  public float Loudest;      // the highest level the run played, before the mute
  public string Problem;     // why sound could not be watched, if so
  public Hush(Func<uint, bool> ours) { this.ours = ours; }
  public void Start() { thread = new Thread(Watch); thread.IsBackground = true; thread.SetApartmentState(ApartmentState.MTA); thread.Start(); }
  public void Stop() { running = false; if (thread != null) thread.Join(2000); }

  // Windows calls this when a program opens its first sound, before it plays.
  public int OnSessionCreated(object session) { try { Quiet(session); } catch (Exception) { } return 0; }

  void Quiet(object session) {
    uint pid; ((IHushControl)session).GetProcessId(out pid);
    if (pid == 0 || !ours(pid)) return;
    lock (gate) {
      var volume = (IHushVolume)session; bool mute; float peak;
      ((IHushMeter)session).GetPeakValue(out peak); if (peak > Loudest) Loudest = peak;
      if (volume.GetMute(out mute) == 0 && !mute) {
        float level; volume.GetMasterVolume(out level);
        volume.SetMute(true, IntPtr.Zero); Muted++;
        if (peak * level > 0.0011f) Heard++;
      }
    }
  }

  void Watch() {
    try {
      var enumerator = (IHushEnumerator)new HushEnumeratorCom(); Guid iid = typeof(IHushManager).GUID; int round = 0;
      while (running) {
        if (round++ % 40 == 0) {           // sound devices come and go
          IHushDevices devices; uint n;
          if (enumerator.EnumAudioEndpoints(0, 1, out devices) == 0 && devices.GetCount(out n) == 0) for (uint i = 0; i < n; i++) {
            IHushDevice device; string id; object o;
            if (devices.Item(i, out device) != 0 || device.GetId(out id) != 0 || managers.ContainsKey(id) || device.Activate(ref iid, 23, IntPtr.Zero, out o) != 0) continue;
            var m = (IHushManager)o; managers[id] = m; m.RegisterSessionNotification(this);
          }
        }
        foreach (var m in managers.Values) {
          IHushSessions sessions; int count;
          if (m.GetSessionEnumerator(out sessions) != 0 || sessions.GetCount(out count) != 0) continue;
          for (int i = 0; i < count; i++) { object s; if (sessions.GetSession(i, out s) == 0) try { Quiet(s); } catch (Exception) { } }
        }
        Thread.Sleep(50);
      }
      foreach (var m in managers.Values) m.UnregisterSessionNotification(this);
    } catch (Exception e) { Problem = e.Message; }
  }
}
