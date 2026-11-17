# Checks the mouse and the shelf selection:
# A. cursor parked over the 4th card before the shelf opens, never moved: Enter pastes the 1st card.
# B. then the mouse really moves onto the 3rd card: Enter pastes the 3rd card.
# Assumes the shelf on the primary monitor at 100% scale (cards ~320 px wide). Run with the PC idle:
# it sends keys and moves the mouse. Pass the PID from Get-Process Plico.
param([int]$AppPid, [string]$Qa = $PSScriptRoot)
. "$Qa\tree.ps1"
$src = Get-Content "$Qa\overlay-paste.ps1" -Raw
Add-Type -TypeDefinition ([regex]::Match($src, "(?s)@'\r?\n(.*?)\r?\n'@").Groups[1].Value)
Add-Type -Namespace Hv -Name Cur -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);'

$combo = [uint16[]]@(0x12, 0x10, 0x56)
$out = Join-Path $Qa 'run'; New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$hostProc = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$Qa\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
function Text { (Get-Content "$out\target-text.txt" -Raw -ErrorAction SilentlyContinue) ?? '' }
function Open { [void][B]::Front($target); Start-Sleep -Milliseconds 250; if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys($combo) }; Start-Sleep -Milliseconds 900 }

$tag = Get-Random -Maximum 99999
$texts = "c1-$tag", "c2-$tag", "c3-$tag", "c4-$tag", "c5-$tag"
foreach ($t in $texts) { Set-Clipboard -Value $t; Start-Sleep -Milliseconds 700 }
# Newest first on the shelf: c5, c4, c3, c2, c1.

try {
  # The shelf spans the primary monitor's bottom; park the cursor over the 4th card.
  [void][Hv.Cur]::SetCursorPos(992, 955)
  Start-Sleep -Milliseconds 300
  Open
  $len = (Text).Length; [B]::Keys([uint16[]]@(0x0D)); Start-Sleep -Milliseconds 1000
  $a = (Text).Substring($len)
  "A still cursor over the 4th card, Enter -> '$a' expected c5-$tag : $($a -eq "c5-$tag")"

  Open
  # Real movement onto the 3rd card (about x 650): several steps.
  foreach ($x in 900, 820, 740, 660, 650) { [void][Hv.Cur]::SetCursorPos($x, 955); Start-Sleep -Milliseconds 40 }
  Start-Sleep -Milliseconds 300
  $len = (Text).Length; [B]::Keys([uint16[]]@(0x0D)); Start-Sleep -Milliseconds 1000
  $b = (Text).Substring($len)
  "B mouse moved onto a card, Enter -> '$b' (the card under the cursor, not c5): $($b -ne "c5-$tag" -and $b -like "c*-$tag")"
} finally {
  [void][Hv.Cur]::SetCursorPos(471, 258)
  Stop-Process -Id $hostProc.Id -ErrorAction SilentlyContinue
}
