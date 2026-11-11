# Multi-select check (keyboard): put three known texts on the clipboard (newest first), open the shelf,
# extend the selection with Shift+Right twice, press Enter and compare what the paste target received.
# Run with the PC idle: it simulates keys. Needs the release build running.
# Pass the PID from Get-Process Plico: Start-Process returns a launcher PID, not the real one.
# Mouse clicks cannot be tested here: the app runs elevated and Windows (UIPI) drops injected clicks
# coming from a non-elevated shell. Ctrl/Shift+click has to be checked by hand.
param([int]$AppPid, [string]$ShotPng)
. "$PSScriptRoot\tree.ps1"
$src = Get-Content "$PSScriptRoot\overlay-paste.ps1" -Raw
Add-Type -TypeDefinition ([regex]::Match($src, "(?s)@'\r?\n(.*?)\r?\n'@").Groups[1].Value)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
# Keep the cursor off the shelf: hovering a card highlights it and would change the selection start.
[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point(10, 10)
$pidSet = [System.Collections.Generic.HashSet[uint32]]::new(); foreach ($p in (Get-TreePids $AppPid)) { [void]$pidSet.Add([uint32]$p) }
$out = Join-Path $PSScriptRoot 'run'; New-Item -ItemType Directory -Force $out | Out-Null; Remove-Item "$out\target-*.txt" -ErrorAction SilentlyContinue
$h = Start-Process pwsh -ArgumentList '-NoProfile','-File',"$PSScriptRoot\target-host.ps1",'-OutDir',$out -PassThru
while (-not (Test-Path "$out\target-hwnd.txt")) { Start-Sleep -Milliseconds 100 }
$target = [IntPtr][long](Get-Content "$out\target-hwnd.txt")
function ReadTarget { Start-Sleep -Milliseconds 1500; ((Get-Content "$out\target-text.txt" -Raw -ErrorAction SilentlyContinue) -replace "`r`n", "`n") }
function OpenShelf { [void][B]::Front($target); Start-Sleep -Milliseconds 300; if ([B]::VisibleOf($pidSet).Count -eq 0) { [B]::Keys([uint16[]]@(0x12, 0x10, 0x56)) }; Start-Sleep -Milliseconds 1200 }
function Run([int]$extra, [string]$name) {
  OpenShelf
  if ([B]::VisibleOf($pidSet).Count -eq 0) { "$name ABORT: shelf not visible, no keys sent"; return }
  for ($i = 0; $i -lt $extra; $i++) { [B]::Keys([uint16[]]@(0x10, 0x27)); Start-Sleep -Milliseconds 500 }   # Shift+Right
  if ($ShotPng -and $extra -eq 2) {
    $shelf = [B]::VisibleOf($pidSet) | Select-Object -First 1; $r = New-Object B+RECT; [void][B]::GetWindowRect($shelf, [ref]$r)
    $fb = New-Object System.Drawing.Bitmap ([Math]::Min(1700, $r.R - $r.L)), ($r.B - $r.T); $fg = [System.Drawing.Graphics]::FromImage($fb)
    $fg.CopyFromScreen($r.L, $r.T, 0, 0, $fb.Size); $fb.Save($ShotPng)
  }
  [B]::Keys([uint16[]]@(0x0D))                                                                              # Enter
  return $true
}

$tag = Get-Random -Maximum 99999
$texts = @("multi-A-$tag", "multi-B-$tag", "multi-C-$tag")
foreach ($t in $texts) { Set-Clipboard -Value $t; Start-Sleep -Milliseconds 1000 }

# Newest first: card 1 = C, 2 = B, 3 = A.
if (Run 2 'three') {
  $got = ReadTarget; $expected = "$($texts[2])`n$($texts[1])`n$($texts[0])"
  "three cards: expected [$($expected -replace "`n",'|')] got [$($got -replace "`n",'|')] ok=$($got -eq $expected)"
}
if ([B]::VisibleOf($pidSet).Count -gt 0) { [B]::Keys([uint16[]]@(0x1B)); Start-Sleep -Milliseconds 400 }

# Selection must not survive a close: Esc clears it first, then a plain Enter pastes one card.
OpenShelf
if ([B]::VisibleOf($pidSet).Count -gt 0) {
  $before = ReadTarget
  [B]::Keys([uint16[]]@(0x10, 0x27)); Start-Sleep -Milliseconds 500
  [B]::Keys([uint16[]]@(0x1B)); Start-Sleep -Milliseconds 500          # Esc: clears the multi-selection
  [B]::Keys([uint16[]]@(0x0D))                                          # Enter: single paste of the highlighted card
  $got = (ReadTarget).Substring($before.Length)
  "esc clears selection: pasted one card [$($got -replace "`n",'|')] ok=$($got -notmatch "`n" -and $got -ne '')"
}
if ([B]::VisibleOf($pidSet).Count -gt 0) { [B]::Keys([uint16[]]@(0x1B)); Start-Sleep -Milliseconds 400 }
Stop-Process -Id $h.Id -Force -ErrorAction SilentlyContinue
