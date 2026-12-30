/* The engine's files, on the H92 SDK's: only reading. */
#ifndef GBA_FILE_STREAM_H
#define GBA_FILE_STREAM_H
#include <h92.h>
#include <stdint.h>
typedef h92_file RFILE;
enum { RETRO_VFS_FILE_ACCESS_READ = 1, RETRO_VFS_FILE_ACCESS_HINT_NONE = 0 };
#ifndef SEEK_SET
#define SEEK_SET 0
#endif
RFILE *filestream_open(const char *path, unsigned mode, unsigned hints);
int64_t filestream_get_size(RFILE *file);
int64_t filestream_read(RFILE *file, void *to, int64_t length);
int64_t filestream_seek(RFILE *file, int64_t to, int whence);
int filestream_close(RFILE *file);
#endif
