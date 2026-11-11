# Measures shortcut -> overlay visible, and checks Enter pastes the newest item into a target window.
# usage: overlay-paste.ps1 -AppPid <pid> -Hotkey 'alt+shift+v' | 'ctrl+shift+v' -Runs 5
param([int]$AppPid, [string]$Hotkey, [int]$Runs = 5)
. "$PSScriptRoot\tree.ps1"
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class B {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetWindowRect(IntPtr h, out RECT r);
  public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct KI { public ushort vk; public ushort sc; public uint fl; public uint t; public IntPtr x; }
  [StructLayout(LayoutKind.Sequential)] public struct IN { public uint type; public KI ki; public long pad; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, IN[] i, int sz);
  public static void Keys(ushort[] vks) {
    var l = new List<IN>();
    foreach (var v in vks) l.Add(new IN { type = 1, ki = new KI { vk = v } });
    for (int i = vks.Length - 1; i >= 0; i--) l.Add(new IN { type = 1, ki = new KI { vk = vks[i], fl = 2 } });
    SendInput((uint)l.Count, l.ToArray(), Marshal.SizeOf(typeof(IN)));
  }
  public static bool Front(IntPtr h) {
    for (int i = 0; i < 5; i++) {
      Keys(new ushort[] { 0x12 });           // Alt tap: grants this process foreground rights
      SetForegroundWindow(h);
      System.Threading.Thread.Sleep(120);
      if (GetForegroundWindow() == h) return true;
    }
    return false;
  }
  public static List<IntPtr> VisibleOf(HashSet<uint> pids) {
    var res = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (pids.Contains(p) && IsWindowVisible(h)) { RECT r; GetWindowRect(h, out r); if (r.R - r.L > 100 && r.B - r.T > 100) res.Add(h); } return true; }, IntPtr.Zero);
    return res;
  }
}
'@
$vk = @{ alt = 0x12; ctrl = 0x11; shift = 0x10; c = 0x43; v = 0x56; enter = 0x0D; esc = 0x1B }
$combo = [uint16[]]($Hotkey.Split('+') | ForEach-Object { $vk[$_] })
$out = Join-Path $PSScriptRoot 'run'; New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$host_ = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$PSScriptRoot\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
$before = [B]::VisibleOf($pidSet).Count

$times = @()
for ($i = 0; $i -lt $Runs; $i++) {
  if (-not [B]::Front($target)) { "open #$i : SKIPPED (target not foreground)"; continue }
  Start-Sleep -Milliseconds 300
  $sw = [Diagnostics.Stopwatch]::StartNew()
  [B]::Keys($combo)
  $ms = $null
  while ($sw.ElapsedMilliseconds -lt 3000) { if ([B]::VisibleOf($pidSet).Count -gt $before) { $ms = $sw.ElapsedMilliseconds; break }; Start-Sleep -Milliseconds 2 }
  $times += $ms
  "open #$i : $(if ($ms -eq $null) { 'NOT SHOWN' } else { "$ms ms" }) ; foreground-is-target=$([B]::GetForegroundWindow() -eq $target)"
  Start-Sleep -Milliseconds 500
  [B]::Keys([uint16[]]@($vk.esc)); Start-Sleep -Milliseconds 700
  $left = [B]::VisibleOf($pidSet).Count - $before
  if ($left -gt 0) { "  Esc did not close overlay -> closing with hotkey"; [B]::Keys($combo); Start-Sleep -Milliseconds 700 }
}

# Paste test: put a marker on the clipboard, open overlay, press Enter.
$marker = "paste-test-$(Get-Random)"
Set-Clipboard -Value $marker; Start-Sleep -Milliseconds 1500
Set-Clipboard -Value 'decoy-current-clipboard'; Start-Sleep -Milliseconds 1500   # newest item = decoy, marker = 2nd
if (-not [B]::Front($target)) { "paste: SKIPPED (target not foreground)"; Stop-Process -Id $host_.Id; return }
Start-Sleep -Milliseconds 300
[B]::Keys($combo); Start-Sleep -Milliseconds 900
$fg = [B]::GetForegroundWindow(); $fp = 0; [void][B]::GetWindowThreadProcessId($fg, [ref]$fp)
"paste: overlay visible=$([B]::VisibleOf($pidSet).Count - $before) foreground-is-app=$($pidSet.Contains([uint32]$fp))"
[B]::Keys([uint16[]]@($vk.enter)); Start-Sleep -Milliseconds 1200
$text = Get-Content "$out\target-text.txt" -Raw -ErrorAction SilentlyContinue
"paste result: '$text'"
"paste-ok=$($text -like '*decoy-current-clipboard*')"
Stop-Process -Id $host_.Id -ErrorAction SilentlyContinue
$ok = $times | Where-Object { $_ -ne $null } | Sort-Object
"open-median-ms=$(if ($ok) { $ok[[int][math]::Floor($ok.Count/2)] } else { 'n/a' })"
