# Opens the shelf over a target window, optionally types a word, and saves a screenshot
# (BitBlt with CAPTUREBLT so layered / transparent windows are included).
param([int]$AppPid, [string]$Word = '', [string]$Png, [switch]$KeepOpen)
. "$PSScriptRoot\tree.ps1"
$src = Get-Content "$PSScriptRoot\overlay-paste.ps1" -Raw
Add-Type -TypeDefinition ([regex]::Match($src, "(?s)@'\r?\n(.*?)\r?\n'@").Groups[1].Value)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path "$PSScriptRoot\snapcore.cs"
$out = Join-Path $PSScriptRoot 'run'; Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$h = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$PSScriptRoot\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
"visible before open: $([B]::VisibleOf($pidSet).Count)"
[void][B]::Front($target); Start-Sleep -Milliseconds 250
if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys([uint16[]]@(0x12, 0x10, 0x56)) }; Start-Sleep -Milliseconds 800
foreach ($ch in $Word.ToUpper().ToCharArray()) { [B]::Keys([uint16[]]@([int][char]$ch)); Start-Sleep -Milliseconds 60 }
Start-Sleep -Milliseconds 900
"visible at snap: $([B]::VisibleOf($pidSet).Count)"
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$y = [int]($b.Height * 0.6)
$bmp = New-Object System.Drawing.Bitmap $b.Width, ($b.Height - $y)
$gr = [System.Drawing.Graphics]::FromImage($bmp); $dst = $gr.GetHdc(); $scr = [Snap]::GetDC([IntPtr]::Zero)
[void][Snap]::BitBlt($dst, 0, 0, $b.Width, $b.Height - $y, $scr, 0, $y, 0x40CC0020)
[void][Snap]::ReleaseDC([IntPtr]::Zero, $scr); $gr.ReleaseHdc($dst); $gr.Dispose()
$bmp.Save($Png, [System.Drawing.Imaging.ImageFormat]::Png)
if (-not $KeepOpen) { [B]::Keys([uint16[]]@(0x1B)); Start-Sleep -Milliseconds 400 }
"visible after Esc: $([B]::VisibleOf($pidSet).Count)"
Stop-Process -Id $h.Id -ErrorAction SilentlyContinue
"saved $Png"
