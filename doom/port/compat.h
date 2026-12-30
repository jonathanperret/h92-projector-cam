/* What the engine expects of newlib and the H92 SDK's C library does not have. build.py puts it before each engine file. */
#ifndef COMPAT_H
#define COMPAT_H
#include <ctype.h>
#include <stdint.h>
#include <stdio.h>

static inline char *strupr(char *s) {
    for (char *c = s; *c; c++) *c = (char)toupper((unsigned char)*c);
    return s;
}
/* Only ever asked for decimal numbers. */
static inline char *itoa(int value, char *to, int base) {
    (void)base;
    sprintf(to, "%d", value);
    return to;
}
#endif
