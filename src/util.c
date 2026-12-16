#define UNICODE
#define _UNICODE
#include "util.h"
#include <stdio.h>
#include <string.h>
#include <stdlib.h>

char *u8_from_w(const wchar_t *w) {
    if (!w) return NULL;
    int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, NULL, 0, NULL, NULL);
    if (n <= 0) return NULL;
    char *o = (char *)malloc(n);
    if (!o) return NULL;
    WideCharToMultiByte(CP_UTF8, 0, w, -1, o, n, NULL, NULL);
    return o;
}

wchar_t *w_from_u8(const char *s) {
    if (!s) return NULL;
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, NULL, 0);
    if (n <= 0) return NULL;
    wchar_t *o = (wchar_t *)malloc(sizeof(wchar_t) * n);
    if (!o) return NULL;
    MultiByteToWideChar(CP_UTF8, 0, s, -1, o, n);
    return o;
}

char *url_encode(const char *s) {
    if (!s) return NULL;
    size_t n = strlen(s);
    char *o = (char *)malloc(n * 3 + 4);
    if (!o) return NULL;
    char *p = o;
    for (size_t i = 0; i < n; i++) {
        unsigned char c = (unsigned char)s[i];
        if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
            (c >= '0' && c <= '9') || c == '-' || c == '_' || c == '.' || c == '~') {
            *p++ = (char)c;
        } else {
            sprintf(p, "%%%02X", c);
            p += 3;
        }
    }
    *p = 0;
    return o;
}

static const char B64[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

char *b64_encode(const unsigned char *d, size_t n) {
    size_t olen = ((n + 2) / 3) * 4 + 1;
    char *o = (char *)malloc(olen);
    if (!o) return NULL;
    size_t j = 0;
    for (size_t i = 0; i < n; i += 3) {
        unsigned v = d[i] << 16;
        if (i + 1 < n) v |= d[i + 1] << 8;
        if (i + 2 < n) v |= d[i + 2];
        o[j++] = B64[(v >> 18) & 63];
        o[j++] = B64[(v >> 12) & 63];
        o[j++] = (i + 1 < n) ? B64[(v >> 6) & 63] : '=';
        o[j++] = (i + 2 < n) ? B64[v & 63] : '=';
    }
    o[j] = 0;
    return o;
}

char *read_file(const wchar_t *path, size_t *out_len) {
    FILE *f = _wfopen(path, L"rb");
    if (!f) return NULL;
    fseek(f, 0, SEEK_END);
    long sz = ftell(f);
    fseek(f, 0, SEEK_SET);
    if (sz < 0) { fclose(f); return NULL; }
    char *b = (char *)malloc((size_t)sz + 1);
    if (!b) { fclose(f); return NULL; }
    size_t rd = fread(b, 1, (size_t)sz, f);
    fclose(f);
    b[rd] = 0;
    if (out_len) *out_len = rd;
    return b;
}

int write_file(const wchar_t *path, const void *d, size_t n) {
    FILE *f = _wfopen(path, L"wb");
    if (!f) return 0;
    size_t w = fwrite(d, 1, n, f);
    fclose(f);
    return w == n;
}

char *clipboard_text(void) {
    for (int attempt = 0; attempt < 6; attempt++) {
        if (!OpenClipboard(NULL)) { Sleep(40); continue; }
        HANDLE h = GetClipboardData(CF_UNICODETEXT);
        if (!h) { CloseClipboard(); return NULL; }
        wchar_t *w = (wchar_t *)GlobalLock(h);
        char *out = NULL;
        if (w) {
            out = u8_from_w(w);
            GlobalUnlock(h);
        }
        CloseClipboard();
        return out;
    }
    return NULL;
}

int clipboard_set_text(const wchar_t *t) {
    if (!t) return 0;
    size_t cb = (wcslen(t) + 1) * sizeof(wchar_t);
    for (int attempt = 0; attempt < 6; attempt++) {
        if (!OpenClipboard(NULL)) { Sleep(40); continue; }
        EmptyClipboard();
        HGLOBAL g = GlobalAlloc(GMEM_MOVEABLE, cb);
        if (!g) { CloseClipboard(); return 0; }
        void *p = GlobalLock(g);
        memcpy(p, t, cb);
        GlobalUnlock(g);
        SetClipboardData(CF_UNICODETEXT, g);
        CloseClipboard();
        return 1;
    }
    return 0;
}

void exe_dir(wchar_t *out, int cch) {
    GetModuleFileNameW(NULL, out, cch);
    wchar_t *p = wcsrchr(out, L'\\');
    if (p) *p = 0;
}

static char *trim(char *s) {
    while (*s == ' ' || *s == '\t' || *s == '\r' || *s == '\n') s++;
    char *e = s + strlen(s);
    while (e > s && (e[-1] == ' ' || e[-1] == '\t' || e[-1] == '\r' || e[-1] == '\n')) *--e = 0;
    return s;
}

void ini_get(const wchar_t *path, const char *section, const char *key,
             const char *def, char *out, int outsz) {
    if (def) { strncpy(out, def, outsz - 1); out[outsz - 1] = 0; }
    size_t len = 0;
    char *buf = read_file(path, &len);
    if (!buf) return;
    char cursec[128] = "";
    char *line = buf;
    while (line && *line) {
        char *nl = strchr(line, '\n');
        if (nl) *nl = 0;
        char *s = trim(line);
        if (*s == '[') {
            char *e = strchr(s, ']');
            if (e) { *e = 0; strncpy(cursec, s + 1, sizeof(cursec) - 1); }
        } else if (*s && *s != '#' && *s != ';') {
            char *eq = strchr(s, '=');
            if (eq) {
                *eq = 0;
                char *k = trim(s);
                char *v = trim(eq + 1);
                if (_stricmp(cursec, section) == 0 && _stricmp(k, key) == 0) {
                    strncpy(out, v, outsz - 1);
                    out[outsz - 1] = 0;
                    free(buf);
                    return;
                }
            }
        }
        if (!nl) break;
        line = nl + 1;
    }
    free(buf);
}
