/* What the engine uses of the C library's time.h: for the clock that some cartridges have. main.c has the functions. */
#ifndef GBA_TIME_H
#define GBA_TIME_H
#include <stdint.h>
typedef int64_t time_t;
struct tm {
    int tm_sec, tm_min, tm_hour, tm_mday, tm_mon, tm_year, tm_wday, tm_yday, tm_isdst;
};
time_t time(time_t *to);
struct tm *localtime(const time_t *t);
#endif
