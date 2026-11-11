# Seeds varied clipboard items, opens the shelf over a target window and screenshots it.
param([int]$AppPid, [string]$Png, [switch]$NoSeed)
. "$PSScriptRoot\tree.ps1"
$src = Get-Content "$PSScriptRoot\overlay-paste.ps1" -Raw
Add-Type -TypeDefinition ([regex]::Match($src, "(?s)@'\r?\n(.*?)\r?\n'@").Groups[1].Value)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing; Add-Type -Path "$PSScriptRoot\snapcore.cs"

if (-not $NoSeed) {
  $items = @(
    "Riunione di allineamento spostata a giovedì alle 15:00.`nPortare la demo della shelf e i numeri di performance.",
    "https://github.com/Steve-Rog/ClipboardSuper",
    "#2F7BF6",
    "function debounce(fn, ms) {`n  let t;`n  return (...args) => {`n    clearTimeout(t);`n    t = setTimeout(() => fn(...args), ms);`n  };`n}",
    "#FF6B35"
  )
  foreach ($t in $items) { Set-Clipboard -Value $t; Start-Sleep -Milliseconds 600 }
  # A generated image (gradient + shapes) copied as a bitmap.
  pwsh -NoProfile -STA -Command {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $bmp = New-Object System.Drawing.Bitmap 640, 400
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush ([System.Drawing.Point]::new(0,0)), ([System.Drawing.Point]::new(640,400)), ([System.Drawing.Color]::FromArgb(255,94,92,230)), ([System.Drawing.Color]::FromArgb(255,48,176,199))
    $g.FillRectangle($brush, 0, 0, 640, 400)
    $g.FillEllipse([System.Drawing.Brushes]::White, 420, 60, 160, 160)
    $g.FillRectangle((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(180,255,255,255))), 60, 260, 360, 60)
    [System.Windows.Forms.Clipboard]::SetImage($bmp)
  }
  Start-Sleep -Milliseconds 900
}

$out = Join-Path $PSScriptRoot 'run'; Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$h = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$PSScriptRoot\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
[void][B]::Front($target); Start-Sleep -Milliseconds 250
if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys([uint16[]]@(0x12, 0x10, 0x56)) }
Start-Sleep -Milliseconds 1200
[B]::Keys([uint16[]]@(0x27)); Start-Sleep -Milliseconds 500   # select 2nd card
$win = [B]::VisibleOf($pidSet)[0]; $r = New-Object B+RECT; [void][B]::GetWindowRect($win, [ref]$r)
$w = [Math]::Min(1900, $r.R - $r.L); $hh = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $hh; $gr = [System.Drawing.Graphics]::FromImage($bmp); $dst = $gr.GetHdc(); $scr = [Snap]::GetDC([IntPtr]::Zero)
[void][Snap]::BitBlt($dst, 0, 0, $w, $hh, $scr, $r.L, $r.T, 0x40CC0020); [void][Snap]::ReleaseDC([IntPtr]::Zero, $scr); $gr.ReleaseHdc($dst); $bmp.Save($Png)
"rect=($($r.L),$($r.T),$($r.R),$($r.B))"
[B]::Keys([uint16[]]@(0x1B)); Start-Sleep -Milliseconds 300
Stop-Process -Id $h.Id -ErrorAction SilentlyContinue
