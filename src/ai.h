#pragma once
#include <windows.h>

void  ai_init(const wchar_t *exe_dir);
int   ai_has_vision(void);
char *ai_text(const char *question, char **err);
char *ai_image(const wchar_t *png_path, char **err);
