# Reads the text on the screen with the OCR built into Windows 10/11. Used by picker_agent.py.
# Windows PowerShell 5.1 (powershell.exe). The screenshot is saved to $Path; the agent deletes it.
param([Parameter(Mandatory = $true)][string]$Path, [string]$Find = '', [int]$N = 1)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, System.Runtime.WindowsRuntime
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public class PickerShot {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  public delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool EnumWindows(Cb cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  // the front-most normal window; the always-on-top corner chat is skipped
  public static IntPtr Target() {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h) || IsIconic(h) || (GetWindowLong(h, -20) & 0x88) != 0) return true;
      var s = new StringBuilder(256); GetWindowText(h, s, 256); var t = s.ToString();
      if (t.Length == 0 || t == "Program Manager" || t.Contains("picker_agent")) return true;
      found = h; return false; }, IntPtr.Zero);
    return found;
  }
}
'@
[PickerShot]::SetProcessDPIAware() | Out-Null

$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Graphics, ContentType = WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Storage, ContentType = WindowsRuntime]
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($op, $type) { $task = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $task.Wait() | Out-Null; $task.Result }

# Read the front window itself, so that the corner chat lying on top of it does not hide anything.
$area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$left = $area.X; $top = $area.Y; $shot = $false
$h = [PickerShot]::Target()
$r = New-Object PickerShot+Rect
if ($h -ne [IntPtr]::Zero -and [PickerShot]::GetWindowRect($h, [ref]$r) -and ($r.Right - $r.Left) -gt 200 -and ($r.Bottom - $r.Top) -gt 150) {
  $bmp = New-Object System.Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $dc = $g.GetHdc()
  $shot = [PickerShot]::PrintWindow($h, $dc, 2)
  $g.ReleaseHdc($dc); $g.Dispose()
  if ($shot) {   # some programs give an all-black picture: use the screen then
    $shot = $false
    foreach ($i in 1..9) { if ($bmp.GetPixel([int]($bmp.Width * $i / 10), [int]($bmp.Height * $i / 10)).GetBrightness() -gt 0.02) { $shot = $true; break } }
  }
  if ($shot) { $left = $r.Left; $top = $r.Top; if ($Find) { [PickerShot]::SetForegroundWindow($h) | Out-Null } }
  else { $bmp.Dispose() }
}
if (-not $shot) {
  $bmp = New-Object System.Drawing.Bitmap $area.Width, $area.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $g.Dispose()
}
# small letters are read much better from a picture twice the size
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
$max = [Windows.Media.Ocr.OcrEngine]::MaxImageDimension
$scale = [Math]::Min(2.0, [Math]::Min($max / $bmp.Width, $max / $bmp.Height))
$big = New-Object System.Drawing.Bitmap ([int]($bmp.Width * $scale)), ([int]($bmp.Height * $scale))
$g = [System.Drawing.Graphics]::FromImage($big)
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$g.DrawImage($bmp, 0, 0, $big.Width, $big.Height)
$g.Dispose(); $bmp.Dispose(); $bmp = $big
$bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()

$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($Path)) ([Windows.Storage.StorageFile])
$stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
try {
    $decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
    $soft = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
    if (-not $engine) { throw 'No OCR language is installed. Add one in Windows language settings.' }
    $result = Await ($engine.RecognizeAsync($soft)) ([Windows.Media.Ocr.OcrResult])
    if ($Find) {     # print the centre of the Nth place where these words are written
        # only the matching words, not the whole line: two buttons side by side are one line
        function Plain($t) { $p = $t -replace '[^\p{L}\p{Nd}]', ''; if ($p) { $p } else { $t } }
        $want = Plain $Find
        $hits = @(foreach ($line in $result.Lines) {
            $words = @($line.Words)
            for ($i = 0; $i -lt $words.Count; $i++) {
                $text = ''; $j = $i
                while ($j -lt $words.Count -and $text.Length -lt $want.Length) { $text += Plain $words[$j].Text; $j++ }
                if ($text.IndexOf($want, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
                    while ($i -lt $j - 1 -and (-join ($words[($i + 1)..($j - 1)] | ForEach-Object { Plain $_.Text })).IndexOf($want, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $i++ }
                    , @($words[$i..($j - 1)] | ForEach-Object { $_.BoundingRect }); $i = $j - 1
                }
            }
        })
        if ($hits.Count -ge $N) {
            $w = $hits[$N - 1]
            $x1 = ($w | ForEach-Object { $_.X } | Measure-Object -Minimum).Minimum
            $x2 = ($w | ForEach-Object { $_.X + $_.Width } | Measure-Object -Maximum).Maximum
            "$([int](($x1 + $x2) / 2 / $scale) + $left) $([int](($w[0].Y + $w[0].Height / 2) / $scale) + $top)"
        }
    } else { $result.Lines | ForEach-Object { $_.Text } }
} finally { $stream.Dispose() }
