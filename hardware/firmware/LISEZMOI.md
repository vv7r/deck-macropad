# Firmware du deck (puce JieLi AC6321A / BD19)

**Français** · [English](README.md)

Firmware maison en C qui remplace celui d'origine tout en restant 100 % compatible avec l'application Deck (Windows, Linux, macOS) :
même identité USB (`1189:8840`, interfaces `MI_00` et `MI_01`, descripteurs copiés du firmware d'origine), même
protocole de programmation (`03 FE …`, `03 FD FE FF`), mêmes identifiants de touches.

> [!TIP]
> **Assistant interactif tout-en-un recommandé** : lance **`deck-tool.bat`** (Windows) ou **`./deck-tool.sh`** (Linux / macOS) à la racine du dépôt — les étapes **`[3]`** (`.key`), **`[4]`** (compilation) et **`[5]`** (flash) automatisent toute la procédure ci-dessous !

Commandes étendues `03 FA …` sur `MI_00` (voir `crates/deck-core/src/firmware.rs`) :

| Commande | Rôle |
|---|---|
| `FA 10` | effet de fond, vitesse, luminosités, couleurs, effet à l'appui (couleur, durée, fin fondu/immédiate) |
| `FA 12` / `FA 13` | couleurs par touche / couleurs du dégradé (calculées par l'app) |
| `FA 01` / `FA 02` | image envoyée en direct (en RAM, ex. volume sur les touches) / fin |
| `FA 11` | enregistrer l'éclairage en flash (l'app le fait 2 s après le dernier réglage) |
| `FA 20` | version (`DKFW`) et état |
| `FA F0 55 AA` | redémarrer en mode mise à jour USB (UBOOT), sans ESP32 |

Brochage et notes PCB Bluetooth/batterie : [`../testfw/BROCHAGE.md`](../testfw/BROCHAGE.md). Sortie LED avec correction gamma 2,2.

## Piloter les LED depuis une autre appli
Active d'abord **Éclairage → Laisser les LED à une autre appli** dans Deck, sinon les deux applis écrivent sur les mêmes LED. Ensuite, depuis l'autre appli :
- Envoie en continu des images `FA 01 <début> <nombre> <r v b>…` (LED 0 = touche d'identifiant 1). Elles restent en RAM, et l'éclairage réglé dans Deck revient tout seul quand elles s'arrêtent. Les octets 61-62 du rapport (identifiant de rapport `03` = octet 0, petit-boutiste) donnent la durée d'une image en ms si aucune autre ne suit ; `0` = 3 s. `FA 02` les arrête tout de suite.
- Le deck dessine son effet à l'appui par-dessus tout, images en direct comprises, et cet effet reste réglé dans Deck (**Rien** pour le cacher). Quand l'utilisateur le change, Deck envoie un `FA 10`, qui met fin à l'image en cours, puis une image vide (`FA 01 00 00`), qui la réaffiche pendant 3 s : renvoie ton image toutes les une ou deux secondes, même si ses couleurs ne changent pas.
- Ne touche pas à `FA 11` : il écrit en flash, par-dessus l'éclairage enregistré par Deck.

## Compiler
Prérequis :
1. Compilateur JieLi PI32 installé dans `C:\JL` (sous Linux, dans `~/.wine/drive_c/JL` ; l'installateur officiel peut aussi être extrait avec `innoextract`).
2. SDK `Jieli-Tech/fw-AC63_BT_SDK` cloné dans `hardware/sdk/fw-AC63_BT_SDK` (commit `fdc018d`) avec `sdk_changes.patch` appliqué (`deck-tool` propose de le cloner et patcher automatiquement) :
   ```bash
   git clone https://github.com/Jieli-Tech/fw-AC63_BT_SDK.git hardware/sdk/fw-AC63_BT_SDK
   git -C hardware/sdk/fw-AC63_BT_SDK checkout fdc018d
   git -C hardware/sdk/fw-AC63_BT_SDK apply ../../firmware/sdk_changes.patch
   ```
3. Compiler `app.bin` via **`deck-tool` → `[4]`** (ou `.\hardware\firmware\build.ps1` sous Windows).
   Cette étape ne flashe jamais : elle produit `cpu/bd19/tools/app.bin` dans le SDK et force `FLASH_WRITE_PROTECT = NO`.
   Elle demande s'il faut **éteindre les LED des touches quand le PC est éteint ou en veille** (option de compilation `DECK_LEDS_OFF_WITH_PC`, 1 par défaut) : le firmware surveille le compteur de trames USB (SOF, une par ms envoyée par le PC), éteint les LED après 500 ms sans trame et les rallume à la première trame. `build.ps1 -LedsWithPc On|Off` évite la question.

## Flasher
> [!IMPORTANT]
> Branche le deck sur un **port USB relié en direct à la carte mère** — certaines cartes mères intègrent un **hub USB interne** sur une partie de leurs ports, donc si `UBOOT` ou le flash échoue, **essaie d'autres ports USB un par un** !

1. Mettre le deck en mode mise à jour : bouton **Redémarrer en mode mise à jour** (app, onglet Appareil), ou **`[1]`** dans `deck-tool`. Avec le firmware d'origine : ESP32 ([`../usbkey/LISEZMOI.md`](../usbkey/LISEZMOI.md)).
2. Générer le fichier `.key` une seule fois (`deck-tool` → **`[3]`**, ou `python hardware/testfw/make_keyfile.py 0xXXXX hardware/testfw/chipkey.key`).
3. Lancer le flash via **`deck-tool` → `[5]`** (ou `.\hardware\testfw\flash_testfw.ps1` sous Windows) :
   - Sous **Windows**, exécute `isd_download.exe` directement sur l'USB.
   - Sous **Linux**, exécute `isd_download.exe` hors-ligne via Wine pour assembler l'image chiffrée `jl_isd.bin`, puis flashe directement les secteurs de 4 Ko modifiés via `/dev/sgX` (`SG_IO`) avec relecture SHA-256.
4. Débrancher / rebrancher le deck.

## Revenir au firmware d'origine
Voir [`../dump/LISEZMOI.md`](../dump/LISEZMOI.md) (`deck-tool` → **`[6]`** ou `deck_restore.py` avec la sauvegarde de `hardware/deck-firmware-backup/`).

## Limites connues
- La petite LED de statut (`RGB50`, près du connecteur USB) reste éteinte avec le firmware maison.
- Le Bluetooth et la gestion de batterie ne sont pas activés dans le code actuel (voir [`../testfw/BROCHAGE.md`](../testfw/BROCHAGE.md) concernant l'antenne PCB intégrée et les emplacements batterie + switch ON/OFF).
