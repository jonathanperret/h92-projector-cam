/* The game's picture on the camera's screen, 4/3 as large: 320 x 213 of 320 x 240 pixels.
 *
 * Three pixels a, b, c become four: a, half of a and b, half of b and c, c. The same goes for the lines. The camera's
 * pictures are held in columns, from the bottom up, so this writes eight short columns for each 6 x 3 pixels. All of it
 * goes by words of two pixels: loads, blends and stores. */
#include "plat.h"

enum {
    WIDTH = 240,
    LINES = 160,
    TOP = (H92_HEIGHT - LINES * 4 / 3) / 2,
    COLUMN = H92_HEIGHT / 2, /* in words */
};

/* The mean of two colours, or of two pairs of them. */
static inline uint32_t half(uint32_t a, uint32_t b) {
    return (a & b) + (((a ^ b) & 0xF7DEF7DEu) >> 1);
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
        const uint32_t *a = (const uint32_t *)(from + y * WIDTH);
        uint32_t *to = (uint32_t *)(frame + H92_HEIGHT - TOP - (y / 3 + 1) * 4);
        for (const uint32_t *const end = a + WIDTH / 2; a < end; a += 3, to += 8 * COLUMN) {
            /* Two of the six columns after another: the four pixels of each, the lowest first, in two words. The left
             * pixel is in the lower half of a word. */
            uint32_t low0, low1, low2, low3, low4, low5, high0, high1, high2, high3, high4, high5;
#define TWO(n, left, right)                                                                                \
    do {                                                                                                   \
        const uint32_t p = a[n], q = a[WIDTH / 2 + n], r = a[WIDTH + n], pq = half(p, q), qr = half(q, r); \
        low##left = (r & 0xFFFF) | qr << 16;                                                               \
        low##right = r >> 16 | (qr & 0xFFFF0000);                                                          \
        high##left = (pq & 0xFFFF) | p << 16;                                                              \
        high##right = pq >> 16 | (p & 0xFFFF0000);                                                         \
    } while (0)
            TWO(0, 0, 1);
            to[0] = low0;
            to[1] = high0;
            to[COLUMN] = half(low0, low1);
            to[COLUMN + 1] = half(high0, high1);
            TWO(1, 2, 3);
            to[2 * COLUMN] = half(low1, low2);
            to[2 * COLUMN + 1] = half(high1, high2);
            to[3 * COLUMN] = low2;
            to[3 * COLUMN + 1] = high2;
            to[4 * COLUMN] = low3;
            to[4 * COLUMN + 1] = high3;
            TWO(2, 4, 5);
            to[5 * COLUMN] = half(low3, low4);
            to[5 * COLUMN + 1] = half(high3, high4);
            to[6 * COLUMN] = half(low4, low5);
            to[6 * COLUMN + 1] = half(high4, high5);
            to[7 * COLUMN] = low5;
            to[7 * COLUMN + 1] = high5;
#undef TWO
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
