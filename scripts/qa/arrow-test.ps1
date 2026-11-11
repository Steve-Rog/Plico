# Right arrow + Enter should paste the 2nd newest item; also saves a screenshot of the open shelf.
param([int]$AppPid, [string]$Png)
. "$PSScriptRoot\tree.ps1"
$src = Get-Content "$PSScriptRoot\overlay-paste.ps1" -Raw
Add-Type -TypeDefinition ([regex]::Match($src, "(?s)@'\r?\n(.*?)\r?\n'@").Groups[1].Value)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing; Add-Type -Path "$PSScriptRoot\snapcore.cs"
$out = Join-Path $PSScriptRoot 'run'; Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$h = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$PSScriptRoot\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
function ReadTarget { for ($i = 0; $i -lt 10; $i++) { $t = Get-Content "$out\target-text.txt" -Raw -ErrorAction SilentlyContinue; if ($t) { return $t }; Start-Sleep -Milliseconds 100 }; '' }

$tag = Get-Random -Maximum 99999
foreach ($t in "one-$tag", "two-$tag", "three-$tag") { Set-Clipboard -Value $t; Start-Sleep -Milliseconds 700 }
[void][B]::Front($target); Start-Sleep -Milliseconds 250
if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys([uint16[]]@(0x12, 0x10, 0x56)) }
Start-Sleep -Milliseconds 900
[B]::Keys([uint16[]]@(0x27)); Start-Sleep -Milliseconds 400   # Right
$win = [B]::VisibleOf($pidSet)[0]; $r = New-Object B+RECT; [void][B]::GetWindowRect($win, [ref]$r)
$w = [Math]::Min(1800, $r.R - $r.L); $hh = $r.B - $r.T
$bmp = New-Object System.Drawing.Bitmap $w, $hh; $gr = [System.Drawing.Graphics]::FromImage($bmp); $dst = $gr.GetHdc(); $scr = [Snap]::GetDC([IntPtr]::Zero)
[void][Snap]::BitBlt($dst, 0, 0, $w, $hh, $scr, $r.L, $r.T, 0x40CC0020); [void][Snap]::ReleaseDC([IntPtr]::Zero, $scr); $gr.ReleaseHdc($dst); $bmp.Save($Png)
[B]::Keys([uint16[]]@(0x0D)); Start-Sleep -Milliseconds 1000
$txt = ReadTarget
"after Right+Enter target='$txt' -> expected two-$tag : $($txt -like "*two-$tag*")"
Stop-Process -Id $h.Id -ErrorAction SilentlyContinue
