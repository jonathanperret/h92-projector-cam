/* The game's picture in the middle of the camera's screen, in its own size: 240 x 160 of 320 x 240 pixels. The chip turns
 * it while the engine goes on. */
#include "common.h"

#include "plat.h"

/* The chip takes a square: the picture with its black bands. The engine wants a line more than the picture has. */
enum { SIDE = H92_HEIGHT, BAND = (SIDE - GBA_SCREEN_HEIGHT) / 2 };
static uint16_t square[SIDE * SIDE] __attribute__((aligned(64)));
uint16_t *const plat_picture = square + BAND * SIDE;

/* A picture is drawn, or still being drawn, and has not been sent to the panel */
static bool waits;

static void present(void) {
    if (!waits || h92_is_drawing() || h92_screen_is_busy()) return;
    h92_swap();
    waits = false;
}

void plat_present(void) {
    /* The engine calls 11 lines after the last one of a picture, and draws the next one's first line 57 lines later: the
     * chip has read the picture by then */
    enum { CALLED_AT = 171 };
    present();
    if (read_ioreg(REG_VCOUNT) == CALLED_AT - 1 && !skip_next_frame && !waits) waits = h92_start_square(square);
}

void plat_clear(void) {
    while (waits) present();
    h92_clear(0);
    h92_show();
}
