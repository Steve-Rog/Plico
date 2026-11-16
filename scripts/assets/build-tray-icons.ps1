# Builds the Windows tray icons in src-tauri/assets/tray/ from the identity kit's glyph.
#
# Microsoft's guidance for notification-area icons: a transparent background, an exact size per
# display scale (16 px at 100% ... 64 px at 400%) and enough contrast on light and dark themes.
# So the tray uses the glyph of branding/plico/svg/plico-mark.svg without its tile and without
# the tail fade (drawn for the dark tile), cropped to its bounds:
# - dark-<px>.png: as in the logo (cream and coral), for a dark taskbar;
# - light-<px>.png: the cream ribbon in the tile's graphite, for a light taskbar.
#
# Windows only (Microsoft Edge renders the SVG, System.Drawing scales it). Run from the repo root:
#   pwsh -NoProfile -File scripts/assets/build-tray-icons.ps1
param([string]$Repo = (Get-Location).Path)

Add-Type -AssemblyName System.Drawing

$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$work = Join-Path ([IO.Path]::GetTempPath()) "plico-tray-icons-$PID"
$out = Join-Path $Repo 'src-tauri\assets\tray'
$sizes = 16, 20, 24, 32, 40, 48, 64

$svg = Get-Content (Join-Path $Repo 'branding\plico\svg\plico-mark.svg') -Raw
$svg = $svg -replace '(?s)<g id="ribbon-tail">.*?</g>', ''
$variants = [ordered]@{
  dark  = $svg
  light = ($svg -replace 'fill="url\(#cream\)"', 'fill="url(#tile)"' -replace '(?s)<path id="cream-edge"[^>]*/>', '')
}

New-Item -ItemType Directory -Force $work, $out | Out-Null
try {
  foreach ($name in $variants.Keys) {
    $html = Join-Path $work "$name.html"
    $png = Join-Path $work "$name-1024.png"
    Set-Content $html "<!doctype html><html><head><style>html,body{margin:0;background:transparent}svg{display:block;width:1024px;height:1024px}</style></head><body>$($variants[$name])</body></html>" -Encoding utf8

    $edgeArgs = @('--headless=new', '--disable-gpu', '--hide-scrollbars',
      '--default-background-color=00000000', '--window-size=1024,1024',
      "--user-data-dir=$work\edge-$name", "--screenshot=$png", ([Uri]$html).AbsoluteUri)
    Start-Process -FilePath $edge -ArgumentList $edgeArgs -Wait -WindowStyle Hidden
    # Headless Edge can return before the screenshot is on disk.
    for ($i = 0; -not (Test-Path $png) -and $i -lt 20; $i++) { Start-Sleep 1 }
    if (-not (Test-Path $png)) { throw "Edge did not render $name" }
    Start-Sleep 1

    $src = [System.Drawing.Bitmap]::FromFile($png)
    $minX = 1024; $minY = 1024; $maxX = 0; $maxY = 0
    for ($y = 0; $y -lt 1024; $y += 2) {
      for ($x = 0; $x -lt 1024; $x += 2) {
        if ($src.GetPixel($x, $y).A -le 8) { continue }
        $minX = [Math]::Min($minX, $x); $minY = [Math]::Min($minY, $y)
        $maxX = [Math]::Max($maxX, $x); $maxY = [Math]::Max($maxY, $y)
      }
    }
    # A square around the glyph, so its longer side fills the tray square.
    $side = [Math]::Max($maxX - $minX, $maxY - $minY) + 4
    $crop = New-Object System.Drawing.Rectangle ([int](($minX + $maxX - $side) / 2)), ([int](($minY + $maxY - $side) / 2)), $side, $side

    foreach ($px in $sizes) {
      $bmp = New-Object System.Drawing.Bitmap $px, $px, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
      $g = [System.Drawing.Graphics]::FromImage($bmp)
      $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'
      $g.SmoothingMode = 'HighQuality'; $g.CompositingQuality = 'HighQuality'
      $g.Clear([System.Drawing.Color]::Transparent)
      $g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $px, $px), $crop, [System.Drawing.GraphicsUnit]::Pixel)
      $g.Dispose()
      $bmp.Save((Join-Path $out "$name-$px.png"), [System.Drawing.Imaging.ImageFormat]::Png)
      $bmp.Dispose()
    }
    $src.Dispose()
    "built $name ($($sizes -join ', ') px)"
  }
} finally {
  Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
