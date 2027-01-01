/* Sound: Ok plays a tone, Right a scale made on the way, Left stops all. A tone comes at the start too. */
#include <h92.h>
#include <stdio.h>

/* A square wave that climbs a scale, one step each 100 ms. All that it uses is its own: it runs in an interrupt. */
struct scale {
    uint32_t place, step;
    int blocks;
};
static bool climb(int16_t *samples, size_t count, void *data) {
    struct scale *s = data;
    if (s->blocks++ % 10 == 0) s->step += s->step / 8;
    for (size_t i = 0; i < count; i++, s->place += s->step) samples[i] = s->place >> 31 ? 3000 : -3000;
    return s->blocks < 80;
}

int main(void) {
    static struct scale scale;
    uint32_t climbing = 0;
    h92_text(20, 40, "Ok      a tone\nRight   a scale\nLeft    stop", 0xFFFF, true);
    h92_show();
    h92_sound_tone(440, 500);
    for (;;) switch (h92_button_wait()) {
        case H92_BUTTON_OK: h92_sound_tone(880, 200); break;
        case H92_BUTTON_RIGHT:
            if (h92_sound_is_playing(climbing)) break;
            scale = (struct scale){.step = (uint32_t)((300ull << 32) / h92_sound_output_rate(0))};
            climbing = h92_sound_stream(climb, &scale);
            break;
        case H92_BUTTON_LEFT: h92_sound_stop_all(); break;
        case H92_BUTTON_POWER: return 0;
        }
}
