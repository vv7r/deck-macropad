# Step 2: read-only backup of the deck's flash, JieLi BD19 chip in UBOOT1.00 mode.
# Beforehand: .\..\usbkey\usbkey.ps1 -EspPort COM3 -BitBang -Seconds 6  (keep the deck plugged in afterwards).
# Usage: .\dump.ps1        (requests administrator privileges, required for raw drive access)
#
# Étape 2 : sauvegarde (lecture seule) de la flash du deck, puce JieLi BD19 en mode UBOOT1.00.
# Avant : .\..\usbkey\usbkey.ps1 -EspPort COM3 -BitBang -Seconds 6  (le deck doit rester branché ensuite).
# Usage : .\dump.ps1        (demande les droits administrateur, nécessaires pour parler au disque)
param([string]$Size)
$ErrorActionPreference = "Stop"

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    $a = "-NoExit -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    if ($Size) { $a += " -Size $Size" }
    Start-Process powershell -Verb RunAs -ArgumentList $a
    Write-Host "Une fenêtre administrateur s'est ouverte pour la sauvegarde."
    return
}

# Drive letter of "BD19 UBOOT1.00" (never the Edifier speakers' "BR17")
# Lettre du disque « BD19 UBOOT1.00 » (jamais le « BR17 » des enceintes Edifier)
$wpd = @(Get-PnpDevice -PresentOnly -Class WPD | Where-Object { $_.InstanceId -match 'VEN_BD19&PROD_UBOOT1\.00' })
if ($wpd.Count -ne 1 -or $wpd[0].FriendlyName -notmatch '^([A-Z]):') {
    Write-Host "Disque « BD19 UBOOT1.00 » introuvable : lance d'abord usbkey.ps1 (le deck doit être en mode UBOOT)." -ForegroundColor Red
    return
}
$drive = $Matches[1] + ":"
Write-Host "Disque du deck : $drive (BD19 UBOOT1.00). Ne l'ouvre pas et refuse tout formatage proposé par Windows."

$here = $PSScriptRoot
$out = Join-Path (Split-Path (Split-Path $here)) "hardware\deck-firmware-backup"
$pyArgs = @("$here\deck_dump.py", "--tool", "$here\jl-uboot-tool", "--drive", $drive, "--out", $out)
if ($Size) { $pyArgs += @("--size", $Size) }
& python @pyArgs
if ($LASTEXITCODE -eq 0) { Write-Host "`nSauvegarde dans $out" -ForegroundColor Green }
else { Write-Host "`nÉchec (code $LASTEXITCODE) : rien n'a été écrit dans le deck. Débranche-le pour le remettre en marche normale." -ForegroundColor Red }