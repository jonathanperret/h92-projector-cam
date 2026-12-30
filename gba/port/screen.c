/* The game's picture on the camera's screen, 4/3 as large: 320 x 213 of 320 x 240 pixels.
 *
 * Three pixels a, b, c become four: a, half of a and b, half of b and c, c. The same goes for the lines. The camera's
 * pictures are held in columns, from the bottom up, so this writes four short columns for each square of 3 x 3. */
#include "plat.h"

enum { WIDTH = 240, LINES = 160, TOP = (H92_HEIGHT - LINES * 4 / 3) / 2 };

/* The mean of two colours, or of two pairs of them. */
static inline uint32_t half(uint32_t a, uint32_t b) {
    return (a & b) + (((a ^ b) & 0xF7DEF7DEu) >> 1);
}

/* Four pixels of a column. `ab`: line a in the upper half, b in the lower; so for the memory, where b comes first. */
static inline void column(uint32_t *to, uint32_t a, uint32_t b, uint32_t c) {
    const uint32_t ab = half(a, b), bc = half(b, c);
    to[0] = c | bc << 16;
    to[1] = ab | a << 16;
}

/* A picture is drawn and waits for the one before, which is still on its way to the panel */
static bool waits;

void plat_present(void) {
    if (!waits || h92_screen_is_busy()) return;
    h92_swap();
    waits = false;
}

bool plat_draw(const uint16_t *from) {
    plat_present();
    if (waits) return false;
    uint16_t *const frame = h92_frame();
    /* The last line has no partner: 159 of 160 make 53 squares, 212 lines */
    for (int y = 0; y + 3 <= LINES; y += 3) {
        const uint16_t *a = from + y * WIDTH, *b = a + WIDTH, *c = b + WIDTH;
        uint32_t *to = (uint32_t *)(frame + H92_HEIGHT - TOP - (y / 3 + 1) * 4);
        for (int x = 0; x < WIDTH; x += 3, a += 3, b += 3, c += 3) {
            /* Two lines in one word; c alone */
            const uint32_t p0 = a[0] | (uint32_t)b[0] << 16, p1 = a[1] | (uint32_t)b[1] << 16,
                           p2 = a[2] | (uint32_t)b[2] << 16;
            const uint32_t c0 = c[0], c1 = c[1], c2 = c[2];
            const uint32_t p01 = half(p0, p1), p12 = half(p1, p2), c01 = half(c0, c1), c12 = half(c1, c2);
            column(to, p0 & 0xFFFF, p0 >> 16, c0);
            column(to + H92_HEIGHT / 2, p01 & 0xFFFF, p01 >> 16, c01);
            column(to + H92_HEIGHT, p12 & 0xFFFF, p12 >> 16, c12);
            column(to + H92_HEIGHT * 3 / 2, p2 & 0xFFFF, p2 >> 16, c2);
            to += H92_HEIGHT * 2;
        }
    }
    waits = true;
    plat_present();
    return true;
}

void plat_clear(void) {
    waits = false;
    h92_clear(0);
    h92_show();
}
