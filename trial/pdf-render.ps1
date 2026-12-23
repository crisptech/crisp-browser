# Render-Pdf <file> <page number from 0> <width in pixels>: a page of a PDF as a bitmap, drawn by Windows' own
# PDF reader. Used by print-shell.ps1.
Add-Type -AssemblyName System.Runtime.WindowsRuntime, System.Drawing
[void][Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
[void][Windows.Data.Pdf.PdfDocument, Windows.Data.Pdf, ContentType = WindowsRuntime]
[void][Windows.Storage.Streams.InMemoryRandomAccessStream, Windows.Storage.Streams, ContentType = WindowsRuntime]
$asTask = [WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 }
function Await($what, $type) {
  $m = $asTask | Where-Object { $_.GetParameters()[0].ParameterType.Name -eq $(if ($type) { 'IAsyncOperation`1' } else { 'IAsyncAction' }) } | Select-Object -First 1
  if ($type) { $m = $m.MakeGenericMethod($type) }
  $task = $m.Invoke($null, @($what))
  if (-not $task.Wait(20000)) { throw 'the PDF reader did not answer' }
  if ($type) { $task.Result }
}
function Render-Pdf($path, $page, $width) {
  $file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
  $doc = Await ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
  $p = $doc.GetPage($page)
  $options = New-Object Windows.Data.Pdf.PdfPageRenderOptions
  $options.DestinationWidth = $width
  $to = New-Object Windows.Storage.Streams.InMemoryRandomAccessStream
  Await ($p.RenderToStreamAsync($to, $options)) $null
  $in = [IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($to)
  $memory = New-Object IO.MemoryStream; $in.Position = 0; $in.CopyTo($memory); $memory.Position = 0
  $p.Dispose()
  New-Object Drawing.Bitmap $memory
}
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Pix {
  static byte[] Bytes(Bitmap b) {
    var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
    var a = new byte[b.Width * b.Height * 4]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
  }
  // Average difference per channel (0 to 255) of two pictures of the same size; 255 when the sizes differ.
  public static double Diff(Bitmap a, Bitmap b) {
    if (a.Width != b.Width || a.Height != b.Height) return 255;
    byte[] x = Bytes(a), y = Bytes(b); long sum = 0;
    for (int i = 0; i < x.Length; i++) if (i % 4 != 3) sum += Math.Abs(x[i] - y[i]);
    return sum / (x.Length * 0.75);
  }
  // Pixels that differ by more than `more` in some channel, inside a rectangle.
  public static int Differ(Bitmap a, Bitmap b, int left, int top, int width, int height, int more) {
    if (a.Width != b.Width || a.Height != b.Height) return int.MaxValue;
    byte[] x = Bytes(a), y = Bytes(b); int n = 0;
    for (int r = top; r < top + height; r++) for (int c = left; c < left + width; c++) { int i = (r * a.Width + c) * 4; for (int k = 0; k < 3; k++) if (Math.Abs(x[i + k] - y[i + k]) > more) { n++; break; } }
    return n;
  }
  // How many pixels are close to a colour.
  public static int Count(Bitmap b, int red, int green, int blue, int near) {
    var x = Bytes(b); int n = 0;
    for (int i = 0; i < x.Length; i += 4) if (Math.Abs(x[i] - blue) <= near && Math.Abs(x[i + 1] - green) <= near && Math.Abs(x[i + 2] - red) <= near) n++;
    return n;
  }
  // How much black there is between two columns, counted in whole black pixels.
  public static double Ink(Bitmap b, int left, int right) {
    var x = Bytes(b); double sum = 0;
    for (int r = 0; r < b.Height; r++) for (int c = left; c < right; c++) sum += (255 - x[(r * b.Width + c) * 4 + 1]) / 255.0;
    return sum;
  }
  // Squares of `size` pixels that hold something in one picture and next to nothing in the other. A drawing on the
  // border of two squares may fall on either side, so the neighbours count too.
  public static string Missing(Bitmap a, Bitmap b, int size) {
    if (a.Width != b.Width || a.Height != b.Height) return "sizes differ";
    int w = a.Width, h = a.Height, n = 0; string first = "";
    byte[][] p = { Bytes(a), Bytes(b) }; int cw = w / size + 1, ch = h / size + 1;
    var ink = new double[2][] { new double[cw * ch], new double[cw * ch] };
    for (int k = 0; k < 2; k++) for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) { int i = (y * w + x) * 4; ink[k][y / size * cw + x / size] += (765 - p[k][i] - p[k][i + 1] - p[k][i + 2]) / 765.0; }
    for (int k = 0; k < 2; k++) for (int y = 0; y < ch; y++) for (int x = 0; x < cw; x++) {
      double mine = ink[k][y * cw + x], near = 0;
      for (int dy = -1; dy <= 1; dy++) for (int dx = -1; dx <= 1; dx++) if (y + dy >= 0 && y + dy < ch && x + dx >= 0 && x + dx < cw) near = Math.Max(near, ink[1 - k][(y + dy) * cw + x + dx]);
      if (mine > 3 && near < mine / 2) { if (n++ == 0) first = " (first at " + x * size + ", " + y * size + (k == 0 ? ", only in the first" : ", only in the second") + ")"; }
    }
    return n == 0 ? "" : n + " squares differ" + first;
  }
  // Pixels with some colour in them: neither grey, black nor white.
  public static int Coloured(Bitmap b, int top) {
    var x = Bytes(b); int n = 0;
    for (int i = top * b.Width * 4; i < x.Length; i += 4) if (Math.Max(x[i], Math.Max(x[i + 1], x[i + 2])) - Math.Min(x[i], Math.Min(x[i + 1], x[i + 2])) > 24) n++;
    return n;
  }
}
'@
