/* The C library's assert.h: a failed assert stops the program with a message on the screen. */
#undef assert
#ifdef NDEBUG
#define assert(x) ((void)0)
#else
_Noreturn void h92_assert_failed(const char *what, const char *file, int line);
#define assert(x) ((x) ? (void)0 : h92_assert_failed(#x, __FILE__, __LINE__))
#endif
#if !defined static_assert && (!defined __STDC_VERSION__ || __STDC_VERSION__ < 202311L)
#define static_assert _Static_assert
#endif
