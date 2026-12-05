# Put the deck's JieLi chip into its USB update mode (UBOOT) without writing anything to it.
# The helper board (ESP32-C6 or another 3.3 V board) must run jieli_usbkey\jieli_usbkey.ino.
# This script pings the board, prompts you to unplug the deck, starts key transmission, counts down
# when to plug back in, and watches for the "BD19 UBOOT1.00" drive (USB 4C4A:3442).
#
# Fait entrer la puce JieLi du deck dans son mode de mise à jour USB (UBOOT), sans rien y écrire.
# La carte (ESP32-C6 ou autre carte 3,3 V) doit avoir le sketch jieli_usbkey\jieli_usbkey.ino.
# Le script vérifie la carte, fait débrancher le deck, lance l'envoi de la clé, annonce le moment de rebrancher
# et surveille l'apparition du disque « BD19 UBOOT1.00 » (USB 4C4A:3442).
#
# Usage / Utilisation : .\usbkey.ps1 -EspPort COM3 [-Seconds 6] [-HalfUs 10] [-Swap] [-PlugDelay 3]
#   -Swap : D+ and D- wired reversed (software swap) / D+ et D- câblées à l'envers (inversion par logiciel)
param(
    [Parameter(Mandatory = $true)][string]$EspPort,
    [int]$Seconds = 6,
    [int]$HalfUs = 10,
    [switch]$Swap,
    [int]$WatchSeconds = 25,
    [int]$PlugDelay = 3
)
$ErrorActionPreference = "Stop"

function Get-UsbIds {
    Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match '^USB\\VID_' } |
        ForEach-Object { "{0}|{1}" -f $_.InstanceId, $_.FriendlyName }
}

function Open-Esp {
    # Two attempts: the second resets the ESP32 via RTS first (if wedged). Nothing is written.
    # Deux tentatives : la seconde redémarre d'abord l'ESP32 par la ligne RTS (programme figé). Rien n'est écrit.
    foreach ($reset in $false, $true) {
        $p = New-Object System.IO.Ports.SerialPort $EspPort, 115200
        $p.NewLine = "`n"
        $p.ReadTimeout = 200
        $p.WriteTimeout = 300
        $p.DtrEnable = $false
        $p.RtsEnable = $false
        try { $p.Open() } catch { return $null }
        if ($reset) {
            $p.RtsEnable = $true; Start-Sleep -Milliseconds 100; $p.RtsEnable = $false
            Start-Sleep -Milliseconds 1500
            try { $null = $p.ReadExisting() } catch {}
        }
        for ($i = 0; $i -lt 8; $i++) {
            try { $p.WriteLine("PING") } catch {}
            $t = (Get-Date).AddMilliseconds(400)
            while ((Get-Date) -lt $t) {
                try { if ($p.ReadLine() -match 'PONG') { return $p } } catch {}
            }
        }
        try { $p.Close() } catch {}
    }
    return $null
}

# 0. Ensure the ESP32 responds before touching the deck / L'ESP32 doit répondre avant de toucher au deck.
Write-Host "0. Vérification de l'ESP32 sur $EspPort..."
$port = Open-Esp
if (-not $port) { Write-Host "   Pas de réponse : sketch jieli_usbkey absent, mauvais port, ou carte figée (débranche/rebranche-la)." -ForegroundColor Red; exit 1 }
$port.Close()
$mode = if ($Swap) { "D+/D- INVERSÉS" } else { "D+ = GPIO18, D- = GPIO19" }
Write-Host "   Carte prête. Réglages : $Seconds s, demi-période $HalfUs µs, $mode." -ForegroundColor Green

Write-Host "1. Débranche SEULEMENT le connecteur USB-C du deck (l'ESP32 et le reste du câble restent branchés)."
Read-Host  "   Appuie sur Entrée quand c'est fait"
$before = @(Get-UsbIds)
$port = Open-Esp
if (-not $port) { Write-Host "   L'ESP32 ne répond plus : il doit rester branché sur le PC. Rebranche-le et relance." -ForegroundColor Red; exit 1 }
try {
    Write-Host "2. Envoi de la clé : attends le signal « BRANCHE MAINTENANT » ($PlugDelay s), puis rebranche le USB-C du deck." -ForegroundColor Yellow
    $port.DiscardInBuffer()
    $port.WriteLine(("GO {0} {1} {2}" -f $Seconds, $HalfUs, [int][bool]$Swap))
    $found = $null; $envoiAt = $null; $announced = $false; $lastLeft = $null; $done = $false
    $deadline = (Get-Date).AddSeconds($WatchSeconds)
    while ((Get-Date) -lt $deadline -and -not $found) {
        try {
            while ($true) {
                $l = $port.ReadLine().TrimEnd("`r")
                Write-Host "   [ESP32] $l"
                if ($l -match 'ENVOI' -and -not $envoiAt) { $envoiAt = Get-Date }
                if ($l -match 'TERMINE') { $done = $true }
            }
        } catch [TimeoutException] {}
        if ($envoiAt -and -not $announced -and -not $done) {
            $left = [math]::Ceiling($PlugDelay - ((Get-Date) - $envoiAt).TotalSeconds)
            if ($left -le 0) { Write-Host "   >>> BRANCHE LE USB-C DU DECK MAINTENANT <<<" -ForegroundColor Green; $announced = $true }
            elseif ($left -ne $lastLeft) { Write-Host "   ... attends $left s" -ForegroundColor Yellow; $lastLeft = $left }
        }
        $new = @(Get-UsbIds) | Where-Object { $before -notcontains $_ }
        $uboot = $new | Where-Object { $_ -match 'VID_4C4A|UBOOT' }
        if ($uboot) { $found = $uboot }
    }
    Start-Sleep -Milliseconds 500
    try { while ($true) { Write-Host "   [ESP32] $($port.ReadLine().TrimEnd("`r"))" } } catch [TimeoutException] {}
} finally {
    $port.Close()
}

$new = @(Get-UsbIds) | Where-Object { $before -notcontains $_ }
if ($found) {
    Write-Host "`nRÉUSSI : la puce est en mode de mise à jour USB :" -ForegroundColor Green
    $found | ForEach-Object { Write-Host "   $_" }
} else {
    Write-Host "`nPas de périphérique UBOOT détecté." -ForegroundColor Red
    if ($new) { Write-Host "Nouveaux périphériques vus :"; $new | ForEach-Object { Write-Host "   $_" } }
    Write-Host "Le deck a sans doute démarré normalement : rien n'a été modifié."
}
