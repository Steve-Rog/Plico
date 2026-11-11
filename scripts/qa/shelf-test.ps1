# Spike test for the bottom shelf: geometry, type-to-search, arrow navigation, paste.
param([int]$AppPid, [string]$Hotkey = 'alt+shift+v')
. "$PSScriptRoot\tree.ps1"
$src = Get-Content "$PSScriptRoot\overlay-paste.ps1" -Raw
Add-Type -TypeDefinition ([regex]::Match($src, "(?s)@'\r?\n(.*?)\r?\n'@").Groups[1].Value)
Add-Type -AssemblyName System.Windows.Forms

$vk = @{ alt = 0x12; ctrl = 0x11; shift = 0x10; c = 0x43; v = 0x56; enter = 0x0D; esc = 0x1B; right = 0x27 }
$combo = [uint16[]]($Hotkey.Split('+') | ForEach-Object { $vk[$_] })
function Tap([int]$k) { [B]::Keys([uint16[]]@($k)); Start-Sleep -Milliseconds 60 }
function TypeWord([string]$w) { foreach ($ch in $w.ToUpper().ToCharArray()) { Tap ([int][char]$ch) } }

$out = Join-Path $PSScriptRoot 'run'; New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$hostProc = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$PSScriptRoot\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
function TargetText { Start-Sleep -Milliseconds 300; (Get-Content "$out\target-text.txt" -Raw -ErrorAction SilentlyContinue) ?? '' }
function ClearTarget { Stop-Process -Id $script:hostProc.Id -ErrorAction SilentlyContinue }

$tag = Get-Random -Maximum 99999
foreach ($t in "alpha-$tag", "beta-$tag", "gamma-$tag") { Set-Clipboard -Value $t; Start-Sleep -Milliseconds 700 }

function OpenShelf {
  if (-not [B]::Front($target)) { throw 'target not foreground' }
  Start-Sleep -Milliseconds 250
  if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys($combo) } else { "  (shelf was already open)" }
  Start-Sleep -Milliseconds 700
}
function FgIsTarget { [B]::GetForegroundWindow() -eq $target }

# 1. Geometry
OpenShelf
$wins = [B]::VisibleOf($pidSet)
$r = New-Object B+RECT; [void][B]::GetWindowRect($wins[0], [ref]$r)
$scr = [System.Windows.Forms.Screen]::FromPoint([System.Windows.Forms.Cursor]::Position).WorkingArea
"geometry: window L=$($r.L) T=$($r.T) R=$($r.R) B=$($r.B) (w=$($r.R-$r.L) h=$($r.B-$r.T)) | workArea L=$($scr.Left) T=$($scr.Top) R=$($scr.Right) B=$($scr.Bottom)"
"focus stays on target after open: $(FgIsTarget)"

# 2. Type-to-search + Enter
$before = TargetText
TypeWord 'beta'; Start-Sleep -Milliseconds 700
"focus stays on target while typing: $(FgIsTarget)"
"letters leaked into target while typing: $((TargetText) -ne $before)"
Tap $vk.enter; Start-Sleep -Milliseconds 900
$txt = TargetText
"after search+Enter target='$txt' -> expected beta-$tag : $($txt -like "*beta-$tag*")"

# 3. Arrow navigation: newest is now beta (re-copied by paste), so Right -> next item
OpenShelf
Tap $vk.right; Start-Sleep -Milliseconds 300
Tap $vk.enter; Start-Sleep -Milliseconds 900
$txt2 = TargetText
"after Right+Enter target='$txt2'"

ClearTarget
