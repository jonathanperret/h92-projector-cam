/* What the C library and the calls between C and Rust do, on the camera's processor. ../../tests runs it. */
#include <assert.h>
#include <ctype.h>
#include <h92.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int zeroed[1000];
static int set[] = {1, 2, 3};

static int format(char *to, size_t size, const char *f, ...) {
    va_list args;
    va_start(args, f);
    int n = vsnprintf(to, size, f, args);
    va_end(args);
    return n;
}
static int by_value(const void *a, const void *b) { return *(const int *)a - *(const int *)b; }

static void library(void) {
    char s[64];
    /* 64-bit arguments start at an even register, so these show whether both sides agree */
    assert(format(s, sizeof s, "%d %lld %s %.2f %c", 1, -5000000000LL, "text", 2.5, 'x') == 25);
    assert(!strcmp(s, "1 -5000000000 text 2.50 x"));
    assert(snprintf(s, 4, "%d", 123456) == 6 && !strcmp(s, "123"));

    volatile int a = -100, b = 7;
    volatile unsigned long long c = 10000000000ULL;
    assert(a / b == -14 && a % b == -2 && c / 3 == 3333333333ULL && c * 7 == 70000000000ULL);
    volatile double d = 1.5;
    assert((int)(d * 4) == 6);

    int numbers[] = {5, 3, 9, 1}, key = 9;
    qsort(numbers, 4, sizeof(int), by_value);
    assert(numbers[0] == 1 && numbers[3] == 9 && bsearch(&key, numbers, 4, sizeof(int), by_value) == &numbers[3]);
    assert(strtol("-0x1F", NULL, 0) == -31 && atoi("12a") == 12 && toupper('q') == 'Q');

    /* All alignments, since copies go word by word where they can */
    uint8_t from[80], to[80];
    for (int i = 0; i < 80; i++) from[i] = (uint8_t)(i * 7);
    for (int x = 0; x < 4; x++)
        for (int y = 0; y < 4; y++)
            for (size_t n = 0; n < 70; n++) {
                memset(to, 0xEE, sizeof to);
                memcpy(to + x + 1, from + y, n);
                assert(!memcmp(to + x + 1, from + y, n) && to[x] == 0xEE && to[(size_t)x + 1 + n] == 0xEE);
            }
    memmove(from + 1, from, 60);
    assert(from[60] == (uint8_t)(59 * 7) && from[1] == 0);
}

static void heap(void) {
    size_t before = h92_heap_free();
    char *p = malloc(100), *q = aligned_alloc(64, 1000);
    assert(p && q && (uintptr_t)q % 64 == 0 && (uintptr_t)p % 8 == 0);
    strcpy(p, "kept");
    p = realloc(p, 100000);
    assert(!strcmp(p, "kept"));
    free(p);
    free(q);
    assert(h92_heap_free() == before);
    /* volatile: clang leaves out a malloc whose block nobody uses, and takes it as done */
    void *volatile much = malloc(100u << 20), *volatile more = calloc(1u << 31, 4);
    assert(!much && !more);
}

static void drawing(void) {
    uint16_t *rows = aligned_alloc(64, H92_WIDTH * H92_HEIGHT * 2);
    assert(rows);
    for (int i = 0; i < H92_WIDTH * H92_HEIGHT; i++) rows[i] = (uint16_t)i;
    assert(h92_draw_rows(rows));
    assert(h92_frame()[h92_at(17, 5)] == 5 * H92_WIDTH + 17);
    h92_clear(1);
    h92_draw(0, 0, H92_WIDTH, H92_HEIGHT, rows, H92_WIDTH);
    assert(h92_frame()[h92_at(319, 239)] == (uint16_t)(H92_WIDTH * H92_HEIGHT - 1));
    /* Partly and wholly outside */
    h92_clear(1);
    h92_draw(-10, -20, 30, 40, rows, H92_WIDTH);
    assert(h92_frame()[h92_at(0, 0)] == 20 * H92_WIDTH + 10 && h92_frame()[h92_at(20, 0)] == 1);
    h92_fill(-2147483647, 3, 2147483647, 5, 9);
    h92_fill(300, 230, 2147483647, 2147483647, 9);
    h92_draw(400, 400, 10, 10, rows, 10);
    h92_text(-2000000000, 2000000000, "nowhere", 0xFFFF, true);
    assert(h92_frame()[h92_at(300, 230)] == 9 && h92_frame()[h92_at(299, 230)] == 1);
    free(rows);
}

int main(void) {
    for (int i = 0; i < 1000; i++) assert(!zeroed[i]);
    assert(set[2] == 3);
    library();
    heap();
    drawing();
    uint64_t t = h92_micros();
    h92_sleep_ms(30);
    t = h92_micros() - t;
    assert(t >= 30000 && t < 32000);
    puts("all is well");
    char *volatile p = malloc(10);
    free(p);
    free(p);
}
