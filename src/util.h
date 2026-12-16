#pragma once
#include <windows.h>
#include <stddef.h>

char      *u8_from_w(const wchar_t *w);
wchar_t   *w_from_u8(const char *s);
char      *url_encode(const char *s);
char      *b64_encode(const unsigned char *d, size_t n);
char      *read_file(const wchar_t *path, size_t *out_len);
int        write_file(const wchar_t *path, const void *d, size_t n);
char      *clipboard_text(void);
int        clipboard_set_text(const wchar_t *t);
void       ini_get(const wchar_t *path, const char *section, const char *key,
                   const char *def, char *out, int outsz);
void       exe_dir(wchar_t *out, int cch);
