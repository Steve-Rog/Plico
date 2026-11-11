# P0 checks: concealed markers, Shift+Enter plain paste, pinboard tab colors, Space preview position.
param([int]$AppPid, [string]$Db, [string]$Png1, [string]$Png2)
. "$PSScriptRoot\tree.ps1"
$src = Get-Content "$PSScriptRoot\overlay-paste.ps1" -Raw
Add-Type -TypeDefinition ([regex]::Match($src, "(?s)@'\r?\n(.*?)\r?\n'@").Groups[1].Value)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing; Add-Type -Path "$PSScriptRoot\snapcore.cs"
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class K {
  [StructLayout(LayoutKind.Sequential)] public struct KI { public ushort vk; public ushort sc; public uint fl; public uint t; public IntPtr x; }
  [StructLayout(LayoutKind.Sequential)] public struct IN { public uint type; public KI ki; public long pad; }
  [DllImport("user32.dll")] static extern uint SendInput(uint n, IN[] i, int sz);
  public static void Key(ushort vk, bool up) { SendInput(1, new[] { new IN { type = 1, ki = new KI { vk = vk, fl = up ? 2u : 0u } } }, Marshal.SizeOf(typeof(IN))); }
}
'@
function DbHas([string]$text) { (node -e "const {DatabaseSync}=require('node:sqlite');const d=new DatabaseSync(process.argv[1],{readOnly:true});console.log(d.prepare('SELECT COUNT(*) c FROM clipboard_items WHERE content=?').get(process.argv[2]).c)" $Db $text 2>$null) -eq '1' }
function Snap([string]$png) {
  $win = [B]::VisibleOf($pidSet) | Sort-Object { $r = New-Object B+RECT; [void][B]::GetWindowRect($_, [ref]$r); -($r.R - $r.L) } | Select-Object -First 1
  $r = New-Object B+RECT; [void][B]::GetWindowRect($win, [ref]$r)
  $top = [Math]::Max(0, $r.T - 560); $w = [Math]::Min(1900, $r.R - $r.L); $h = $r.B - $top
  $bmp = New-Object System.Drawing.Bitmap $w, $h; $gr = [System.Drawing.Graphics]::FromImage($bmp); $dst = $gr.GetHdc(); $scr = [Snap]::GetDC([IntPtr]::Zero)
  [void][Snap]::BitBlt($dst, 0, 0, $w, $h, $scr, $r.L, $top, 0x40CC0020); [void][Snap]::ReleaseDC([IntPtr]::Zero, $scr); $gr.ReleaseHdc($dst); $bmp.Save($png)
}
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
$tag = Get-Random -Maximum 99999

# A. Concealed marker
pwsh -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; `$d = New-Object System.Windows.Forms.DataObject; `$d.SetText('secret-$tag'); `$d.SetData('ExcludeClipboardContentFromMonitorProcessing', `$false, (New-Object System.IO.MemoryStream (,[byte[]](0)))); [System.Windows.Forms.Clipboard]::SetDataObject(`$d, `$true)"
Start-Sleep -Milliseconds 800
Set-Clipboard -Value "visible-$tag"; Start-Sleep -Milliseconds 800
"A concealed: secret stored=$(DbHas "secret-$tag") (expected False) | normal stored=$(DbHas "visible-$tag") (expected True)"

# B. Shift+Enter pastes plain text: put HTML + text on the clipboard, then paste it back with Shift+Enter.
pwsh -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; `$h = 'Version:0.9`r`nStartHTML:00000097`r`nEndHTML:00000170`r`nStartFragment:00000131`r`nEndFragment:00000134`r`n<html><body><!--StartFragment--><b>rich-$tag</b><!--EndFragment--></body></html>'; `$d = New-Object System.Windows.Forms.DataObject; `$d.SetText('rich-$tag'); `$d.SetData('HTML Format', `$h); [System.Windows.Forms.Clipboard]::SetDataObject(`$d, `$true)"
Start-Sleep -Milliseconds 900
Set-Clipboard -Value "other-$tag"; Start-Sleep -Milliseconds 700   # newest = other, rich = 2nd
$out = Join-Path $PSScriptRoot 'run'; Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$host_ = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$PSScriptRoot\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
[void][B]::Front($target); Start-Sleep -Milliseconds 250
if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys([uint16[]]@(0x12, 0x10, 0x56)) }; Start-Sleep -Milliseconds 900
[B]::Keys([uint16[]]@(0x27)); Start-Sleep -Milliseconds 300       # Right -> rich item
[K]::Key(0x10, $false); [K]::Key(0x0D, $false); [K]::Key(0x0D, $true); [K]::Key(0x10, $true)
Start-Sleep -Milliseconds 1000
$formats = pwsh -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; ([System.Windows.Forms.Clipboard]::GetDataObject().GetFormats() -join ',')"
$txt = ''; for ($i = 0; $i -lt 15 -and -not $txt; $i++) { $txt = Get-Content "$out\target-text.txt" -Raw -ErrorAction SilentlyContinue; if (-not $txt) { Start-Sleep -Milliseconds 100 } }
"B shift+enter: target='$txt' | clipboard formats after paste: $formats | html present=$($formats -match 'HTML')"

# C + D. Open shelf, screenshot tabs; then hold Space for the preview and screenshot again.
[void][B]::Front($target); Start-Sleep -Milliseconds 250
if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys([uint16[]]@(0x12, 0x10, 0x56)) }; Start-Sleep -Milliseconds 1000
Snap $Png1
[B]::Keys([uint16[]]@(0x27)); Start-Sleep -Milliseconds 300
[K]::Key(0x20, $false); Start-Sleep -Milliseconds 1200
Snap $Png2
[K]::Key(0x20, $true); Start-Sleep -Milliseconds 300
[B]::Keys([uint16[]]@(0x1B)); Start-Sleep -Milliseconds 300
Stop-Process -Id $host_.Id -ErrorAction SilentlyContinue
"snapshots saved"
