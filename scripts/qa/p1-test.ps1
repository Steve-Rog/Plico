# P1 checks: app: filter (type-to-search + Enter), undo delete (Ctrl+Delete then Ctrl+Z), number badges screenshot.
# Needs settings clipboard.content.deleteConfirm = false (the confirm dialog would need focus).
param([int]$AppPid, [string]$Db, [string]$AppTerm, [string]$BadgePng, [string]$FilterPng)
. "$PSScriptRoot\tree.ps1"
$src = Get-Content "$PSScriptRoot\overlay-paste.ps1" -Raw
Add-Type -TypeDefinition ([regex]::Match($src, "(?s)@'\r?\n(.*?)\r?\n'@").Groups[1].Value)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing; Add-Type -Path "$PSScriptRoot\snapcore.cs"
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class T {
  [StructLayout(LayoutKind.Sequential)] public struct KI { public ushort vk; public ushort sc; public uint fl; public uint t; public IntPtr x; }
  [StructLayout(LayoutKind.Sequential)] public struct IN { public uint type; public KI ki; public long pad; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, IN[] i, int sz);
  [DllImport("user32.dll")] static extern short VkKeyScanW(char c);
  public static void Key(ushort vk, bool up) { SendInput(1, new[] { new IN { type = 1, ki = new KI { vk = vk, fl = up ? 2u : 0u } } }, Marshal.SizeOf(typeof(IN))); }
  public static void Type(string text) {
    foreach (var c in text) {
      short scan = VkKeyScanW(c); ushort vk = (ushort)(scan & 0xff); bool shift = (scan & 0x100) != 0;
      if (shift) Key(0x10, false); Key(vk, false); Key(vk, true); if (shift) Key(0x10, true);
      System.Threading.Thread.Sleep(40);
    }
  }
}
'@
function Sql([string]$q, [string[]]$a = @()) { node --no-warnings -e "const {DatabaseSync}=require('node:sqlite');const d=new DatabaseSync(process.argv[1],{readOnly:true});const r=d.prepare(process.argv[2]).all(...process.argv.slice(3));console.log(JSON.stringify(r))" $Db $q @a | ConvertFrom-Json }
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
$out = Join-Path $PSScriptRoot 'run'; New-Item -ItemType Directory -Force $out | Out-Null; Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$h = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$PSScriptRoot\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
function ReadTarget { for ($i = 0; $i -lt 15; $i++) { $t = Get-Content "$out\target-text.txt" -Raw -ErrorAction SilentlyContinue; if ($t) { return $t }; Start-Sleep -Milliseconds 100 }; '' }
function OpenShelf { [void][B]::Front($target); Start-Sleep -Milliseconds 250; if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys([uint16[]]@(0x12, 0x10, 0x56)) }; Start-Sleep -Milliseconds 900 }
function CloseShelf { if ([B]::VisibleOf($pidSet).Count -gt 0) { [B]::Keys([uint16[]]@(0x1B)); Start-Sleep -Milliseconds 400 } }

# 1. app: filter. Newest item comes from another app; the filtered Enter must paste the newest $AppTerm item.
$expected = (Sql "SELECT substr(i.search_text,1,60) AS t FROM clipboard_items i JOIN clipboard_apps a ON a.id = i.source_app_id WHERE (a.name LIKE ? OR a.id LIKE ?) AND i.kind = 'text' ORDER BY i.is_pinned DESC, i.created_at DESC LIMIT 1" @("%$AppTerm%", "%$AppTerm%")).t
OpenShelf
[T]::Type("app:$AppTerm"); Start-Sleep -Milliseconds 900
if ($FilterPng) {
  $fw = [B]::VisibleOf($pidSet) | Sort-Object { $rr = New-Object B+RECT; [void][B]::GetWindowRect($_, [ref]$rr); -($rr.R - $rr.L) } | Select-Object -First 1
  $fr = New-Object B+RECT; [void][B]::GetWindowRect($fw, [ref]$fr)
  $fb = New-Object System.Drawing.Bitmap ([Math]::Min(1700, $fr.R - $fr.L)), ($fr.B - $fr.T); $fg = [System.Drawing.Graphics]::FromImage($fb); $fd = $fg.GetHdc(); $fs = [Snap]::GetDC([IntPtr]::Zero)
  [void][Snap]::BitBlt($fd, 0, 0, $fb.Width, $fb.Height, $fs, $fr.L, $fr.T, 0x40CC0020); [void][Snap]::ReleaseDC([IntPtr]::Zero, $fs); $fg.ReleaseHdc($fd); $fb.Save($FilterPng)
}
[B]::Keys([uint16[]]@(0x0D)); Start-Sleep -Milliseconds 1100
$pasted = ReadTarget
"1 app filter: expected newest '$AppTerm' item starting '$($expected.Substring(0, [Math]::Min(30, $expected.Length)))' | pasted '$($pasted.Substring(0, [Math]::Min(30, $pasted.Length)))' | ok=$($expected -and $pasted.StartsWith($expected.Substring(0, [Math]::Min(20, $expected.Length))))"
CloseShelf

# 2. Undo delete: Ctrl+Delete removes the selected (first) card, Ctrl+Z restores it.
$tag = "undo-$(Get-Random -Maximum 99999)"
Set-Clipboard -Value $tag; Start-Sleep -Milliseconds 900
$before = (Sql "SELECT COUNT(*) AS c FROM clipboard_items WHERE content = ?" @($tag)).c
OpenShelf
[T]::Key(0x11, $false); [T]::Key(0x2E, $false); [T]::Key(0x2E, $true); [T]::Key(0x11, $true); Start-Sleep -Milliseconds 900
$afterDelete = (Sql "SELECT COUNT(*) AS c FROM clipboard_items WHERE content = ?" @($tag)).c
[T]::Key(0x11, $false); [T]::Key(0x5A, $false); [T]::Key(0x5A, $true); [T]::Key(0x11, $true); Start-Sleep -Milliseconds 900
$afterUndo = (Sql "SELECT COUNT(*) AS c FROM clipboard_items WHERE content = ?" @($tag)).c
"2 undo delete: before=$before afterDelete=$afterDelete afterUndo=$afterUndo ok=$($before -eq 1 -and $afterDelete -eq 0 -and $afterUndo -eq 1)"

# 3. Number badges: hold Ctrl and screenshot the shelf.
[T]::Key(0x11, $false); Start-Sleep -Milliseconds 500
$win = [B]::VisibleOf($pidSet) | Sort-Object { $r = New-Object B+RECT; [void][B]::GetWindowRect($_, [ref]$r); -($r.R - $r.L) } | Select-Object -First 1
$r = New-Object B+RECT; [void][B]::GetWindowRect($win, [ref]$r)
$w = [Math]::Min(1700, $r.R - $r.L); $hh = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $hh; $gr = [System.Drawing.Graphics]::FromImage($bmp); $dst = $gr.GetHdc(); $scr = [Snap]::GetDC([IntPtr]::Zero)
[void][Snap]::BitBlt($dst, 0, 0, $w, $hh, $scr, $r.L, $r.T, 0x40CC0020); [void][Snap]::ReleaseDC([IntPtr]::Zero, $scr); $gr.ReleaseHdc($dst); $bmp.Save($BadgePng)
[T]::Key(0x11, $true)
"3 badges: screenshot $BadgePng (rect $($r.L),$($r.T),$($r.R),$($r.B))"
CloseShelf
Stop-Process -Id $h.Id -ErrorAction SilentlyContinue
