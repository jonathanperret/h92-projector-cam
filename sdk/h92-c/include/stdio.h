/* The part of the C library's stdio.h that this SDK has: printing, no files. */
#ifndef H92_STDIO_H
#define H92_STDIO_H
#include <stdarg.h>
#include <stddef.h>
#define EOF (-1)
/* Formats: d i u x X o c s p f %, with the flags - 0 + space #, width and precision (* too), and hh h l ll z t j.
 * No e, g, a or n: these return -1. printf, puts and putchar go to the serial port. */
__attribute__((format(printf, 1, 2))) int printf(const char *restrict format, ...);
__attribute__((format(printf, 2, 3))) int sprintf(char *restrict to, const char *restrict format, ...);
__attribute__((format(printf, 3, 4))) int snprintf(char *restrict to, size_t size, const char *restrict format, ...);
int vprintf(const char *restrict format, va_list args);
int vsprintf(char *restrict to, const char *restrict format, va_list args);
int vsnprintf(char *restrict to, size_t size, const char *restrict format, va_list args);
int puts(const char *s);
int putchar(int c);
#endif
