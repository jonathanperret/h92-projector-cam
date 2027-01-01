/* The camera's six keys for the ten of a Game Boy Advance. Any two are seen at once and Power beside them; Shutter with
 * Right counts as Shutter.
 *
 *   Projector, Left      up, down: under the left thumb
 *   Shutter, Right       left, right: under the right one
 *   OK                   A
 *   Power                B
 *   Projector and Left   stops the game and shows a menu, where the next key is Start, Select, L or R in the game,
 *                        for as long as it is held, or ends the game.
 *                        Both again: a second menu, to save and load the state
 *
 * Up and B are often pressed together in games. So these two keys do not switch the projector while one plays, as they do
 * in other programs, but only in the menu. */
#include "common.h"

#include "plat.h"

#define BIT(key) (1u << (key))

static uint32_t pressed;    /* since the last look, also if let go again */
static uint32_t ignored;    /* until they are let go */

void plat_poll(void) {
    plat_present();
    h92_event e;
    while (h92_key_event(&e)) {
        if (e.pressed) pressed |= BIT(e.key);
        else ignored &= ~BIT(e.key);
    }
}

int plat_key(void) {
    plat_poll();
    for (int k = H92_KEY_PROJECTOR; k <= H92_KEY_OK; k++)
        if (pressed & BIT(k)) {
            pressed &= ~BIT(k);
            return k;
        }
    return 0;
}

void plat_forget_keys(void) {
    plat_poll();
    pressed = 0;
    ignored = h92_keys_held();
}

enum { TOGETHER_MS = 120, BOTH = 100 /* Projector and Left, beside the H92 SDK's keys */ };

typedef struct { int key; u16 button; const char *text; } line;
static const line menu[] = {
    { H92_KEY_OK, BUTTON_START, "OK         Start" },
    { H92_KEY_PROJECTOR, BUTTON_SELECT, "Projector  Select" },
    { H92_KEY_LEFT, BUTTON_L, "Left       L" },
    { H92_KEY_RIGHT, BUTTON_R, "Right      R" },
    { H92_KEY_SHUTTER, 0, "Shutter    Back to the game" },
    { H92_KEY_POWER, 0, "Power      End the game" },
    { BOTH, 0, "Projector+Left   Save, load" },
    { 0, 0, "Projector+Power  Lamp" },
};
static const line states[] = {
    { H92_KEY_OK, 0, "OK         Save the state" },
    { H92_KEY_RIGHT, 0, "Right      Load the state" },
    { H92_KEY_SHUTTER, 0, "Shutter    Back to the game" },
    { H92_KEY_POWER, 0, "Power      End the game" },
};
#define COUNT(lines) (int)(sizeof(lines) / sizeof *(lines))

/* The key and the button that the menu has given, until the key is let go. */
static int menu_key;
static u16 menu_button;

/* The next key. Projector may be the first of the two that switch the projector: then it is none. */
static int menu_choice(void) {
    const bool lamp = h92_projector_is_on();
    const uint32_t both = BIT(H92_KEY_PROJECTOR) | BIT(H92_KEY_LEFT);
    int key;
    /* The keys that opened the menu are let go first */
    while (!(key = plat_key()) || ignored) h92_sleep_ms(4);
    if (key == H92_KEY_PROJECTOR || key == H92_KEY_LEFT)
        for (const uint32_t start = h92_millis(); h92_millis() - start < TOGETHER_MS; h92_sleep_ms(4)) {
            plat_poll();
            if (h92_projector_is_on() != lamp) return 0;
            if ((h92_keys_held() & both) == both) return BOTH;
        }
    return key;
}

static void box(int lines) {
    h92_fill(15, 40, 290, 20 + 20 * lines, 0x0000);
}

/* Shows the lines and waits for the key of one of them. */
static const line *choose(const line *lines, int count) {
    box(count);
    for (int i = 0; i < count; i++) h92_text(25, 50 + 20 * i, lines[i].text, 0xFFFF, true);
    h92_show();
    plat_forget_keys();
    for (;;) {
        const int key = menu_choice();
        for (int i = 0; key && i < count; i++)
            if (lines[i].key == key) return &lines[i];
    }
}

static void tell(const char *text, const char *more) {
    plat_clear();
    box(2);
    h92_text(25, 50, text, 0xFFFF, true);
    h92_text(25, 70, more, 0xFFFF, true);
    h92_show();
}

static void keep_or_load(bool load) {
    tell(load ? "Loading the state" : "Saving the state", "");
    const char *const problem = load ? plat_load_state() : plat_save_state();
    if (!problem) return;
    tell(problem, "OK         Back to the game");
    plat_forget_keys();
    while (plat_key() != H92_KEY_OK) h92_sleep_ms(4);
}

static bool show_menu(void) {
    plat_pause_sound(true);
    const bool fast = h92_cpu_fast(false);
    plat_keep_save(true);
    h92_projector_keys(true);
    const line *chosen = choose(menu, COUNT(menu));
    if (chosen->key == BOTH) {
        plat_clear();
        chosen = choose(states, COUNT(states));
        if (chosen->key == H92_KEY_OK || chosen->key == H92_KEY_RIGHT) keep_or_load(chosen->key == H92_KEY_RIGHT);
    }
    h92_projector_keys(false);
    plat_clear();
    plat_forget_keys();
    menu_key = chosen->key;
    menu_button = chosen->button;
    /* Start and the like are down for as long as their key */
    if (menu_button) ignored &= ~BIT(menu_key);
    h92_cpu_fast(fast);
    plat_pause_sound(false);
    return chosen->key != H92_KEY_POWER;
}

static void give(u32 keys) {
    static u32 before;
    const u32 control = read_ioreg(REG_P1CNT), chosen = control & 0x3FF;
    write_ioreg(REG_P1, ~keys & 0x3FF);
    /* The keys' interrupt: at any of those chosen, or at all together */
    if (keys & ~before && control & 0x4000 && (control & 0x8000 ? (keys & chosen) == chosen : (keys & chosen) != 0)) {
        flag_interrupt(IRQ_KEYPAD);
        check_and_raise_interrupts();
    }
    before = keys;
}

bool plat_give_keys(void) {
    static int least;    /* pictures that the menu's button stays down, however short the press */
    plat_poll();
    uint32_t held = h92_keys_held() & ~ignored;
    if (held & BIT(H92_KEY_PROJECTOR) && held & BIT(H92_KEY_LEFT)) {
        if (!show_menu()) return false;
        least = 6;
        held = h92_keys_held() & ~ignored;
    }
    /* A tap shorter than a picture counts too */
    held |= pressed & ~ignored;
    pressed = 0;
    u32 keys = 0;
    if (menu_button) {
        const bool down = h92_keys_held() & BIT(menu_key);
        if (least) least--;
        if (down || least) keys = menu_button;
        else menu_button = 0;
        held &= ~BIT(menu_key);
    }
    if (held & BIT(H92_KEY_PROJECTOR)) keys |= BUTTON_UP;
    if (held & BIT(H92_KEY_LEFT)) keys |= BUTTON_DOWN;
    if (held & BIT(H92_KEY_SHUTTER)) keys |= BUTTON_LEFT;
    if (held & BIT(H92_KEY_RIGHT)) keys |= BUTTON_RIGHT;
    if (held & BIT(H92_KEY_OK)) keys |= BUTTON_A;
    if (held & BIT(H92_KEY_POWER)) keys |= BUTTON_B;
    give(keys);
    return true;
}
