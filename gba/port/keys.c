/* The camera's six keys for the ten of a Game Boy Advance. Any two are seen at once and Power beside them, but Shutter
 * only alone or with Power.
 *
 *   Projector, Shutter   up, down
 *   Left, Right          left, right
 *   OK                   A
 *   Power                B
 *   Left and Right       stops the game and shows a menu, where the next key is Start, Select, L or R in the game,
 *                        for as long as it is held, or ends the game */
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

static const struct { int key; u16 button; const char *text; } menu[] = {
    { H92_KEY_OK, BUTTON_START, "OK           Start" },
    { H92_KEY_PROJECTOR, BUTTON_SELECT, "Projector    Select" },
    { H92_KEY_LEFT, BUTTON_L, "Left         L" },
    { H92_KEY_RIGHT, BUTTON_R, "Right        R" },
    { H92_KEY_SHUTTER, 0, "Shutter      Back to the game" },
    { H92_KEY_POWER, 0, "Power        End the game" },
};
enum { LINES = sizeof menu / sizeof *menu };

/* The key and the button that the menu has given, until the key is let go. */
static int menu_key;
static u16 menu_button;

static bool show_menu(void) {
    plat_pause_sound(true);
    plat_keep_save(true);
    h92_fill(50, 50, 220, 20 + 20 * LINES, 0x0000);
    for (int i = 0; i < LINES; i++) h92_text(60, 60 + 20 * i, menu[i].text, 0xFFFF, true);
    h92_show();
    plat_forget_keys();
    int key;
    /* The two keys that opened it are let go first */
    while (!(key = plat_key()) || ignored) h92_sleep_ms(4);
    plat_clear();
    for (int i = 0; i < LINES; i++)
        if (menu[i].key == key) {
            menu_key = key;
            menu_button = menu[i].button;
        }
    plat_forget_keys();
    ignored &= ~BIT(key);
    plat_pause_sound(false);
    return key != H92_KEY_POWER;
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
    if (held & BIT(H92_KEY_LEFT) && held & BIT(H92_KEY_RIGHT)) {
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
    if (held & BIT(H92_KEY_SHUTTER)) keys |= BUTTON_DOWN;
    if (held & BIT(H92_KEY_LEFT)) keys |= BUTTON_LEFT;
    if (held & BIT(H92_KEY_RIGHT)) keys |= BUTTON_RIGHT;
    if (held & BIT(H92_KEY_OK)) keys |= BUTTON_A;
    if (held & BIT(H92_KEY_POWER)) keys |= BUTTON_B;
    give(keys);
    return true;
}
