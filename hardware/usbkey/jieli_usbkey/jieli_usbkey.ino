// =====================================================================================================================
// JieLi "USB key" sender — puts a JieLi chip (here the AC6321A / BD19 of the macropad) into its USB update mode
// ("UBOOT1.00" mass-storage device). Nothing is written to the target chip.
//
// Envoi de la « clé USB » JieLi — fait entrer une puce JieLi (ici l'AC6321A / BD19 du macropad) dans son mode de
// mise à jour USB (disque « UBOOT1.00 »). Rien n'est écrit dans la puce.
//
// Signal: 16-bit key 0x16EF, MSB first, D+ = clock, D- = data; the chip samples D- on each rising edge of D+.
// Signal : clé 16 bits 0x16EF, bit de poids fort d'abord, D+ = horloge, D- = données ; la puce lit D- à chaque front
// montant de D+.
// References / Références : https://kagaimiq.github.io/jielie/isp/usb/usb-key.html
//                           https://github.com/Tom-Rfid/jieli-usbkey-unbrick
//
// Why it works reliably / Pourquoi c'est fiable :
//   EN  D+ is checked after EVERY bit. As soon as the chip pulls D+ up (it accepted the key and connects to the PC),
//       both lines are released within a few microseconds, so the chip can lock its clock on the PC's SOF packets.
//       D+ is always driven low BEFORE being released: a line released while high would fall slowly through the PC's
//       15 kOhm pull-down and create spurious clock edges.
//   FR  D+ est vérifié après CHAQUE bit. Dès que la puce tire D+ vers le haut (elle a pris la clé et se connecte au
//       PC), les deux lignes sont relâchées en quelques microsecondes : la puce peut caler son horloge sur les SOF du
//       PC. D+ est toujours remis à 0 AVANT d'être relâché : une ligne relâchée à 1 redescendrait lentement par la
//       résistance de 15 kOhm du PC et créerait de faux fronts d'horloge.
//
// Wiring / Câblage (USB cable of the target, opened / câble USB de la cible, ouvert) :
//   D+  (green / vert)  -> 100 ohm -> PIN_DPLUS
//   D-  (white / blanc) -> 100 ohm -> PIN_DMINUS
//   GND (black / noir)  -> GND
//   5 V (red / rouge)   -> NEVER connected to the board / JAMAIS relié à la carte
//
// !! 3.3 V boards only (ESP32, RP2040, SAMD, STM32...). A 5 V Arduino (Uno, Nano, Mega) would put 5 V on the USB data
//    lines, which are 3.3 V lines: use a level shifter or another board.
// !! Cartes 3,3 V uniquement (ESP32, RP2040, SAMD, STM32...). Un Arduino 5 V (Uno, Nano, Mega) mettrait 5 V sur les
//    lignes de données USB, prévues pour 3,3 V : utiliser un adaptateur de niveau ou une autre carte.
//
// Use / Utilisation :
//   - with the PC script / avec le script PC : hardware/usbkey/usbkey.ps1 -EspPort COMx
//   - or by hand in a serial monitor (115200 baud, newline) / ou à la main dans un moniteur série :
//       PING                         -> PONG
//       GO <seconds> <half_us> <swap>   e.g. / ex. : GO 6 10 0
//     then plug the target's USB within the window / puis brancher l'USB de la cible pendant la fenêtre.
// =====================================================================================================================

// ------------------------------------------ SETTINGS / RÉGLAGES ------------------------------------------------------
// GPIO numbers as used by your board's pinMode() / numéros de broches tels que les utilise pinMode() sur ta carte.
#define PIN_DPLUS        18       // D+ (clock / horloge)
#define PIN_DMINUS       19       // D- (data / données)

#define SERIAL_BAUD      115200   // serial monitor speed / vitesse du moniteur série
#define USB_KEY          0x16EF   // JieLi USB key / clé USB JieLi
#define DEFAULT_SECONDS  6        // sending window when GO has no argument / fenêtre d'envoi par défaut
#define DEFAULT_HALF_US  10       // half clock period in us (~50 kHz with 10) / demi-période d'horloge en µs
#define SETTLE_US        4        // wait after releasing D+ before reading it / attente avant de relire D+
#define KEY_GAP_HALVES   2        // pause between two keys, in half periods / pause entre deux clés

// 1 = fast register access on ESP32 boards (recommended), 0 = portable Arduino calls (slower, any 3.3 V board).
// 1 = accès rapide aux registres sur ESP32 (recommandé), 0 = fonctions Arduino portables (plus lent, toute carte 3,3 V).
#if defined(ARDUINO_ARCH_ESP32)
#define USE_FAST_GPIO    1
#else
#define USE_FAST_GPIO    0
#endif
// ---------------------------------------------------------------------------------------------------------------------

#include <Arduino.h>
#include <stdarg.h>
#include <stdio.h>

#if USE_FAST_GPIO
#include "driver/gpio.h"
#include "hal/gpio_ll.h"
#endif

static int pinClk = PIN_DPLUS;    // swapped by "GO ... 1" if D+ and D- were wired the other way round
static int pinDat = PIN_DMINUS;   // inversées par « GO ... 1 » si D+ et D- ont été câblées à l'envers

// --- Pin access / accès aux broches ---
#if USE_FAST_GPIO
static inline void lineDrive(int pin)   { gpio_ll_output_enable(&GPIO, (gpio_num_t)pin); }
static inline void lineRelease(int pin) { gpio_ll_output_disable(&GPIO, (gpio_num_t)pin); }
static inline void lineHigh(int pin)    { gpio_ll_set_level(&GPIO, (gpio_num_t)pin, 1); }
static inline void lineLow(int pin)     { gpio_ll_set_level(&GPIO, (gpio_num_t)pin, 0); }
static inline bool lineRead(int pin)    { return gpio_ll_get_level(&GPIO, (gpio_num_t)pin); }

// Input AND output (to read the line back), no pull resistor, output off.
// Entrée ET sortie (pour relire la ligne), sans résistance de tirage, sortie coupée.
static void lineSetup(int pin)
{
    gpio_config_t c = {};
    c.pin_bit_mask = 1ULL << pin;
    c.mode = GPIO_MODE_INPUT_OUTPUT;
    c.pull_up_en = GPIO_PULLUP_DISABLE;
    c.pull_down_en = GPIO_PULLDOWN_DISABLE;
    c.intr_type = GPIO_INTR_DISABLE;
    gpio_config(&c);
    lineRelease(pin);
}
#else
static bool levelOf[64];          // last level written per pin / dernier niveau écrit par broche
static inline void lineHigh(int pin)    { levelOf[pin] = true;  digitalWrite(pin, HIGH); }
static inline void lineLow(int pin)     { levelOf[pin] = false; digitalWrite(pin, LOW); }
static inline void lineDrive(int pin)   { pinMode(pin, OUTPUT); digitalWrite(pin, levelOf[pin] ? HIGH : LOW); }
static inline void lineRelease(int pin) { pinMode(pin, INPUT); }
static inline bool lineRead(int pin)    { return digitalRead(pin) == HIGH; }
static void lineSetup(int pin)          { pinMode(pin, INPUT); levelOf[pin] = false; }
#endif

static void releaseAll()
{
    lineRelease(pinClk);
    lineRelease(pinDat);
}

static void say(const char *fmt, ...)
{
    char buf[160];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    Serial.println(buf);
}

// D+ (already low) released: it stays low through the PC's 15 kOhm pull-down, unless the chip connected its
// 1.5 kOhm pull-up. Read twice to ignore a glitch.
// D+ (déjà à 0) relâché : il reste bas par la résistance de 15 kOhm du PC, sauf si la puce a mis sa résistance de
// 1,5 kOhm vers le haut. Deux lectures pour ignorer un parasite.
static bool chipAttached()
{
    lineRelease(pinClk);
    delayMicroseconds(SETTLE_US);
    if (!lineRead(pinClk)) {
        return false;
    }
    delayMicroseconds(3);
    return lineRead(pinClk);
}

static void sendKey(unsigned long seconds, unsigned long half)
{
    unsigned long keys = 0;
    long attachedMs = -1;
    say("ENVOI / SENDING key 0x%04X, half period %lu us, D+ = GPIO%d, D- = GPIO%d, %lu s",
        USB_KEY, half, pinClk, pinDat, seconds);
    Serial.flush();
    lineLow(pinClk);
    lineHigh(pinDat);
    lineDrive(pinDat);
    const unsigned long t0 = micros();
    const unsigned long span = seconds * 1000000UL;
    while (attachedMs < 0 && micros() - t0 < span) {
        for (int i = 15; i >= 0; i--) {
            if ((USB_KEY >> i) & 1) {
                lineHigh(pinDat);
            } else {
                lineLow(pinDat);
            }
            lineLow(pinClk);              // clock low (driven) / horloge basse (pilotée)
            lineDrive(pinClk);
            delayMicroseconds(half);
            lineHigh(pinClk);             // rising edge: the chip reads D- / front montant : la puce lit D-
            delayMicroseconds(half);
            lineLow(pinClk);              // clean falling edge BEFORE releasing / front descendant net AVANT de relâcher
            if (chipAttached()) {
                attachedMs = (long)((micros() - t0) / 1000);
                break;
            }
        }
        if (attachedMs < 0) {
            keys++;
            delayMicroseconds(KEY_GAP_HALVES * half);
        }
    }
    releaseAll();
    say("FIN / END: %lu keys sent in %lu ms, lines released", keys, (micros() - t0) / 1000);
    if (attachedMs < 0) {
        say("D+ never went high: the chip did not connect during the window / la puce ne s'est pas connectee");
        return;
    }
    // What D+ does next, lines released: high = the chip stays connected.
    // Ce que fait D+ ensuite, lignes relâchées : haut = la puce reste connectée.
    unsigned long hi = 0;
    for (int i = 0; i < 2000; i++) {
        hi += lineRead(pinClk);
        delayMicroseconds(100);
    }
    say("D+ HIGH / HAUT at %ld ms (after %lu keys): sending stopped. Then D+ high %lu%% of the time",
        attachedMs, keys, hi / 20);
}

void setup()
{
    Serial.begin(SERIAL_BAUD);
    lineSetup(PIN_DPLUS);
    lineSetup(PIN_DMINUS);
    releaseAll();
    say("USBKEY READY / PRET");
}

void loop()
{
    if (!Serial.available()) {
        delay(5);
        return;
    }
    String line = Serial.readStringUntil('\n');
    line.trim();
    if (line == "PING") {
        Serial.println("PONG");
        return;
    }
    if (line.startsWith("GO")) {
        unsigned long seconds = DEFAULT_SECONDS, half = DEFAULT_HALF_US, swap = 0;
        sscanf(line.c_str(), "GO %lu %lu %lu", &seconds, &half, &swap);
        if (seconds < 1 || seconds > 30 || half < 2 || half > 100) {
            say("ERROR / ERREUR: GO <1..30 s> <2..100 us> <0|1>");
            return;
        }
        pinClk = swap ? PIN_DMINUS : PIN_DPLUS;
        pinDat = swap ? PIN_DPLUS : PIN_DMINUS;
        sendKey(seconds, half);
        say("TERMINE / DONE");
        return;
    }
    if (line.length()) {
        say("Commands / commandes: PING | GO <seconds> <half_us> <swap 0|1>");
    }
}
