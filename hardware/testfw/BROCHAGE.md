# Brochage du deck (puce JieLi AC6321A, famille BD19 / AC632N, QFN32)

**Français** · [English](PINOUT.md)

Établi sur le PCB `AX-@KEY12-V02` avec le firmware de test (`pin_test_v2.c` + USB1, SDK JieLi AC63, sortie UART sur D+ lue par l'ESP32-C6).

| Élément | Broches | Détail |
|---|---|---|
| 12 touches | matrice 3 colonnes × 4 lignes | colonnes **PA2, PA1, PA0** mises à la masse tour à tour, lignes **PA4, PA3, PB9, PB8** lues avec tirage vers le haut (diodes : colonne → ligne) |
| Clic bouton droit | colonne **PB2** × ligne **PB9** | dans la même matrice (4e colonne) |
| Clic bouton gauche | colonne **PB2** × ligne **PB8** | idem |
| Bouton rotatif gauche | **PA7 + PB1** | encodeur en quadrature, commun à la masse, tirage vers le haut |
| Bouton rotatif droit | **USB1DM + USB1DP** (`IO_PORT_DM1`, `IO_PORT_DP1`) | passer USB1 en GPIO (`usb1_iomode(1)`) ; DM1 en tête = sens gauche |
| LED RGB adressables | donnée sur **PA5** | contrôleur `ledc` du SDK, timings WS2812 (`t_42ns`, 24/7, 7/24) ; la 1re LED de la chaîne est celle de la touche 10 |
| USB vers le PC | USBDP / USBDM | interface USB full-speed principale |

Matrice (numéros de touche du deck, orientation portrait, potentiomètres en haut) :

| | PA2 | PA1 | PA0 | PB2 |
|---|---|---|---|---|
| **PA4** | 1 | 2 | 3 | |
| **PA3** | 4 | 5 | 6 | |
| **PB9** | 7 | 8 | 9 | clic droit |
| **PB8** | 10 | 11 | 12 | clic gauche |

Le firmware d'origine contient aussi `RESET = PB01_08_0` (réinitialisation si PB1 reste bas 8 s) dans sa config.
Broches libres : PA6, PA8, PA9, PB0, PB3–PB7, PP0.

## Emplacements Bluetooth, batterie et interrupteur ON/OFF sur `AX-@KEY12-V02`

Ce firmware et cette application ont été développés sur **le modèle vendu sans Bluetooth ni batterie (version filaire uniquement)**. Toutefois, le circuit imprimé `AX-@KEY12-V02` est commun avec les variantes sans-fil et comporte déjà :
- **La radio Bluetooth (BLE) native** intégrée à la puce **JieLi AC6321A (`BD19`)** (prise en charge par le SDK `fw-AC63_BT_SDK`).
- **L'antenne PCB 2,4 GHz déjà gravée** directement sur la carte.
- **Les connecteurs/pastilles prévus pour souder une batterie LiPo ainsi que l'emplacement dédié pour un switch ON/OFF** (et les fonctions de charge `charge_start_deal` sont d'ailleurs présentes dans le binaire d'usine).

**État actuel** : notre code actuel (`deck_app.c` et l'application) n'utilise ni le Bluetooth ni la batterie (fonctionnement USB filaire uniquement), mais toute la base matérielle est déjà présente pour qui souhaiterait ajouter une batterie, souder un interrupteur ON/OFF sur l'emplacement prévu et activer la pile BLE HID du SDK.

## Petite LED d'état (RGB50) : non résolue

Avec le firmware d'origine, elle était verte, et parfois rouge puis de nouveau verte « toute seule ».
Avec notre firmware, elle reste éteinte. Constats :

- Pas sur la chaîne de PA5 : les LED 13 à 16 de la chaîne, allumées seules, ne l'allument pas.
- Sur les broches libres (PA6, PA8, PA9, PB0, PB3–PB7, PP0), aucun état ne l'allume :
  - chaque broche seule à 1 puis à 0 ;
  - toutes à 0, toutes à 1, toutes flottantes ;
  - une seule à 1 avec les autres à 0 (paire tête-bêche).
- Une trame de LED adressable sur **PA6**, envoyée par le second contrôleur `LEDC1` (`FO_LEDC1_DO`), l'a allumée en
  **rouge** à deux reprises : à la première trame après le branchement. Les trames suivantes n'ont jamais changé sa
  couleur. Le rouge restait en mode UBOOT, jusqu'à la coupure d'alimentation.
- Plus tard, la même recette exacte, `LEDC0` aiguillé sur PA6, d'autres couleurs, ou les broches libres forcées
  à 1 n'ont plus rien allumé.
- Avec le chargeur interne activé (`TCFG_CHARGE_ENABLE`, comme le firmware d'origine qui contient
  `charge_start_deal`…), elle reste éteinte.

Piste suivante : mesurer au multimètre ou à l'oscilloscope sur le circuit (alimentation et entrée de RGB50, piste
vers la puce).
