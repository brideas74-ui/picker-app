# Clicks something on the screen for picker_agent.py: by name, or the Nth video / link / button.
# Uses Windows UI Automation, so it sees real clickable items, not only text. Windows PowerShell 5.1.
param([string]$Name = '', [string]$Kind = 'any', [int]$N = 1, [switch]$List, [switch]$Points)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, WindowsBase
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public class PickerWin {
  public delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool EnumWindows(Cb cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  // normal windows, front-most first. The corner chat is always-on-top, so it is skipped.
  public static IntPtr[] Targets() {
    var found = new System.Collections.Generic.List<IntPtr>();
    EnumWindows((h, l) => {
      if (!IsWindowVisible(h) || IsIconic(h) || (GetWindowLong(h, -20) & 0x88) != 0) return true;   // tool and always-on-top windows
      var s = new StringBuilder(256); GetWindowText(h, s, 256); var t = s.ToString();
      if (t.Length == 0 || t == "Program Manager" || t.Contains("picker_agent")) return true;
      found.Add(h); return found.Count < 4; }, IntPtr.Zero);
    return found.ToArray();
  }
}
'@
[PickerWin]::SetProcessDPIAware() | Out-Null
$windows = [PickerWin]::Targets()
if (-not $windows.Count) { throw 'No window to click in' }
$A = [System.Windows.Automation.AutomationElement]
$T = [System.Windows.Automation.ControlType]
$types = switch ($Kind) { 'button' { @($T::Button, $T::SplitButton) } 'link' { @($T::Hyperlink) } 'video' { @($T::Hyperlink) }
  default { @($T::Button, $T::SplitButton, $T::Hyperlink, $T::MenuItem, $T::TabItem, $T::ListItem, $T::CheckBox, $T::RadioButton, $T::ComboBox, $T::Edit) } }
$conds = [System.Windows.Automation.Condition[]]@($types | ForEach-Object { New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, $_) })
$cond = if ($conds.Count -gt 1) { New-Object System.Windows.Automation.OrCondition -ArgumentList (, $conds) } else { $conds[0] }
# "download chat" also matches "Download  Chat" or "download-chat"
function Plain($s) { $p = $s -replace '[^\p{L}\p{Nd}]', ''; if ($p) { $p } else { $s } }
$want = if ($Name) { Plain $Name } else { '' }

# the clickable items of one window that fit; $hidden gets those that are scrolled out of view
function Get-Items($root, [ref]$hidden) {
  $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
  if ($all.Count -lt 5) { Start-Sleep -Milliseconds 1500; $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond) }    # Chrome builds this list on first request
  $items = @(); $seen = @{}
  foreach ($e in $all) {
    try {
      $c = $e.Current; $r = $c.BoundingRectangle
      $label = Plain $c.Name
      if ($want -and $label.IndexOf($want, [StringComparison]::CurrentCultureIgnoreCase) -lt 0 -and $label.IndexOf($want, [StringComparison]::OrdinalIgnoreCase) -lt 0) { continue }
      if ($c.IsOffscreen -or $r.IsEmpty -or $r.Width -lt 4 -or $r.Height -lt 4) { if ($want) { $hidden.Value += $e }; continue }
      if ($Kind -eq 'video') {
        $v = $null
        if (-not $e.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$v)) { continue }
        $u = $v.Current.Value
        if ($u -notmatch '/watch\?v=|/shorts/') { continue }
        $key = $u -replace '&.*$', ''
        if ($seen[$key]) { continue }
        $seen[$key] = 1
      }
      $items += [pscustomobject]@{ Element = $e; Label = $c.Name; Exact = [int]($label -ne $want); Top = [int]($r.Y / 40); Left = $r.X }
    } catch {}
  }
  if ($want) { $items | Sort-Object Exact, { $_.Label.Length }, Top, Left } else { $items | Sort-Object Top, Left }
}

function Click-Item($h, $e) {
  [PickerWin]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 400
  $r = $e.Current.BoundingRectangle
  [PickerWin]::SetCursorPos([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)) | Out-Null
  [PickerWin]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
  [PickerWin]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Write-Output $e.Current.Name
}

# -List: only print the names of what can be clicked in the front window
if ($List) {
  $hidden = @()
  Get-Items ($A::FromHandle($windows[0])) ([ref]$hidden) | ForEach-Object { ($_.Label -replace '\s+', ' ').Trim() } | Where-Object { $_ -and $_.Length -le 60 } | Select-Object -Unique -First 60
  exit 0
}

# -Points: where each clickable item of the front window is, for the numbers overlay
if ($Points) {
  $hidden = @()
  Get-Items ($A::FromHandle($windows[0])) ([ref]$hidden) | Select-Object -First 99 | ForEach-Object {
    $r = $_.Element.Current.BoundingRectangle
    '{0},{1},{2},{3}' -f [int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height }
  exit 0
}

# the front window first; if it has no such item, the windows behind it
$scroll = $null
foreach ($h in $windows) {
  try {
    $hidden = @()
    $items = @(Get-Items ($A::FromHandle($h)) ([ref]$hidden))
    if ($items.Count -ge $N) { Click-Item $h $items[$N - 1].Element; exit 0 }
    if (-not $scroll -and $hidden.Count -ge $N) { $scroll = @($h, $hidden[$N - 1]) }
  } catch {}
  if (-not $want -and $Kind -ne 'video') { break }
}
# found, but further down the page: bring it into view
if ($scroll) {
  try {
    $scroll[1].GetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
    Start-Sleep -Milliseconds 500
    if (-not $scroll[1].Current.IsOffscreen) { Click-Item $scroll[0] $scroll[1]; exit 0 }
  } catch {}
}
Write-Output 'NOTFOUND'
