/* Checks the timers, the clock, the microphone and the USB serial port of h92.h: ../../tests/tests/c.rs has the date, the
 * tone in the room and the computer. */
#include <assert.h>
#include <h92.h>
#include <stdio.h>
#include <string.h>

static volatile uint32_t ticks[3];
static void tick(void *data) { ++*(volatile uint32_t *)data; }

static void timers(void) {
    assert(!h92_timer_every(3, 1000, tick, NULL) && !h92_timer_every(-1, 1000, tick, NULL));
    assert(!h92_timer_every(0, 0, tick, NULL) && !h92_timer_every(0, 17000000, tick, NULL));
    assert(!h92_timer_every(0, 1000, NULL, NULL) && !h92_timer_at_hz(0, 0, tick, NULL));
    assert(h92_timer_every(0, 10000, tick, (void *)&ticks[0]));
    assert(h92_timer_at_hz(1, 60, tick, (void *)&ticks[1]));
    assert(h92_timer_every(2, 10, tick, (void *)&ticks[2]));
    h92_timer_stop(2);
    uint32_t stopped = ticks[2];
    h92_sleep_ms(505);
    h92_timer_stop(0);
    h92_timer_stop(1);
    h92_timer_stop(3);
    uint32_t n[2] = {ticks[0], ticks[1]};
    h92_sleep_ms(50);
    printf("ticks %u %u\n", n[0], n[1]);
    assert(ticks[0] == n[0] && ticks[1] == n[1] && ticks[2] == stopped);
}

static void show(const char *what, const h92_date *d) {
    printf("%s %d-%02d-%02d %02d:%02d:%02d, day %d\n", what, d->year, d->month, d->day, d->hour, d->minute, d->second,
           d->weekday);
}
static void clocks(void) {
    h92_date d;
    assert(!h92_clock_now(&d));
    show("now", &d);
    int64_t s = h92_date_seconds(&d);
    h92_date same = h92_date_from_seconds(s);
    assert(!memcmp(&d, &same, sizeof d));
    d.month = 13;
    assert(h92_date_seconds(&d) == -1 && h92_clock_set(&d) == H92_WRONG_DATE && h92_clock_set(NULL) == H92_WRONG_DATE);
    d = h92_date_from_seconds(0);
    assert(d.year == 1970 && d.weekday == 3 && h92_clock_set_alarm(&d) == H92_WRONG_DATE);
    d = h92_date_from_seconds(s + 86400);
    assert(!h92_clock_set(&d) && !h92_clock_now(&d));
    show("set", &d);
    d = h92_date_from_seconds(h92_date_seconds(&d) + 2);
    assert(!h92_clock_set_alarm(&d) && !h92_clock_rang());
    uint32_t start = h92_millis();
    while (!h92_clock_rang()) assert(h92_millis() - start < 3000);
    assert(!h92_clock_rang() && h92_millis() - start > 900 && !h92_clock_clear_alarm());
}

/* Upward passages through the middle: the pitch of a pure tone */
static int ups(const int16_t *samples, size_t count) {
    int n = 0;
    for (size_t i = 1; i < count; i++) n += samples[i - 1] < 0 && samples[i] >= 0;
    return n;
}
static void microphone(void) {
    static int16_t samples[8000];
    h92_mic_gain(15);
    assert(!h92_mic_read(samples, 8000) && !h92_mic_lost());
    assert(h92_mic_record(samples, 8000, 16000));
    printf("recorded %d\n", ups(samples, 8000));
    memset(samples, 0, sizeof samples);
    uint32_t start = h92_millis();
    assert(h92_mic_start(8000));
    for (size_t n = 0; n < 8000;) n += h92_mic_read(samples + n, 8000 - n);
    uint32_t end = h92_millis();
    assert(!h92_mic_lost());
    printf("listened %d in %u ms\n", ups(samples, 8000), end - start);
    h92_sleep_ms(700);
    assert(h92_mic_lost());
    h92_mic_stop();
    assert(!h92_mic_read(samples, 8000));
}

int main(void) {
    timers();
    clocks();
    microphone();
    h92_usb_start(true);
    puts("all is well");
    for (char c[64];;) {
        size_t room = h92_usb_room(), n = h92_usb_read(c, room < sizeof c ? room : sizeof c);
        for (size_t i = 0; i < n; i++) c[i] ^= 0x20;
        assert(h92_usb_write(c, n) == n);
        h92_led(h92_usb_is_open());
    }
}
