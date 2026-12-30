/* The files on the memory card, in the folder of the launcher's apps: doom1.wad, and the saved games beside it. */
#include <h92.h>
#include <stdio.h>

#include "plat.h"

static h92_file *file;

const char *wad_beside(const char *name) {
    static char path[32];
    snprintf(path, sizeof path, "APPS/%s", name);
    return path;
}

int wad_open(void) {
    wad_close();
    return h92_file_open(&file, wad_beside("doom1.wad"), H92_READ);
}

uint32_t wad_length(void) {
    return (uint32_t)h92_file_size(file);
}

int wad_read(uint32_t at, void *to, uint32_t length) {
    const int e = h92_file_seek(file, at);
    if (e) return e;
    const ptrdiff_t n = h92_file_read(file, to, length);
    return n < 0 ? (int)n : (uint32_t)n == length ? 0 : H92_CARD_DAMAGED;
}

void wad_close(void) {
    h92_file_close(file);
    file = NULL;
}
