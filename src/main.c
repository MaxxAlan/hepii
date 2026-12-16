#define UNICODE
#define _UNICODE
#define _WIN32_WINNT 0x0A00
#include <windows.h>
#include <shellapi.h>
#include <shlobj.h>
#include <tlhelp32.h>
#include "util.h"
#include "ai.h"
#include "capture.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* ------------------------------------------------------------------ */
#define WM_X_REFRESH (WM_APP + 1)
#define WM_X_QUIT   (WM_APP + 2)

#define HK_SOLVE   1
#define HK_TOGGLE  2
#define HK_THROUGH 3
#define HK_SIZE    4
#define HK_CAP     5
#define HK_CLEAR   6
#define HK_PANIC   7
#define HK_EXIT    9

#define WDA_EXCLUDEFROMCAPTURE 0x00000011

#define CLS_OVERLAY L"SysShadow"
#define CLS_TRAY    L"SysShadowTray"

static HINSTANCE g_inst = NULL;
static HWND g_tray_wnd = NULL;
static CRITICAL_SECTION g_lock;

static WCHAR g_answer[24000];
static WCHAR g_status[512] = L"sẵn sàng";

static HWND g_ov_default = NULL;   /* overlay on Default desktop            */
static HWND g_ov_kiosk   = NULL;   /* overlay on SVA kiosk desktop (worker) */

static int g_visible   = 1;
static int g_through   = 0;
static int g_sizeidx   = 0;
static int g_alpha     = 232;
static int g_w         = 620;
static int g_h         = 300;
static volatile LONG g_busy = 0;

static WCHAR g_dir[MAX_PATH];
static WCHAR g_ini[MAX_PATH];

/* worker ------------------------------------------------------------- */
typedef struct {
    HDESK  desk;
    WCHAR  name[128];
    DWORD  tid;
    volatile LONG running;
} Worker;

static Worker g_worker;
static BOOL   g_worker_on = FALSE;

typedef struct { HWND h; WCHAR path[MAX_PATH]; } ImgJob;
static DWORD WINAPI img_thread(LPVOID p);

/* ------------------------------------------------------------------ */
static void status_set(const wchar_t *s) {
    EnterCriticalSection(&g_lock);
    lstrcpynW(g_status, s, 500);
    LeaveCriticalSection(&g_lock);
    if (g_ov_default) PostMessageW(g_ov_default, WM_X_REFRESH, 0, 0);
    if (g_ov_kiosk)   PostMessageW(g_ov_kiosk,   WM_X_REFRESH, 0, 0);
}

static void answer_set(const char *utf8) {
    wchar_t *w = w_from_u8(utf8 ? utf8 : "");
    EnterCriticalSection(&g_lock);
    if (w) { lstrcpynW(g_answer, w, 23000); free(w); }
    LeaveCriticalSection(&g_lock);
    if (g_ov_default) PostMessageW(g_ov_default, WM_X_REFRESH, 0, 0);
    if (g_ov_kiosk)   PostMessageW(g_ov_kiosk,   WM_X_REFRESH, 0, 0);
}

static void show_all(int show) {
    g_visible = show;
    HWND hs[2] = {g_ov_default, g_ov_kiosk};
    for (int i = 0; i < 2; i++) {
        if (!hs[i]) continue;
        ShowWindow(hs[i], show ? SW_SHOWNOACTIVATE : SW_HIDE);
        if (show) SetWindowPos(hs[i], HWND_TOPMOST, 0, 0, 0, 0,
                               SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

static void apply_look(HWND h) {
    LONG ex = GetWindowLongW(h, GWL_EXSTYLE);
    ex |= WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
    if (g_through) ex |= WS_EX_TRANSPARENT;
    else           ex &= ~WS_EX_TRANSPARENT;
    SetWindowLongW(h, GWL_EXSTYLE, ex);
    SetLayeredWindowAttributes(h, 0, (BYTE)g_alpha, LWA_ALPHA);
    /* keep our own window out of screen captures (Win10 2004+) */
    SetWindowDisplayAffinity(h, (DWORD)WDA_EXCLUDEFROMCAPTURE);
}

/* ------------------------------------------------------------------ */
static void render(HWND h) {
    PAINTSTRUCT ps;
    HDC dc = BeginPaint(h, &ps);
    RECT rc;
    GetClientRect(h, &rc);

    HBRUSH bg = CreateSolidBrush(RGB(13, 15, 19));
    HRGN rgn = CreateRoundRectRgn(0, 0, rc.right + 1, rc.bottom + 1, 16, 16);
    int saved = SaveDC(dc);
    SelectClipRgn(dc, rgn);
    FillRect(dc, &rc, bg);
    DeleteObject(bg);

    RECT accent = {0, 0, rc.right, 3};
    HBRUSH ab = CreateSolidBrush(RGB(0, 200, 255));
    FillRect(dc, &accent, ab);
    DeleteObject(ab);

    SetBkMode(dc, TRANSPARENT);

    /* header */
    HFONT fh = CreateFontW(-14, 0, 0, 0, FW_SEMIBOLD, 0, 0, 0, DEFAULT_CHARSET,
                           0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
    HGDIOBJ of = SelectObject(dc, fh);
    SetTextColor(dc, RGB(0, 200, 255));
    RECT hr = {14, 9, rc.right - 14, 30};
    DrawTextW(dc, L"◈", -1, &hr, DT_LEFT | DT_SINGLELINE);

    EnterCriticalSection(&g_lock);
    WCHAR st[512];
    lstrcpynW(st, g_status, 500);
    LeaveCriticalSection(&g_lock);

    SetTextColor(dc, RGB(140, 152, 170));
    hr.left = 34;
    DrawTextW(dc, st, -1, &hr, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);

    /* body */
    HFONT fb = CreateFontW(-16, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
                           0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
    SelectObject(dc, fb);
    SetTextColor(dc, RGB(236, 241, 248));
    RECT br = {16, 36, rc.right - 16, rc.bottom - 26};

    EnterCriticalSection(&g_lock);
    WCHAR body[23000];
    lstrcpynW(body, g_answer, 22800);
    LeaveCriticalSection(&g_lock);

    if (body[0]) {
        DrawTextW(dc, body, -1, &br, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
    } else {
        SetTextColor(dc, RGB(110, 120, 136));
        DrawTextW(dc, L"Ctrl+Shift+1  ·  giải đề đang copy\n"
                      L"Ctrl+Shift+5  ·  chụp vùng đề\n"
                      L"Ctrl+Shift+2  ·  ẩn/hiện   ·   Ctrl+Shift+3  ·  xuyên click\n"
                      L"Ctrl+Shift+0  ·  ẩn hết (panic)   ·   Ctrl+Shift+9  ·  thoát",
                  -1, &br, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
    }

    /* footer */
    HFONT ff = CreateFontW(-11, 0, 0, 0, FW_NORMAL, 0, 0, 0, DEFAULT_CHARSET,
                           0, 0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
    SelectObject(dc, ff);
    SetTextColor(dc, RGB(90, 100, 116));
    RECT fr = {16, rc.bottom - 22, rc.right - 16, rc.bottom - 4};
    DrawTextW(dc, L"^⇧1 Giải   ^⇧2 Ẩn   ^⇧3 Xuyên   ^⇧4 Cỡ   ^⇧5 Chụp   ^⇧0 Panic",
              -1, &fr, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);

    SelectObject(dc, of);
    DeleteObject(fh);
    DeleteObject(fb);
    DeleteObject(ff);
    RestoreDC(dc, saved);
    DeleteObject(rgn);
    EndPaint(h, &ps);
}

/* ------------------------------------------------------------------ */
static void do_capture_solve(HWND h) {
    WCHAR tmp[MAX_PATH];
    GetTempPathW(MAX_PATH, tmp);
    WCHAR path[MAX_PATH];
    _snwprintf(path, MAX_PATH - 1, L"%s~ss%lu.png", tmp, (unsigned long)GetTickCount());
    path[MAX_PATH - 1] = 0;

    status_set(L"chọn vùng đề…");
    if (InterlockedExchange(&g_busy, 1)) return;

    if (!capture_region_png(path)) {
        InterlockedExchange(&g_busy, 0);
        status_set(L"đã huỷ chụp");
        return;
    }
    if (!ai_has_vision()) {
        InterlockedExchange(&g_busy, 0);
        status_set(L"ảnh đã lưu — chưa có vision key");
        MessageBoxW(h, L"Đã lưu ảnh vùng đề.\n\nMuốn tự giải bằng ảnh, thêm gemini_key vào app.ini.",
                    L"IME", MB_OK | MB_ICONINFORMATION);
        return;
    }
    status_set(L"đang giải từ ảnh…");

    ImgJob *j = (ImgJob *)malloc(sizeof(ImgJob));
    j->h = h;
    lstrcpynW(j->path, path, MAX_PATH);
    CreateThread(NULL, 0, img_thread, j, 0, NULL);
}

static DWORD WINAPI img_thread(LPVOID p) {
    ImgJob *j = (ImgJob *)p;
    char *err = NULL;
    char *ans = ai_image(j->path, &err);
    if (ans) {
        answer_set(ans);
        status_set(L"xong");
        free(ans);
    } else {
        wchar_t *we = w_from_u8(err ? err : "lỗi");
        WCHAR msg[256];
        _snwprintf(msg, 255, L"lỗi: %s", we ? we : L"?");
        status_set(msg);
        free(we);
    }
    if (err) free(err);
    DeleteFileW(j->path);
    free(j);
    InterlockedExchange(&g_busy, 0);
    return 0;
}

static DWORD WINAPI txt_thread(LPVOID p) {
    char *q = (char *)p;
    status_set(L"đang hỏi AI…");
    char *err = NULL;
    char *ans = ai_text(q, &err);
    if (ans) {
        answer_set(ans);
        status_set(L"xong");
        free(ans);
    } else {
        wchar_t *we = w_from_u8(err ? err : "lỗi");
        WCHAR msg[256];
        _snwprintf(msg, 255, L"lỗi: %s", we ? we : L"?");
        status_set(msg);
        free(we);
    }
    if (err) free(err);
    free(q);
    InterlockedExchange(&g_busy, 0);
    return 0;
}

static void do_clipboard_solve(void) {
    if (InterlockedExchange(&g_busy, 1)) return;
    char *txt = clipboard_text();
    if (!txt || !*txt) {
        if (txt) free(txt);
        InterlockedExchange(&g_busy, 0);
        status_set(L"clipboard trống");
        return;
    }
    CreateThread(NULL, 0, txt_thread, txt, 0, NULL);
    status_set(L"đang gửi đề…");
}

/* ------------------------------------------------------------------ */
static int cmp_base(const wchar_t *path, const wchar_t *name) {
    const wchar_t *b = wcsrchr(path, L'\\');
    b = b ? b + 1 : path;
    return _wcsicmp(b, name) == 0;
}

static BOOL pid_is_sva(DWORD pid) {
    static const wchar_t *names[] = {
        L"sva-runtime.exe", L"sva-agent.exe", L"sva_browser_host.exe",
        L"sva-launcher.exe", NULL
    };
    HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!h) return FALSE;
    WCHAR path[MAX_PATH];
    DWORD n = MAX_PATH;
    BOOL hit = FALSE;
    if (QueryFullProcessImageNameW(h, 0, path, &n)) {
        for (int i = 0; names[i]; i++) if (cmp_base(path, names[i])) { hit = TRUE; break; }
    }
    CloseHandle(h);
    return hit;
}

typedef struct { BOOL found; WCHAR name[128]; } DeskSearch;

static BOOL CALLBACK enum_win_cb(HWND h, LPARAM lp) {
    DWORD pid = 0;
    GetWindowThreadProcessId(h, &pid);
    if (pid && pid_is_sva(pid)) { *(BOOL *)lp = TRUE; return FALSE; }
    return TRUE;
}

static BOOL CALLBACK enum_desk_cb(LPWSTR name, LPARAM lp) {
    DeskSearch *ds = (DeskSearch *)lp;
    if (!_wcsicmp(name, L"Default") || !_wcsicmp(name, L"Winlogon") ||
        !_wcsicmp(name, L"Disconnect")) return TRUE;

    HDESK d = OpenDesktopW(name, 0, FALSE, DESKTOP_ENUMERATE | DESKTOP_READOBJECTS);
    if (!d) return TRUE;
    BOOL found = FALSE;
    EnumDesktopWindows(d, enum_win_cb, (LPARAM)&found);
    CloseDesktop(d);
    if (found) {
        ds->found = TRUE;
        lstrcpynW(ds->name, name, 120);
        return FALSE;
    }
    return TRUE;
}

static BOOL find_kiosk(WCHAR *out, int cch) {
    DeskSearch ds;
    ZeroMemory(&ds, sizeof(ds));
    EnumDesktopsW(GetProcessWindowStation(), enum_desk_cb, (LPARAM)&ds);
    if (ds.found) { lstrcpynW(out, ds.name, cch); return TRUE; }
    return FALSE;
}

static BOOL sva_alive(void) {
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return FALSE;
    PROCESSENTRY32W pe;
    ZeroMemory(&pe, sizeof(pe));
    pe.dwSize = sizeof(pe);
    BOOL any = FALSE;
    if (Process32FirstW(snap, &pe)) {
        do {
            if (pid_is_sva(pe.th32ProcessID)) { any = TRUE; break; }
        } while (Process32NextW(snap, &pe));
    }
    CloseHandle(snap);
    return any;
}

/* ------------------------------------------------------------------ */
static void place(HWND h) {
    RECT wa;
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &wa, 0);
    int x = wa.right - g_w - 28;
    int y = wa.bottom - g_h - 28;
    if (x < 0) x = 0;
    if (y < 0) y = 0;
    SetWindowPos(h, HWND_TOPMOST, x, y, g_w, g_h, SWP_NOACTIVATE);
}

static LRESULT CALLBACK ov_proc(HWND h, UINT m, WPARAM wp, LPARAM lp) {
    switch (m) {
        case WM_PAINT:
            render(h);
            return 0;
        case WM_ERASEBKGND:
            return 1;
        case WM_NCHITTEST:
            return g_through ? HTTRANSPARENT : HTCAPTION;
        case WM_X_REFRESH:
            InvalidateRect(h, NULL, FALSE);
            return 0;
        case WM_TIMER:
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            return 0;
        case WM_DISPLAYCHANGE:
            place(h);
            return 0;
        case WM_HOTKEY:
            switch (wp) {
                case HK_SOLVE:   do_clipboard_solve(); return 0;
                case HK_TOGGLE:  show_all(!g_visible); return 0;
                case HK_THROUGH:
                    g_through = !g_through;
                    if (g_ov_default) apply_look(g_ov_default);
                    if (g_ov_kiosk)   apply_look(g_ov_kiosk);
                    status_set(g_through ? L"xuyên click: bật" : L"xuyên click: tắt");
                    return 0;
                case HK_SIZE: {
                    static const int sz[3][2] = {{620, 300}, {860, 460}, {460, 230}};
                    g_sizeidx = (g_sizeidx + 1) % 3;
                    g_w = sz[g_sizeidx][0];
                    g_h = sz[g_sizeidx][1];
                    if (g_ov_default) place(g_ov_default);
                    if (g_ov_kiosk)   place(g_ov_kiosk);
                    return 0;
                }
                case HK_CAP:     do_capture_solve(h); return 0;
                case HK_CLEAR:   answer_set(""); status_set(L"đã xoá"); return 0;
                case HK_PANIC:   answer_set(""); show_all(0); status_set(L"ẩn"); return 0;
                case HK_EXIT:    PostQuitMessage(0); return 0;
            }
            return 0;
        case WM_DESTROY:
            return 0;
    }
    return DefWindowProcW(h, m, wp, lp);
}

static void ensure_class(const wchar_t *cls, WNDPROC proc) {
    WNDCLASSEXW wc;
    ZeroMemory(&wc, sizeof(wc));
    wc.cbSize = sizeof(wc);
    wc.lpfnWndProc = proc;
    wc.hInstance = g_inst;
    wc.hCursor = LoadCursorW(NULL, IDC_ARROW);
    wc.lpszClassName = cls;
    RegisterClassExW(&wc);
}

static HWND make_overlay(void) {
    ensure_class(CLS_OVERLAY, ov_proc);
    HWND h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
                             CLS_OVERLAY, L"",
                             WS_POPUP,
                             0, 0, g_w, g_h, NULL, NULL, g_inst, NULL);
    if (!h) return NULL;
    apply_look(h);
    place(h);
    SetTimer(h, 1, 900, NULL);
    ShowWindow(h, SW_SHOWNOACTIVATE);
    return h;
}

/* low-level keyboard hook: per input desktop, needs no focus, cannot be
   "taken" by another app the way RegisterHotKey can. */
static HHOOK g_hook = NULL;

static int combo_to_id(DWORD vk) {
    switch (vk) {
        case '1': return HK_SOLVE;
        case '2': return HK_TOGGLE;
        case '3': return HK_THROUGH;
        case '4': return HK_SIZE;
        case '5': return HK_CAP;
        case '6': return HK_CLEAR;
        case '0': return HK_PANIC;
        case '9': return HK_EXIT;
    }
    return 0;
}

static LRESULT CALLBACK kb_proc(int code, WPARAM wp, LPARAM lp) {
    if (code == HC_ACTION && (wp == WM_KEYDOWN || wp == WM_SYSKEYDOWN)) {
        KBDLLHOOKSTRUCT *k = (KBDLLHOOKSTRUCT *)lp;
        int ctrl  = (GetAsyncKeyState(VK_CONTROL) & 0x8000) != 0;
        int shift = (GetAsyncKeyState(VK_SHIFT) & 0x8000) != 0;
        int alt   = (GetAsyncKeyState(VK_MENU) & 0x8000) != 0;
        if (ctrl && shift && !alt) {
            int id = combo_to_id(k->vkCode);
            if (id) {
                HWND h = g_ov_kiosk ? g_ov_kiosk : (g_ov_default ? g_ov_default : g_tray_wnd);
                if (h) PostMessageW(h, WM_HOTKEY, (WPARAM)id, 0);
                return 1;
            }
        }
    }
    return CallNextHookEx(g_hook, code, wp, lp);
}

static void register_hotkeys(void) {
    if (!g_hook) g_hook = SetWindowsHookExW(WH_KEYBOARD_LL, kb_proc, g_inst, 0);
    if (g_hook) return;
    UINT mod = MOD_CONTROL | MOD_SHIFT;
    RegisterHotKey(NULL, HK_SOLVE,   mod, '1');
    RegisterHotKey(NULL, HK_TOGGLE,  mod, '2');
    RegisterHotKey(NULL, HK_THROUGH, mod, '3');
    RegisterHotKey(NULL, HK_SIZE,    mod, '4');
    RegisterHotKey(NULL, HK_CAP,     mod, '5');
    RegisterHotKey(NULL, HK_CLEAR,   mod, '6');
    RegisterHotKey(NULL, HK_PANIC,   mod, '0');
    RegisterHotKey(NULL, HK_EXIT,    mod, '9');
}

/* -------------------------- kiosk worker --------------------------- */
typedef struct { HDESK desk; WCHAR name[128]; } DeskArg;

static DWORD WINAPI desk_thread(LPVOID p) {
    DeskArg *a = (DeskArg *)p;
    if (!SetThreadDesktop(a->desk)) {
        CloseDesktop(a->desk);
        free(a);
        InterlockedExchange(&g_worker.running, 0);
        return 0;
    }
    g_worker.tid = GetCurrentThreadId();
    g_worker.desk = a->desk;
    lstrcpynW(g_worker.name, a->name, 120);

    HWND h = make_overlay();
    g_ov_kiosk = h;
    if (h) {
        register_hotkeys();
        status_set(L"sẵn sàng (kiosk)");
        if (!g_visible) ShowWindow(h, SW_HIDE);
    }
    InterlockedExchange(&g_worker.running, 1);

    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0)) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    g_ov_kiosk = NULL;
    if (g_hook) { UnhookWindowsHookEx(g_hook); g_hook = NULL; }
    UnregisterHotKey(NULL, HK_SOLVE);
    UnregisterHotKey(NULL, HK_TOGGLE);
    UnregisterHotKey(NULL, HK_THROUGH);
    UnregisterHotKey(NULL, HK_SIZE);
    UnregisterHotKey(NULL, HK_CAP);
    UnregisterHotKey(NULL, HK_CLEAR);
    UnregisterHotKey(NULL, HK_PANIC);
    UnregisterHotKey(NULL, HK_EXIT);
    CloseDesktop(a->desk);
    free(a);
    InterlockedExchange(&g_worker.running, 0);
    return 0;
}

static void start_worker(void) {
    WCHAR name[128];
    if (!find_kiosk(name, 128)) return;
    HDESK d = OpenDesktopW(name, 0, FALSE,
                           DESKTOP_ENUMERATE | DESKTOP_READOBJECTS | DESKTOP_CREATEWINDOW |
                           DESKTOP_WRITEOBJECTS | DESKTOP_SWITCHDESKTOP | GENERIC_ALL);
    if (!d) {
        status_set(L"kiosk thấy nhưng không mở được (chạy admin)");
        return;
    }
    DeskArg *a = (DeskArg *)malloc(sizeof(DeskArg));
    a->desk = d;
    lstrcpynW(a->name, name, 120);
    HANDLE t = CreateThread(NULL, 0, desk_thread, a, 0, NULL);
    if (t) CloseHandle(t);
    g_worker_on = TRUE;
    status_set(L"đã bám kiosk desktop");
}

static void stop_worker(void) {
    if (!g_worker_on) return;
    if (g_worker.tid) PostThreadMessageW(g_worker.tid, WM_QUIT, 0, 0);
    g_worker_on = FALSE;
}

/* ------------------------------ tray ------------------------------- */
static void tray_add(void) {
    NOTIFYICONDATAW nid;
    ZeroMemory(&nid, sizeof(nid));
    nid.cbSize = sizeof(nid);
    nid.hWnd = g_tray_wnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_APP + 10;
    nid.hIcon = LoadIconW(NULL, IDI_APPLICATION);
    lstrcpynW(nid.szTip, L"IME", 60);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

static void tray_menu(HWND h) {
    POINT pt;
    GetCursorPos(&pt);
    HMENU m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, 1, g_visible ? L"Ẩn overlay  (Ctrl+Shift+2)" : L"Hiện overlay  (Ctrl+Shift+2)");
    AppendMenuW(m, MF_STRING, 2, L"Giải từ clipboard  (Ctrl+Shift+1)");
    AppendMenuW(m, MF_STRING, 3, L"Chụp vùng đề  (Ctrl+Shift+5)");
    AppendMenuW(m, MF_STRING | (g_through ? MF_CHECKED : 0), 4, L"Xuyên click  (Ctrl+Shift+3)");
    AppendMenuW(m, MF_SEPARATOR, 0, NULL);
    AppendMenuW(m, MF_STRING, 9, L"Thoát");

    SetForegroundWindow(h);
    int cmd = (int)TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, h, NULL);
    DestroyMenu(m);

    switch (cmd) {
        case 1: show_all(!g_visible); break;
        case 2: do_clipboard_solve(); break;
        case 3: do_capture_solve(g_ov_default ? g_ov_default : h); break;
        case 4:
            g_through = !g_through;
            if (g_ov_default) apply_look(g_ov_default);
            if (g_ov_kiosk)   apply_look(g_ov_kiosk);
            break;
        case 9: PostQuitMessage(0); break;
    }
}

static LRESULT CALLBACK tray_proc(HWND h, UINT m, WPARAM wp, LPARAM lp) {
    if (m == WM_APP + 10) {
        if (LOWORD(lp) == WM_RBUTTONUP || LOWORD(lp) == WM_LBUTTONUP) tray_menu(h);
        return 0;
    }
    if (m == WM_TIMER && wp == 7) {
        BOOL alive = sva_alive();
        if (alive && !g_worker_on) start_worker();
        if (!alive && g_worker_on) stop_worker();
        return 0;
    }
    if (m == WM_DESTROY) { PostQuitMessage(0); return 0; }
    return DefWindowProcW(h, m, wp, lp);
}

/* ---------------------------- install ------------------------------ */
static void install_self(void) {
    WCHAR dst[MAX_PATH];
    WCHAR appdata[MAX_PATH];
    SHGetFolderPathW(NULL, CSIDL_LOCAL_APPDATA, NULL, 0, appdata);
    _snwprintf(dst, MAX_PATH - 1, L"%s\\Microsoft\\IME", appdata);
    CreateDirectoryW(dst, NULL);
    _snwprintf(dst, MAX_PATH - 1, L"%s\\Microsoft\\IME\\imehost.exe", appdata);
    dst[MAX_PATH - 1] = 0;

    WCHAR self[MAX_PATH];
    GetModuleFileNameW(NULL, self, MAX_PATH);
    if (_wcsicmp(self, dst) != 0) CopyFileW(self, dst, FALSE);

    HKEY k;
    if (RegCreateKeyExW(HKEY_CURRENT_USER,
                        L"Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                        0, NULL, 0, KEY_SET_VALUE, NULL, &k, NULL) == ERROR_SUCCESS) {
        RegSetValueExW(k, L"IMEFramework", 0, REG_SZ, (const BYTE *)dst,
                       (DWORD)((wcslen(dst) + 1) * sizeof(wchar_t)));
        RegCloseKey(k);
    }
    ShellExecuteW(NULL, L"open", dst, NULL, NULL, SW_SHOWNORMAL);
}

static void uninstall_self(void) {
    HKEY k;
    if (RegOpenKeyExW(HKEY_CURRENT_USER,
                      L"Software\\Microsoft\\Windows\\CurrentVersion\\Run",
                      0, KEY_SET_VALUE, &k) == ERROR_SUCCESS) {
        RegDeleteValueW(k, L"IMEFramework");
        RegCloseKey(k);
    }
    WCHAR appdata[MAX_PATH], dst[MAX_PATH];
    SHGetFolderPathW(NULL, CSIDL_LOCAL_APPDATA, NULL, 0, appdata);
    _snwprintf(dst, MAX_PATH - 1, L"%s\\Microsoft\\IME\\imehost.exe", appdata);
    dst[MAX_PATH - 1] = 0;
    if (DeleteFileW(dst)) {
        MessageBoxW(NULL, L"Đã gỡ.", L"IME", MB_OK);
    } else {
        MessageBoxW(NULL, L"Không xoá được (đang chạy). Tắt app rồi xoá tay.", L"IME", MB_OK);
    }
}

/* ------------------------------ main ------------------------------- */
int WINAPI wWinMain(HINSTANCE inst, HINSTANCE prev, LPWSTR cmd, int show) {
    (void)prev; (void)cmd; (void)show;
    g_inst = inst;
    InitializeCriticalSection(&g_lock);

    exe_dir(g_dir, MAX_PATH);
    ai_init(g_dir);

    _snwprintf(g_ini, MAX_PATH - 1, L"%s\\app.ini", g_dir);
    g_ini[MAX_PATH - 1] = 0;
    char v[64];
    ini_get(g_ini, "ui", "alpha", "232", v, sizeof(v));
    if (atoi(v) > 0) g_alpha = atoi(v);
    ini_get(g_ini, "ui", "width", "620", v, sizeof(v));
    if (atoi(v) > 200) g_w = atoi(v);
    ini_get(g_ini, "ui", "height", "300", v, sizeof(v));
    if (atoi(v) > 150) g_h = atoi(v);

    /* CLI */
    int argc = 0;
    LPWSTR *argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    for (int i = 1; i < argc; i++) {
        if (!_wcsicmp(argv[i], L"--install")) { install_self(); return 0; }
        if (!_wcsicmp(argv[i], L"--uninstall")) { uninstall_self(); return 0; }

        /* --- self test: clipboard -> AI -> file (no GUI, no hotkey) --- */
        if (!_wcsicmp(argv[i], L"--selftest-solve")) {
            char *q = clipboard_text();
            wchar_t out[MAX_PATH], msg[512];
            _snwprintf(out, MAX_PATH - 1, L"%s\\selftest.txt", g_dir);
            FILE *f = _wfopen(out, L"wb");
            if (q && *q) {
                char *err = NULL;
                char *a = ai_text(q, &err);
                if (f) {
                    fprintf(f, "Q=%s\n---\n%s\n", q, a ? a : (err ? err : "?"));
                    fclose(f);
                }
                return a ? 0 : 2;
            }
            if (f) { fprintf(f, "EMPTY_CLIPBOARD\n"); fclose(f); }
            (void)msg;
            return 3;
        }
        if (!_wcsicmp(argv[i], L"--selftest-cap")) {
            wchar_t out[MAX_PATH];
            _snwprintf(out, MAX_PATH - 1, L"%s\\cap.png", g_dir);
            return capture_rect_png(0, 0, 400, 200, out) ? 0 : 4;
        }
    }

    /* single instance */
    HANDLE mtx = CreateMutexW(NULL, TRUE, L"Global\\IMEFrameworkHost");
    if (GetLastError() == ERROR_ALREADY_EXISTS) return 0;

    ensure_class(CLS_TRAY, tray_proc);
    g_tray_wnd = CreateWindowExW(WS_EX_TOOLWINDOW, CLS_TRAY, L"", WS_POPUP,
                                 0, 0, 0, 0, NULL, NULL, inst, NULL);
    tray_add();
    SetTimer(g_tray_wnd, 7, 1500, NULL);

    g_ov_default = make_overlay();
    register_hotkeys();

    if (ai_has_vision()) status_set(L"sẵn sàng · vision");
    else                 status_set(L"sẵn sàng");

    /* if SVA already running, attach immediately */
    if (sva_alive()) start_worker();

    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0)) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    stop_worker();
    NOTIFYICONDATAW nid;
    ZeroMemory(&nid, sizeof(nid));
    nid.cbSize = sizeof(nid);
    nid.hWnd = g_tray_wnd;
    nid.uID = 1;
    Shell_NotifyIconW(NIM_DELETE, &nid);
    ReleaseMutex(mtx);
    return 0;
}
