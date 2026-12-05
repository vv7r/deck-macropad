# Mode de mise à jour USB de la puce du deck (JieLi AC6321A / BD19)

**Français** · [English](README.md)

But : faire entrer la puce du deck dans son **mode de mise à jour USB** (« UBOOT »), nécessaire pour la première
sauvegarde et le premier flash, tant que le deck tourne encore avec le firmware d'origine.
**Rien n'est écrit dans le deck.** Si ça ne marche pas, il redémarre normalement.

> [!TIP]
> **Assistant interactif tout-en-un recommandé (Windows, Linux, macOS)** : lance **`deck-tool.bat`** (Windows) ou **`./deck-tool.sh`** (Linux / macOS) à la racine du dépôt et choisis **`[A]`** (assistant guidé) ou **`[1]`** (*Entrer en mode mise à jour USB*).

Avec notre firmware maison installé, ce montage ne sert plus : l'appli (**Appareil → Redémarrer en mode mise à jour**) ou `deck-tool` (`[1]`) redémarre directement le deck en mode mise à jour via USB HID.

## Matériel
- Un **ESP32-C6** (ou une autre ESP32, ou une carte **3,3 V** compatible Arduino : RP2040, SAMD, STM32…).
  ⚠ Pas d'Arduino 5 V (Uno, Nano, Mega) : il mettrait 5 V sur les lignes de données USB.
- Le câble USB du deck, dont on dénude les fils de données (ou une carte de dérivation USB).
- 2 résistances d'environ **100 Ω** (47 à 220 Ω conviennent), des fils Dupont, un multimètre.

## Câblage et avertissement sur le port USB direct

![Câblage](../../docs/wiring-esp32.fr.svg)

```text
PC (port direct carte mère) ──USB-A──┬───────── câble du deck ─────────── USB-C ── deck
                                     │  rouge 5 V   : NE PAS TOUCHER
                                     │  vert  D+  ──[100 Ω]── GPIO18 (PIN_DPLUS)
                                     │  blanc D-  ──[100 Ω]── GPIO19 (PIN_DMINUS)
                                     │  noir  GND ──────────── GND
ESP32 ──USB── PC (un autre port que le deck)
```

- **Vérifie les fils au multimètre** : les couleurs ne sont pas toujours respectées. USB-A, vu de face, contacts
  en haut : 1 = 5 V, 2 = D-, 3 = D+, 4 = GND.
- Autres broches : changer `PIN_DPLUS` / `PIN_DMINUS` en haut du sketch.
- **Port USB en direct obligatoire (attention aux hubs internes !)** : branche le deck directement à l'arrière de la carte mère, jamais sur un hub externe. Attention : **certaines cartes mères et façades de boîtier passent une partie de leurs ports USB par un hub interne intégré** — si `BD19 UBOOT1.00` n'apparaît pas, **essaie d'autres ports USB un par un** !

## Programmer la carte (une fois)
Sketch : `jieli_usbkey/jieli_usbkey.ino` (réglages en haut du fichier, commentaires bilingues EN/FR).

- **IDE Arduino** : ajouter le cœur ESP32 d'Espressif
  (`https://raw.githubusercontent.com/espressif/arduino-esp32/gh-pages/package_esp32_index.json`), choisir la carte
  (ex. « ESP32C6 Dev Module », option **USB CDC On Boot : Enabled**), puis Téléverser.
- **arduino-cli** :
  ```powershell
  arduino-cli config add board_manager.additional_urls https://raw.githubusercontent.com/espressif/arduino-esp32/gh-pages/package_esp32_index.json
  arduino-cli core install esp32:esp32
  arduino-cli compile --fqbn esp32:esp32:esp32c6:CDCOnBoot=cdc --output-dir jieli_usbkey\build jieli_usbkey
  arduino-cli upload -p COM3 --fqbn esp32:esp32:esp32c6:CDCOnBoot=cdc --input-dir jieli_usbkey\build
  ```

Vérification : dans un moniteur série (115200 bauds), `PING` répond `PONG`.

## Procédure

### Option A — Assistant interactif multi-plateforme (Windows / Linux / macOS)
```bash
# Windows : .\deck-tool.bat
# Linux / macOS : ./deck-tool.sh
python3 hardware/deck_tool.py   # Choisir [A] ou [1]
```

### Option B — Script PowerShell autonome (Windows)
```powershell
.\hardware\usbkey\usbkey.ps1 -EspPort COM3
```

1. Le script vérifie la carte, puis demande de débrancher **seulement le USB-C côté deck** (la carte reste branchée).
2. Après Entrée, il lance l'envoi et compte 3 s : **rebrancher le USB-C du deck** au signal « BRANCHE MAINTENANT ».
3. La carte envoie la clé en boucle et vérifie D+ après chaque bit. Dès que la puce tire D+ vers le haut, elle
   relâche les deux lignes en quelques µs : la puce peut alors caler son horloge sur les SOF du PC.
4. Succès : périphérique **« BD19 UBOOT1.00 »** (`VID_4C4A&PID_3442`). Débrancher le deck le remet en marche normale.

Sans script : dans le moniteur série (`115200` bauds), `GO 6 10 0` (`GO 6 10 1` pour inverser `D+`/`D-`) envoie la clé pendant 6 s ; brancher le deck pendant ce temps.

⚠ Sous Windows, une lettre de lecteur est attribuée au disque UBOOT : **ne jamais l'ouvrir ni accepter de le formater**.
⚠ D'autres appareils JieLi (ex. enceintes Edifier G2000 : « BR17 DEVICE V1.00 ») apparaissent aussi comme disque :
ne jamais les confondre avec le deck (`BD19`).

## Références
- Signal : [kagaimiq/jielie — USB key](https://kagaimiq.github.io/jielie/isp/usb/usb-key.html)
- Montage d'origine : [Tom-Rfid/jieli-usbkey-unbrick](https://github.com/Tom-Rfid/jieli-usbkey-unbrick) (MIT)
- Étape suivante (lecture de la mémoire) : [kagaimiq/jl-uboot-tool](https://github.com/kagaimiq/jl-uboot-tool)
