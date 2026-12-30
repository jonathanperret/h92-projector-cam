/* The part of the C library's stdlib.h that this SDK has. */
#ifndef H92_STDLIB_H
#define H92_STDLIB_H
#include <stddef.h>
/* Blocks are aligned to 8 bytes. free and realloc stop the program at a block that is not one of these. */
void *malloc(size_t size);
void *calloc(size_t count, size_t size);
void *realloc(void *p, size_t size);
/* `align` is a power of two, up to 32768. */
void *aligned_alloc(size_t align, size_t size);
void free(void *p);
/* There is no errno. */
int atoi(const char *s);
long strtol(const char *restrict s, char **restrict end, int base);
unsigned long strtoul(const char *restrict s, char **restrict end, int base);
void qsort(void *base, size_t count, size_t size, int (*compare)(const void *, const void *));
void *bsearch(const void *key, const void *base, size_t count, size_t size, int (*compare)(const void *, const void *));
/* 0 to RAND_MAX, the same row of numbers for the same seed. For chance, h92_random. */
#define RAND_MAX 32767
int rand(void);
void srand(unsigned seed);
static inline int abs(int n) { return n < 0 ? -n : n; }
static inline long labs(long n) { return n < 0 ? -n : n; }
#define EXIT_SUCCESS 0
#define EXIT_FAILURE 1
/* 0 restarts the camera; other numbers, and abort, stop with a message. */
_Noreturn void exit(int status);
_Noreturn void abort(void);
#endif
