/*
 * Deck firmware (12-key + 2-rotary-knob macropad, JieLi AC6321A / BD19 chip).
 * Replaces apps/hid/examples/idle/app_idle.c in fw-AC63_BT_SDK (copied by build.ps1).
 *
 * Compatible with the factory firmware and the Deck app:
 *  - USB 1189:8840, MI_00 = vendor channel (report 3, 64 bytes), MI_01 = keyboard/mouse/media;
 *  - "CH57x 884x" programming protocol: 03 FE <id> <layer> <type> ... / 03 AA AA / 03 FD FE FF;
 *  - LED: 03 FE B0 <layer> 08 .. 01 00 <code> (code = color<<4 | mode).
 * Additions (03 FA ... commands): built-in effects, per-key color, live frames streamed by the app
 * (in RAM: zero flash wear), version query, LEDs off while the PC is off (build option).
 *
 * Pinout (hardware/testfw/BROCHAGE.md):
 *  - matrix: columns PA2, PA1, PA0, PB2 pulled low in turn; rows PB8, PB9, PA3, PA4 read;
 *    protocol ID of a key = column * 4 + row + 1 (= PCB KEYn silkscreen);
 *    column PB2: row PB8 = left knob click (id 17), row PB9 = right knob click (id 20);
 *  - left knob: PA7 (A) + PB1 (B), ids 16 (CCW) / 18 (CW);
 *  - right knob: USB1 DM1 (A) + DP1 (B), ids 19 / 21;
 *  - addressable LEDs: data on PA5, LED n matches key with id n.
 *
 * Firmware du deck (macropad 12 touches + 2 boutons rotatifs, puce JieLi AC6321A / BD19).
 * Remplace apps/hid/examples/idle/app_idle.c du SDK fw-AC63_BT_SDK (copié par build.ps1).
 *
 * Compatible avec le firmware d'origine et l'app Deck :
 *  - USB 1189:8840, MI_00 = canal fournisseur (rapport 3, 64 octets), MI_01 = clavier/souris/multimédia ;
 *  - protocole de programmation « CH57x 884x » : 03 FE <id> <couche> <type> ... / 03 AA AA / 03 FD FE FF ;
 *  - LED : 03 FE B0 <couche> 08 .. 01 00 <code> (code = couleur<<4 | mode).
 * Ajouts (commandes 03 FA ...) : effets intégrés, couleur par touche, images envoyées en direct par l'app
 * (en RAM : aucune usure de la flash), interrogation de version, LED éteintes PC éteint (option de compilation).
 *
 * Brochage (hardware/testfw/BROCHAGE.md) :
 *  - matrice : colonnes PA2, PA1, PA0, PB2 mises à la masse tour à tour ; lignes PB8, PB9, PA3, PA4 lues ;
 *    identifiant de protocole d'une touche = colonne * 4 + ligne + 1 (= sérigraphie KEYn du circuit) ;
 *    colonne PB2 : ligne PB8 = clic du bouton gauche (id 17), ligne PB9 = clic du bouton droit (id 20) ;
 *  - bouton gauche : PA7 (A) + PB1 (B), ids 16 (gauche) / 18 (droite) ;
 *  - bouton droit : USB1 DM1 (A) + DP1 (B), ids 19 / 21 ;
 *  - LED adressables : donnée sur PA5, la LED n est celle de la touche d'id n.
 */
#include "system/app_core.h"
#include "system/includes.h"
#include "server/server_core.h"
#include "app_config.h"
#include "app_action.h"
#include "asm/gpio.h"
#include "asm/ledc.h"
#include "usb/device/hid.h"

#define LOG_TAG_CONST       APP_IDLE
#define LOG_TAG             "[DECK]"
#define LOG_ERROR_ENABLE
#define LOG_INFO_ENABLE
#include "debug.h"

#if CONFIG_APP_IDLE

#define FW_VERSION_MAJOR    1
#define FW_VERSION_MINOR    5

/* Build option: turn the key LEDs off while the PC is off or asleep (1 = yes, 0 = no, LEDs always on).
 * Many motherboards keep USB powered when the PC is off: the deck then sees no USB frames (SOF) any more.
 * build.ps1 -LedsWithPc On|Off and deck-tool step [4] set it; default below.
 *
 * Option de compilation : éteindre les LED des touches quand le PC est éteint ou en veille
 * (1 = oui, 0 = non, LED toujours allumées). Beaucoup de cartes mères laissent l'USB alimenté
 * PC éteint : le deck ne reçoit alors plus de trames USB (SOF).
 * build.ps1 -LedsWithPc On|Off et l'étape [4] de deck-tool la règlent ; valeur par défaut ci-dessous. */
#ifndef DECK_LEDS_OFF_WITH_PC
#define DECK_LEDS_OFF_WITH_PC 1
#endif

/* ------------------------------------------------------------------------------------------------ */
/* SDK declarations used / Déclarations du SDK utilisées                                            */
/* ------------------------------------------------------------------------------------------------ */
void usb_start(void);
void usb1_iomode(u32 enable);
u32 custom_hid_tx_data(const usb_dev usb_id, const u8 *buffer, u32 len);
void custom_hid_set_rx_hook(void *priv, void (*rx_hook)(void *priv, u8 *buf, u32 len));
u32 hid_send_data(const void *p, u32 len);
void ledc_init(const struct ledc_platform_data *arg);
void ledc_rgb_to_buf(u8 r, u8 g, u8 b, u8 *buf, int idx);
void ledc_send_rgbbuf_isr(u8 index, u8 *rgbbuf, u32 led_num, u16 again_cnt);
void go_mask_usb_updata(void);
u16 usb_read_sofframe(const usb_dev id);

/* ------------------------------------------------------------------------------------------------ */
/* Controls / Contrôles                                                                             */
/* ------------------------------------------------------------------------------------------------ */
#define NIDS        22          /* IDs 0..21 (0 unused) / identifiants 0..21 (0 inutilisé) */
#define NLAYERS     3
#define MAX_CHORDS  18
#define ID_KNOB0_CCW 16
#define ID_KNOB0_CLICK 17
#define ID_KNOB0_CW 18
#define ID_KNOB1_CCW 19
#define ID_KNOB1_CLICK 20
#define ID_KNOB1_CW 21

static const u8 cols[4] = { IO_PORTA_02, IO_PORTA_01, IO_PORTA_00, IO_PORTB_02 };
static const u8 rows[4] = { IO_PORTB_08, IO_PORTB_09, IO_PORTA_03, IO_PORTA_04 };
static const u8 col3_ids[4] = { ID_KNOB0_CLICK, ID_KNOB1_CLICK, 0, 0 };

static u8 matrix_id(u8 c, u8 r)
{
    return c < 3 ? c * 4 + r + 1 : col3_ids[r];
}

/* ------------------------------------------------------------------------------------------------ */
/* Bindings (original protocol) and storage / Affectations (protocole d'origine) et stockage        */
/* ------------------------------------------------------------------------------------------------ */
enum { KIND_NONE = 0, KIND_KEYS = 1, KIND_MEDIA = 2, KIND_MOUSE = 3 };

struct binding {
    u8 kind;
    u8 n;                       /* KIND_KEYS: chord count; KIND_MOUSE: data length / KIND_KEYS : nombre d'accords ; KIND_MOUSE : longueur des données */
    u8 data[2 * MAX_CHORDS];    /* KEYS: (modifiers, key); MEDIA: LE usage; MOUSE: raw / KEYS : (modificateurs, touche) ; MEDIA : usage LE ; MOUSE : brut */
};

#define BIND_MAGIC  0x44454B31  /* "DEK1" */
struct layer_store {
    u32 magic;
    struct binding b[NIDS];
};

static struct layer_store layers[NLAYERS];
static u8 layer_dirty[NLAYERS];
static u8 active_layer;

#define VM_ID_LAYER0    19      /* 19, 20, 21 */
#define VM_ID_LED       2

static void default_layer(struct layer_store *s, int layer)
{
    memset(s, 0, sizeof(*s));
    s->magic = BIND_MAGIC;
    if (layer != 0) {
        return;
    }
    /* Values written by the Deck app wizard: F13..F24 and Ctrl+Alt+Shift+F13..F18.
     * Valeurs écrites par l'assistant de l'app Deck : F13..F24 et Ctrl+Alt+Shift+F13..F18. */
    for (int id = 1; id <= 12; id++) {
        s->b[id].kind = KIND_KEYS;
        s->b[id].n = 1;
        s->b[id].data[0] = 0;
        s->b[id].data[1] = 0x68 + (id - 1);
    }
    for (int id = 16; id <= 21; id++) {
        s->b[id].kind = KIND_KEYS;
        s->b[id].n = 1;
        s->b[id].data[0] = 0x07;
        s->b[id].data[1] = 0x68 + (id - 16);
    }
}

/* ------------------------------------------------------------------------------------------------ */
/* Lighting / Éclairage                                                                             */
/* ------------------------------------------------------------------------------------------------ */
/* Background effects (5 and 7 = legacy "reactive" / "ripple", converted to off background + press effect)
 * Effets de fond (5 et 7 = anciens « à l'appui » / « onde », convertis en fond éteint + effet à l'appui) */
enum {
    FX_OFF = 0, FX_STATIC, FX_PERKEY, FX_RAINBOW, FX_BREATH, FX_LEGACY_REACTIVE, FX_CYCLE, FX_LEGACY_RIPPLE,
    FX_GRADIENT, FX_TWINKLE, FX_FIRE,
    FX_COUNT
};
/* Press effects, overlaid on the background / Effets à l'appui, superposés au fond */
enum { PR_NONE = 0, PR_FLASH, PR_RIPPLE, PR_CROSS, PR_RAINBOW, PR_COUNT };

#define NLED        16          /* 12 keys + margin (optional status LED at end of chain) / 12 touches + marge (une LED d'état éventuelle en fin de chaîne) */
#define LED_MAGIC   0x4C454434  /* "LED4" */
struct led_store {
    u32 magic;
    u8 effect;
    u8 speed;                   /* 1..255 */
    u8 bright;                  /* 0..255 */
    u8 rgb[3];                  /* background color / couleur du fond */
    u8 rgb2[3];                 /* second color (gradient) / seconde couleur (dégradé) */
    u8 press;                   /* press effect / effet à l'appui */
    u8 press_rgb[3];
    u8 press_time;              /* press effect duration, in tenths of a second (1..100) / durée de l'effet à l'appui, en dixièmes de seconde (1..100) */
    u8 press_bright;            /* press effect brightness (0 = same as background) / luminosité de l'effet à l'appui (0 = comme le fond) */
    u8 press_immediate;         /* 1 = stays lit for full duration then cuts off; 0 = fade / 1 = reste allumé toute la durée puis s'éteint d'un coup ; 0 = fondu */
    u8 key_rgb[NLED][3];        /* per-key colors (FX_PERKEY), index = id - 1 / couleurs par touche (FX_PERKEY), index = id - 1 */
    u8 grad_rgb[NLED][3];       /* gradient (FX_GRADIENT) computed by the app (angle, 2 or 3 colors) / dégradé (FX_GRADIENT) calculé par l'app (angle, 2 ou 3 couleurs) */
};

/* Gamma 2.2 correction: LEDs display colors as seen on screen.
 * Correction gamma 2,2 : les LED affichent la couleur telle qu'on la voit à l'écran. */
static const u8 gamma22[256] = {
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2,
    3, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 8, 8, 8, 9, 9, 9, 10, 10, 11, 11, 11, 12,
    12, 13, 13, 13, 14, 14, 15, 15, 16, 16, 17, 17, 18, 18, 19, 19, 20, 20, 21, 22, 22, 23, 23, 24, 25, 25, 26, 26, 27, 28, 28, 29,
    30, 30, 31, 32, 33, 33, 34, 35, 35, 36, 37, 38, 39, 39, 40, 41, 42, 43, 43, 44, 45, 46, 47, 48, 49, 49, 50, 51, 52, 53, 54, 55,
    56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 73, 74, 75, 76, 77, 78, 79, 81, 82, 83, 84, 85, 87, 88, 89, 90,
    91, 93, 94, 95, 97, 98, 99, 100, 102, 103, 105, 106, 107, 109, 110, 111, 113, 114, 116, 117, 119, 120, 121, 123, 124, 126, 127, 129, 130, 132, 133, 135,
    137, 138, 140, 141, 143, 145, 146, 148, 149, 151, 153, 154, 156, 158, 159, 161, 163, 165, 166, 168, 170, 172, 173, 175, 177, 179, 181, 182, 184, 186, 188, 190,
    192, 194, 196, 197, 199, 201, 203, 205, 207, 209, 211, 213, 215, 217, 219, 221, 223, 225, 227, 229, 231, 234, 236, 238, 240, 242, 244, 246, 248, 251, 253, 255,
};
static struct led_store ledcfg;
static u8 led_dirty;

/* Original LED code palette (color 0..7), vivid colors (output goes through gamma22)
 * Palette du code LED d'origine (couleur 0..7), en couleurs vives (la sortie passe par gamma22) */
static const u8 legacy_palette[8][3] = {
    {255, 255, 255}, {255, 0, 0}, {255, 90, 0}, {255, 200, 0},
    {0, 255, 40}, {0, 220, 255}, {0, 60, 255}, {150, 0, 255},
};

static void default_leds(void)
{
    memset(&ledcfg, 0, sizeof(ledcfg));
    ledcfg.magic = LED_MAGIC;
    ledcfg.effect = FX_STATIC;
    ledcfg.speed = 128;
    ledcfg.bright = 200;
    memcpy(ledcfg.rgb, legacy_palette[1], 3);
    memcpy(ledcfg.rgb2, legacy_palette[6], 3);
    ledcfg.press = PR_NONE;
    memcpy(ledcfg.press_rgb, legacy_palette[0], 3);
    ledcfg.press_time = 10;
    ledcfg.press_bright = 255;
    for (int i = 0; i < NLED; i++) {
        memcpy(ledcfg.key_rgb[i], legacy_palette[6], 3);
        for (int c = 0; c < 3; c++) {          /* default gradient: red -> blue / dégradé par défaut : rouge -> bleu */
            ledcfg.grad_rgb[i][c] = (legacy_palette[1][c] * (11 - (i % 12)) + legacy_palette[6][c] * (i % 12)) / 11;
        }
    }
}

/* Legacy "reactive" / "ripple" effects: off background + press effect of the same color.
 * Anciens effets « à l'appui » / « onde » : fond éteint + effet à l'appui de la même couleur. */
static void normalize_effect(void)
{
    if (ledcfg.effect == FX_LEGACY_REACTIVE || ledcfg.effect == FX_LEGACY_RIPPLE) {
        ledcfg.press = ledcfg.effect == FX_LEGACY_REACTIVE ? PR_FLASH : PR_RIPPLE;
        memcpy(ledcfg.press_rgb, ledcfg.rgb, 3);
        ledcfg.effect = FX_OFF;
    }
    if (ledcfg.effect >= FX_COUNT) {
        ledcfg.effect = FX_STATIC;
    }
    if (ledcfg.press >= PR_COUNT) {
        ledcfg.press = PR_NONE;
    }
    if (!ledcfg.press_time) {
        ledcfg.press_time = 10;
    }
    if (ledcfg.press_time > 100) {
        ledcfg.press_time = 100;
    }
    if (!ledcfg.press_bright) {
        ledcfg.press_bright = 255;
    }
}

/* Original LED code: color<<4 | mode (0 off, 1 static, 2/3 ripple on press, 4 reactive on press)
 * Code LED d'origine : couleur<<4 | mode (0 éteint, 1 fixe, 2/3 vague à l'appui, 4 à l'appui) */
static void apply_legacy_led(u8 code)
{
    u8 mode = code & 0x0f;
    u8 color = (code >> 4) & 0x07;
    ledcfg.press = PR_NONE;
    if (code == 0x10 || mode == 0) {
        ledcfg.effect = FX_OFF;
        return;
    }
    memcpy(ledcfg.rgb, legacy_palette[color], 3);
    switch (mode) {
    case 1:
        ledcfg.effect = FX_STATIC;
        break;
    case 2:
    case 3:
        ledcfg.effect = FX_LEGACY_RIPPLE;
        break;
    case 4:
        ledcfg.effect = FX_LEGACY_REACTIVE;
        break;
    default:
        ledcfg.effect = FX_STATIC;
        memcpy(ledcfg.rgb, legacy_palette[0], 3);
        break;
    }
    ledcfg.press_time = 10;
    normalize_effect();
}

/* ------------------------------------------------------------------------------------------------ */
/* Event queue (interrupt scan -> task) / File d'événements (balayage sous interruption -> tâche)   */
/* ------------------------------------------------------------------------------------------------ */
#define EVQ 32
static volatile u8 evq_id[EVQ], evq_down[EVQ];
static volatile u8 evq_w, evq_r;

static void ev_push(u8 id, u8 down)
{
    u8 n = (evq_w + 1) % EVQ;
    if (n == evq_r || id == 0) {
        return;
    }
    evq_id[evq_w] = id;
    evq_down[evq_w] = down;
    evq_w = n;
}

/* ------------------------------------------------------------------------------------------------ */
/* Scanning: matrix (one column per ms) + encoders / Balayage : matrice (une colonne par ms) + encodeurs */
/* ------------------------------------------------------------------------------------------------ */
static u8 cur_col;
static u8 key_state[4];         /* bit r = key (column, row) pressed (debounced) / bit r = touche (colonne, ligne) appuyée (après anti-rebond) */
static u8 key_cnt[4][4];

struct encoder {
    u8 a, b;                    /* pins / broches */
    u8 id_a_first, id_b_first;  /* emitted ID depending on which line fell first / id émis selon la ligne tombée en premier */
    u8 prev;                    /* previous state (a<<1 | b) / état précédent (a<<1 | b) */
    u8 first;                   /* 0 = none, 1 = A fell first, 2 = B fell first / 0 = aucune, 1 = A tombée d'abord, 2 = B tombée d'abord */
    u8 seen_low;                /* both lines went low / les deux lignes sont passées à 0 */
};
static struct encoder enc[2] = {
    { IO_PORTA_07, IO_PORTB_01, ID_KNOB0_CCW, ID_KNOB0_CW, 3, 0, 0 },
    { IO_PORT_DM1, IO_PORT_DP1, ID_KNOB1_CCW, ID_KNOB1_CW, 3, 0, 0 },
};

static void enc_poll(struct encoder *e)
{
    u8 s = (gpio_read(e->a) ? 2 : 0) | (gpio_read(e->b) ? 1 : 0);
    if (s == e->prev) {
        return;
    }
    if (e->prev == 3) {                     /* leaving idle: which line falls first? / on quitte le repos : quelle ligne tombe d'abord ? */
        e->first = (s == 1) ? 1 : (s == 2) ? 2 : 0;
        e->seen_low = 0;
    }
    if (s == 0) {
        e->seen_low = 1;
    }
    if (s == 3) {                           /* back to idle: one full detent / retour au repos : un cran complet */
        if (e->seen_low && e->first) {
            u8 id = e->first == 1 ? e->id_a_first : e->id_b_first;
            ev_push(id, 1);
            ev_push(id, 0);
        }
        e->first = 0;
        e->seen_low = 0;
    }
    e->prev = s;
}

static void pin_input_pu(u8 io)
{
    gpio_set_direction(io, 1);
    gpio_set_pull_down(io, 0);
    gpio_set_pull_up(io, 1);
    gpio_set_die(io, 1);
}

static void scan_tick(void *p)
{
    /* column cur_col has been pulled low for 1 ms: read rows / la colonne cur_col est à la masse depuis 1 ms : lecture des lignes */
    u8 raw = 0;
    for (int r = 0; r < 4; r++) {
        if (!gpio_read(rows[r])) {
            raw |= BIT(r);
        }
    }
    pin_input_pu(cols[cur_col]);
    for (int r = 0; r < 4; r++) {
        u8 now = !!(raw & BIT(r));
        u8 was = !!(key_state[cur_col] & BIT(r));
        if (now != was) {
            if (++key_cnt[cur_col][r] >= 3) {           /* stable for 3 scans (~12 ms) / stable 3 balayages (~12 ms) */
                key_cnt[cur_col][r] = 0;
                key_state[cur_col] ^= BIT(r);
                ev_push(matrix_id(cur_col, r), now);
            }
        } else {
            key_cnt[cur_col][r] = 0;
        }
    }
    cur_col = (cur_col + 1) & 3;
    gpio_direction_output(cols[cur_col], 0);

    enc_poll(&enc[0]);
    enc_poll(&enc[1]);
}

/* ------------------------------------------------------------------------------------------------ */
/* HID output (kbd report 1, media report 5, mouse report 2) / Sortie HID (clavier 1, média 5, souris 2) */
/* ------------------------------------------------------------------------------------------------ */
struct step {
    u8 type;                    /* 1 chord down, 2 chord up, 3 media down, 4 media up / 1 accord appuyé, 2 accord relâché, 3 média appuyé, 4 média relâché */
    u8 mods, key;
    u16 usage;
};
#define STEPQ 64
static struct step steps[STEPQ];
static u8 st_w, st_r;

static u8 held[NIDS];           /* keys held with a single chord / touches maintenues avec un accord unique */
static u8 last_kbd[9], last_media[3];
static u8 step_mods, step_key;  /* chord currently playing (macro / detent) / accord en cours de lecture (macro / cran) */
static u16 media_usage;

static void step_push(u8 type, u8 mods, u8 key, u16 usage)
{
    u8 n = (st_w + 1) % STEPQ;
    if (n == st_r) {
        return;
    }
    steps[st_w].type = type;
    steps[st_w].mods = mods;
    steps[st_w].key = key;
    steps[st_w].usage = usage;
    st_w = n;
}

static void send_kbd(void)
{
    u8 rep[9] = { 0x01, 0, 0, 0, 0, 0, 0, 0, 0 };
    int k = 3;
    for (int id = 1; id < NIDS; id++) {
        if (!held[id]) {
            continue;
        }
        struct binding *b = &layers[active_layer].b[id];
        rep[1] |= b->data[0];
        if (b->data[1] && k < 9) {
            rep[k++] = b->data[1];
        }
    }
    rep[1] |= step_mods;
    if (step_key && k < 9) {
        rep[k++] = step_key;
    }
    if (memcmp(rep, last_kbd, sizeof(rep))) {
        memcpy(last_kbd, rep, sizeof(rep));
        hid_send_data(rep, sizeof(rep));
    }
}

static void send_media(u16 usage)
{
    u8 rep[3] = { 0x05, usage & 0xff, usage >> 8 };
    if (memcmp(rep, last_media, sizeof(rep))) {
        memcpy(last_media, rep, sizeof(rep));
        hid_send_data(rep, sizeof(rep));
    }
}

static int is_rotation(u8 id)
{
    return id == ID_KNOB0_CCW || id == ID_KNOB0_CW || id == ID_KNOB1_CCW || id == ID_KNOB1_CW;
}

static void led_key_event(u8 id);

static void handle_event(u8 id, u8 down)
{
    struct binding *b = &layers[active_layer].b[id];
    if (down) {
        led_key_event(id);
    }
    switch (b->kind) {
    case KIND_KEYS:
        if (b->n == 1 && !is_rotation(id)) {
            held[id] = down;                    /* single chord: held while key is held / accord unique : maintenu tant que la touche l'est */
            send_kbd();
        } else if (down) {                      /* macro or detent: chords played sequentially / macro ou cran : accords joués l'un après l'autre */
            for (int i = 0; i < b->n && i < MAX_CHORDS; i++) {
                step_push(1, b->data[2 * i], b->data[2 * i + 1], 0);
                step_push(2, 0, 0, 0);
            }
        }
        break;
    case KIND_MEDIA: {
        u16 usage = b->data[0] | (b->data[1] << 8);
        if (is_rotation(id)) {
            if (down) {
                step_push(3, 0, 0, usage);
                step_push(4, 0, 0, 0);
            }
        } else {
            media_usage = down ? usage : 0;
            send_media(media_usage);
        }
        break;
    }
    default:
        break;
    }
}

static void steps_tick(void)
{
    if (st_r == st_w) {
        return;
    }
    struct step *s = &steps[st_r];
    st_r = (st_r + 1) % STEPQ;
    switch (s->type) {
    case 1:
        step_mods = s->mods;
        step_key = s->key;
        send_kbd();
        break;
    case 2:
        step_mods = 0;
        step_key = 0;
        send_kbd();
        break;
    case 3:
        send_media(s->usage);
        break;
    case 4:
        send_media(media_usage);
        break;
    }
}

/* ------------------------------------------------------------------------------------------------ */
/* LED rendering / Rendu des LED                                                                    */
/* ------------------------------------------------------------------------------------------------ */
static struct ledc_platform_data ledc_cfg = {
    .index = 0, .port = IO_PORTA_05, .idle_level = 0, .out_inv = 0, .bit_inv = 1,
    .t_unit = t_42ns, .t1h_cnt = 24, .t1l_cnt = 7, .t0h_cnt = 7, .t0l_cnt = 24,
    .t_rest_cnt = 20000, .cbfun = NULL,
};
static u8 led_buf[3 * NLED] __attribute__((aligned(4)));
static u16 react[NLED];                 /* per-key press effect intensity (0..65535) / intensité de l'effet à l'appui par touche (0..65535) */
static u8 react_hue[NLED];              /* starting hue (rainbow press effect) / teinte de départ (effet à l'appui arc-en-ciel) */
static u8 twinkle[NLED];                /* "twinkle" background / fond « étoiles » */
static u8 fire[NLED], fire_target[NLED];/* "fire" background / fond « feu » */
static u8 live_rgb[NLED][3];
static u32 live_until;                  /* in 20 ms ticks; 0 = no live frame / en ticks de 20 ms ; 0 = pas d'image directe */
static u32 fx_t;                        /* effect time, in 20 ms ticks / temps de l'effet, en ticks de 20 ms */
static u32 rng = 0x2545F491;

static u8 rnd8(void)
{
    rng ^= rng << 13;
    rng ^= rng >> 17;
    rng ^= rng << 5;
    return rng >> 24;
}

#define NRIPPLE 8
static struct {
    u8 active;
    u8 x, y;                            /* center, in tenths of a key / centre, en dixièmes de touche */
    u16 t0;
} ripple[NRIPPLE];

/* Key position (id 1..12): column x 0..20, row y 0..30 (portrait, knobs at top).
 * Position d'une touche (id 1..12) : colonne x 0..20, ligne y 0..30 (portrait, boutons en haut). */
static void key_pos(u8 id, u8 *x, u8 *y)
{
    u8 c = (id - 1) / 4, r = (id - 1) % 4;
    *x = c * 10;
    *y = (3 - r) * 10;                  /* KEY1 at bottom-left / KEY1 en bas à gauche */
}

static void led_key_event(u8 id)
{
    if (id < 1 || id > 12) {
        return;
    }
    u8 x, y;
    key_pos(id, &x, &y);
    switch (ledcfg.press) {
    case PR_FLASH:
        react[id - 1] = 0xFFFF;
        break;
    case PR_RAINBOW:
        react[id - 1] = 0xFFFF;
        react_hue[id - 1] = rnd8();
        break;
    case PR_CROSS:
        for (u8 k = 1; k <= 12; k++) {
            u8 kx, ky;
            key_pos(k, &kx, &ky);
            if (k == id) {
                react[k - 1] = 0xFFFF;
            } else if ((kx == x || ky == y) && react[k - 1] < 0xBE00) {
                react[k - 1] = 0xBE00;
            }
        }
        break;
    case PR_RIPPLE: {
        /* free slot, otherwise the oldest ripple (otherwise rapid presses were ignored)
         * un emplacement libre, sinon l'onde la plus ancienne (sinon les appuis rapprochés étaient ignorés) */
        int slot = 0;
        u16 oldest = 0;
        for (int i = 0; i < NRIPPLE; i++) {
            if (!ripple[i].active) {
                slot = i;
                break;
            }
            u16 age = (fx_t - ripple[i].t0) & 0xffff;
            if (age >= oldest) {
                oldest = age;
                slot = i;
            }
        }
        ripple[slot].active = 1;
        ripple[slot].x = x;
        ripple[slot].y = y;
        ripple[slot].t0 = fx_t;
        break;
    }
    default:
        break;
    }
}

static void hsv(u16 h, u8 v, u8 *rgb)  /* h: 0..1535 / h : 0..1535 */
{
    u8 sec = h >> 8, f = h & 0xff;
    u8 up = (u16)v * f >> 8, dn = (u16)v * (255 - f) >> 8;
    switch (sec % 6) {
    case 0: rgb[0] = v;  rgb[1] = up; rgb[2] = 0;  break;
    case 1: rgb[0] = dn; rgb[1] = v;  rgb[2] = 0;  break;
    case 2: rgb[0] = 0;  rgb[1] = v;  rgb[2] = up; break;
    case 3: rgb[0] = 0;  rgb[1] = dn; rgb[2] = v;  break;
    case 4: rgb[0] = up; rgb[1] = 0;  rgb[2] = v;  break;
    default: rgb[0] = v; rgb[1] = 0;  rgb[2] = dn; break;
    }
}

static u8 scale8(u8 v, u8 s)
{
    return ((u16)v * s + 255) >> 8;
}

static u8 lerp8(u8 a, u8 b, u8 t)
{
    return a + (((int)b - (int)a) * t) / 255;
}

static void scale_rgb(const u8 *src, u8 v, u8 *dst)
{
    dst[0] = scale8(src[0], v);
    dst[1] = scale8(src[1], v);
    dst[2] = scale8(src[2], v);
}

/* Background for key i (LED i = key with id i + 1) / Fond de la touche i (LED i = touche d'id i + 1). */
static void render_base(u8 i, u8 *rgb)
{
    u8 id = i + 1, x, y;
    u32 sp = ledcfg.speed ? ledcfg.speed : 1;
    rgb[0] = rgb[1] = rgb[2] = 0;
    if (id > 12) {
        return;
    }
    key_pos(id, &x, &y);
    switch (ledcfg.effect) {
    case FX_STATIC:
        memcpy(rgb, ledcfg.rgb, 3);
        break;
    case FX_PERKEY:
        memcpy(rgb, ledcfg.key_rgb[i], 3);
        break;
    case FX_GRADIENT:                   /* colors computed by the app (angle, 2 or 3 colors) / couleurs calculées par l'app (angle, 2 ou 3 couleurs) */
        memcpy(rgb, ledcfg.grad_rgb[i], 3);
        break;
    case FX_RAINBOW:
        hsv((fx_t * sp / 8 + (x + y) * 24) % 1536, 255, rgb);
        break;
    case FX_CYCLE:
        hsv((fx_t * sp / 8) % 1536, 255, rgb);
        break;
    case FX_BREATH: {
        u16 ph = (fx_t * sp / 16) % 512;
        u8 v = ph < 256 ? ph : 511 - ph;
        scale_rgb(ledcfg.rgb, scale8(v, v), rgb);   /* smoother curve / courbe plus douce */
        break;
    }
    case FX_TWINKLE:
        scale_rgb(ledcfg.rgb, twinkle[i], rgb);
        break;
    case FX_FIRE: {                     /* embers (color 1) -> bright flames (color 2) / braises (couleur 1) -> flammes vives (couleur 2) */
        u8 v = fire[i];
        for (int c = 0; c < 3; c++) {
            rgb[c] = scale8(lerp8(ledcfg.rgb[c], ledcfg.rgb2[c], v), v);
        }
        break;
    }
    default:
        break;
    }
}

/* Press effect for key i: intensity 0..255 and color / Effet à l'appui de la touche i : intensité 0..255 et couleur. */
static u8 render_press(u8 i, u8 *rgb)
{
    u8 id = i + 1, x, y;
    if (id > 12 || ledcfg.press == PR_NONE) {
        return 0;
    }
    if (ledcfg.press == PR_RIPPLE) {
        key_pos(id, &x, &y);
        u16 best = 0;
        u32 life = (u32)ledcfg.press_time * 5;           /* tenths of a second -> 20 ms ticks / dixièmes de seconde -> ticks de 20 ms */
        for (int k = 0; k < NRIPPLE; k++) {
            if (!ripple[k].active) {
                continue;
            }
            u32 age = (fx_t - ripple[k].t0) & 0xffff;
            int dx = (int)x - ripple[k].x, dy = (int)y - ripple[k].y;
            int d = 0;
            while ((d + 1) * (d + 1) <= dx * dx + dy * dy) {
                d++;
            }
            int rad = (int)age * 6 / 5;                   /* ~6 keys per second / ~6 touches par seconde */
            int gap = d > rad ? d - rad : rad - d;
            if (gap < 10) {
                u32 v = (10 - gap) * 25;
                if (life && age < life && !ledcfg.press_immediate) {
                    v = v * (life - age) / life;          /* fades out over its lifetime / s'éteint au fil de sa durée */
                }
                if (v > best) {
                    best = v;
                }
            }
        }
        memcpy(rgb, ledcfg.press_rgb, 3);
        return best > 255 ? 255 : best;
    }
    if (ledcfg.press == PR_RAINBOW) {
        hsv(((u16)react_hue[i] * 6 + (255 - (react[i] >> 8)) * 6) % 1536, 255, rgb);
    } else {
        memcpy(rgb, ledcfg.press_rgb, 3);
    }
    if (ledcfg.press_immediate) {
        return react[i] ? 255 : 0;                      /* full brightness then instant cut-off / pleine intensité puis extinction nette */
    }
    return react[i] >> 8;
}

static void effects_step(void)
{
    /* decay of the press effect over its duration / déclin de l'effet à l'appui sur sa durée */
    u16 dec = 13107 / (ledcfg.press_time ? ledcfg.press_time : 10);   /* 65535 * 20 ms / duration / 65535 * 20 ms / durée */
    if (!dec) {
        dec = 1;
    }
    for (int i = 0; i < NLED; i++) {
        react[i] = react[i] > dec ? react[i] - dec : 0;
    }
    /* twinkle: occasionally a key lights up then fades out gently / étoiles : de temps en temps une touche s'allume puis s'éteint doucement */
    u8 sp = ledcfg.speed ? ledcfg.speed : 1;
    for (int i = 0; i < 12; i++) {
        u8 d = 2 + sp / 40;
        twinkle[i] = twinkle[i] > d ? twinkle[i] - d : 0;
    }
    if (rnd8() < sp / 3 + 4) {
        u8 k = rnd8() % 12;
        if (twinkle[k] < 40) {
            twinkle[k] = 255;
        }
    }
    /* fire: each key targets a random brightness and approaches it / feu : chaque touche vise une intensité aléatoire et s'en approche */
    for (int i = 0; i < 12; i++) {
        if (rnd8() < 30 + sp / 4) {
            fire_target[i] = 90 + rnd8() % 166;
        }
        fire[i] = ((u16)fire[i] * 3 + fire_target[i]) / 4;
    }
    for (int k = 0; k < NRIPPLE; k++) {
        u32 life = (u32)ledcfg.press_time * 5;
        if (ripple[k].active && ((fx_t - ripple[k].t0) & 0xffff) > (life > 30 ? life : 30)) {
            ripple[k].active = 0;
        }
    }
}

#if DECK_LEDS_OFF_WITH_PC
/* The PC sends a USB frame (SOF) every 1 ms while it runs; the 11-bit counter stops when it is off,
 * asleep or absent. Stopped for 25 checks (500 ms): LEDs off. Moving again: LEDs back at once.
 * Le PC envoie une trame USB (SOF) toutes les 1 ms quand il tourne ; le compteur (11 bits) s'arrête
 * quand il est éteint, en veille ou absent. Arrêté 25 fois de suite (500 ms) : LED éteintes. Il repart : LED rallumées. */
#define PC_OFF_TICKS 25
static u16 sof_last;
static u8 sof_still;
static u8 leds_blank;

static int pc_is_off(void)
{
    u16 f = usb_read_sofframe(0);
    if (f != sof_last) {
        sof_last = f;
        sof_still = 0;
        return 0;
    }
    if (sof_still < PC_OFF_TICKS) {
        sof_still++;
    }
    return sof_still >= PC_OFF_TICKS;
}
#endif

static void led_tick(void)
{
#if DECK_LEDS_OFF_WITH_PC
    if (pc_is_off()) {
        if (!leds_blank) {                               /* one black frame, then nothing until the PC is back / une image noire, puis plus rien jusqu'au retour du PC */
            for (int i = 0; i < NLED; i++) {
                ledc_rgb_to_buf(0, 0, 0, led_buf, i);
            }
            ledc_send_rgbbuf_isr(0, led_buf, NLED, 1);
            live_until = 0;
            leds_blank = 1;
        }
        return;
    }
    leds_blank = 0;
#endif
    fx_t++;
    effects_step();
    for (int i = 0; i < NLED; i++) {
        u8 rgb[3];
        u8 prgb[3];
        if (live_until && fx_t < live_until) {
            memcpy(rgb, live_rgb[i], 3);                 /* live frame from app (volume...), brightness included / image de l'app (volume...), luminosité incluse */
        } else {
            render_base(i, rgb);
            scale_rgb(rgb, ledcfg.bright, rgb);          /* background brightness / luminosité du fond */
        }
        u8 a = render_press(i, prgb);                    /* press effect always overlays on top / l'appui passe toujours par-dessus */
        if (a) {
            scale_rgb(prgb, ledcfg.press_bright, prgb);  /* press brightness / luminosité de l'appui */
            for (int c = 0; c < 3; c++) {
                rgb[c] = lerp8(rgb[c], prgb[c], a);
            }
        }
        /* gamma to LED (brightness levels are applied in perceptual space) / gamma vers la LED (les luminosités sont appliquées dans l'espace perçu) */
        ledc_rgb_to_buf(gamma22[rgb[0]], gamma22[rgb[1]], gamma22[rgb[2]], led_buf, i);
    }
    if (live_until && fx_t >= live_until) {
        live_until = 0;
    }
    ledc_send_rgbbuf_isr(0, led_buf, NLED, 1);
}

/* ------------------------------------------------------------------------------------------------ */
/* Programming (vendor channel MI_00, report 3) / Programmation (canal fournisseur MI_00, rapport 3) */
/* ------------------------------------------------------------------------------------------------ */
#define RXQ 8
static u8 rxq[RXQ][64];
static volatile u8 rxq_w, rxq_r;

static void vendor_rx(void *priv, u8 *buf, u32 len)
{
    /* Report 3 is 65 bytes: it arrives as a 64-byte packet (with the command) followed by 1 byte.
     * Le rapport 3 fait 65 octets : il arrive en un paquet de 64 (avec la commande) puis 1 octet. */
    if (len < 3 || buf[0] != 0x03) {
        return;
    }
    u8 n = (rxq_w + 1) % RXQ;
    if (n == rxq_r) {
        return;
    }
    memset(rxq[rxq_w], 0, 64);
    memcpy(rxq[rxq_w], buf, len > 64 ? 64 : len);
    rxq_w = n;
}

static void vendor_reply(const u8 *data, int len)
{
    u8 rep[64];
    memset(rep, 0, sizeof(rep));
    rep[0] = 0x03;
    memcpy(rep + 1, data, len > 63 ? 63 : len);
    custom_hid_tx_data(0, rep, 64);
    u8 last = 0;
    custom_hid_tx_data(0, &last, 1);
}

static void save_all(void)
{
    for (int l = 0; l < NLAYERS; l++) {
        if (layer_dirty[l]) {
            syscfg_write(VM_ID_LAYER0 + l, &layers[l], sizeof(layers[l]));
            layer_dirty[l] = 0;
        }
    }
    if (led_dirty) {
        syscfg_write(VM_ID_LED, &ledcfg, sizeof(ledcfg));
        led_dirty = 0;
    }
}

static void handle_packet(const u8 *p)
{
    if (p[1] == 0xFE) {                         /* binding or LED (original protocol) / affectation ou LED (protocole d'origine) */
        u8 id = p[2];
        u8 layer = p[3] ? p[3] - 1 : 0;
        if (layer >= NLAYERS) {
            return;
        }
        if (id == 0xB0) {
            apply_legacy_led(p[12]);
            live_until = 0;
            led_dirty = 1;
            return;
        }
        if (id == 0 || id >= NIDS) {
            return;
        }
        struct binding *b = &layers[layer].b[id];
        memset(b, 0, sizeof(*b));
        switch (p[4]) {
        case KIND_KEYS: {
            u8 n = p[10] > MAX_CHORDS ? MAX_CHORDS : p[10];
            b->kind = n ? KIND_KEYS : KIND_NONE;
            b->n = n;
            memcpy(b->data, p + 11, 2 * n);
            break;
        }
        case KIND_MEDIA:
            b->kind = KIND_MEDIA;
            b->data[0] = p[11];
            b->data[1] = p[12];
            break;
        case KIND_MOUSE:
            b->kind = KIND_MOUSE;
            b->n = 16;
            memcpy(b->data, p + 5, 16);
            break;
        default:
            break;
        }
        layer_dirty[layer] = 1;
        return;
    }
    if (p[1] == 0xFD && p[2] == 0xFE && p[3] == 0xFF) {   /* end of programming: save / fin de programmation : on enregistre */
        save_all();
        return;
    }
    if (p[1] != 0xFA) {                         /* 03 AA AA and others: nothing to do / 03 AA AA et le reste : rien à faire */
        return;
    }
    switch (p[2]) {                             /* deck firmware extensions / extensions du firmware du deck */
    case 0x01: {                                /* live frame: FA 01 <start> <count> <rgb...> / image directe : FA 01 <début> <nombre> <rgb...> */
        /* bytes 61-62 (optional): display hold time in ms after this frame (0 = 3 s)
         * octets 61-62 (facultatifs) : durée d'affichage en ms après cette image (0 = 3 s) */
        u8 start = p[3], cnt = p[4];
        u16 hold_ms = p[61] | (p[62] << 8);
        for (int i = 0; i < cnt && start + i < NLED && 5 + 3 * i + 2 < 64; i++) {
            memcpy(live_rgb[start + i], p + 5 + 3 * i, 3);
        }
        live_until = fx_t + (hold_ms ? (hold_ms + 19) / 20 : 150);   /* then the effect resumes / puis l'effet reprend */
        break;
    }
    case 0x02:                                  /* end of live frames / fin des images directes */
        live_until = 0;
        break;
    case 0x10:
        /* FA 10 <effect> <speed> <brightness> <r g b> [<press> <r g b> <duration 1/10 s> <r2 g2 b2>]
         * (optional bytes default to 0 if omitted: no press effect, default duration)
         * FA 10 <effet> <vitesse> <luminosité> <r g b> [<appui> <r g b> <durée 1/10 s> <r2 g2 b2>]
         * (octets optionnels à 0 si absents : pas d'effet à l'appui, durée par défaut) */
        if (p[3] < FX_COUNT) {
            ledcfg.effect = p[3];
        }
        ledcfg.speed = p[4] ? p[4] : 1;
        ledcfg.bright = p[5];
        memcpy(ledcfg.rgb, p + 6, 3);
        ledcfg.press = p[9];
        memcpy(ledcfg.press_rgb, p + 10, 3);
        ledcfg.press_time = p[13];
        memcpy(ledcfg.rgb2, p + 14, 3);
        ledcfg.press_bright = p[17];
        ledcfg.press_immediate = p[18] & 1;
        normalize_effect();
        live_until = 0;
        led_dirty = 1;
        break;
    case 0x11:                                  /* save lighting / enregistrer l'éclairage */
        save_all();
        break;
    case 0x13: {                                /* gradient: FA 13 <start> <count> <rgb...> / dégradé : FA 13 <début> <nombre> <rgb...> */
        u8 start = p[3], cnt = p[4];
        for (int i = 0; i < cnt && start + i < NLED && 5 + 3 * i + 2 < 64; i++) {
            memcpy(ledcfg.grad_rgb[start + i], p + 5 + 3 * i, 3);
        }
        led_dirty = 1;
        break;
    }
    case 0x12: {                                /* per-key colors: FA 12 <start> <count> <rgb...> / couleurs par touche : FA 12 <début> <nombre> <rgb...> */
        u8 start = p[3], cnt = p[4];
        for (int i = 0; i < cnt && start + i < NLED && 5 + 3 * i + 2 < 64; i++) {
            memcpy(ledcfg.key_rgb[start + i], p + 5 + 3 * i, 3);
        }
        led_dirty = 1;
        break;
    }
    case 0xF0:                                  /* FA F0 55 AA: reboot into USB update mode (UBOOT) / FA F0 55 AA : redémarrer en mode mise à jour USB (UBOOT) */
        if (p[3] == 0x55 && p[4] == 0xAA) {
            go_mask_usb_updata();               /* SDK msd_upgrade.c: NVRAM flag + reset -> UBOOT1.00 / SDK msd_upgrade.c : drapeau NVRAM + reset -> UBOOT1.00 */
        }
        break;
    case 0x20: {                                /* version and status / version et état */
        /* bytes 16-19 (1.5+): effect clock fx_t, little endian, so the app can draw the same animation phase
         * octets 16-19 (1.5+) : horloge des effets fx_t, petit-boutiste, pour que l'app dessine la même phase d'animation */
        u8 info[20] = { 0xFA, 0x20, 'D', 'K', 'F', 'W', FW_VERSION_MAJOR, FW_VERSION_MINOR,
                        ledcfg.effect, ledcfg.speed, ledcfg.bright, ledcfg.rgb[0], ledcfg.rgb[1],
                        ledcfg.rgb[2], active_layer, NLED,
                        (u8)fx_t, (u8)(fx_t >> 8), (u8)(fx_t >> 16), (u8)(fx_t >> 24)
                      };
        vendor_reply(info, sizeof(info));
        break;
    }
    default:
        break;
    }
}

/* ------------------------------------------------------------------------------------------------ */
/* Main loop (task, every 5 ms) / Boucle principale (tâche, toutes les 5 ms)                        */
/* ------------------------------------------------------------------------------------------------ */
static u32 main_ticks;

static void main_tick(void *p)
{
    while (rxq_r != rxq_w) {
        handle_packet(rxq[rxq_r]);
        rxq_r = (rxq_r + 1) % RXQ;
    }
    while (evq_r != evq_w) {
        u8 id = evq_id[evq_r], down = evq_down[evq_r];
        evq_r = (evq_r + 1) % EVQ;
        handle_event(id, down);
    }
    steps_tick();
    if ((++main_ticks & 3) == 0) {              /* LEDs every 20 ms / LED toutes les 20 ms */
        led_tick();
    }
}

static void load_settings(void)
{
    for (int l = 0; l < NLAYERS; l++) {
        if (syscfg_read(VM_ID_LAYER0 + l, &layers[l], sizeof(layers[l])) != sizeof(layers[l]) ||
            layers[l].magic != BIND_MAGIC) {
            default_layer(&layers[l], l);
        }
    }
    if (syscfg_read(VM_ID_LED, &ledcfg, sizeof(ledcfg)) != sizeof(ledcfg) || ledcfg.magic != LED_MAGIC ||
        ledcfg.effect >= FX_COUNT) {
        default_leds();
    }
    normalize_effect();
}

static void deck_start(void)
{
    clk_set("sys", BT_NORMAL_HZ);
    load_settings();

    usb1_iomode(1);                             /* USB1 DM1/DP1 = right knob encoder / USB1 DM1/DP1 = encodeur du bouton droit */
    for (int i = 0; i < 4; i++) {
        pin_input_pu(cols[i]);
        pin_input_pu(rows[i]);
    }
    for (int k = 0; k < 2; k++) {
        pin_input_pu(enc[k].a);
        pin_input_pu(enc[k].b);
    }
    gpio_direction_output(cols[0], 0);

    ledc_init(&ledc_cfg);

    usb_start();
    custom_hid_set_rx_hook(NULL, vendor_rx);

    usr_timer_add(NULL, scan_tick, 1, 1);
    sys_timer_add(NULL, main_tick, 5);
    log_info("deck firmware %d.%d", FW_VERSION_MAJOR, FW_VERSION_MINOR);
}

/* ------------------------------------------------------------------------------------------------ */
/* Application (same registration as SDK "idle" example) / Application (idem exemple « idle » SDK)  */
/* ------------------------------------------------------------------------------------------------ */
static int idle_event_handler(struct application *app, struct sys_event *event)
{
    return false;
}

static int idle_state_machine(struct application *app, enum app_state state, struct intent *it)
{
    if (state == APP_STA_START && it && it->action == ACTION_IDLE_MAIN) {
        deck_start();
    }
    return 0;
}

static const struct application_operation app_idle_ops = {
    .state_machine  = idle_state_machine,
    .event_handler 	= idle_event_handler,
};

REGISTER_APPLICATION(app_app_idle) = {
    .name 	= "idle",
    .action	= ACTION_IDLE_MAIN,
    .ops 	= &app_idle_ops,
    .state  = APP_STA_DESTROY,
};

#endif
