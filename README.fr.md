# Deck

<p align="center">
  <a href="../../releases"><img alt="release v1.4.0" src="https://img.shields.io/badge/release-v1.4.0-007ec6"></a>
  <img alt="platform Windows | Linux x64 | macOS arm64" src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20x64%20%7C%20macOS%20arm64-007ec6">
  <img alt="runtime none" src="https://img.shields.io/badge/runtime-none-2ea043">
  <img alt="built with Rust + egui" src="https://img.shields.io/badge/built%20with-Rust%20%2B%20egui-b7410e">
  <img alt="firmware v1.5" src="https://img.shields.io/badge/firmware-v1.5-8250df">
  <a href="LICENSE"><img alt="license MIT" src="https://img.shields.io/badge/license-MIT-007ec6"></a>
</p>

**Français** · [English](README.md) · [Journal des versions](CHANGELOG.md)

Contrôleur de bureau multi-plateforme (**Windows**, **Linux**, **macOS**) et firmware RGB sur mesure pour le macropad USB **1189:8840** (12 touches, 2 potentiomètres cliquables, LED RGB par touche). Remplace le logiciel d'origine par un exécutable léger écrit en Rust, et débloque en option des effets lumineux matériels avancés par touche sur les modèles équipés de la puce **JieLi AC6321A (`BD19`)**.

<p align="center">
  <img src="docs/product-1189-8840.jpg" alt="Macropad USB 1189:8840 — 12 touches et 2 potentiomètres" width="520">
</p>

- **Multi-plateforme** : versions natives pour **Windows** (`x64`), **Linux** (`x64`) et **macOS** (`Apple Silicon`).
- **Interface et outils bilingues** : Français & Anglais (détection automatique de la langue du système ou choix manuel dans les Paramètres).
- **Empreinte minimale** : tourne en tâche de fond sous forme d'un démon ultra-léger dans la zone de notification (**~3 Mo de RAM privée sous Windows**, **0 % CPU au repos**, aucun contexte OpenGL/GPU chargé tant que la fenêtre est fermée) ; la fenêtre de réglages `egui` ne s'ouvre qu'à la demande et libère 100 % de sa mémoire dès qu'on la referme.
- **Assistant interactif tout-en-un** : un seul script guidé (`deck-tool.bat` / `./deck-tool.sh`) rassemble l'entrée en mode `UBOOT`, la sauvegarde lecture seule, la génération du fichier `.key`, la compilation, le flash et la restauration d'usine.

<p align="center">
  <img src="docs/screenshots/dashboard.jpg" alt="Tableau de bord de Deck : deck en direct, volume de sortie, effet d'éclairage et profil" width="760">
</p>

| Touches | Potentiomètres | Éclairage |
|:---:|:---:|:---:|
| <img src="docs/screenshots/keys.jpg" alt="Page Touches : inspecteur d'action par touche" width="250"> | <img src="docs/screenshots/knobs.jpg" alt="Page Potentiomètres : volume par appli ou par sortie" width="250"> | <img src="docs/screenshots/lighting.jpg" alt="Page Éclairage : effets intégrés, effet à l'appui et aperçu en direct" width="250"> |

*Captures de l'interface en anglais ; elle suit la langue du système (français ou anglais).*

---

## Sommaire

1. [Fonctionnalités](#fonctionnalités)
2. [Modèle matériel et lien d'achat](#modèle-matériel-et-lien-dachat)
3. [Firmware d'origine vs Firmware maison](#firmware-dorigine-vs-firmware-maison)
4. [Démarrage rapide — Application Windows, Linux et macOS](#démarrage-rapide--application-windows-linux-et-macos)
5. [Vérifier son matériel avant de flasher](#vérifier-son-matériel-avant-de-flasher)
6. [Guide complet du firmware maison (interactif et pas-à-pas)](#guide-complet-du-firmware-maison-interactif-et-pas-à-pas)
   - [Point crucial : port USB en direct et hubs internes de carte mère](#point-crucial--port-usb-en-direct-et-hubs-internes-de-carte-mère)
   - [Script interactif tout-en-un (`deck-tool`)](#script-interactif-tout-en-un-deck-tool)
   - [Prérequis matériels et logiciels](#prérequis-matériels-et-logiciels)
   - [Étape 1 — Câblage et entrée en mode mise à jour USB (`UBOOT`)](#étape-1--câblage-et-entrée-en-mode-mise-à-jour-usb-uboot)
   - [Étape 2 — Sauvegarde intégrale (lecture seule) et clé de la puce](#étape-2--sauvegarde-intégrale-lecture-seule-et-clé-de-la-puce)
   - [Étape 3 — Générer le fichier de clé (`.key`)](#étape-3--générer-le-fichier-de-clé-key)
   - [Étape 4 — Compiler le firmware maison](#étape-4--compiler-le-firmware-maison)
   - [Étape 5 — Flasher le firmware maison](#étape-5--flasher-le-firmware-maison)
   - [Mises à jour suivantes (sans ESP32)](#mises-à-jour-suivantes-sans-esp32)
   - [Restaurer le firmware d'origine](#restaurer-le-firmware-dorigine)
7. [Brochage matériel, Bluetooth / batterie et limites connues](#brochage-matériel-bluetooth--batterie-et-limites-connues)
8. [Compiler l'application depuis les sources](#compiler-lapplication-depuis-les-sources)
9. [Structure du dépôt](#structure-du-dépôt)
10. [Crédits et licence](#crédits-et-licence)

---

## Fonctionnalités

- **12 touches programmables** :
  - **Boîte à sons (Soundboard)** : lecture de sons (`mp3`, `wav`, `ogg`, `flac`, `m4a`, `aac`) avec volume par touche et volume général, mode boucle (réappuyer pour arrêter), superposition ou relance, arrêt des autres sons, et choix d'une sortie audio dédiée (ex. câble virtuel VB-Cable ou sink virtuel PipeWire pour Discord).
  - **Raccourcis clavier** : enregistrement direct et envoi de combinaisons de touches dans la fenêtre active.
  - **Lanceur** : ouverture d'applications, scripts, dossiers, raccourcis ou adresses web avec arguments optionnels.
  - **Stop sons** & **Changement de profil** (profil suivant en boucle ou profil précis).
  - **Glisser-déposer** : glisse une touche sur une autre dans la page *Touches* pour échanger leurs actions, noms et couleurs.
- **2 potentiomètres cliquables** :
  - **Mode Applications** : tourner règle le volume d'une application qui joue du son (Spotify, Discord, jeu, navigateur…) ; cliquer passe à l'application suivante (*Windows Core Audio, Linux PipeWire/PulseAudio, prises audio Core Audio sous macOS 14.2+*).
  - **Mode Sortie audio** : tourner règle le volume de la sortie ; cliquer bascule aussi instantanément la **sortie audio par défaut du système** sur la suivante dans ta liste (*COM natif sous Windows, `pactl` sous Linux, CoreAudio + `SwitchAudioSource` pour changer de sortie sous macOS*).
- **Overlay à l'écran (click-through)** :
  - Barre discrète affichant la cible, ses pastilles de couleur, l'état muet et le niveau sonore. Ne prend jamais le focus (idéal en plein écran en jeu) et laisse passer les clics. Position, marges, taille, opacité, durée et suivi de l'écran actif réglables.
- **Profils, orientations et thèmes** :
  - Profils illimités, 4 orientations physiques du deck sur le bureau (portrait, portrait inversé, paysage gauche, paysage droite — renumérotation automatique sans recalibrer), 4 thèmes de couleurs et lancement automatique à l'ouverture de session (`--tray`).

---

## Modèle matériel et lien d'achat

Ce projet a été conçu pour le macropad générique **12 touches + 2 potentiomètres RGB USB-C** (`USB VID:PID 1189:8840`) vendu notamment sur AliExpress :

- **Lien AliExpress du modèle utilisé (version filaire sans Bluetooth/batterie)** : <https://www.aliexpress.com/item/1005007980710302.html>

> [!WARNING]
> **Aucune garantie sur la puce reçue !** Même en commandant sur cette fiche produit exacte, les vendeurs AliExpress expédient régulièrement différentes révisions internes de circuit imprimé sous une coque strictement identique :
> - Certains exemplaires embarquent un microcontrôleur **JieLi AC6321A (`BD19`)** sur un PCB marqué **`AX-@KEY12-V02`** (compatible à la fois avec **l'application** et avec le **firmware RGB maison**).
> - D'autres exemplaires embarquent une puce **WCH CH57x** (`CH571` / `CH573` / `CH552`) (**compatible avec l'application**, mais **incompatible** avec le firmware maison).
>
> **Je ne garantis donc absolument pas que le modèle reçu aura la même puce JieLi.** Démonte toujours les 4 vis au dos du boîtier pour vérifier la puce avant toute tentative de sauvegarde ou de flash !

---

## Firmware d'origine vs Firmware maison

L'application de bureau et le firmware maison sont **deux briques indépendantes et complémentaires** :
- **Pas besoin de flasher le deck pour utiliser l'application.** Les sons, raccourcis, volumes par appli/sortie, profils et l'overlay marchent directement avec le firmware d'origine sous Windows, Linux et macOS.
- **Le firmware maison** conserve exactement l'identité USB (`1189:8840`), les descripteurs HID, le protocole de programmation et les numéros de touches d'origine, tout en ajoutant des commandes `03 FA …` sur l'interface `0` (`MI_00`) détectées automatiquement par l'application (**Appareil → Firmware**).

| Fonction | Firmware d'origine | Firmware maison JieLi (`DKFW`) |
| :--- | :---: | :---: |
| Sons, raccourcis, lanceur, profils, potentiomètres, overlay | ✔ | ✔ |
| Compatibilité matérielle | JieLi & WCH CH57x | **JieLi AC6321A uniquement** |
| Effets d'éclairage de fond | 1 mode et 1 couleur (parmi 8) pour tout le deck | **9 effets matériels** (fixe, couleur par touche, dégradé 2/3 couleurs avec angle, arc-en-ciel, cycle, respiration, étoiles, feu) |
| Effets lumineux à l'appui d'une touche | Basique | **4 effets superposés** (flash, onde, croix, arc-en-ciel) avec couleur, fondu/maintien, durée et luminosité séparés |
| Barre de volume sur les touches en tournant un potentiomètre | ✘ | ✔ (couleur de la cible ou au choix, luminosité, délai de retour) |
| Laisser les LED à une autre appli (un interrupteur) | ✔ | ✔ |
| Passage en mode mise à jour USB (`UBOOT`) en 1 clic | ✘ (nécessite un ESP32 la 1ʳᵉ fois) | ✔ (**Appareil → Redémarrer en mode mise à jour**) |

> **Quand l'application Deck n'est pas lancée** : le deck envoie des codes multimédia que rien n'utilise, écrits une fois par l'appli (`0x120–0x12B` pour les touches, `0x130–0x135` pour les potentiomètres, tous réservés dans les tables USB HID). Aucune touche de clavier n'est enfoncée, donc ni le système ni un jeu n'y réagit. L'éclairage enregistré dans la mémoire du deck continue de tourner de façon autonome.

> **Tu as déjà une appli RGB pour tout le PC ?** Active **Laisser les LED à une autre appli**, en haut des réglages de la page **Éclairage** : Deck laisse alors les LED tranquilles (ni effet de fond, ni barre de volume), et tout le reste continue de marcher. Avec le firmware maison, cette appli peut éclairer les touches avec les [commandes `03 FA …`](hardware/firmware/LISEZMOI.md#piloter-les-led-depuis-une-autre-appli), et l'effet à l'appui réglé dans Deck se joue toujours par-dessus ses couleurs ; elle peut aussi lire la clé `external` de la section `[led]` de `config.toml`.

---

## Démarrage rapide — Application Windows, Linux et macOS

Télécharge l'exécutable correspondant à ton système depuis la page [Releases](../../releases) :

### Windows (`Deck-windows-x64.exe` / `Deck.exe`)
1. Lance **`Deck.exe`** (un seul fichier portable sans installateur ni DLL externe, pilotes HID standard de Windows).
2. Fichier de configuration : **`%APPDATA%\deck\config.toml`**.

### Linux (`Deck-linux-x64`)
1. Installe une fois la règle `udev` fournie pour accéder au deck (`hidraw` + `evdev`) sans droits `root` :
   ```bash
   sudo cp hardware/99-deck-1189-8840.rules /etc/udev/rules.d/
   sudo udevadm control --reload-rules && sudo udevadm trigger
   # Débranche puis rebranche le deck une fois
   ```
2. Outils système optionnels :
   - Contrôle audio via **`pactl`** (`pulseaudio-utils` / `pipewire-pulse`, préinstallé sur la majorité des distributions).
   - Envoi de raccourcis clavier via **`wtype`** sous Wayland ou **`xdotool`** sous X11.
3. Rends le binaire exécutable et lance-le :
   ```bash
   chmod +x Deck-linux-x64
   ./Deck-linux-x64
   ```
4. Fichier de configuration : **`~/.config/deck/config.toml`**.

### macOS (`Deck-macos-arm64.dmg`, Apple Silicon)
1. Ouvre le `.dmg` et glisse **Deck** dans **Applications**.
2. Premier lancement : l'appli n'est pas notariée par Apple, donc macOS la bloque une fois. Fais un clic droit sur **Deck** dans Applications → **Ouvrir**, ou va dans **Réglages Système → Confidentialité et sécurité** et clique sur **Ouvrir quand même**. Deck vit ensuite dans la **barre des menus** (pas d'icône dans le Dock) ; sa fenêtre de réglages s'ouvre depuis là.
3. Autorise **Deck** dans **Réglages Système → Confidentialité et sécurité** :

   | Réglage | À quoi il sert |
   |---|---|
   | **Surveillance de l'entrée** | **Indispensable.** Lire les touches et les potentiomètres du deck (`IOHIDManager`). Sans lui, le deck apparaît connecté mais touches et potentiomètres ne font rien. |
   | **Enregistrement de l'écran et de l'audio du système** → **Audio du système uniquement** | Le mode **Applications** des potentiomètres (volume par appli, macOS 14.2+). macOS le demande la première fois que tu tournes un tel potentiomètre. |
   | **Accessibilité** | L'action **Raccourci clavier** des touches (`CGEventPost`). |

   macOS ne demande chaque autorisation qu'une fois. Si **Deck** manque dans une liste (demande refusée, entrée supprimée…), clique sur **+** sous la liste, tape **⌘⇧G**, saisis `/Applications/Deck.app` et active-le — ou glisse **Deck** depuis le Finder dans la liste. Deck prend l'autorisation en compte tout seul, sans redémarrer.
4. **Après chaque mise à jour de Deck** : Deck est signé *ad hoc* (sans compte Apple Developer payant), donc macOS lie chaque autorisation à la version exacte et cesse en silence de l'appliquer quand l'appli change. Symptôme : le deck est détecté, mais touches et potentiomètres ne font rien (ou le volume par appli signale une autorisation manquante). Solution : dans chaque liste ci-dessus, sélectionne **Deck**, retire-le avec **−**, puis rajoute-le avec **+**.
5. **En venant d'une version précédente de Deck** : appuie sur une touche ou tourne un potentiomètre, puis clique sur **Mettre à jour le deck** en bas de la fenêtre. Les codes des versions précédentes appuient sur Ctrl, Maj et Alt, ce qui fait réagir les jeux, et les plus anciens (`F14`/`F15` seuls) changent la luminosité de l'écran du Mac avant que Deck ne les voie. (Les anciens codes restent reconnus, rien ne casse en attendant.)
6. **Firmware maison** : détecté sous macOS comme sous Windows (page **Appareil** : *Firmware du deck v1.5 détecté*). macOS n'envoie pas la requête HID `SET_IDLE` que la pile USB du deck attend avant de répondre, donc Deck l'envoie lui-même.
7. **Volume par appli** (mode *Applications* des potentiomètres) : liste les applis avec une icône dans le Dock qui ont joué du son ces 10 dernières minutes (le processus audio d'un navigateur compte comme le navigateur). macOS n'a pas d'API de volume par appli : sous 100 %, Deck coupe la sortie propre de l'appli via une *prise audio* Core Audio (« process tap ») et la rejoue au volume choisi sur la sortie par défaut ; revenu à 100 %, la prise est retirée et le son reprend son chemin normal.
8. *(Optionnel)* Installe `SwitchAudioSource` (`brew install switchaudio-osx`) pour basculer entre plusieurs sorties audio au clic d'un potentiomètre. Le volume et le muet de la sortie fonctionnent nativement (CoreAudio).
9. Fichier de configuration : **`~/Library/Application Support/deck/config.toml`**.
10. **Outil de debug** (`deck-debug-macos-arm64`, facultatif) : un simple exécutable. Rends-le lançable et démarre-le depuis le **Terminal** :
    ```bash
    xattr -d com.apple.quarantine deck-debug-macos-arm64
    chmod +x deck-debug-macos-arm64
    ./deck-debug-macos-arm64
    ```
    Lancé depuis le Terminal, il utilise les autorisations du **Terminal** : autorise **Terminal** dans **Surveillance de l'entrée** pour y voir les touches du deck.

### Première configuration du deck (tous OS)
1. Ouvre **Appareil → Configurer le deck…** :
   - **Étape 1** : écrit une fois, dans la mémoire du deck, des codes multimédia que rien d'autre n'utilise. Après une mise à jour depuis une version précédente de Deck, un clic sur **Mettre à jour le deck**, en bas de la fenêtre, suffit : pas de nouvelle calibration.
   - **Étape 2** : te demande d'actionner chaque touche et chaque potentiomètre pour associer leur position physique.
2. Fermer la fenêtre (`[X]`) quitte complètement le processus graphique et laisse uniquement l'icône légère en zone de notification ; choisis **Quitter** dans le menu de l'icône pour tout arrêter.

---

## Vérifier son matériel avant de flasher

> [!CAUTION]
> **Le firmware maison est exclusivement destiné aux macropads `1189:8840` équipés d'une puce JieLi AC6321A (`BD19` / `AC632N`).**
> Les macropads `1189:8840` identiques d'aspect équipés d'un microcontrôleur **WCH CH57x** **ne doivent surtout pas être flashés avec ces outils.**

Ouvre le boîtier du deck (4 vis au dos) et inspecte le circuit imprimé ainsi que la puce QFN32 principale :
- **Compatible** : carte marquée **`AX-@KEY12-V02`**, puce QFN32 portant le logo **`JL` (JieLi)** (famille `AC6321A4` / `AC632N`).
- **Non compatible pour le firmware maison** (utiliser l'application seule) : marquage WCH `CH571` / `CH573` / `CH552`.

---

## Guide complet du firmware maison (interactif et pas-à-pas)

### Point crucial : port USB en direct et hubs internes de carte mère

> [!IMPORTANT]
> **Branche le deck sur un port USB relié en direct — et essaie d'autres ports si besoin !**
>
> Pour la première utilisation du dump/flash et l'entrée en mode `UBOOT`, le bootloader USB ROM de la puce JieLi exige une synchronisation très stricte sur les trames USB (SOF) ainsi qu'un dialogue SCSI brut direct :
> 1. **N'utilise jamais de hub USB externe**, ni le port USB d'un écran, d'un clavier ou d'un dock.
> 2. **Attention aux hubs intégrés à la carte mère** : même en te branchant directement sur le PC, certaines cartes mères (ainsi que beaucoup de ports en façade du boîtier) font passer une partie de leurs prises USB par **une puce hub USB interne intégrée directement sur la carte mère** !
> 3. **Si le lecteur `BD19 UBOOT1.00` n'apparaît pas, se déconnecte, ou si le dump/flash échoue, essaie simplement d'autres ports USB à l'arrière de la carte mère un par un** (les ports USB 2.0 noirs ou ceux reliés directement au CPU/chipset passent en général du premier coup).

---

### Script interactif tout-en-un (`deck-tool`)

Plutôt que d'exécuter plusieurs scripts séparés, toutes les opérations de sauvegarde, clé, compilation, flash et restauration sont rassemblées dans **un seul assistant interactif bilingue** (`hardware/deck_tool.py`) accompagné de lanceurs pour Windows, Linux et macOS :

- **Windows** : double-clique sur **`deck-tool.bat`** ou lance `.\deck-tool.bat` dans un terminal.
- **Linux / macOS** : lance **`./deck-tool.sh`** (ou `python3 hardware/deck_tool.py`).

```text
────────────────────────────────────────────────────────────────────
  Deck Hardware Assistant  ·  Français / English
────────────────────────────────────────────────────────────────────
  [A] Assistant complet guidé (1er flash de A à Z : 1 → 2 → 3 → 4 → 5)
  [1] Entrer en mode mise à jour USB (UBOOT : ESP32 ou commande HID)
  [2] Sauvegarder le firmware d'origine (lecture seule + clé puce)
  [3] Générer le fichier de clé puce (.key)
  [4] Compiler le firmware maison (app.bin)
  [5] Flasher le firmware maison
  [6] Restaurer le firmware d'origine (vérifié par SHA-256)
  [L] Switch language to English
  [Q] Quitter
```

**Prise en charge par système d'exploitation pour le dump/flash :**

| Étape | Windows | Linux | macOS |
| :--- | :---: | :---: | :---: |
| `[1]` Entrée en mode `UBOOT` (série ESP32 ou HID) | ✔ Natif | ✔ Natif | ✔ Natif |
| `[2]` Sauvegarde flash lecture seule (double lecture) | ✔ Natif (`\\.\X:`) | ✔ Natif (`/dev/sgX`) | Via VM Linux (passthrough USB `4C4A:3442`)* |
| `[3]` Génération du fichier `.key` (AES-128 pur Python) | ✔ Natif | ✔ Natif | ✔ Natif |
| `[4]` Compilation du firmware (`app.bin`) | ✔ Natif (`C:\JL`) | ✔ Via Wine (`C:\JL`) | Via VM Linux/Win ou binaire compilé |
| `[5]` Flash du firmware maison | ✔ Natif (`isd_download`) | ✔ Pack Wine + flash natif `/dev/sgX` | Via VM Linux (passthrough USB `4C4A:3442`)* |
| `[6]` Restauration du firmware d'origine (SHA-256) | ✔ Natif (`\\.\X:`) | ✔ Natif (`/dev/sgX`) | Via VM Linux (passthrough USB `4C4A:3442`)* |

*\*Sous macOS, le pilote noyau `IOSCSIArchitectureModelFamily` verrouille exclusivement les périphériques de stockage USB (`BD19 UBOOT1.00`) et bloque l'envoi de commandes SCSI constructeur (`0xFB`/`0xFC`/`0xFD`) depuis l'espace utilisateur. Il suffit de rediriger le périphérique USB `4C4A:3442` vers une petite VM Linux gratuite (ex. [UTM](https://mac.getutm.app/) ou VMware Fusion) et d'y lancer `./deck-tool.sh`.*

---

### Prérequis matériels et logiciels

#### Matériel (nécessaire **une seule fois** pour le tout premier flash)
- **1× ESP32-C6** (ou autre ESP32 / carte **3,3 V** compatible Arduino : RP2040, STM32, SAMD21…).
  - **JAMAIS d'Arduino 5 V (Uno, Nano, Mega)** : les lignes de données USB `D+`/`D-` fonctionnent en 3,3 V !
- **2× résistances d'environ 100 Ω** (toute valeur entre 47 Ω et 220 Ω convient).
- **Un câble USB-A vers USB-C de données** dont on dénude `D+`, `D-` et `GND` (ou une petite carte de dérivation USB), des fils Dupont et un **multimètre**.

#### Logiciels
1. **Python 3.10+** avec `pyserial` (pour piloter l'ESP32 depuis `deck_tool.py`) :
   ```bash
   pip install pyserial
   ```
   *(Le chiffrement AES-128 et le CRC32 JieLi sont intégrés en pur Python dans `deck_tool.py`, qui propose aussi de cloner automatiquement `jl-uboot-tool` et `fw-AC63_BT_SDK` s'ils sont absents ! Sous Linux, assure-toi que le module noyau `sg` est chargé via `sudo modprobe sg`, et que `wine` est installé pour la compilation/préparation de l'image.)*
2. **Arduino IDE** ou **`arduino-cli`** avec le cœur Espressif ESP32 (uniquement pour l'étape 1).
3. **[`kagaimiq/jl-uboot-tool`](https://github.com/kagaimiq/jl-uboot-tool)** au commit vérifié `adb3f18` dans `hardware/dump/jl-uboot-tool` (`deck-tool` peut le cloner automatiquement) :
   ```bash
   git clone https://github.com/kagaimiq/jl-uboot-tool.git hardware/dump/jl-uboot-tool
   git -C hardware/dump/jl-uboot-tool checkout adb3f18
   ```
4. **Compilateur JieLi PI32 (`C:\JL`)** & **[`Jieli-Tech/fw-AC63_BT_SDK`](https://github.com/Jieli-Tech/fw-AC63_BT_SDK)** au commit `fdc018d` dans `hardware/sdk/fw-AC63_BT_SDK` avec notre patch (`deck-tool` peut cloner le SDK et appliquer `sdk_changes.patch` automatiquement) :
   ```bash
   git clone https://github.com/Jieli-Tech/fw-AC63_BT_SDK.git hardware/sdk/fw-AC63_BT_SDK
   git -C hardware/sdk/fw-AC63_BT_SDK checkout fdc018d
   git -C hardware/sdk/fw-AC63_BT_SDK apply ../../firmware/sdk_changes.patch
   ```

---

### Étape 1 — Câblage et entrée en mode mise à jour USB (`UBOOT`)

Le firmware d'origine ne possède aucune commande logicielle de mise à jour. La première fois, on fait entrer la puce JieLi dans son chargeur USB ROM (`UBOOT`) en injectant une trame clé sur `D+`/`D-` à la mise sous tension, puis en relâchant les lignes en quelques microsecondes dès que la puce répond pour laisser le PC l'énumérer.

**Rien n'est écrit dans le deck à cette étape.** Si le timing échoue, le deck démarre simplement en mode normal.

![Câblage de l'ESP32-C6 sur le câble USB du deck](docs/wiring-esp32.fr.svg)

```text
PC (port direct carte mère) ──USB-A──┬───────── câble USB du deck ───────── USB-C ── Deck
                                     │  Rouge 5V  : NE JAMAIS BRANCHER SUR L'ESP32
                                     │  Vert  D+  ──[ 100 Ω ]── GPIO18 (PIN_DPLUS)
                                     │  Blanc D-  ──[ 100 Ω ]── GPIO19 (PIN_DMINUS)
                                     │  Noir  GND ───────────── GND
ESP32-C6 ──USB── PC (un autre port)
```

**Règles essentielles de sécurité et de réussite :**
- **Vérifie toujours chaque fil au multimètre** : les couleurs des câbles USB ne respectent pas toujours la norme ! Connecteur USB-A mâle vu de face, contacts vers le haut : 1 = `5 V`, 2 = `D-`, 3 = `D+`, 4 = `GND`.
- **Ne branche jamais le fil 5 V (rouge) sur l'ESP32.**
- **Branche le deck sur un port USB relié en direct à la carte mère** — rappelle-toi que certaines cartes mères intègrent un hub USB interne sur une partie de leurs ports : **si ça ne passe pas, essaie d'autres ports USB un par un**.

1. **Téléverser le sketch sur l'ESP32** (`hardware/usbkey/jieli_usbkey/jieli_usbkey.ino`, voir [`hardware/usbkey/LISEZMOI.md`](hardware/usbkey/LISEZMOI.md)) :
   - Dans l'IDE Arduino, choisir **ESP32C6 Dev Module**, activer **USB CDC On Boot : Enabled**, puis téléverser.
2. **Lancer `deck-tool.bat` / `./deck-tool.sh`** et choisir **`[A]`** (assistant guidé complet) ou **`[1]`** (*Entrer en mode mise à jour USB*).
3. Sélectionne le port série de l'ESP32 (`COMx`, `/dev/ttyACM0`, `/dev/cu.usbmodem*`). Quand l'assistant le demande, **débranche uniquement la prise USB-C côté deck**, appuie sur `Entrée`, attends le compte à rebours de 3 s, puis **rebranche le USB-C du deck exactement au signal `BRANCHE MAINTENANT !`**.
4. **Réussite** : le périphérique **`BD19 UBOOT1.00`** (`VID_4C4A&PID_3442`) apparaît ! *(Si `D+` et `D-` ont été câblés à l'envers, réponds `o` à l'option d'inversion proposée par `deck-tool`.)*

> [!WARNING]
> - Sous Windows, une lettre de lecteur est attribuée à `BD19 UBOOT1.00` : **ne l'ouvre jamais dans l'Explorateur et refuse toujours tout formatage proposé par Windows !**
> - D'autres périphériques audio JieLi branchés au PC (ex. enceintes Edifier G2000 : `BR17 DEVICE V1.00`) apparaissent aussi comme lecteur SCSI. Notre assistant vérifie strictement `BD19` + `UBOOT1.00` et ignore tout autre appareil.

---

### Étape 2 — Sauvegarde intégrale (lecture seule) et clé de la puce

Deck branché en mode **`BD19 UBOOT1.00`**, choisis **`[2]`** dans `deck-tool` (ou poursuis automatiquement via `[A]`).

L'outil charge `bd19loader.bin` **uniquement en RAM volatile**, applique une liste blanche logicielle stricte sur les codes SCSI (toute commande d'effacement ou d'écriture est bloquée), lit toute la mémoire flash **deux fois**, vérifie que les deux lectures sont identiques octet par octet, et enregistre deux fichiers dans `hardware/deck-firmware-backup/` (dossier ignoré par Git) :
- `bd19_keyXXXX_full_512KB_<date>.bin` — **conserve-le précieusement !** C'est la copie exacte de ton firmware d'origine.
- `bd19_keyXXXX_full_512KB_<date>.txt` — empreinte SHA-256, **clé 16 bits gravée dans ta puce (`0xXXXX`)** et identifiant JEDEC de la flash.

---

### Étape 3 — Générer le fichier de clé (`.key`)

Le flasher JieLi chiffre le firmware avec la clé 16 bits propre à ta puce. Choisis **`[3]`** dans `deck-tool` : il récupère automatiquement la clé `0xXXXX` de ta sauvegarde de l'étape 2 et génère `hardware/testfw/chipkey.key` en pur Python (AES-128 + CRC32 JieLi, compatible Windows, Linux et macOS sans dépendance externe).

---

### Étape 4 — Compiler le firmware maison

Choisis **`[4]`** dans `deck-tool` (ou `.\hardware\firmware\build.ps1` sous Windows).
Le script demande d'abord **s'il faut éteindre les LED des touches quand le PC est éteint ou en veille** (par défaut : oui). Beaucoup de cartes mères laissent l'USB alimenté PC éteint ; avec cette option, le deck voit que le PC ne parle plus sur l'USB et éteint ses LED, puis les rallume dès que le PC se réveille. Sous Windows, `build.ps1 -LedsWithPc On` ou `-LedsWithPc Off` évite la question.
L'assistant copie [`hardware/firmware/deck_app.c`](hardware/firmware/deck_app.c) dans le SDK JieLi patché, compile `sdk.elf`, assemble `cpu/bd19/tools/app.bin` et force `FLASH_WRITE_PROTECT = NO` dans `isd_config.ini` afin de ne jamais verrouiller la flash en écriture.

---

### Étape 5 — Flasher le firmware maison

1. Vérifie que le deck est en mode **`BD19 UBOOT1.00`**, puis choisis **`[5]`** dans `deck-tool` :
   - **Sous Windows** : lance `isd_download.exe` avec ton fichier `.key` (avec élévation Administrateur automatique).
   - **Sous Linux** : exécute `isd_download.exe` hors-ligne via Wine pour assembler l'image chiffrée `jl_isd.bin`, puis écrit directement les secteurs de 4 Ko modifiés sur `/dev/sgX` (`SG_IO`) et relit la flash pour contrôler le SHA-256.
2. **Débranche puis rebranche le câble USB-C du deck.**
3. Retire définitivement le montage ESP32 — **il ne servira plus jamais !** Ouvre `Deck` → **Appareil** pour vérifier que `Firmware perso du deck v1.x` est bien détecté, puis profite de l'onglet **Éclairage**.

---

### Mises à jour suivantes (sans ESP32)

Une fois le firmware maison installé :
1. Clique sur **Appareil → Redémarrer en mode mise à jour** dans l'application Deck, **ou** choisis **`[1]`** dans `deck-tool` (qui envoie directement la commande HID `03 FA F0 55 AA`).
   *(Rappel : si `BD19 UBOOT1.00` ne monte pas sur ton port habituel à cause d'un hub USB interne à la carte mère, branche le deck sur un autre port USB en direct.)*
2. Lance les étapes **`[4]`** (compilation) et **`[5]`** (flash) dans `deck-tool`, puis débranche/rebranche le deck.

---

### Restaurer le firmware d'origine

Tu peux revenir à tout moment à l'état d'usine exact :
1. Mets le deck en mode **`BD19 UBOOT1.00`** (`[1]`).
2. Choisis **`[6]`** (*Restaurer le firmware d'origine*) dans `deck-tool` et sélectionne ta sauvegarde issue de `hardware/deck-firmware-backup/`.
   `deck-tool` vérifie le SHA-256 du `.bin` avec son fichier `.txt`, contrôle que la clé de la puce et l'ID JEDEC de la flash correspondent avant la moindre écriture, ne réécrit que les secteurs de 4 Ko différents, puis relit toute la flash pour valider le SHA-256 final.

---

## Brochage matériel, Bluetooth / batterie et limites connues

Tous les relevés matériels et la matrice complète sont détaillés dans [`hardware/testfw/BROCHAGE.md`](hardware/testfw/BROCHAGE.md) ([EN](hardware/testfw/PINOUT.md)) :

- **Puce** : JieLi **AC6321A** (`BD19` / `AC632N`, boîtier QFN32), USB HID générique sans aucun pilote à installer.
- **12 touches + 2 clics d'encodeurs** : matrice 4×4 à diodes — colonnes `PA2, PA1, PA0, PB2` mises à la masse tour à tour, lignes `PA4, PA3, PB9, PB8` en pull-up.
- **Encodeur rotatif gauche** : quadrature sur `PA7` + `PB1`.
- **Encodeur rotatif droit** : quadrature sur `USB1DM` + `USB1DP` basculées en GPIO (`usb1_iomode(1)`).
- **12 LED RGB adressables** : chaîne série type WS2812 sur **`PA5`** pilotée par le périphérique matériel `ledc` avec correction gamma 2,2 (LED 0 = touche 10 en bas à gauche en orientation portrait).
- **Petite LED de statut (`RGB50`)** : située près du port USB-C, elle reste éteinte avec le firmware maison (tous les essais réalisés sont documentés dans [`hardware/testfw/BROCHAGE.md`](hardware/testfw/BROCHAGE.md)).

### Note sur le Bluetooth, la batterie et l'interrupteur ON/OFF (potentiel matériel non utilisé)

Ce firmware et cette application ont été développés sur **un modèle vendu en version filaire uniquement (sans Bluetooth ni batterie)**. Cependant, l'inspection du circuit imprimé **`AX-@KEY12-V02`** montre que la carte est prévue d'origine pour les deux variantes (filaire et sans-fil) :
- **Bluetooth natif dans la puce** : le microcontrôleur **JieLi AC6321A (`BD19`)** intègre nativement une radio **Bluetooth Low Energy (BLE)** 2,4 GHz (et le SDK officiel `fw-AC63_BT_SDK` contient toute la pile BLE HID clavier/multimédia ainsi que la gestion de charge).
- **Antenne déjà intégrée** : **l'antenne PCB 2,4 GHz en piste serpentin est déjà gravée directement sur la carte**.
- **Emplacements batterie et switch présents** : **les pastilles/connecteurs pour souder une batterie LiPo ainsi que l'emplacement prévu pour un interrupteur glissière ON/OFF sont déjà présents** sur le PCB.
- **État actuel du code** : **le code actuel du firmware (`deck_app.c`) et de l'application n'utilise ni le Bluetooth ni la gestion de batterie** (fonctionnement 100 % USB filaire). Il est toutefois tout à fait possible de l'activer matériellement et logiciellement en ajoutant une batterie sur les connecteurs prévus, un switch ON/OFF à l'emplacement dédié, et en activant le profil BLE HID du SDK dans le firmware.

---

## Compiler l'application depuis les sources

Nécessite une chaîne **Rust stable** (`1.80+`) :

- **Windows** (`x86_64-pc-windows-msvc` + Windows SDK) :
  ```powershell
  cargo build --release -p deck-app       # → target\release\Deck.exe
  ```
- **Linux** (dépendances `Ubuntu / Debian`) :
  ```bash
  sudo apt-get install -y pkg-config libudev-dev libgtk-3-dev libasound2-dev
  cargo build --release -p deck-app       # → target/release/Deck
  ```
- **macOS** (Xcode Command Line Tools) :
  ```bash
  cargo build --release -p deck-app       # → target/release/Deck
  ```
- **Lancer les tests unitaires** :
  ```bash
  cargo test --workspace
  ```

GitHub Actions ([`.github/workflows/build.yml`](.github/workflows/build.yml)) compile et teste automatiquement les versions **Windows**, **Linux** et **macOS** à chaque push, et publie les binaires (macOS : `Deck.app` dans un `.dmg`, créé par [`tools/macos_bundle.sh`](tools/macos_bundle.sh)) dans une *Release* GitHub lors du push d'un tag `vX.Y.Z`.

---

## Structure du dépôt

- `deck-tool.bat` / `deck-tool.sh` / `hardware/deck_tool.py` — Assistant interactif bilingue tout-en-un (UBOOT, sauvegarde, génération `.key`, compilation, flash et restauration d'origine) pour Windows, Linux et macOS.
- `crates/deck-core` — Détection USB HID multi-plateforme (`hidapi`), protocole de programmation (`03 FE …`), écoute clavier bas niveau sans surcharge (`Win32 RawInput` / Linux `evdev` / macOS `IOHIDManager`), décodage des 18 entrées, commandes du firmware maison (`03 FA …`).
- `crates/deck-app` — Démon léger en zone de notification (`daemon.rs`), IPC (`Named Pipe` sous Windows / `UnixStream` sous Linux & macOS), contrôle audio système (`Core Audio` / `pactl` / CoreAudio avec prises audio par appli dans `mac_audio.rs` sous macOS), boîte à sons `rodio` (`sound.rs`), overlay click-through (`overlay.rs`) et fenêtre de réglages `egui` lancée à la demande (`ui/`).
- `crates/deck-debug` — Outil graphique de diagnostic (journal brut HID/entrées, apprentissage, test de paquets).
- `hardware/99-deck-1189-8840.rules` — Règle `udev` Linux autorisant l'accès `hidraw` & `evdev` sans `root` pour le deck `1189:8840`.
- `hardware/usbkey` — Sketch Arduino ESP32 et script d'entrée en mode `UBOOT` ([FR](hardware/usbkey/LISEZMOI.md) · [EN](hardware/usbkey/README.md)).
- `hardware/dump` — Sauvegarde flash lecture seule à double lecture et restauration d'origine vérifiée par SHA-256 ([FR](hardware/dump/LISEZMOI.md) · [EN](hardware/dump/README.md)).
- `hardware/firmware` — Firmware C sur mesure pour JieLi AC6321A (`deck_app.c`), patch SDK et script de build ([FR](hardware/firmware/LISEZMOI.md) · [EN](hardware/firmware/README.md)).
- `hardware/testfw` — Brochage complet de la carte ([FR](hardware/testfw/BROCHAGE.md) · [EN](hardware/testfw/PINOUT.md)), générateur de fichier `.key`, compilation SDK et script de flash.

---

## Crédits et licence

- **[kagaimiq/jielie](https://kagaimiq.github.io/jielie/)** & **[kagaimiq/jl-uboot-tool](https://github.com/kagaimiq/jl-uboot-tool)** (MIT) — Documentation de l'architecture JieLi, protocole USB key, `bd19loader` et lecture SCSI de la flash.
- **[Tom-Rfid/jieli-usbkey-unbrick](https://github.com/Tom-Rfid/jieli-usbkey-unbrick)** (MIT) — Principe matériel de la clé USB sur `D+`/`D-`.
- **[Jieli-Tech/fw-AC63_BT_SDK](https://github.com/Jieli-Tech/fw-AC63_BT_SDK)** (Apache-2.0) — SDK firmware JieLi AC63 / BD19.
- **[kriomant/ch57x-keyboard-tool](https://github.com/kriomant/ch57x-keyboard-tool)** (MIT) — Protocole de programmation HID du macropad `1189:8840`.

Publié sous [licence MIT](LICENSE).
