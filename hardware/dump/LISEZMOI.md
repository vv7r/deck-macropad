# Étape 2 : sauvegarde de la flash du deck et restauration

**Français** · [English](README.md)

Puce du deck : **JieLi BD19 (AC6321A / AC632N)**, confirmée par son mode de mise à jour « BD19 UBOOT1.00 ».

> [!TIP]
> **Assistant interactif tout-en-un recommandé (Windows & Linux)** : lance **`deck-tool.bat`** (Windows) ou **`./deck-tool.sh`** (Linux) à la racine du dépôt et choisis **`[2]`** (*Sauvegarder le firmware d'origine*) ou **`[6]`** (*Restaurer le firmware d'origine*). Sous macOS, redirige le périphérique USB `4C4A:3442` vers une VM Linux et lances-y `./deck-tool.sh`.

> [!IMPORTANT]
> **Port USB en direct** : branche le deck directement à l'arrière de la carte mère. Même sans hub externe, certaines cartes mères passent une partie de leurs prises par **un hub USB interne intégré** — si la sauvegarde ou la restauration échoue, **essaie d'autres ports USB un par un** !

## Prérequis
- Python 3.10+ (`deck_tool.py` intègre le CRC32 JieLi en pur Python ; les scripts autonomes `deck_dump.py` / `deck_restore.py` utilisent `pip install crcmod`).
- [`kagaimiq/jl-uboot-tool`](https://github.com/kagaimiq/jl-uboot-tool) cloné dans `hardware/dump/jl-uboot-tool` au commit `adb3f18` (`deck-tool` propose de le cloner automatiquement) :
  ```bash
  git clone https://github.com/kagaimiq/jl-uboot-tool.git hardware/dump/jl-uboot-tool
  git -C hardware/dump/jl-uboot-tool checkout adb3f18
  ```

## Sauvegarde (lecture seule)
1. Mettre la puce en mode UBOOT (voir [`../usbkey/LISEZMOI.md`](../usbkey/LISEZMOI.md)) et **laisser le deck branché**.
2. Lancer **`deck-tool.bat`** / **`./deck-tool.sh`** → **`[2]`** *(ou `.\hardware\dump\dump.ps1` sous Windows)*.
   Accepter l'élévation Administrateur / `sudo` (requise pour envoyer des commandes SCSI brutes sur `\\.\X:` sous Windows ou `/dev/sgX` sous Linux).
3. Résultat dans `hardware/deck-firmware-backup/` (exclu de Git) : un fichier `.bin` (la flash complète)
   et un `.txt` (SHA-256, clé de la puce `0xXXXX`, ID JEDEC de la flash).
4. Débrancher le deck : il redémarre normalement (ou le laisser branché pour passer directement au flash).

## Garanties de sécurité
- Vérifie que le disque répond **BD19 / UBOOT1.00** (refuse tout autre disque comme les enceintes Edifier « BR17 »).
- Envoie le programme de chargement `bd19loader.bin` (vérifié par SHA-256) uniquement en **mémoire vive** : il disparaît dès le débranchement.
- Lit les informations de la puce, puis **toute la flash deux fois** ; ne valide le fichier que si les deux lectures sont strictement identiques.
- **Liste blanche logicielle** : toute commande d'effacement, d'écriture flash, de gravure de clé, ou d'écriture mémoire hors du loader est bloquée avant envoi.

## Restauration du firmware d'origine
Deck en mode `BD19 UBOOT1.00` :
- **Interactif (Windows & Linux)** : lance `deck-tool.bat` / `./deck-tool.sh` et choisis **`[6]`**.
- **Ligne de commande autonome** :
  ```powershell
  python hardware\dump\deck_restore.py `
    --tool hardware\dump\jl-uboot-tool `
    --drive F: `
    --image hardware\deck-firmware-backup\<sauvegarde.bin>
  ```
  *(Sous Linux, passer `--drive /dev/sgX` avec `sudo`.)* Le script lit automatiquement le fichier `.txt` associé à côté du `.bin`, vérifie l'empreinte SHA-256, la taille, la clé de la puce et l'ID JEDEC de la flash avant toute écriture, ne réécrit que les secteurs de 4 Ko qui diffèrent, puis relit toute la flash pour valider le SHA-256 final.
