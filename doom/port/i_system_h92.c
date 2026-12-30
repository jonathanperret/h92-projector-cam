/* GBADoom's platform layer, the functions of i_system_e32.h, on the SDK of the H92 camera.
 *
 * The engine draws palette numbers in an array of unsigned short, two pixels side by side in each, the left one in the
 * low byte: 320 x 240. The screen's memory goes up the columns (h92_at), so each picture is turned on its way. */
#include <h92.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#include "d_event.h"
#include "d_main.h"
#include "doomstat.h"
#include "doomtype.h"
#include "global_data.h"
#include "am_map.h"
#include "i_system_e32.h"

#include "plat.h"

static unsigned short framebuffer[SCREENPITCH * SCREENHEIGHT] __attribute__((aligned(16)));
static uint32_t drawing_since; /* us */
/* The engine asks when it begins a picture. */
unsigned short *I_GetBackBuffer(void) {
    drawing_since = (uint32_t)h92_micros();
    return framebuffer;
}
unsigned short *I_GetFrontBuffer(void) { return framebuffer; }
int I_GetVideoWidth_e32(void) { return SCREENWIDTH; }
int I_GetVideoHeight_e32(void) { return SCREENHEIGHT; }
void I_InitScreen_e32(void) {}
void I_CreateBackBuffer_e32(void) {}

/* ---- Picture */

/* Each colour in the lower half, and in the upper half: two pixels are one access to the memory. */
static uint32_t low[256], high[256];
static const unsigned short *palette;

void I_SetPallete_e32(const unsigned short *p) {
    if (!p) return;
    palette = p;
    for (unsigned i = 0; i < 256; i++) {
        /* 5 bits a colour, red lowest */
        const uint32_t c = (p[i] & 0x1Fu) << 11 | (p[i] & 0x3E0u) << 1 | (p[i] >> 4 & 0x20u) | (p[i] >> 10 & 0x1Fu);
        low[i] = c;
        high[i] = c << 16;
    }
}

/* Four columns at a time, from the top down, which in the screen's memory is from the end: rows y and y + 1 are the
 * upper and the lower half of a word. */
static void turn(uint16_t *to) {
    enum { PITCH = SCREENPITCH / 2, COLUMN = H92_HEIGHT / 2 }; /* words */
    const uint32_t *const lo = low, *const hi = high;
    for (int x = 0; x < H92_WIDTH / 4; x++) {
        const uint32_t *s = (const uint32_t *)(const void *)framebuffer + x;
        uint32_t *d = (uint32_t *)(void *)(to + (size_t)x * 4 * H92_HEIGHT) + COLUMN;
        for (int n = COLUMN; n; n--) {
            const uint32_t a = s[0], b = s[PITCH];
            s += 2 * PITCH;
            *--d = hi[a & 255] | lo[b & 255];
            d[COLUMN] = hi[a >> 8 & 255] | lo[b >> 8 & 255];
            d[2 * COLUMN] = hi[a >> 16 & 255] | lo[b >> 16 & 255];
            d[3 * COLUMN] = hi[a >> 24] | lo[b >> 24];
        }
    }
}

static const uint16_t *shown;

static void show(void) {
    shown = h92_frame();
    plat_poll();
#if DOOM_STATS
    static uint32_t pictures, since, drawing, worst;
    const uint32_t t0 = (uint32_t)h92_micros(), took = t0 - drawing_since;
    drawing += took;
    if (took > worst) worst = took;
    pictures++;
    if (t0 - since >= 1000000) {
        printf("%u pictures in %u ms; drawing one: %u us, at most %u; sound %u/1000\n", (unsigned)pictures,
               (unsigned)((t0 - since) / 1000), (unsigned)(drawing / pictures), (unsigned)worst,
               (unsigned)h92_sound_load());
        const mobj_t *const me = _g->player.mo;
        if (me && _g->gamestate == GS_LEVEL)
            printf("map %d, at %d %d, facing %u, health %d, weapon %d, bullets %d%s%s\n", _g->gamemap,
                   (int)me->x >> FRACBITS, (int)me->y >> FRACBITS, (unsigned)(me->angle / (ANG90 / 90)),
                   _g->player.health, _g->player.readyweapon, _g->player.ammo[am_clip], _g->menuactive ? ", menu" : "",
                   _g->automapmode & am_active ? ", map" : "");
        pictures = drawing = worst = 0;
        since = t0;
    }
#endif
    h92_swap();
    plat_poll();
}

void I_FinishUpdate_e32(const byte *from, const unsigned short *p, const unsigned int width,
                        const unsigned int height) {
    (void)from, (void)width, (void)height;
    if (p && p != palette) I_SetPallete_e32(p);
    turn(h92_frame());
    show();
}

/* ---- The melt from one screen to the next */

static uint16_t old[H92_WIDTH * H92_HEIGHT];
static bool have_old;

void I_StartMelt(void) {
    have_old = shown != NULL;
    if (have_old) memcpy(old, shown, sizeof old);
}

int I_FinishMelt(const short *rows) {
    if (!have_old) return 0;
    drawing_since = (uint32_t)h92_micros();
    uint16_t *const to = h92_frame();
    turn(to);
    for (int x = 0; x < H92_WIDTH; x++) {
        const int down = rows[x / 2] < 0 ? 0 : rows[x / 2];
        const size_t column = (size_t)x * H92_HEIGHT;
        if (down < H92_HEIGHT) memcpy(to + column, old + column + down, sizeof *old * (size_t)(H92_HEIGHT - down));
    }
    show();
    return 1;
}

/* ---- Time: 35 tics a second */

uint32_t plat_ms(void) { return h92_millis(); }

int I_GetTime_e32(void) {
    static uint32_t last, part;
    static int tics;
    plat_poll();
    const uint32_t now = (uint32_t)h92_micros();
    uint32_t passed = now - last;
    last = now;
    for (; passed >= 1000000; passed -= 1000000) tics += TICRATE;
    part += passed * TICRATE;
    for (; part >= 1000000; part -= 1000000) tics++;
    return tics;
}

/* ---- Keys */

void plat_post_keys(uint16_t keys) {
    static uint16_t before;
    for (int k = KEYD_A; k <= KEYD_SELECT; k++) {
        if (!((keys ^ before) & KBIT(k))) continue;
        event_t e = {.type = keys & KBIT(k) ? ev_keydown : ev_keyup, .data1 = k};
        D_PostEvent(&e);
    }
    before = keys;
}

/* ---- Texts and the end */

void plat_status(const char *title, const char *line) {
    static const char *const controls[][2] = {
        {"Projector", "Forward. Tap: keep going"},
        {"Left", "Back, stop"},
        {"Shutter, Right", "Turn left, right"},
        {"OK", "Fire. Open doors, use switches"},
        {"Power, tap", "Next weapon"},
        {"Power, 1 s", "Menu"},
        {"Power, 3 s", "End the game"},
        {"Power+Projector", "Projector on, off"},
    };
    h92_clear(0);
    h92_text(20, 14, title, H92_RGB(255, 40, 20), true);
    h92_text(20, 42, line, 0xFFFF, false);
    for (int i = 0; i < 8; i++) {
        h92_text(20, 82 + 18 * i, controls[i][0], H92_RGB(255, 200, 60), false);
        h92_text(125, 82 + 18 * i, controls[i][1], H92_RGB(200, 200, 200), false);
    }
    shown = h92_frame();
    h92_swap();
    printf("%s: %s\n", title, line);
}

void I_Error(const char *error, ...) {
    char text[160];
    va_list args;
    va_start(args, error);
    vsnprintf(text, sizeof text, error, args);
    va_end(args);
    h92_panic(text);
}

void I_Quit_e32(void) { h92_leave(); }

/* ---- The engine's own heap (z_zone.c) */

unsigned char doom_zone_storage[DOOM_ZONE] __attribute__((aligned(16)));
