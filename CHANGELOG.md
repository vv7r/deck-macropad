# Changelog

All notable changes to Deck, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow [Semantic Versioning](https://semver.org/). Each version is described in English, then in French.

Toutes les évolutions notables de Deck, de la plus récente à la plus ancienne. Format : [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) ; les versions suivent le [versionnage sémantique](https://semver.org/lang/fr/). Chaque version est décrite en anglais, puis en français.

## [1.4.0] — 2026-12-26

### English
#### Added
- **Let another app control the LEDs**: a switch at the top of the Lighting page's settings. Deck then sends no background effect and no volume bar to the deck, not even at start-up or when it is plugged in, so an RGB app for the whole PC can drive its LEDs. With the custom firmware, the key-press effect still plays over that app's colours and stays set in Deck. Turned off, Deck sends its own lighting again.
- README: screenshots of the app. Firmware page: how to drive the LEDs from another app.

#### Changed
- **Games no longer react to the deck**: it now sends media codes that nothing uses (`0x120–0x12B` for the keys, `0x130–0x135` for the knobs) instead of F13–F24 with Ctrl, Shift and Alt, which a game took for your own keys (Ctrl = crouch). If your deck still has the codes of an earlier version, Deck offers to write the new ones at the bottom of its window: one click, no new calibration. Earlier codes are still recognised, but earlier versions of Deck do not know the new ones: update Deck on every computer you use the deck with. An app that used the deck's codes directly as hotkeys no longer gets them: give the key a shortcut in Deck instead.
- **Windows**: the window no longer has the Windows title bar. The minimise, maximise and close buttons are part of the interface; the window is moved by its top (logo, page title) and resized by its edges.
- The page title and the profile picker stay in place while the page scrolls.

#### Fixed
- **macOS / Linux**: menu and button icons showed as one placeholder glyph (egui's symbol fonts are opt-in since 0.37); the few symbols no bundled font has were replaced.
- Knobs page tip: "switches the system audio output" instead of "the Windows output".
- Choices in a row (on key press, language…), badges and status labels: the text is centred vertically, and every choice keeps the same size.
- **Windows**: a shortcut sent by a key no longer makes a game believe you let go of Ctrl or Shift: Deck presses them back right after it.

### Français
#### Ajouté
- **Laisser les LED à une autre appli** : un interrupteur en haut des réglages de la page Éclairage. Deck n'envoie alors plus ni effet de fond ni barre de volume au deck, même au démarrage ou au branchement, pour qu'une appli RGB pour tout le PC puisse gérer ses LED. Avec le firmware maison, l'effet à l'appui se joue toujours par-dessus les couleurs de cette appli et se règle toujours dans Deck. Option désactivée, Deck renvoie son propre éclairage.
- README : captures d'écran de l'appli. Page du firmware : comment piloter les LED depuis une autre appli.

#### Modifié
- **Les jeux ne réagissent plus au deck** : il envoie maintenant des codes multimédia que rien n'utilise (`0x120–0x12B` pour les touches, `0x130–0x135` pour les potentiomètres) au lieu de F13–F24 avec Ctrl, Maj et Alt, qu'un jeu prenait pour tes propres touches (Ctrl = s'accroupir). Si ton deck a encore les codes d'une version précédente, Deck propose d'écrire les nouveaux en bas de sa fenêtre : un clic, sans nouvelle calibration. Les anciens codes restent reconnus, mais les versions précédentes de Deck ne connaissent pas les nouveaux : mets Deck à jour sur chaque ordinateur où tu utilises le deck. Une appli qui utilisait directement les codes du deck comme raccourcis ne les reçoit plus : règle plutôt un raccourci sur la touche dans Deck.
- **Windows** : la fenêtre n'a plus la barre de titre de Windows. Les boutons réduire, agrandir et fermer font partie de l'interface ; la fenêtre se déplace par le haut (logo, titre de la page) et se redimensionne par ses bords.
- Le titre de la page et le sélecteur de profil restent en place quand la page défile.

#### Corrigé
- **macOS / Linux** : les icônes du menu et des boutons s'affichaient toutes avec le même glyphe de remplacement (les polices de symboles d'egui sont optionnelles depuis la 0.37) ; les quelques symboles absents de toutes les polices embarquées ont été remplacés.
- Astuce de la page Potentiomètres : « bascule la sortie audio du système » au lieu de « la sortie Windows ».
- Choix en ligne (à l'appui, langue…), badges et pastilles d'état : le texte est centré verticalement, et tous les choix gardent la même taille.
- **Windows** : un raccourci envoyé par une touche ne fait plus croire à un jeu que tu as lâché Ctrl ou Maj : Deck les réenfonce juste après.

## [1.3.2] — 2026-12-06

### English
#### Fixed
- **macOS**: <kbd>⌘C</kbd>, <kbd>⌘X</kbd> and <kbd>⌘V</kbd> can be recorded as key shortcuts (egui turned them into clipboard events, so the recorder never saw them).
- **macOS**: modifiers are named **Control, Option, Shift, Cmd**, in Apple's order, instead of Ctrl, Alt, Win (shortcuts, deck codes, debug tool).

### Français
#### Corrigé
- **macOS** : <kbd>⌘C</kbd>, <kbd>⌘X</kbd> et <kbd>⌘V</kbd> peuvent être enregistrés comme raccourcis de touche (egui les transformait en événements de presse-papiers, que l'enregistrement ne voyait jamais).
- **macOS** : les modificateurs s'appellent **Control, Option, Shift, Cmd**, dans l'ordre d'Apple, au lieu de Ctrl, Alt, Win (raccourcis, codes du deck, outil de debug).

## [1.3.1] — 2026-12-06

### English
#### Added
- **macOS: per-app volume** for the knobs' *Applications* mode (macOS 14.2+): the apps that play sound are listed (a browser's audio helper counts as the browser), and below 100 % Deck mutes the app's own output through a Core Audio process tap and plays it again at the chosen volume. Needs the **System Audio Recording** permission.
- **macOS: `Deck.app` in a drag-and-drop `.dmg`** (menu bar app, ad hoc signature, usage description for system audio recording).
- README (EN/FR): complete macOS setup — the three permissions and what each is for, adding Deck back when it is missing, what to do after each update, the debug tool.

#### Changed
- **Deck codes**: keys now send `Ctrl+Shift+F13–F24` (knobs keep `Ctrl+Alt+Shift+F13–F18`): never a bare F-key, which systems reserve (`F14`/`F15` change the display brightness on macOS). Codes written by earlier versions are still recognised; **run Device → Set up the deck… again, Step 1 included**, to switch.
- **macOS**: output volume and mute through CoreAudio — a few milliseconds per knob notch instead of ~250 ms (two `osascript` runs).

#### Fixed
- **macOS: custom firmware detected** (it showed as the original firmware): Deck sends the HID `SET_IDLE` request the deck's USB stack waits for before answering, opens the deck in shared mode, finds the programming interface without an interface number, and retries every 5 s while the deck cannot be opened.
- **macOS: knob calibration** stopped on "This code is already linked to Key 10": a report's modifiers now reach the decoder before its key.
- **macOS**: menu bar icon clicks, Input Monitoring prompt (Deck resumes by itself once allowed), interface language follows the Mac's.
- **macOS / Linux**: the on-screen overlay follows its position and margin settings, and no longer flickers on each volume step.
- **Windows**: a shortcut sent by a key no longer gets the deck's Ctrl / Shift added (Ctrl+C stayed Ctrl+C after the new codes).
- **Debug tool**: no longer crashes at start-up on macOS; shows each control's current code.
- Keys page: the unknown-code warning is cleared once calibration starts.

### Français
#### Ajouté
- **macOS : volume par appli** pour le mode *Applications* des potentiomètres (macOS 14.2+) : les applis qui jouent du son sont listées (le processus audio d'un navigateur compte comme le navigateur), et sous 100 % Deck coupe la sortie propre de l'appli via une prise audio Core Audio et la rejoue au volume choisi. Demande l'autorisation **Enregistrement audio du système**.
- **macOS : `Deck.app` dans un `.dmg` à glisser-déposer** (appli de barre des menus, signature ad hoc, description d'usage pour l'enregistrement audio du système).
- README (EN/FR) : installation macOS complète — les trois autorisations et leur rôle, rajouter Deck quand il manque, que faire après chaque mise à jour, l'outil de debug.

#### Modifié
- **Codes du deck** : les touches envoient désormais `Ctrl+Maj+F13–F24` (les potentiomètres gardent `Ctrl+Alt+Maj+F13–F18`) : jamais une touche F seule, que les systèmes se réservent (`F14`/`F15` changent la luminosité de l'écran sous macOS). Les codes écrits par les versions précédentes restent reconnus ; **refais Appareil → Configurer le deck…, étape 1 comprise**, pour passer aux nouveaux.
- **macOS** : volume et muet de la sortie via CoreAudio — quelques millisecondes par cran au lieu d'environ 250 ms (deux lancements d'`osascript`).

#### Corrigé
- **macOS : firmware maison détecté** (il apparaissait comme le firmware d'origine) : Deck envoie la requête HID `SET_IDLE` que la pile USB du deck attend avant de répondre, ouvre le deck en mode partagé, trouve l'interface de programmation sans numéro d'interface et réessaie toutes les 5 s tant que le deck ne peut pas être ouvert.
- **macOS : calibration des potentiomètres** bloquée sur « Ce code est déjà associé à Touche 10 » : les modificateurs d'un rapport arrivent maintenant au décodeur avant sa touche.
- **macOS** : clics sur l'icône de la barre des menus, demande de Surveillance de l'entrée (Deck reprend tout seul une fois autorisé), langue de l'interface alignée sur celle du Mac.
- **macOS / Linux** : le bandeau à l'écran suit ses réglages de position et de marges, et ne clignote plus à chaque cran de volume.
- **Windows** : un raccourci envoyé par une touche ne reçoit plus les Ctrl / Maj du deck (Ctrl+C reste Ctrl+C avec les nouveaux codes).
- **Outil de debug** : ne plante plus au démarrage sous macOS ; affiche le code actuel de chaque contrôle.
- Page Touches : l'avertissement de code inconnu s'efface dès le début de la calibration.

## [1.3.0] — 2026-12-05

First release on the public repository. / Première version publiée sur le dépôt public.

### English
#### Added
- **Linux and macOS ports** (raw input through `evdev` / `IOHIDManager`, audio through `pactl` / AppleScript), with Windows, Linux and macOS builds on every push.
- **`deck-tool`**: one bilingual interactive assistant for update mode (`UBOOT`), flash backup, chip key file, firmware build, flashing and factory restore.
- **New bilingual interface (FR/EN)**, a lightweight tray daemon (~3 MB RAM) and a settings window started on demand.
- **Firmware 1.5**: key LEDs turn off when the PC is off or asleep (build option); the deck reports its effect clock, so the app's preview follows the real effect.
- **Firmware 1.4 / volume on the keys**: target or chosen colour, own brightness, delay before the effect comes back.
- Debug tool in French and English; "DECK" wordmark; firmware version and repository link on the Device and About pages.
- Complete FR/EN documentation, MIT licence, public scripts without hard-coded keys.

#### Changed
- An unreadable configuration is kept as `config.toml.bak` instead of being lost; the previous one is kept as `config.prev.toml`.
- Dashboard: the deck sits in the same card as on the Keys page.

### Français
#### Ajouté
- **Versions Linux et macOS** (lecture des entrées via `evdev` / `IOHIDManager`, audio via `pactl` / AppleScript), avec compilation Windows, Linux et macOS à chaque push.
- **`deck-tool`** : un seul assistant interactif bilingue pour le mode mise à jour (`UBOOT`), la sauvegarde de la flash, le fichier de clé de la puce, la compilation, le flashage et la restauration d'usine.
- **Nouvelle interface bilingue (FR/EN)**, démon léger en zone de notification (~3 Mo de RAM) et fenêtre de réglages lancée à la demande.
- **Firmware 1.5** : les LEDs des touches s'éteignent quand le PC est éteint ou en veille (option de compilation) ; le deck transmet l'horloge de ses effets, l'aperçu de l'appli suit donc l'effet réel.
- **Firmware 1.4 / volume sur les touches** : couleur de la cible ou couleur choisie, luminosité propre, délai avant le retour de l'effet.
- Outil de debug en français et en anglais ; logo texte « DECK » ; version du firmware et lien vers le dépôt dans les pages Appareil et À propos.
- Documentation FR/EN complète, licence MIT, scripts publics sans clés en dur.

#### Modifié
- Une configuration illisible est conservée en `config.toml.bak` au lieu d'être perdue ; la précédente est gardée en `config.prev.toml`.
- Tableau de bord : le deck est dans la même carte que sur la page Touches.

## [1.2.0] — 2026-11-30

Windows only, released before the public repository. / Windows uniquement, publiée avant le dépôt public.

### English
- **Custom deck firmware** (JieLi AC6321A, compatible with the original: USB `1189:8840`, programming protocol): built-in effects, gamma correction, updates without the ESP32.
- **Lighting tab**: 9 backgrounds (static, per key, 2–3-colour gradient with angle, rainbow, cycle, breathing, twinkle, fire) and 4 press effects (flash, ripple, cross, rainbow) with colour, duration up to 10 s, fade or cut, separate brightnesses; per-key preview.
- Volume shown on the keys while turning a knob (RAM only, no flash wear).
- Device tab: firmware version, restart in update mode.
- Hardware tools: `UBOOT` entry with an ESP32-C6, flash backup / verified restore, pin test firmware and full pinout.

### Français
- **Firmware maison du deck** (JieLi AC6321A, compatible avec l'original : USB `1189:8840`, protocole de programmation) : effets intégrés, correction gamma, mises à jour sans ESP32.
- **Onglet Éclairage** : 9 fonds (fixe, par touche, dégradé 2–3 couleurs avec angle, arc-en-ciel, cycle, respiration, étoiles, feu) et 4 effets à l'appui (éclat, onde, croix, arc-en-ciel) avec couleur, durée jusqu'à 10 s, fondu ou arrêt net, luminosités séparées ; aperçu par touche.
- Volume affiché sur les touches en tournant un potentiomètre (en RAM, sans usure de la flash).
- Onglet Appareil : version du firmware, redémarrage en mode mise à jour.
- Outils matériels : passage en `UBOOT` avec un ESP32-C6, sauvegarde / restauration vérifiée de la flash, firmware de test des broches et brochage complet.

## [1.1.1] — 2026-11-29

### English
- Icons restored (symbol font loaded as a fallback since the OpenGL renderer); output and app lists keep their buttons visible and shorten long names; plainer overlay; controls named for accessibility.

### Français
- Icônes rétablies (police de symboles chargée en secours depuis le rendu OpenGL) ; les listes de sorties et d'applis gardent leurs boutons visibles et raccourcissent les noms longs ; bandeau plus sobre ; contrôles nommés pour l'accessibilité.

## [1.1.0] — 2026-11-29

### English
- Deck orientation (portrait, landscape with knobs on the left or right): the picture turns, keys and knobs are renumbered.
- Layout adapts to the window size.
- OpenGL renderer instead of wgpu: 3× less reserved memory, smaller executable, no third-party Vulkan overlay layers injected.
- Crash log in `%APPDATA%\deck\crash.log`.

### Français
- Orientation du deck (portrait, paysage avec les potentiomètres à gauche ou à droite) : le visuel tourne, touches et potentiomètres sont renumérotés.
- Mise en page adaptée à la taille de la fenêtre.
- Rendu OpenGL à la place de wgpu : 3 fois moins de mémoire réservée, exécutable plus léger, plus d'injection des couches d'overlays Vulkan tierces.
- Journal de plantage dans `%APPDATA%\deck\crash.log`.

## [1.0.0] — 2026-11-29

### English
- First version, for Windows: sounds, shortcuts, app launcher, per-app and per-output volume, default output switching, native on-screen overlay, lighting, profiles, 4 themes, tray icon, start with Windows.
- `deck-core`: HID access, programming protocol, raw input filtered on the deck, decoding of the 18 controls.
- `deck-debug`: diagnostic tool (raw log, learning, LEDs). CI builds, tests and publishes a release on each tag.

### Français
- Première version, pour Windows : sons, raccourcis, lancement d'applis, volume par appli et par sortie, changement de sortie par défaut, bandeau natif à l'écran, éclairage, profils, 4 thèmes, icône en zone de notification, démarrage avec Windows.
- `deck-core` : accès HID, protocole de programmation, entrées brutes filtrées sur le deck, décodage des 18 contrôles.
- `deck-debug` : outil de diagnostic (journal brut, apprentissage, LEDs). La CI compile, teste et publie une release à chaque tag.

[1.4.0]: https://github.com/vv7r/deck-macropad/releases/tag/v1.4.0
[1.3.2]: https://github.com/vv7r/deck-macropad/releases/tag/v1.3.2
[1.3.1]: https://github.com/vv7r/deck-macropad/releases/tag/v1.3.1
[1.3.0]: https://github.com/vv7r/deck-macropad/releases/tag/v1.3.0
