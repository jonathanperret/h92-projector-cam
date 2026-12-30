/* From the engine's sound to the H92 SDK's: one channel, 16384 samples a second.
 *
 * The program puts samples in a ring once for each picture of the game, the H92 SDK takes them in an interrupt every 10 ms.
 * The two clocks differ a little, so a block takes one sample more or less when the ring gets too full or too empty. */
#include <stdio.h>

#include "common.h"

#include "plat.h"

enum { RATE = 16384, RING = 4096, FEW = 500, MANY = 1500 };

static int16_t ring[RING];
static volatile uint32_t written, taken;
static volatile bool silent = true;

static bool fill(int16_t *to, size_t n, void *data) {
    static int16_t last;
    (void)data;
    uint32_t at = taken;
    const uint32_t have = written - at;
    if (silent || have < n + 1) {
        /* Too slow: from the last sample softly to silence */
        for (size_t i = 0; i < n; i++) {
            to[i] = last;
            last -= last / 32;
        }
        return true;
    }
    for (size_t i = 0; i < n; i++) to[i] = ring[at++ % RING];
    if (have > MANY) at++;
    else if (have < FEW) at--;
    last = to[n - 1];
    taken = at;
    return true;
}

void plat_start_sound(void) {
    sound_frequency = RATE;
    sound_freq_bits = 14;
    h92_sound_output_rate(RATE);
    h92_sound_stream(fill, NULL);
}

void plat_pause_sound(bool on) {
    if (on) silent = true;
    else {
        /* Some silence first, for what the first pictures lack */
        taken = written;
        for (int i = 0; i < 800; i++) ring[written++ % RING] = 0;
        silent = false;
    }
}

void plat_take_sound(void) {
    static s16 samples[2 * 512];
    u32 n;
    while ((n = sound_read_samples(samples, 512)) != 0) {
        for (u32 i = 0; i < n; i++) {
            /* What does not fit is lost: the program is faster than the sound, which the pace prevents */
            if (written - taken >= RING - 4) return;
            ring[written % RING] = (int16_t)((samples[2 * i] + samples[2 * i + 1]) >> 1);
            written++;
        }
    }
}
