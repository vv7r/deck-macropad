$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
# Regenerates crates/deck-app/assets (deck.ico, icon32/64.rgba, icon-256.png).
# Régénère crates/deck-app/assets (deck.ico, icon32/64.rgba, icon-256.png).
$out = Join-Path $PSScriptRoot "..\crates\deck-app\assets"
New-Item -ItemType Directory -Force $out | Out-Null

$fontName = if (Test-Path "$env:WINDIR\Fonts\SegoeIcons.ttf") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" }
$glyph = [string][char]0xECA5   # Tiles: same symbol as the app logo / Tuiles : même symbole que le logo de l'appli

function New-IconBitmap([int]$s) {
    $bmp = New-Object System.Drawing.Bitmap $s, $s, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.Clear([System.Drawing.Color]::Transparent)
    # Rounded square filled with the accent gradient (violet -> magenta -> cyan), like the logo in the app.
    # Carré arrondi rempli du dégradé d'accentuation (violet -> magenta -> cyan), comme le logo de la fenêtre.
    $r = [Math]::Max(2, [int]($s * 0.28))
    $rect = New-Object System.Drawing.RectangleF 0, 0, $s, $s
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = 2 * $r
    $path.AddArc($rect.X, $rect.Y, $d, $d, 180, 90)
    $path.AddArc($rect.Right - $d, $rect.Y, $d, $d, 270, 90)
    $path.AddArc($rect.Right - $d, $rect.Bottom - $d, $d, $d, 0, 90)
    $path.AddArc($rect.X, $rect.Bottom - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $grad = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, ([System.Drawing.Color]::Black), ([System.Drawing.Color]::Black), 35.0
    $blend = New-Object System.Drawing.Drawing2D.ColorBlend 3
    $blend.Colors = @([System.Drawing.Color]::FromArgb(255, 124, 58, 237), [System.Drawing.Color]::FromArgb(255, 192, 38, 211), [System.Drawing.Color]::FromArgb(255, 34, 211, 238))
    $blend.Positions = @([single]0.0, [single]0.5, [single]1.0)
    $grad.InterpolationColors = $blend
    $g.FillPath($grad, $path)
    # 3 x 2 white dots (the keys), same proportions as the logo drawn in the window (32 px grid).
    # Grille 3 x 2 de pastilles blanches (les touches), aux mêmes proportions que le logo de la fenêtre (grille 32 px).
    $k = $s / 32.0
    $white = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(235, 255, 255, 255))
    for ($row = 0; $row -lt 2; $row++) {
        for ($col = 0; $col -lt 3; $col++) {
            $x = (7.0 + $col * 6.6) * $k
            $y = (9.5 + $row * 7.0) * $k
            $w = 4.6 * $k
            $cr = [Math]::Max(1.0, 1.5 * $k) * 2
            $dot = New-Object System.Drawing.Drawing2D.GraphicsPath
            $dot.AddArc($x, $y, $cr, $cr, 180, 90)
            $dot.AddArc($x + $w - $cr, $y, $cr, $cr, 270, 90)
            $dot.AddArc($x + $w - $cr, $y + $w - $cr, $cr, $cr, 0, 90)
            $dot.AddArc($x, $y + $w - $cr, $cr, $cr, 90, 90)
            $dot.CloseFigure()
            $g.FillPath($white, $dot)
        }
    }
    $g.Dispose()
    return $bmp
}

function Get-Rgba($bmp) {
    $s = $bmp.Width
    $bytes = New-Object byte[] ($s * $s * 4)
    $i = 0
    for ($y = 0; $y -lt $s; $y++) { for ($x = 0; $x -lt $s; $x++) {
        $c = $bmp.GetPixel($x, $y)
        $bytes[$i] = $c.R; $bytes[$i + 1] = $c.G; $bytes[$i + 2] = $c.B; $bytes[$i + 3] = $c.A; $i += 4
    } }
    return ,$bytes
}

# .ico container with PNG entries / Conteneur .ico avec entrées PNG
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$pngs = @()
foreach ($s in $sizes) {
    $bmp = New-IconBitmap $s
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $pngs += ,($ms.ToArray())
    if ($s -eq 256) { $bmp.Save("$out\icon-256.png", [System.Drawing.Imaging.ImageFormat]::Png) }
    if ($s -eq 32 -or $s -eq 64) { [System.IO.File]::WriteAllBytes("$out\icon$s.rgba", (Get-Rgba $bmp)) }
    $bmp.Dispose()
}
$ico = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $ico
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($k = 0; $k -lt $sizes.Count; $k++) {
    $s = $sizes[$k]; $len = $pngs[$k].Length
    $dim = if ($s -ge 256) { 0 } else { $s }
    $w.Write([byte]$dim); $w.Write([byte]$dim); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([UInt16]1); $w.Write([UInt16]32); $w.Write([UInt32]$len); $w.Write([UInt32]$offset)
    $offset += $len
}
foreach ($p in $pngs) { $w.Write($p) }
$w.Flush()
[System.IO.File]::WriteAllBytes("$out\deck.ico", $ico.ToArray())
"font: $fontName"
Get-ChildItem $out | Select-Object Name, Length | Format-Table -AutoSize | Out-String
