# Converts crates/deck-app/assets/wordmark.png (made with tools/make_wordmark.html) into the raw RGBA
# file embedded in the app (wordmark.rgba, 246 x 81). Update the size in ui/mod.rs if it changes.
#
# Convertit crates/deck-app/assets/wordmark.png (créé avec tools/make_wordmark.html) en fichier RGBA brut
# intégré à l'appli (wordmark.rgba, 246 x 81). Mettre à jour la taille dans ui/mod.rs si elle change.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
$assets = Join-Path $PSScriptRoot "..\crates\deck-app\assets" | Resolve-Path
$bmp = [System.Drawing.Bitmap]::FromFile("$assets\wordmark.png")
$w = $bmp.Width; $h = $bmp.Height
$raw = New-Object byte[] ($w * $h * 4)
$i = 0
for ($y = 0; $y -lt $h; $y++) {
    for ($x = 0; $x -lt $w; $x++) {
        $c = $bmp.GetPixel($x, $y)
        $raw[$i] = $c.R; $raw[$i + 1] = $c.G; $raw[$i + 2] = $c.B; $raw[$i + 3] = $c.A
        $i += 4
    }
}
$bmp.Dispose()
[System.IO.File]::WriteAllBytes("$assets\wordmark.rgba", $raw)
"wordmark.rgba : $w x $h"
