#define UNICODE
#define _UNICODE
#include "net.h"
#include <winhttp.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>

static void seterr(char **err, const char *msg, DWORD code) {
    if (!err) return;
    char b[256];
    _snprintf(b, sizeof(b) - 1, "%s (code=%lu)", msg, (unsigned long)code);
    b[sizeof(b) - 1] = 0;
    *err = _strdup(b);
}

char *http_request(const wchar_t *url, const char *post_body, const wchar_t *extra_headers, char **err) {
    if (err) *err = NULL;

    URL_COMPONENTS uc;
    ZeroMemory(&uc, sizeof(uc));
    uc.dwStructSize = sizeof(uc);
    wchar_t host[256], path[2048];
    uc.lpszHostName = host;      uc.dwHostNameLength = 255;
    uc.lpszUrlPath = path;       uc.dwUrlPathLength = 2047;
    if (!WinHttpCrackUrl(url, 0, 0, &uc)) { seterr(err, "bad url", GetLastError()); return NULL; }

    BOOL https = (uc.nScheme == INTERNET_SCHEME_HTTPS);
    HINTERNET s = WinHttpOpen(L"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36",
                              WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                              WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0);
    if (!s) { seterr(err, "WinHttpOpen", GetLastError()); return NULL; }
    WinHttpSetTimeouts(s, 12000, 12000, 30000, 120000);

    HINTERNET c = WinHttpConnect(s, host, uc.nPort ? uc.nPort : (https ? 443 : 80), 0);
    if (!c) { seterr(err, "connect", GetLastError()); WinHttpCloseHandle(s); return NULL; }

    DWORD flags = https ? WINHTTP_FLAG_SECURE : 0;
    HINTERNET r = WinHttpOpenRequest(c, post_body ? L"POST" : L"GET", path, NULL,
                                     WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, flags);
    if (!r) { seterr(err, "request", GetLastError()); WinHttpCloseHandle(c); WinHttpCloseHandle(s); return NULL; }

    DWORD sec = SECURITY_FLAG_IGNORE_UNKNOWN_CA;
    WinHttpSetOption(r, WINHTTP_OPTION_SECURITY_FLAGS, &sec, sizeof(sec));

    wchar_t hdr[512];
    lstrcpynW(hdr, L"Content-Type: application/json\r\nAccept: */*\r\n", 512);
    if (extra_headers) lstrcatW(hdr, extra_headers);

    BOOL ok;
    if (post_body)
        ok = WinHttpSendRequest(r, hdr, (DWORD)-1L, (LPVOID)post_body, (DWORD)strlen(post_body), (DWORD)strlen(post_body), 0);
    else
        ok = WinHttpSendRequest(r, hdr, (DWORD)-1L, WINHTTP_NO_REQUEST_DATA, 0, 0, 0);
    if (!ok) { seterr(err, "send", GetLastError()); goto done; }
    if (!WinHttpReceiveResponse(r, NULL)) { seterr(err, "receive", GetLastError()); goto done; }

    DWORD status = 0, sz = sizeof(status);
    WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                        WINHTTP_HEADER_NAME_BY_INDEX, &status, &sz, WINHTTP_NO_HEADER_INDEX);

    size_t cap = 8192, len = 0;
    char *body = (char *)malloc(cap);
    if (!body) { seterr(err, "oom", 0); goto done; }
    for (;;) {
        DWORD avail = 0;
        if (!WinHttpQueryDataAvailable(r, &avail)) break;
        if (avail == 0) break;
        if (len + avail + 1 > cap) {
            cap = (len + avail + 1) * 2;
            char *nb = (char *)realloc(body, cap);
            if (!nb) break;
            body = nb;
        }
        DWORD rd = 0;
        if (!WinHttpReadData(r, body + len, avail, &rd)) break;
        len += rd;
    }
    body[len] = 0;

    if (status >= 400 && err) {
        char b[512];
        _snprintf(b, sizeof(b) - 1, "http %lu: %.200s", (unsigned long)status, body);
        b[sizeof(b) - 1] = 0;
        *err = _strdup(b);
        free(body);
        body = NULL;
    }

done:
    WinHttpCloseHandle(r);
    WinHttpCloseHandle(c);
    WinHttpCloseHandle(s);
    return ok ? body : NULL;
}
