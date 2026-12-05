# Build the deck firmware: copies deck_app.c into the SDK (replacing the "idle" app) then compiles.
# DOES NOT FLASH. Flash with ..\testfw\flash_testfw.ps1 (deck in UBOOT mode, see ..\usbkey).
#   -LedsWithPc On   key LEDs turn off while the PC is off or asleep (default)
#   -LedsWithPc Off  key LEDs stay on even when the PC is off
#   Without -LedsWithPc, the script asks.
#
# Compile le firmware du deck : copie deck_app.c dans le SDK (à la place de l'appli « idle ») puis compile.
# NE FLASHE PAS. Flasher avec ..\testfw\flash_testfw.ps1 (deck en mode UBOOT, voir ..\usbkey).
#   -LedsWithPc On   les LED des touches s'éteignent quand le PC est éteint ou en veille (par défaut)
#   -LedsWithPc Off  les LED restent allumées même PC éteint
#   Sans -LedsWithPc, le script pose la question.
param([ValidateSet("On", "Off")][string]$LedsWithPc)
$ErrorActionPreference = "Stop"
$sdk = Join-Path $PSScriptRoot "..\sdk\fw-AC63_BT_SDK" | Resolve-Path

if (-not $LedsWithPc) {
    $fr = (Get-UICulture).TwoLetterISOLanguageName -eq "fr"
    $q = if ($fr) { "Éteindre les LED des touches quand le PC est éteint ou en veille ? [O/n] " }
         else { "Turn the key LEDs off while the PC is off or asleep? [Y/n] " }
    $a = (Read-Host $q).Trim().ToLower()
    $LedsWithPc = if ($a -in @("n", "non", "no")) { "Off" } else { "On" }
}
$flag = if ($LedsWithPc -eq "On") { 1 } else { 0 }
Write-Host ("DECK_LEDS_OFF_WITH_PC = {0}" -f $flag)

# The option goes first in the copied source; deck_app.c keeps its own default.
# L'option est placée en tête de la source copiée ; deck_app.c garde sa valeur par défaut.
$src = [IO.File]::ReadAllText((Join-Path $PSScriptRoot "deck_app.c"))
$out = "#define DECK_LEDS_OFF_WITH_PC $flag`n" + $src
[IO.File]::WriteAllText("$sdk\apps\hid\examples\idle\app_idle.c", $out, (New-Object Text.UTF8Encoding $false))

& (Join-Path $PSScriptRoot "..\testfw\build_testfw.ps1")
$ErrorActionPreference = "Continue"
# The SDK patch keeps the plain deck_app.c, whatever the option / Le patch du SDK garde deck_app.c tel quel, quelle que soit l'option
[IO.File]::WriteAllText("$sdk\apps\hid\examples\idle\app_idle.c", $src, (New-Object Text.UTF8Encoding $false))
& git -C $sdk diff -- apps 2>$null | Out-File -Encoding utf8 (Join-Path $PSScriptRoot "sdk_changes.patch")
