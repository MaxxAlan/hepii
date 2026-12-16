#define UNICODE
#define _UNICODE
#include <windows.h>
#include <stdio.h>
#include "../src/ai.h"
#include "../src/util.h"

int wmain(int argc, wchar_t **argv) {
    wchar_t dir[MAX_PATH];
    exe_dir(dir, MAX_PATH);
    ai_init(L".");
    char *q = u8_from_w(argv[1]);
    char *err = NULL;
    char *a = ai_text(q, &err);
    if (a) { printf("ANSWER:\n%s\n", a); return 0; }
    printf("ERR: %s\n", err ? err : "?");
    return 1;
}
