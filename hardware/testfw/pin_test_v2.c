/* ===================== DECK PIN-SCANNER TEST FIRMWARE (AC6321A) — v2 =====================
 * EN  Output: UART0 on USB D+ (115200 baud), captured by an ESP32-C6 wired to D+.
 *     Confirmed by v1: matrix columns PA2/PA1/PA0 x rows PA4/PA3/PB9/PB8, left encoder PA7+PB1.
 *     Phase 1 (inputs), every ~10 ms:
 *       - "D PB1 1>0"   : pin state change at idle (pull-ups on PA0-9/PB0-9/PP0; PD read-only)
 *       - "X PA5>PB3 1" : cross-scan: PA5 driven low, PB3 pulled low (1 = linked, 0 = released)
 *       Hold keys 1 + 12 together for 1 s (or wait 5 min) -> enter Phase 2.
 *     Phase 2 (LEDs): for the n-th candidate pin, light the first n LEDs for 4 s, then off for 1 s.
 *       "LED n=3 PA8": if 3 LEDs light up, LED data is on PA8.
 *
 * FR  Sortie : UART0 sur D+ (115200 bauds), lue par l'ESP32-C6 branché sur D+.
 *     Confirmé par la v1 : matrice colonnes PA2/PA1/PA0 x lignes PA4/PA3/PB9/PB8, bouton gauche PA7+PB1.
 *     Phase 1 (entrées), toutes les ~10 ms :
 *       - "D PB1 1>0"   : broche qui change au repos (tirage haut sur PA0-9/PB0-9/PP0 ; PD lu sans le configurer)
 *       - "X PA5>PB3 1" : balayage croisé : PA5 mise à la masse, PB3 passe à 0 (1 = liaison, 0 = fin)
 *       Touches 1 + 12 ensemble 1 s (ou 5 min) -> phase 2.
 *     Phase 2 (LED) : pour la n-ième broche candidate, les n premières LED s'allument 4 s, puis tout s'éteint 1 s.
 *       "LED n=3 PA8" : si 3 LED s'allument, la donnée des LED est sur PA8.
 */
#include "asm/gpio.h"
#include "asm/ledc.h"

#define NPIN 21
static const u8 pins[NPIN] = {
    IO_PORTA_00, IO_PORTA_01, IO_PORTA_02, IO_PORTA_03, IO_PORTA_04,
    IO_PORTA_05, IO_PORTA_06, IO_PORTA_07, IO_PORTA_08, IO_PORTA_09,
    IO_PORTB_00, IO_PORTB_01, IO_PORTB_02, IO_PORTB_03, IO_PORTB_04,
    IO_PORTB_05, IO_PORTB_06, IO_PORTB_07, IO_PORTB_08, IO_PORTB_09,
    IO_PORTP_00,
};
#define NDRIVE 20                 /* pins driven low sequentially (not PP0) / broches mises à la masse tour à tour (pas PP0) */
#define NPD 5                     /* PD0-PD4: read-only (may carry SPI flash) / PD0-PD4 : lus seulement (peuvent servir à la flash) */

static u32 idle_prev;            /* bit i = idle state of pins[i] / bit i = état de pins[i] au repos */
static u32 pd_prev;
static u32 cross_prev[NDRIVE];   /* bit i = pins[i] pulled low when pins[d] is low / bit i = pins[i] tiré à 0 quand pins[d] est à la masse */
static u32 ever_changed;
static u32 ticks, combo_ticks;
static u8 phase = 1;
static int led_slot = -1, led_pin = -1;
static u32 led_ticks;

static void pn(char *b, u8 io)
{
    b[0] = 'P';
    b[1] = io < 16 ? 'A' : io < 32 ? 'B' : io < 48 ? 'D' : 'P';
    b[2] = '0' + (io & 15);
    b[3] = 0;
}

static void pin_input_pu(u8 io)
{
    gpio_set_direction(io, 1);
    gpio_set_pull_down(io, 0);
    gpio_set_pull_up(io, 1);
    gpio_set_die(io, 1);
}

static u32 read_all(void)
{
    u32 v = 0;
    for (int i = 0; i < NPIN; i++) {
        if (gpio_read(pins[i])) {
            v |= BIT(i);
        }
    }
    return v;
}

static u32 read_pd(void)
{
    return JL_PORTD->IN & 0x1f;   /* read-only register access, zero config / lecture seule du registre, aucune configuration */
}

/* ---------- Phase 2: LEDs / Phase 2 : LED ---------- */
#define NLED 16
static u8 led_buf[3 * NLED] __attribute__((aligned(4)));
static struct ledc_platform_data led_cfg = {
    .index = 0, .port = IO_PORTA_05, .idle_level = 0, .out_inv = 0, .bit_inv = 1,
    .t_unit = t_42ns, .t1h_cnt = 24, .t1l_cnt = 7, .t0h_cnt = 7, .t0l_cnt = 24,
    .t_rest_cnt = 20000, .cbfun = NULL,
};
void ledc_init(const struct ledc_platform_data *arg);
void ledc_rgb_to_buf(u8 r, u8 g, u8 b, u8 *buf, int idx);
void ledc_send_rgbbuf_isr(u8 index, u8 *rgbbuf, u32 led_num, u16 again_cnt);

static int is_known(u8 io)
{
    return io == IO_PORTA_00 || io == IO_PORTA_01 || io == IO_PORTA_02 || io == IO_PORTA_03 ||
           io == IO_PORTA_04 || io == IO_PORTB_08 || io == IO_PORTB_09 || io == IO_PORTA_07 ||
           io == IO_PORTB_01 || io == IO_PORTP_00;
}

static void led_fill(int n)
{
    for (int k = 0; k < NLED; k++) {
        u8 v = k < n ? 50 : 0;
        ledc_rgb_to_buf(v, v, v, led_buf, k);
    }
}

static void led_next(void)
{
    if (led_pin >= 0) {
        led_fill(0);
        ledc_send_rgbbuf_isr(0, led_buf, NLED, 1);
        delay(20000);
        gpio_disable_fun_output_port(pins[led_pin]);
        pin_input_pu(pins[led_pin]);
    }
    for (int n = 0; n < NDRIVE; n++) {
        led_pin = (led_pin + 1) % NDRIVE;
        if (!is_known(pins[led_pin]) && !(ever_changed & BIT(led_pin))) {
            break;
        }
    }
    led_slot++;
    led_cfg.port = pins[led_pin];
    ledc_init(&led_cfg);
    char b[4];
    pn(b, pins[led_pin]);
    printf("LED n=%d %s\n", (led_slot % 12) + 1, b);
    led_ticks = 0;
}

static void led_tick(void)
{
    if (led_pin < 0 || ++led_ticks >= 500) {         /* ~5 s per pin / ~5 s par broche */
        led_next();
    }
    if (led_ticks < 400) {
        led_fill((led_slot % 12) + 1);                  /* first n LEDs lit / n premières LED allumées */
    } else {
        led_fill(0);                                    /* then all off / puis tout éteint */
    }
    if ((led_ticks % 10) == 0) {
        ledc_send_rgbbuf_isr(0, led_buf, NLED, 1);
    }
}

/* ---------- Phase 1: inputs / Phase 1 : entrées ---------- */
static void input_tick(void)
{
    char a[4], b[4];
    u32 idle = read_all();
    u32 diff = idle ^ idle_prev;
    for (int i = 0; i < NPIN; i++) {
        if (diff & BIT(i)) {
            pn(a, pins[i]);
            printf("D %s %d>%d\n", a, !!(idle_prev & BIT(i)), !!(idle & BIT(i)));
            ever_changed |= BIT(i);
        }
    }
    idle_prev = idle;

    u32 pd = read_pd();
    for (int i = 0; i < NPD; i++) {
        if ((pd ^ pd_prev) & BIT(i)) {
            printf("D PD%d %d>%d\n", i, !!(pd_prev & BIT(i)), !!(pd & BIT(i)));
        }
    }
    pd_prev = pd;

    for (int d = 0; d < NDRIVE; d++) {
        if (!(idle & BIT(d))) {
            continue;                                   /* already low: nothing to learn / déjà basse : rien à apprendre */
        }
        gpio_direction_output(pins[d], 0);
        delay(100);
        u32 v = read_all();
        pin_input_pu(pins[d]);
        u32 low = ~v & idle & ~BIT(d);
        u32 dd = low ^ cross_prev[d];
        for (int i = 0; i < NPIN; i++) {
            if (dd & BIT(i)) {
                pn(a, pins[d]);
                pn(b, pins[i]);
                printf("X %s>%s %d\n", a, b, !!(low & BIT(i)));
            }
        }
        cross_prev[d] = low;
    }

    /* keys 1 (PA2 x PA4) + 12 (PA0 x PB8) held 1 s -> LED phase / touches 1 + 12 ensemble 1 s -> phase LED */
    int k1 = !!(cross_prev[2] & BIT(4));
    int k12 = !!(cross_prev[0] & BIT(18));
    combo_ticks = (k1 && k12) ? combo_ticks + 1 : 0;
    if (combo_ticks >= 30 || ticks >= 30000) {
        printf("=== PHASE 2 : LED (ne plus toucher au deck) ===\n");
        phase = 2;
    }
}

static void pin_test_tick(void *p)
{
    ticks++;
    if (phase == 1) {
        input_tick();
    } else {
        led_tick();
    }
    if ((ticks % 1000) == 0) {
        printf("... t=%d phase %d repos PA=%03x PB=%03x PP0=%d PD=%02x\n", ticks, phase,
               idle_prev & 0x3ff, (idle_prev >> 10) & 0x3ff, !!(idle_prev & BIT(20)), pd_prev);
    }
}

static void idle_app_start()
{
    printf("\n===== DECK PIN TEST v2 (AC6321A) =====\n");
    clk_set("sys", BT_NORMAL_HZ);
    for (int i = 0; i < NPIN; i++) {
        pin_input_pu(pins[i]);
    }
    delay(2000);
    idle_prev = read_all();
    pd_prev = read_pd();
    printf("repos PA=%03x PB=%03x PP0=%d PD=%02x\n", idle_prev & 0x3ff, (idle_prev >> 10) & 0x3ff,
           !!(idle_prev & BIT(20)), pd_prev);
    printf("Phase 1 : entrees + balayage croise. Touches 1+12 ensemble 1 s -> phase LED.\n");
    sys_timer_add(NULL, pin_test_tick, 10);
}
