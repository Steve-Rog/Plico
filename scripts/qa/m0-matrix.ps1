# M0 compatibility matrix: pastes one rich (HTML + text) item from the shelf into fresh windows of
# common apps, with Enter (rich) and Shift+Enter (plain), and checks that the target keeps focus.
# Opens only new windows / documents and closes them after; deletes the test item from history.
# Sends real keys for a few minutes: nobody should type meanwhile. PowerShell 7, Windows.
# Usage: pwsh -File scripts/qa/m0-matrix.ps1 -Apps notepad,chrome,edge,vscode,word,excel,terminal
param(
  [string[]]$Apps = @('notepad', 'chrome', 'edge', 'vscode', 'word', 'excel', 'terminal'),
  [string]$Work = (Join-Path $env:TEMP 'plico-m0'),
  # Leave the test item in history, e.g. on a throwaway dev data dir that is deleted after.
  [switch]$KeepItem
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class M0 {
  [DllImport("user32")] public static extern void keybd_event(byte vk, byte s, uint f, IntPtr e);
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  public static string Title(IntPtr h) { var s = new StringBuilder(512); GetWindowText(h, s, 512); return s.ToString(); }
}
'@
New-Item -ItemType Directory -Force $Work | Out-Null
$tag = 'PLICOM0' + (Get-Random -Minimum 1000 -Maximum 9999)
$A = [System.Windows.Automation.AutomationElement]
$results = [System.Collections.Generic.List[object]]::new()

function Key([int[]]$codes) {
  foreach ($c in $codes) { [M0]::keybd_event([byte]$c, 0, 0, [IntPtr]::Zero); Start-Sleep -Milliseconds 25 }
  [array]::Reverse($codes)
  foreach ($c in $codes) { [M0]::keybd_event([byte]$c, 0, 2, [IntPtr]::Zero); Start-Sleep -Milliseconds 25 }
  Start-Sleep -Milliseconds 120
}
function TypeText([string]$text) { foreach ($ch in $text.ToUpper().ToCharArray()) { Key @([int][char]$ch) } }
[M0]::SetProcessDPIAware() | Out-Null

# Clicks the middle of an element (a page area that must take the caret).
function ClickIn($el) {
  $b = $el.Current.BoundingRectangle
  [M0]::SetCursorPos([int]($b.X + $b.Width / 2), [int]($b.Y + $b.Height / 2)) | Out-Null
  Start-Sleep -Milliseconds 100
  [M0]::mouse_event(0x2, 0, 0, 0, [IntPtr]::Zero); [M0]::mouse_event(0x4, 0, 0, 0, [IntPtr]::Zero)
  Start-Sleep -Milliseconds 300
}
function Focus([IntPtr]$h) {
  [M0]::ShowWindow($h, 9) | Out-Null
  Key @(0x12)   # an Alt tap lifts the foreground lock for SetForegroundWindow
  [M0]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 500
  return ([M0]::GetForegroundWindow() -eq $h)
}
function WaitWindow([scriptblock]$match, [int]$seconds = 20) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $deadline) {
    foreach ($w in $A::RootElement.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition)) {
      if (& $match $w) { return $w }
    }
    Start-Sleep -Milliseconds 300
  }
  return $null
}
function OpenShelf { Key @(0x12, 0x10, 0x56); Start-Sleep -Milliseconds 800 }

# One rich item: bold HTML plus its plain text.
$html = "<b>$tag bold</b>"
$body = "<html><body><!--StartFragment-->$html<!--EndFragment--></body></html>"
$header = "Version:0.9`r`nStartHTML:{0:D8}`r`nEndHTML:{1:D8}`r`nStartFragment:{2:D8}`r`nEndFragment:{3:D8}`r`n"
$headLen = ($header -f 0, 0, 0, 0).Length
$fragStart = $headLen + $body.IndexOf($html)
$cf = ($header -f $headLen, ($headLen + $body.Length), $fragStart, ($fragStart + $html.Length)) + $body
$saved = $null
if ([System.Windows.Forms.Clipboard]::ContainsText()) { $saved = [System.Windows.Forms.Clipboard]::GetText() }
$data = New-Object System.Windows.Forms.DataObject
$data.SetText("$tag bold"); $data.SetData('HTML Format', $cf)
[System.Windows.Forms.Clipboard]::SetDataObject($data, $true)
Start-Sleep -Milliseconds 1200

# Every key that could reach another app is sent only while the target is in front: when it is
# not, the shelf is closed and the app is skipped (a stray Enter or Ctrl+W could send a chat
# message or close a tab of the user).
function OnTarget([IntPtr]$target) { return ([M0]::GetForegroundWindow() -eq $target) }
function PasteBoth([IntPtr]$target, [scriptblock]$read, [scriptblock]$between) {
  $row = [ordered]@{ focus = $false; rich = $null; plain = $null }
  if (-not (OnTarget $target)) { throw "target not in front before opening the shelf" }
  OpenShelf
  if (-not (OnTarget $target)) { Key @(0x1B); throw "target lost the foreground with the shelf open" }
  $row.focus = $true
  Key @(0x0D); Start-Sleep -Milliseconds 900
  $row.rich = & $read
  if (-not (OnTarget $target)) { throw "target lost the foreground after the paste" }
  if ($between) { & $between }
  if (-not (OnTarget $target)) { throw "target not in front before the plain paste" }
  OpenShelf
  if (-not (OnTarget $target)) { Key @(0x1B); throw "target lost the foreground with the shelf open" }
  Key @(0x10, 0x0D); Start-Sleep -Milliseconds 900
  $row.plain = & $read
  return $row
}
# Closes a test window by its own handle, never with a shortcut sent to whatever is in front.
function CloseWindow($w) {
  try { $w.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern).Close() } catch { }
}

foreach ($app in $Apps) {
  $r = [ordered]@{ app = $app; opened = $false; focus = $null; rich = ''; plain = ''; note = '' }
  $w = $null
  try {
    switch ($app) {
      'notepad' {
        $before = @(Get-Process Notepad -ErrorAction SilentlyContinue | ForEach-Object Id)
        Start-Process notepad.exe
        $w = WaitWindow { param($e) $e.Current.ClassName -eq 'Notepad' -and $e.Current.Name -match 'Untitled|Senza titolo' }
        $h = [IntPtr]$w.Current.NativeWindowHandle; $r.opened = Focus $h
        $doc = { ($w.FindFirst('Descendants', (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Document)))).GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern).DocumentRange.GetText(-1) }
        $row = PasteBoth $h $doc { if (OnTarget $h) { Key @(0x0D) } }
        $r.focus = $row.focus; $r.rich = $row.rich; $r.plain = $row.plain
        if (OnTarget $h) { Key @(0x11, 0x41); Key @(0x2E); Start-Sleep -Milliseconds 300 }
        CloseWindow $w
      }
      { $_ -in 'chrome', 'edge' } {
        $page = Join-Path $Work "m0-$app.html"
        Set-Content $page '<!doctype html><title>M0 ready</title><textarea id=t></textarea><div id=r contenteditable style="position:fixed;inset:60px 0 0 0;border:1px solid #888"></div><script>const t=document.getElementById("t"),r=document.getElementById("r");function u(){document.title="T["+t.value+"] R["+r.innerHTML+"]"}t.addEventListener("input",u);r.addEventListener("input",u);r.focus();</script>'
        $exe = if ($app -eq 'chrome') { 'C:\Program Files\Google\Chrome\Application\chrome.exe' } else { 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe' }
        Start-Process $exe -ArgumentList '--new-window', ([Uri]$page).AbsoluteUri
        $w = WaitWindow { param($e) $e.Current.Name -like 'M0 ready*' }
        $h = [IntPtr]$w.Current.NativeWindowHandle; $r.opened = Focus $h
        $doc = $w.FindFirst('Descendants', (New-Object System.Windows.Automation.PropertyCondition($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Document)))
        ClickIn $doc
        $read = { [M0]::Title($h) }
        $row = PasteBoth $h $read { if (OnTarget $h) { Key @(0x0D) } }
        $r.focus = $row.focus; $r.rich = $row.rich; $r.plain = $row.plain
        CloseWindow $w
      }
      'vscode' {
        $file = Join-Path $Work 'm0-vscode.txt'; Set-Content $file '' -NoNewline
        Start-Process "$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe" -ArgumentList '--new-window', $file
        $w = WaitWindow { param($e) $e.Current.Name -like 'm0-vscode.txt*' } 40
        $h = [IntPtr]$w.Current.NativeWindowHandle; $r.opened = Focus $h; Start-Sleep 1
        $read = { if (OnTarget $h) { Key @(0x11, 0x53) }; Start-Sleep -Milliseconds 1500; Get-Content $file -Raw }
        $row = PasteBoth $h $read { if (OnTarget $h) { Key @(0x0D) } }
        $r.focus = $row.focus; $r.rich = $row.rich; $r.plain = $row.plain
        CloseWindow $w
      }
      'word' {
        $word = New-Object -ComObject Word.Application; $word.Visible = $true
        $doc = $word.Documents.Add(); Start-Sleep 2
        $w = WaitWindow { param($e) $e.Current.ClassName -eq 'OpusApp' }
        $h = [IntPtr]$w.Current.NativeWindowHandle; $r.opened = Focus $h
        $read = { (@(foreach ($p in $doc.Paragraphs) { $t = $p.Range.Text.Trim(); if ($t) { "[$t] bold=$($p.Range.Bold)" } }) -join ' ; ') }
        $row = PasteBoth $h $read { if (OnTarget $h) { Key @(0x0D) } }
        $r.focus = $row.focus; $r.rich = $row.rich; $r.plain = $row.plain
        $doc.Close([ref]0); $word.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($word)
      }
      'excel' {
        $xl = New-Object -ComObject Excel.Application; $xl.Visible = $true
        $wb = $xl.Workbooks.Add(); $ws = $wb.Worksheets.Item(1); $ws.Range('A1').Select(); Start-Sleep 2
        $w = WaitWindow { param($e) $e.Current.ClassName -eq 'XLMAIN' }
        $h = [IntPtr]$w.Current.NativeWindowHandle; $r.opened = Focus $h
        $read = { $c = $xl.ActiveCell; "A1=[$($ws.Range('A1').Text)] bold=$($ws.Range('A1').Font.Bold) A3=[$($ws.Range('A3').Text)] bold=$($ws.Range('A3').Font.Bold)" }
        $row = PasteBoth $h $read { $ws.Range('A3').Select() }
        $r.focus = $row.focus; $r.rich = $row.rich; $r.plain = $row.plain
        $wb.Close($false); $xl.Quit(); [void][Runtime.InteropServices.Marshal]::ReleaseComObject($xl)
      }
      'terminal' {
        Start-Process wt.exe -ArgumentList '-w', 'new', '--title', 'PlicoM0', 'pwsh', '-NoProfile', '-NoLogo'
        $w = WaitWindow { param($e) $e.Current.Name -eq 'PlicoM0' -and $e.Current.ClassName -eq 'CASCADIA_HOSTING_WINDOW_CLASS' }
        $h = [IntPtr]$w.Current.NativeWindowHandle; $r.opened = Focus $h; Start-Sleep 1
        $read = { $t = $w.FindFirst('Descendants', (New-Object System.Windows.Automation.PropertyCondition($A::ClassNameProperty, 'TermControl'))); $t.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern).DocumentRange.GetText(-1).Trim() }
        $row = PasteBoth $h $read { if (OnTarget $h) { Key @(0x20) } }
        $r.focus = $row.focus; $r.rich = ($row.rich -split "`n" | Select-String $tag | Select-Object -Last 1); $r.plain = ($row.plain -split "`n" | Select-String $tag | Select-Object -Last 1)
        CloseWindow $w
      }
    }
  } catch {
    $r.note = "skipped: $($_.Exception.Message)"
    if ($w) { CloseWindow $w }
  }
  $results.Add([pscustomobject]$r)
  Start-Sleep 1
}

# Remove the test items from history: search the tag, delete (Ctrl+Delete), close the shelf.
if (-not $KeepItem) {
OpenShelf; TypeText $tag; Start-Sleep -Milliseconds 800
for ($i = 0; $i -lt 3; $i++) { Key @(0x11, 0x2E); Start-Sleep -Milliseconds 500 }
Key @(0x1B); Key @(0x1B); Key @(0x1B)
}
if ($null -ne $saved) { [System.Windows.Forms.Clipboard]::SetText($saved) }

"tag $tag"
$results | Format-List
