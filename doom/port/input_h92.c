/* The camera's six buttons. Two are seen at once, and Power; Shutter with Right counts as Shutter.
 *
 *                 in the game                                   in a menu
 *   Projector     forward; a tap goes on by itself, so that     up
 *                 turning and firing are two buttons
 *   Left          back, and stops going forward                 down
 *   Shutter       turn left, while going forward too            less or back
 *   Right         turn right, the same                          more or choose
 *   OK            fire; at a door or a switch, use              choose
 *   Power         tap: next weapon; 0.6 s: menu                 back; 0.6 s: close
 *   Power and Projector together: the projector, by the H92 SDK (h92_projector_buttons)
 *
 * What a button means is decided when it goes down, and stays so until it is let go: a button that
 * closes the menu does not turn the player. */
#include <h92.h>
#include <string.h>

#include "d_event.h"
#include "doomstat.h"
#include "global_data.h"
#include "p_map.h"
#include "p_maputl.h"

#include "plat.h"

/* The menu 0.6 s after the button went down: the H92 SDK gives a press of Power 0.1 s late */
enum { TAP_MS = 250, MENU_MS = 500 };

/* Changes that the engine has not seen yet. */
static struct { uint8_t button; bool pressed, lamp; uint16_t held_ms; } queue[16];
static unsigned first, count;

void plat_poll(void) {
    h92_event e;
    while (h92_button_event(&e)) {
        if (count == 16) continue;
        const unsigned at = (first + count++) % 16;
        queue[at].button = (uint8_t)e.button;
        queue[at].pressed = e.pressed;
        queue[at].lamp = h92_projector_is_on();
        queue[at].held_ms = (uint16_t)(e.held_ms > UINT16_MAX ? UINT16_MAX : e.held_ms);
    }
}

bool plat_wait_ok(uint32_t ms) {
    const uint32_t start = plat_ms();
    count = 0;
    while (plat_ms() - start < ms) {
        plat_poll();
        for (; count; count--, first = (first + 1) % 16)
            if (queue[first].pressed && queue[first].button == H92_BUTTON_OK) return true;
    }
    return false;
}

/* What is in front of the player to be used: 0, or 1 for something that shots can pass over too, or 2. */
static int usable;
static bool look(intercept_t *in) {
    const line_t *const line = in->d.line;
    P_LineOpening(line);
    if (!LN_SPECIAL(line)) return _g->openrange > 0;
    switch (LN_SPECIAL(line)) {
    case 1: case 26: case 27: case 28: case 31: case 32: case 33: case 34: case 117: case 118:
        /* A door: one that is open is no obstacle, and is not to be shut in a fight */
        if (_g->openrange > 0) return true;
        usable = 2;
        return false;
    /* Switches and lifts */
    case 7: case 9: case 11: case 14: case 15: case 18: case 20: case 21: case 23: case 29: case 41: case 42: case 43:
    case 45: case 49: case 50: case 51: case 55: case 60: case 61: case 62: case 63: case 64: case 65: case 66: case 67:
    case 68: case 69: case 70: case 71: case 99: case 101: case 102: case 103: case 111: case 112: case 113: case 114:
    case 115: case 116: case 122: case 123: case 127: case 131: case 132: case 133: case 134: case 135: case 136:
    case 137: case 138: case 139: case 140:
        usable = _g->openrange > 0 ? 1 : 2;
        return false;
    default:
        return _g->openrange > 0;
    }
}
static int in_front(void) {
    const mobj_t *const me = _g->player.mo;
    if (_g->gamestate != GS_LEVEL || !me || _g->player.health <= 0) return 0;
    const int angle = me->angle >> ANGLETOFINESHIFT;
    usable = 0;
    P_PathTraverse(me->x, me->y, me->x + (USERANGE >> FRACBITS) * finecosine[angle],
                   me->y + (USERANGE >> FRACBITS) * finesine[angle], PT_ADDLINES, look);
    return usable;
}

static uint16_t held[7];    /* virtual keys of each button that is down */
static uint16_t tapped;     /* some that a tap keeps down, until the engine has worked with them */
static int until;           /* the gametic */
static bool walking;        /* by itself */
static bool power_to_come;  /* the power button is down and has done nothing yet */
static uint32_t power_since;

static void tap(uint16_t keys) {
    tapped |= keys;
    until = _g->gametic + 2;
}

static uint16_t menu_key(int button) {
    const menu_t *const menu = _g->currentMenu;
    const bool value = !_g->messageToPrint && menu && menu->menuitems[_g->itemOn].status == 2;
    switch (button) {
    case H92_BUTTON_PROJECTOR: return KBIT(KEYD_UP);
    case H92_BUTTON_LEFT: return KBIT(KEYD_DOWN);
    case H92_BUTTON_SHUTTER: return value ? KBIT(KEYD_LEFT) : KBIT(KEYD_B);
    case H92_BUTTON_RIGHT: return value ? KBIT(KEYD_RIGHT) : KBIT(KEYD_A);
    case H92_BUTTON_OK: return KBIT(KEYD_A);
    default: return 0;
    }
}

static uint16_t game_key(int button) {
    switch (button) {
    case H92_BUTTON_PROJECTOR: walking = false; return KBIT(KEYD_UP);
    case H92_BUTTON_LEFT: walking = false; return KBIT(KEYD_DOWN);
    case H92_BUTTON_SHUTTER: return KBIT(KEYD_LEFT);
    case H92_BUTTON_RIGHT: return KBIT(KEYD_RIGHT);
    case H92_BUTTON_OK: {
        const int use = in_front();
        /* The dead begin again with "use"; the other screens go on with either */
        if (use || (_g->gamestate == GS_LEVEL && _g->player.health <= 0)) tap(KBIT(KEYD_A));
        return use == 2 ? 0 : KBIT(KEYD_B);
    }
    default: return 0;
    }
}

void I_ProcessKeyEvents(void) {
    static bool was_walking, lamp;
    plat_poll();
    /* One change for each of the engine's tics, so that it misses none */
    if (count && (!tapped || _g->gametic >= until)) {
        const int button = queue[first].button;
        const bool pressed = queue[first].pressed, short_ = queue[first].held_ms < TAP_MS, lit = queue[first].lamp;
        count--;
        first = (first + 1) % 16;
        if (pressed) {
            if (button == H92_BUTTON_PROJECTOR) {
                was_walking = walking;
                lamp = lit;
            }
            if (button == H92_BUTTON_POWER) {
                power_to_come = true;
                power_since = plat_ms();
            }
            held[button] = _g->menuactive ? menu_key(button) : game_key(button);
            if (held[button]) tap(held[button]);
        } else {
            held[button] = 0;
            /* No tap if Power came with it and switched the projector: all goes on as before */
            if (button == H92_BUTTON_PROJECTOR && lit != lamp) walking = was_walking;
            else if (button == H92_BUTTON_PROJECTOR && short_ && !was_walking && !_g->menuactive &&
                     _g->gamestate == GS_LEVEL)
                walking = true;
            /* The next weapon; in a menu, back */
            if (button == H92_BUTTON_POWER && power_to_come)
                tap(_g->menuactive ? KBIT(KEYD_B) : KBIT(KEYD_A) | KBIT(KEYD_R));
            if (button == H92_BUTTON_POWER) power_to_come = false;
        }
    }
    if (power_to_come && (h92_buttons_held() & 1 << H92_BUTTON_POWER) && plat_ms() - power_since >= MENU_MS) {
        power_to_come = false;
        tap(KBIT(KEYD_START));
    }
    if (_g->gamestate != GS_LEVEL || _g->player.health <= 0) walking = false;
    if (tapped && _g->gametic >= until) tapped = 0;
    uint16_t keys = tapped;
    for (int i = 0; i < 7; i++) keys |= held[i];
    if (walking && !_g->menuactive) keys |= KBIT(KEYD_UP);
#if DOOM_TOUR
    keys = tour_keys();
#endif
#ifdef DOOM_AT
    place_player();
#endif
    plat_post_keys(keys);
}
