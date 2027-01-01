/* Text, colours, buttons, battery, projector: the first program to try. The same as ../../h92/examples/hello.rs. */
#include <h92.h>
#include <stdio.h>
#include <stdlib.h>

H92_ABOUT("Hello from C");

static const char *const names[] = {"none", "Projector", "Left", "Power", "Shutter", "Right", "Ok"};

int main(void) {
    printf("hello from C, %zu KiB of heap free\n", h92_heap_free() / 1024);

    /* An 8-bit picture, whose palette moves: a disc of colours */
    enum { SIZE = 64 };
    uint8_t *picture = malloc(SIZE * SIZE);
    uint16_t palette[256] = {0};
    if (!picture) h92_panic("no memory");
    for (int y = 0; y < SIZE; y++)
        for (int x = 0; x < SIZE; x++) {
            int far = (x - SIZE / 2) * (x - SIZE / 2) + (y - SIZE / 2) * (y - SIZE / 2);
            picture[y * SIZE + x] = far < SIZE * SIZE / 4 ? 1 + far / 8 : 0;
        }

    char last[40] = "press a button";
    uint32_t start = h92_millis(), pictures = 0;
    for (;;) {
        h92_event e;
        while (h92_button_event(&e)) {
            if (e.pressed)
                snprintf(last, sizeof last, "%s pressed", names[e.button]);
            else
                snprintf(last, sizeof last, "%s held for %u ms", names[e.button], (unsigned)e.held_ms);
            puts(last);
            /* On the press: Power with it switches the projector too, and the two agree */
            if (e.pressed && e.button == H92_BUTTON_PROJECTOR) h92_projector(!h92_projector_is_on());
            if (!e.pressed && e.button == H92_BUTTON_POWER) {
                free(picture);
                return 0;
            }
        }

        uint32_t t = h92_millis() - start;
        h92_clear(0);
        static const uint16_t colours[] = {H92_RGB(255, 0, 0), H92_RGB(0, 255, 0), H92_RGB(0, 0, 255)};
        for (int i = 0; i < 3; i++) h92_fill(20 + 70 * i, 170, 60, 50, colours[i]);

        for (unsigned i = 1; i < 256; i++) palette[i] = H92_RGB(255, (i * 2 + t / 8) & 255, 40);
        h92_draw_indexed(236, 163, SIZE, SIZE, picture, SIZE, palette);

        /* A frame around it all, straight to the picture's memory */
        uint16_t *frame = h92_frame();
        for (int x = 0; x < H92_WIDTH; x++) frame[h92_at(x, 0)] = frame[h92_at(x, H92_HEIGHT - 1)] = 0xFFFF;
        for (int y = 0; y < H92_HEIGHT; y++) frame[h92_at(0, y)] = frame[h92_at(H92_WIDTH - 1, y)] = 0xFFFF;

        char lines[160];
        snprintf(lines, sizeof lines, "Hello from C!\n%s\nbattery %d, step %d\n%u s, %u pictures/s", last,
                 h92_battery_raw(), h92_battery_level(), (unsigned)(t / 1000),
                 (unsigned)(pictures * 1000 / (t ? t : 1)));
        h92_text(20, 25, lines, 0xFFFF, true);
        if (!h92_swap()) h92_panic("the screen does not answer");
        pictures++;
    }
}
