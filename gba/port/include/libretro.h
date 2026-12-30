/* What the engine's own files use of libretro's header, in the place of the 8000 lines of that one. */
#ifndef GBA_LIBRETRO_H
#define GBA_LIBRETRO_H
#include <stdbool.h>
#include <stdint.h>
#include "retro_inline.h"

struct retro_game_info;
struct retro_calendar_time {
    int64_t sec;
    int32_t nsec, utc_offset;
};
struct retro_calendar_time_interface {
    unsigned interface_version;
    bool (*get_start_time)(struct retro_calendar_time *time);
    bool (*get_current_time)(struct retro_calendar_time *time);
};
enum {
    RETRO_DEVICE_ID_JOYPAD_B, RETRO_DEVICE_ID_JOYPAD_Y, RETRO_DEVICE_ID_JOYPAD_SELECT, RETRO_DEVICE_ID_JOYPAD_START,
    RETRO_DEVICE_ID_JOYPAD_UP, RETRO_DEVICE_ID_JOYPAD_DOWN, RETRO_DEVICE_ID_JOYPAD_LEFT, RETRO_DEVICE_ID_JOYPAD_RIGHT,
    RETRO_DEVICE_ID_JOYPAD_A, RETRO_DEVICE_ID_JOYPAD_X, RETRO_DEVICE_ID_JOYPAD_L, RETRO_DEVICE_ID_JOYPAD_R,
};
#endif
