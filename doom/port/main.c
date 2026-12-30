/* Entry point: the game data, the start screen, then GBADoom's own main, which build.py renames to doom_main. */
#include <h92.h>
#include <stdio.h>

#include "plat.h"

H92_ABOUT_ICON("DOOM", 32, "icon.565");

int doom_main(int argc, const char *const *argv);

int main(void) {
    printf("DOOM: build of " __DATE__ "\n");
    plat_load_wad();
    plat_load_saves();
#if !DOOM_TOUR
    plat_status("DOOM", "Press OK to start");
    plat_wait_ok(UINT32_MAX);
#endif
    return doom_main(0, 0);
}
