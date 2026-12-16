#pragma once
#include <windows.h>

/* Show a drag-select overlay on the CURRENT thread desktop, grab the region
   and save it as PNG. Returns 1 on success. */
int capture_region_png(const wchar_t *out_path);
int capture_rect_png(int x, int y, int w, int h, const wchar_t *out_path);
