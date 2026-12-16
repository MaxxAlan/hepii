#define UNICODE
#define _UNICODE
#include "capture.h"
#include "util.h"
#include <stdlib.h>
#include <string.h>
#include <stdio.h>

/* ============ minimal PNG writer (stored deflate blocks) ============== */

static unsigned long crc_table[256];
static int crc_ready = 0;

static void crc_init(void) {
    for (unsigned long n = 0; n < 256; n++) {
        unsigned long c = n;
        for (int k = 0; k < 8; k++)
            c = (c & 1) ? 0xEDB88320UL ^ (c >> 1) : (c >> 1);
        crc_table[n] = c;
    }
    crc_ready = 1;
}

static unsigned long crc32_of(const unsigned char *buf, size_t len, unsigned long crc) {
    if (!crc_ready) crc_init();
    crc ^= 0xFFFFFFFFUL;
    for (size_t i = 0; i < len; i++)
        crc = crc_table[(crc ^ buf[i]) & 0xFF] ^ (crc >> 8);
    return crc ^ 0xFFFFFFFFUL;
}

static void put32(unsigned char *p, unsigned long v) {
    p[0] = (unsigned char)(v >> 24);
    p[1] = (unsigned char)(v >> 16);
    p[2] = (unsigned char)(v >> 8);
    p[3] = (unsigned char)v;
}

static void put32le(unsigned char *p, unsigned long v) {
    p[0] = (unsigned char)v;
    p[1] = (unsigned char)(v >> 8);
    p[2] = (unsigned char)(v >> 16);
    p[3] = (unsigned char)(v >> 24);
}

static unsigned long adler32_of(const unsigned char *d, size_t n) {
    unsigned long a = 1, b = 0;
    for (size_t i = 0; i < n; i++) {
        a = (a + d[i]) % 65521;
        b = (b + a) % 65521;
    }
    return (b << 16) | a;
}

/* write one PNG chunk to FILE */
static void chunk(FILE *f, const char *type, const unsigned char *data, size_t len) {
    unsigned char hdr[8];
    put32(hdr, (unsigned long)len);
    memcpy(hdr + 4, type, 4);
    fwrite(hdr, 1, 8, f);
    if (len) fwrite(data, 1, len, f);

    unsigned char *crcbuf = (unsigned char *)malloc(4 + len);
    memcpy(crcbuf, type, 4);
    if (len) memcpy(crcbuf + 4, data, len);
    unsigned long c = crc32_of(crcbuf, 4 + len, 0);
    free(crcbuf);

    unsigned char tail[4];
    put32(tail, c);
    fwrite(tail, 1, 4, f);
}

/* deflate stream with only stored blocks */
static unsigned char *zlib_store(const unsigned char *raw, size_t rawlen, size_t *outlen) {
    size_t nblocks = (rawlen + 65534) / 65535;
    if (nblocks == 0) nblocks = 1;
    size_t cap = 2 + rawlen + nblocks * 5 + 4;
    unsigned char *o = (unsigned char *)malloc(cap);
    if (!o) return NULL;
    size_t p = 0;
    o[p++] = 0x78;
    o[p++] = 0x01;
    size_t off = 0;
    for (size_t b = 0; b < nblocks; b++) {
        size_t n = rawlen - off;
        if (n > 65535) n = 65535;
        o[p++] = (b == nblocks - 1) ? 0x01 : 0x00;
        unsigned short len = (unsigned short)n;
        o[p++] = (unsigned char)(len & 0xFF);
        o[p++] = (unsigned char)(len >> 8);
        unsigned short nlen = (unsigned short)(~len);
        o[p++] = (unsigned char)(nlen & 0xFF);
        o[p++] = (unsigned char)(nlen >> 8);
        memcpy(o + p, raw + off, n);
        p += n;
        off += n;
    }
    unsigned long ad = adler32_of(raw, rawlen);
    o[p++] = (unsigned char)(ad >> 24);
    o[p++] = (unsigned char)(ad >> 16);
    o[p++] = (unsigned char)(ad >> 8);
    o[p++] = (unsigned char)ad;
    *outlen = p;
    return o;
}

static int save_png(const wchar_t *path, const unsigned char *gray, int w, int h) {
    FILE *f = _wfopen(path, L"wb");
    if (!f) return 0;

    static const unsigned char sig[8] = {0x89, 'P', 'N', 'G', 0x0D, 0x0A, 0x1A, 0x0A};
    fwrite(sig, 1, 8, f);

    unsigned char ihdr[13];
    put32(ihdr, (unsigned long)w);
    put32(ihdr + 4, (unsigned long)h);
    ihdr[8] = 8;  ihdr[9] = 0;  ihdr[10] = 0;  ihdr[11] = 0;  ihdr[12] = 0;
    chunk(f, "IHDR", ihdr, 13);

    size_t rawlen = (size_t)(w + 1) * (size_t)h;
    unsigned char *raw = (unsigned char *)malloc(rawlen);
    if (!raw) { fclose(f); return 0; }
    for (int y = 0; y < h; y++) {
        unsigned char *row = raw + (size_t)y * (w + 1);
        row[0] = 0;
        memcpy(row + 1, gray + (size_t)y * w, (size_t)w);
    }
    size_t zlen = 0;
    unsigned char *z = zlib_store(raw, rawlen, &zlen);
    free(raw);
    if (!z) { fclose(f); return 0; }
    chunk(f, "IDAT", z, zlen);
    free(z);
    chunk(f, "IEND", NULL, 0);
    fclose(f);
    return 1;
}

/* ===================== region selector window ======================== */

static RECT g_sel;
static int  g_dragging = 0;
static POINT g_start;
static int  g_done = 0;
static int  g_cancelled = 0;

static void paint(HWND h) {
    PAINTSTRUCT ps;
    HDC dc = BeginPaint(h, &ps);
    RECT rc;
    GetClientRect(h, &rc);

    HDC mem = CreateCompatibleDC(dc);
    int w = rc.right, ht = rc.bottom;
    HBITMAP bmp = CreateCompatibleBitmap(dc, w, ht);
    HGDIOBJ oldb = SelectObject(mem, bmp);

    HBRUSH bg = CreateSolidBrush(RGB(0, 0, 0));
    FillRect(mem, &rc, bg);
    DeleteObject(bg);

    if (g_dragging || g_done) {
        RECT s = g_sel;
        /* punch a transparent-ish hole */
        HBRUSH hole = CreateSolidBrush(RGB(40, 44, 52));
        FillRect(mem, &s, hole);
        DeleteObject(hole);

        HPEN pen = CreatePen(PS_SOLID, 2, RGB(0, 200, 255));
        HGDIOBJ op = SelectObject(mem, pen);
        HGDIOBJ ob = SelectObject(mem, GetStockObject(NULL_BRUSH));
        Rectangle(mem, s.left, s.top, s.right, s.bottom);
        SelectObject(mem, ob);
        SelectObject(mem, op);
        DeleteObject(pen);
    }

    HFONT fnt = CreateFontW(-16, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
                            0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
    HGDIOBJ of = SelectObject(mem, fnt);
    SetBkMode(mem, TRANSPARENT);
    SetTextColor(mem, RGB(0, 220, 255));
    RECT tr = {20, 20, w - 20, 60};
    DrawTextW(mem, L"Kéo chuột chọn vùng đề  ·  ESC huỷ", -1, &tr, DT_LEFT | DT_SINGLELINE);
    SelectObject(mem, of);
    DeleteObject(fnt);

    BitBlt(dc, 0, 0, w, ht, mem, 0, 0, SRCCOPY);
    SelectObject(mem, oldb);
    DeleteObject(bmp);
    DeleteDC(mem);
    EndPaint(h, &ps);
}

static LRESULT CALLBACK sel_proc(HWND h, UINT m, WPARAM wp, LPARAM lp) {
    switch (m) {
        case WM_LBUTTONDOWN:
            g_dragging = 1;
            g_done = 0;
            g_start.x = (short)LOWORD(lp);
            g_start.y = (short)HIWORD(lp);
            g_sel.left = g_start.x; g_sel.top = g_start.y;
            g_sel.right = g_start.x; g_sel.bottom = g_start.y;
            SetCapture(h);
            InvalidateRect(h, NULL, FALSE);
            return 0;
        case WM_MOUSEMOVE:
            if (g_dragging) {
                POINT p;
                p.x = (short)LOWORD(lp);
                p.y = (short)HIWORD(lp);
                g_sel.left = min(g_start.x, p.x);
                g_sel.top = min(g_start.y, p.y);
                g_sel.right = max(g_start.x, p.x);
                g_sel.bottom = max(g_start.y, p.y);
                InvalidateRect(h, NULL, FALSE);
            }
            return 0;
        case WM_LBUTTONUP:
            if (g_dragging) {
                g_dragging = 0;
                ReleaseCapture();
                g_done = 1;
                DestroyWindow(h);
            }
            return 0;
        case WM_RBUTTONUP:
        case WM_MBUTTONUP:
            g_cancelled = 1;
            DestroyWindow(h);
            return 0;
        case WM_KEYDOWN:
            if (wp == VK_ESCAPE) { g_cancelled = 1; DestroyWindow(h); }
            return 0;
        case WM_PAINT:
            paint(h);
            return 0;
        case WM_ERASEBKGND:
            return 1;
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
    }
    return DefWindowProcW(h, m, wp, lp);
}


static int grab_and_save(RECT r, const wchar_t *out_path) {
    int w = r.right - r.left;
    int hh = r.bottom - r.top;
    if (w < 12 || hh < 12) return 0;
    if (w > 2600) w = 2600;
    if (hh > 1600) hh = 1600;

    HDC screen = GetDC(NULL);
    HDC mem = CreateCompatibleDC(screen);
    HBITMAP bmp = CreateCompatibleBitmap(screen, w, hh);
    HGDIOBJ old = SelectObject(mem, bmp);
    BitBlt(mem, 0, 0, w, hh, screen, r.left, r.top, SRCCOPY);

    BITMAPINFO bi;
    ZeroMemory(&bi, sizeof(bi));
    bi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -hh;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 24;
    bi.bmiHeader.biCompression = BI_RGB;

    size_t stride = ((w * 3 + 3) & ~3);
    unsigned char *buf = (unsigned char *)malloc(stride * hh);
    int ok = 0;
    if (buf && GetDIBits(mem, bmp, 0, hh, buf, &bi, DIB_RGB_COLORS)) {
        unsigned char *gray = (unsigned char *)malloc((size_t)w * hh);
        if (gray) {
            for (int yy = 0; yy < hh; yy++) {
                unsigned char *src = buf + yy * stride;
                unsigned char *dst = gray + (size_t)yy * w;
                for (int xx = 0; xx < w; xx++) {
                    unsigned int b = src[xx * 3 + 0];
                    unsigned int g = src[xx * 3 + 1];
                    unsigned int r = src[xx * 3 + 2];
                    dst[xx] = (unsigned char)((r * 299 + g * 587 + b * 114) / 1000);
                }
            }
            ok = save_png(out_path, gray, w, hh);
            free(gray);
        }
    }
    free(buf);
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
    ReleaseDC(NULL, screen);
    return ok;
}

int capture_region_png(const wchar_t *out_path) {
    WNDCLASSEXW wc;
    ZeroMemory(&wc, sizeof(wc));
    wc.cbSize = sizeof(wc);
    wc.lpfnWndProc = sel_proc;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.hCursor = LoadCursorW(NULL, IDC_CROSS);
    wc.lpszClassName = L"SysShadowCap";
    RegisterClassExW(&wc);

    int vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    int vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    int vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
    int vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
    if (vw <= 0 || vh <= 0) { vw = GetSystemMetrics(SM_CXSCREEN); vh = GetSystemMetrics(SM_CYSCREEN); }

    HWND h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                             L"SysShadowCap", L"", WS_POPUP,
                             vx, vy, vw, vh, NULL, NULL, wc.hInstance, NULL);
    if (!h) return 0;
    SetLayeredWindowAttributes(h, 0, 80, LWA_ALPHA);
    ShowWindow(h, SW_SHOW);
    SetForegroundWindow(h);
    SetFocus(h);

    g_dragging = 0; g_done = 0; g_cancelled = 0;

    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0)) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    if (g_cancelled || !g_done) return 0;
    Sleep(90);

    int w = g_sel.right - g_sel.left;
    int hh = g_sel.bottom - g_sel.top;
    RECT r = {g_sel.left, g_sel.top, g_sel.left + w, g_sel.top + hh};
    return grab_and_save(r, out_path);
}

int capture_rect_png(int x, int y, int w, int h, const wchar_t *out_path) {
    RECT r = {x, y, x + w, y + h};
    return grab_and_save(r, out_path);
}
