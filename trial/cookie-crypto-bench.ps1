# Measures what cookie encryption (WebKit patch 0009) adds, using the same Windows calls and
# parameters: AES-256-GCM through bcrypt with a 12-byte nonce and 16-byte tag per cookie
# value, and the DPAPI unwrap of the 32-byte key that happens once per browser start.
# Single-threaded, a few seconds. Writes results\cookie-crypto-bench.json.
param([int]$Values = 100000, [int]$ValueBytes = 64, [int]$Unwraps = 200)

$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies System.Security @'
using System; using System.Diagnostics; using System.Runtime.InteropServices;
public static class CookieCryptoBench {
  [DllImport("bcrypt.dll", CharSet = CharSet.Unicode)] static extern int BCryptOpenAlgorithmProvider(out IntPtr alg, string id, string impl, int flags);
  [DllImport("bcrypt.dll", CharSet = CharSet.Unicode)] static extern int BCryptSetProperty(IntPtr h, string prop, byte[] val, int len, int flags);
  [DllImport("bcrypt.dll")] static extern int BCryptGenerateSymmetricKey(IntPtr alg, out IntPtr key, IntPtr obj, int objLen, byte[] secret, int len, int flags);
  [DllImport("bcrypt.dll")] static extern int BCryptGenRandom(IntPtr alg, byte[] buf, int len, int flags);
  [DllImport("bcrypt.dll")] static extern int BCryptEncrypt(IntPtr key, byte[] input, int inLen, ref AuthInfo info, IntPtr iv, int ivLen, byte[] output, int outLen, out int written, int flags);
  [DllImport("bcrypt.dll")] static extern int BCryptDecrypt(IntPtr key, byte[] input, int inLen, ref AuthInfo info, IntPtr iv, int ivLen, byte[] output, int outLen, out int written, int flags);
  [StructLayout(LayoutKind.Sequential)] struct AuthInfo {
    public int cbSize, dwInfoVersion; public IntPtr pbNonce; public int cbNonce; public IntPtr pbAuthData; public int cbAuthData;
    public IntPtr pbTag; public int cbTag; public IntPtr pbMacContext; public int cbMacContext, cbAAD; public long cbData; public int dwFlags;
  }
  public static double[] Run(int values, int bytes, int unwraps) {
    IntPtr alg, key;
    Check(BCryptOpenAlgorithmProvider(out alg, "AES", null, 0));
    var gcm = System.Text.Encoding.Unicode.GetBytes("ChainingModeGCM\0");
    Check(BCryptSetProperty(alg, "ChainingMode", gcm, gcm.Length, 0));
    var secret = new byte[32]; Check(BCryptGenRandom(IntPtr.Zero, secret, 32, 2));
    Check(BCryptGenerateSymmetricKey(alg, out key, IntPtr.Zero, 0, secret, 32, 0));
    var plain = new byte[bytes]; var sealedV = new byte[bytes]; var opened = new byte[bytes];
    var nonce = new byte[12]; var tag = new byte[16];
    var hn = GCHandle.Alloc(nonce, GCHandleType.Pinned); var ht = GCHandle.Alloc(tag, GCHandleType.Pinned);
    int w;
    var sw = Stopwatch.StartNew();
    for (int i = 0; i < values; i++) {
      Check(BCryptGenRandom(IntPtr.Zero, nonce, 12, 2));
      var info = Info(hn.AddrOfPinnedObject(), ht.AddrOfPinnedObject());
      Check(BCryptEncrypt(key, plain, bytes, ref info, IntPtr.Zero, 0, sealedV, bytes, out w, 0));
    }
    double sealUs = sw.Elapsed.TotalMilliseconds * 1000.0 / values;
    sw.Restart();
    for (int i = 0; i < values; i++) {
      var info = Info(hn.AddrOfPinnedObject(), ht.AddrOfPinnedObject());
      Check(BCryptDecrypt(key, sealedV, bytes, ref info, IntPtr.Zero, 0, opened, bytes, out w, 0));
    }
    double openUs = sw.Elapsed.TotalMilliseconds * 1000.0 / values;
    hn.Free(); ht.Free();
    var entropy = System.Text.Encoding.ASCII.GetBytes("Crisp cookie key v1");
    var wrapped = System.Security.Cryptography.ProtectedData.Protect(secret, entropy, System.Security.Cryptography.DataProtectionScope.CurrentUser);
    sw.Restart();
    for (int i = 0; i < unwraps; i++) System.Security.Cryptography.ProtectedData.Unprotect(wrapped, entropy, System.Security.Cryptography.DataProtectionScope.CurrentUser);
    double unwrapMs = sw.Elapsed.TotalMilliseconds / unwraps;
    return new double[] { sealUs, openUs, unwrapMs };
  }
  static AuthInfo Info(IntPtr nonce, IntPtr tag) {
    var a = new AuthInfo(); a.cbSize = Marshal.SizeOf(typeof(AuthInfo)); a.dwInfoVersion = 1;
    a.pbNonce = nonce; a.cbNonce = 12; a.pbTag = tag; a.cbTag = 16; return a;
  }
  static void Check(int status) { if (status != 0) throw new Exception("bcrypt status 0x" + status.ToString("x8")); }
}
'@
$runs = @(1..3 | ForEach-Object { , [CookieCryptoBench]::Run($Values, $ValueBytes, $Unwraps) })
$median = { param($i) ($runs | ForEach-Object { $_[$i] } | Sort-Object)[1] }
$r = [pscustomobject]@{
    values = $Values; valueBytes = $ValueBytes; unwraps = $Unwraps
    encryptMicroseconds = [math]::Round((& $median 0), 2)
    decryptMicroseconds = [math]::Round((& $median 1), 2)
    keyUnwrapMilliseconds = [math]::Round((& $median 2), 3)
}
$r | ConvertTo-Json | Set-Content (Join-Path $PSScriptRoot 'results\cookie-crypto-bench.json')
$r | Format-List
