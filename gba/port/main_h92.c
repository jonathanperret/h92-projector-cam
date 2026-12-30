/* Game Boy Advance for the H92 projector camera: chooses a game, and runs it at its pace. */
#include <stdio.h>
#include <string.h>

#include "common.h"

#include "plat.h"

H92_ABOUT_ICON("GBA games", 32, "icon.565");

/* What the engine expects of its host */
int dynarec_enable = 1;
int sprite_limit = 1;
u32 idle_loop_target_pc = 0xFFFFFFFF;
u32 translation_gate_target_pc[MAX_TRANSLATION_GATES];
u32 translation_gate_targets;
boot_mode selected_boot_mode = boot_game;
u32 skip_next_frame;

/* For the clock that some cartridges have */
time_t time(time_t *to) {
    h92_date date;
    const time_t t = h92_clock_now(&date) ? 0 : (time_t)h92_date_seconds(&date);
    if (to) *to = t;
    return t;
}
struct tm *localtime(const time_t *t) {
    return NULL; /* The engine then does it by itself, and the camera's clock has the local time */
}

/* ---- Choosing */

static void words(int y, const char *text, uint16_t colour) { h92_text(10, y, text, colour, false); }

static void show_keys(void) {
    words(148, "Projector, Shutter   up, down", 0xC618);
    words(161, "Left, Right          left, right", 0xC618);
    words(174, "OK, Power            A, B", 0xC618);
    words(187, "Left and Right       Start, Select, L, R, end", 0xC618);
    words(200, "Power for 3 s        ends at once", 0xC618);
}

static int choose(int games) {
    enum { SHOWN = 6 };
    int at = 0, first = 0;
    plat_forget_keys();
    for (;;) {
        if (at < first) first = at;
        if (at >= first + SHOWN) first = at - SHOWN + 1;
        h92_clear(0);
        for (int i = first; i < games && i < first + SHOWN; i++) {
            char name[31];
            snprintf(name, sizeof name, "%.*s", (int)strlen(plat_game_name(i)) - 4, plat_game_name(i));
            if (i == at) h92_fill(0, 8 + 22 * (i - first), H92_WIDTH, 22, H92_RGB(0, 60, 140));
            h92_text(10, 9 + 22 * (i - first), name, 0xFFFF, true);
        }
        show_keys();
        words(222, games > 1 ? "Projector, Shutter: choose    OK: start    Power: end" : "OK: start    Power: end", 0xFFFF);
        h92_show();
        int key;
        while (!(key = plat_key())) h92_sleep_ms(4);
        if (key == H92_KEY_PROJECTOR || key == H92_KEY_LEFT) at = at ? at - 1 : games - 1;
        if (key == H92_KEY_SHUTTER || key == H92_KEY_RIGHT) at = at + 1 < games ? at + 1 : 0;
        if (key == H92_KEY_OK) return at;
        if (key == H92_KEY_POWER) return -1;
    }
}

/* ---- Running */

static u16 picture[GBA_SCREEN_PITCH * (GBA_SCREEN_HEIGHT + 1)] __attribute__((aligned(16)));

static bool load(int game) {
    h92_clear(0);
    words(110, "Loading", 0xFFFF);
    h92_show();
    gba_screen_pixels = picture;
    init_gamepak_buffer();
    init_sound();
    plat_start_sound();
    memcpy(bios_rom, open_gba_bios_rom, sizeof open_gba_bios_rom);
    plat_load_save(game);
    if (!gamepak_buffer_count || load_gamepak(NULL, plat_game_path(game), FEAT_AUTODETECT, FEAT_DISABLE, SERIAL_MODE_DISABLED))
        return false;
    if (gamepak_mini_materialized) dynarec_enable = 0;
    reset_gba();
    printf("%s: %u KiB%s\n", plat_game_name(game), gamepak_size / 1024, gamepak_must_swap() ? ", in pages" : "");
    return true;
}

#if GBA_STATS
static uint32_t spent[4], pictures, shown, worst;
#define COUNT(what, ...)                                 \
    do {                                                 \
        const uint64_t from_ = h92_micros();             \
        __VA_ARGS__;                                     \
        spent[what] += (uint32_t)(h92_micros() - from_); \
    } while (0)
static void stats(uint32_t took) {
    static uint64_t since;
    if (took > worst) worst = took;
    if (++pictures < 60) return;
    const uint64_t now = h92_micros();
    printf("60 pictures in %u ms, %u shown; for one: engine %u us, sound %u, drawing %u, at most %u; mixer %u/1000\n",
           (unsigned)((now - since) / 1000), (unsigned)shown, (unsigned)(spent[0] / 60), (unsigned)(spent[1] / 60),
           (unsigned)(shown ? spent[2] / shown : 0), (unsigned)worst, (unsigned)h92_sound_load());
    since = now;
    pictures = shown = worst = 0;
    memset(spent, 0, sizeof spent);
}
#else
#define COUNT(what, ...) __VA_ARGS__
#endif

static void run(void) {
    /* A Game Boy Advance shows 16777216 / 280896 pictures a second */
    enum { PICTURE_US = 16743, MOST_SKIPPED = 4, LATE = 5 * PICTURE_US };
    plat_clear();
    plat_forget_keys();
    plat_pause_sound(false);
    uint64_t due = h92_micros() + PICTURE_US;
    unsigned skipped = 0;
    while (plat_give_keys()) {
        const uint64_t start = h92_micros();
        if (start > due + LATE) due = start;
        /* Late by a whole picture: this one is not drawn */
        skip_next_frame = start > due && skipped < MOST_SKIPPED;
        COUNT(0, {
            if (dynarec_enable) execute_arm_translate(execute_cycles);
            else {
                clear_gamepak_stickybits();
                execute_arm(execute_cycles);
            }
        });
        COUNT(1, plat_take_sound());
        if (skip_next_frame) skipped++;
        else {
            bool drawn;
            COUNT(2, drawn = plat_draw(picture));
            skipped = 0;
#if GBA_STATS
            shown += drawn;
#endif
            (void)drawn;
        }
#if GBA_STATS
        stats((uint32_t)(h92_micros() - start));
#endif
        plat_keep_save(false);
        for (uint64_t now; (now = h92_micros()) < due;) {
            plat_poll();
            h92_sleep_us(due - now < 2000 ? (uint32_t)(due - now) : 2000);
        }
        due += PICTURE_US;
    }
}

int main(void) {
    const int games = plat_find_games();
    const int game = choose(games);
    if (game >= 0) {
        if (!load(game)) h92_panic("The game cannot be read.");
        run();
        plat_keep_save(true);
    }
    h92_sound_stop_all();
    h92_leave_to_disk();
}
