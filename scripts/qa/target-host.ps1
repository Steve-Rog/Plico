# A small paste target: a topmost window with a multiline TextBox.
# Writes its HWND and the TextBox contents to files so the driver can check pastes.
param([string]$OutDir)
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form
$form.Text = 'Paste target (benchmark)'
$form.Width = 520; $form.Height = 220; $form.TopMost = $true
$form.StartPosition = 'Manual'; $form.Left = 60; $form.Top = 60
$tb = New-Object System.Windows.Forms.TextBox
$tb.Multiline = $true; $tb.Dock = 'Fill'
$form.Controls.Add($tb)
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 100
$timer.Add_Tick({ Set-Content -Path (Join-Path $OutDir 'target-text.txt') -Value $tb.Text -NoNewline })
$form.Add_Shown({
    Set-Content -Path (Join-Path $OutDir 'target-hwnd.txt') -Value ([string]$form.Handle.ToInt64())
    $tb.Focus() | Out-Null
    $timer.Start()
})
[System.Windows.Forms.Application]::Run($form)
