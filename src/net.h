#pragma once
#include <windows.h>
#include <stddef.h>

/* post_body == NULL  -> GET. Returns malloc'd UTF-8 body or NULL (err filled). */
char *http_request(const wchar_t *url, const char *post_body, const wchar_t *extra_headers, char **err);
