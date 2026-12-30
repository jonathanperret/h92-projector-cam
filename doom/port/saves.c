/* The saved games and the settings, in doom.sav beside doom1.wad.
 *
 * GBADoom keeps them in the cartridge's battery-backed RAM (LoadSRAM and SaveSRAM in gba_functions.h). Here that RAM is
 * an array, read from the card at the start and written back when something in it changes. A saved game is the map, the
 * weapons and the ammunition, as on the GBA, not a position in the map. */
#include <h92.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "plat.h"

static uint8_t sram[1024];
static bool saved = true;

void plat_load_saves(void) {
    void *data;
    size_t size;
    const int e = h92_card_load(wad_beside("doom.sav"), &data, &size);
    if (!e && size == sizeof sram) memcpy(sram, data, sizeof sram);
    free(data);
    printf("%s: %s\n", wad_beside("doom.sav"), e ? h92_card_text(e) : "read");
}

static bool inside(unsigned size, unsigned offset) {
    return offset <= sizeof sram && size <= sizeof sram - offset;
}

void plat_sram_read(void *to, unsigned size, unsigned offset) {
    if (inside(size, offset)) memcpy(to, sram + offset, size);
    else memset(to, 0, size);
}

void plat_sram_write(const void *from, unsigned size, unsigned offset) {
    if (!inside(size, offset) || (saved && !memcmp(sram + offset, from, size))) return;
    memcpy(sram + offset, from, size);
    const int e = h92_card_save(wad_beside("doom.sav"), sram, sizeof sram);
    saved = !e;
    printf("%s: %s\n", wad_beside("doom.sav"), e ? h92_card_text(e) : "written");
}

bool plat_saved(void) {
    return saved;
}
