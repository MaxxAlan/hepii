//! Giữ cửa sổ Hepi nhìn thấy được khi môi trường đích đang chạy.
//!
//! **Dùng chung cho cả SEB lẫn SVA (design §3 #8):** cơ chế hoàn toàn phía
//! app — chặn `WM_CLOSE` từ BẤT KỲ ai gửi và giữ topmost — không phụ thuộc
//! target, không patch tiến trình nào. SEB 3.x gửi WM_CLOSE qua
//! `ApplicationMonitor`; SVA đóng *tiến trình* thay vì cửa sổ [T1 §4] — nhưng
//! mọi sender WM_CLOSE đều bị chặn regardless.
//!
//! SEB 3.x có `ApplicationMonitor`: dò cửa sổ của tiến trình không nằm trong
//! whitelist rồi gọi `ShowWindow(SW_HIDE)` / gửi `WM_CLOSE`.
//! Log SEB thật: `Window '' (197992, Overlay) belongs to not whitelisted process
//! 'hepi.exe'!` → `Failed to hide window` → `Sent close message` → `Successfully
//! closed window`. Hậu quả: app còn sống nhưng mất cửa sổ ⇒ trông như
//! "đứng".
//!
//! Legacy v0.20.9 chống bằng 2 lớp:
//! - `ShowWindow` filter trong tiến trình SEB (chặn `SW_HIDE`).
//! - `topmost_keeper`: hằng kỳ đặt lại `HWND_TOPMOST`.
//!
//! Ở đây ta làm lớp tự vệ phía app (không cần patch code SEB):
//! - Chặn `WM_CLOSE` từ bên ngoài (SEB gửi qua `PostMessage`).
//! - Hằng kỳ nhấc lại `HWND_TOPMOST` + `ShowWindow(SW_SHOWNOACTIVATE)` nếu bị ẩn.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, Runtime, WindowEvent};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, IsWindowVisible, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

static KEEP_TOPMOST: AtomicBool = AtomicBool::new(true);

/// T19 (#48) — topmost keeper tách riêng khỏi lớp chặn `WM_CLOSE`: legacy có
/// `set_topmost_keeper_enabled` độc lập; mặc định bật (zero regression — vòng
/// cửa sổ giữ nguyên hành vi cũ khi không ai gọi lệnh).
static TOPMOST_KEEPER: AtomicBool = AtomicBool::new(true);

/// #50 — cửa sổ ẩn theo yêu cầu (virtual hide): `ensure_visible` của guard KHÔNG
/// được bật lại cửa sổ trong trạng thái này.
static VIRTUALLY_HIDDEN: AtomicBool = AtomicBool::new(false);

/// #49/#15 — trạng thái click-through đã yêu cầu (cửa sổ thật có thể khác nếu
/// chưa áp được — snapshot đọc cửa sổ khi có HWND).
static CLICK_THROUGH: AtomicBool = AtomicBool::new(false);

/// Bật/tắt lớp tự vệ cửa sổ.
pub fn set_enabled(on: bool) {
    KEEP_TOPMOST.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    KEEP_TOPMOST.load(Ordering::Relaxed)
}

/// #48 — bật/tắt riêng topmost keeper (không đụng cờ chặn `WM_CLOSE`).
pub fn set_topmost_keeper(on: bool) {
    TOPMOST_KEEPER.store(on, Ordering::Relaxed);
}

pub fn topmost_keeper_enabled() -> bool {
    TOPMOST_KEEPER.load(Ordering::Relaxed)
}

/// Trạng thái virtual-hide đã yêu cầu (#50).
pub fn virtually_hidden() -> bool {
    VIRTUALLY_HIDDEN.load(Ordering::Relaxed)
}

/// Trạng thái click-through đã yêu cầu (#49).
pub fn click_through_enabled() -> bool {
    CLICK_THROUGH.load(Ordering::Relaxed)
}

pub fn set_click_through_state(on: bool) {
    CLICK_THROUGH.store(on, Ordering::Relaxed);
}

/// Đặt `WS_EX_TOPMOST` cho một cửa sổ.
fn make_topmost(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_TOPMOST.0 as isize));
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Nếu cửa sổ bị ẩn → hiện lại (không chiếm focus).
/// #50: ẩn theo yêu cầu người dùng ⇒ guard KHÔNG được bật lại.
fn ensure_visible(hwnd: HWND) {
    if virtually_hidden() {
        return;
    }
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
}

/// HWND thô của cửa sổ "main" (tauri dùng `windows` 0.62, ta dùng 0.58 ⇒ lấy con trỏ).
fn main_hwnd<R: Runtime>(app: &AppHandle<R>) -> Option<HWND> {
    let win = app.get_webview_window("main")?;
    let h = win.hwnd().ok()?;
    Some(HWND(h.0))
}

/// Đăng ký chặn `WM_CLOSE` từ bên ngoài và khởi động thread giữ topmost.
///
/// `WM_CLOSE` do SEB gửi tới cửa sổ của ta sẽ bị chặn ở đây: app vẫn sống,
/// cửa sổ vẫn còn.
pub fn install<R: Runtime>(app: &AppHandle<R>) {
    let handle = app.clone();

    // Chặn WM_CLOSE từ bên ngoài (SEB gửi qua PostMessage).
    if let Some(win) = app.get_webview_window("main") {
        win.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if enabled() {
                    api.prevent_close();
                }
            }
        });
    }

    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(1000));
            if !enabled() {
                continue;
            }
            let Some(hwnd) = main_hwnd(&handle) else {
                continue;
            };
            ensure_visible(hwnd);
            // #48 — topmost keeper có cờ riêng; tắt ⇒ cửa sổ không bị nhấc lại
            // mỗi giây, lớp chặn WM_CLOSE vẫn chạy theo `enabled()`.
            if topmost_keeper_enabled() {
                make_topmost(hwnd);
            }
        }
    });
}

/// Đặt topmost cho cửa sổ chính (dùng khi app vừa bật).
#[allow(dead_code)]
pub fn assert_topmost<R: Runtime>(app: &AppHandle<R>) {
    if let Some(hwnd) = main_hwnd(app) {
        ensure_visible(hwnd);
        make_topmost(hwnd);
    }
}

// ---- T9 — cửa sổ theo IPC (#32/#43/#49/#50) ----------------------------------
// Mọi hàm dưới đây: predicate đọc lại từ cửa sổ (R10) — không "cảm nhận",
// không báo thành công khi style/affinity không thật sự đổi.

/// #49 — click-through: `WS_EX_TRANSPARENT|WS_EX_LAYERED` cho cửa sổ chính.
/// Trả về predicate sau khi ghi: style đã đúng như yêu cầu chưa.
pub fn apply_click_through<R: Runtime>(app: &AppHandle<R>, on: bool) -> bool {
    let Some(hwnd) = main_hwnd(app) else {
        return false;
    };
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = if on {
            ex | (WS_EX_TRANSPARENT.0 as isize) | (WS_EX_LAYERED.0 as isize)
        } else {
            ex & !(WS_EX_TRANSPARENT.0 as isize) & !(WS_EX_LAYERED.0 as isize)
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        let now = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        (now & (WS_EX_TRANSPARENT.0 as isize) != 0) == on
    }
}

/// Trạng thái click-through THẬT của cửa sổ (`None` = không có cửa sổ).
pub fn click_through_actual<R: Runtime>(app: &AppHandle<R>) -> Option<bool> {
    let hwnd = main_hwnd(app)?;
    let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    Some(ex & (WS_EX_TRANSPARENT.0 as isize) != 0)
}

/// #50 — ẩn/hiện cửa sổ bằng `ShowWindow` (virtual hide). Predicate:
/// `IsWindowVisible == !hidden` sau khi gọi.
pub fn apply_virtual_hidden<R: Runtime>(app: &AppHandle<R>, hidden: bool) -> bool {
    // Đặt cờ TRƯỚC khi gọi ShowWindow — thread guard (1 s) không bật lại.
    VIRTUALLY_HIDDEN.store(hidden, Ordering::Relaxed);
    let Some(hwnd) = main_hwnd(app) else {
        return false;
    };
    unsafe {
        let _ = ShowWindow(hwnd, if hidden { SW_HIDE } else { SW_SHOWNOACTIVATE });
        IsWindowVisible(hwnd).as_bool() != hidden
    }
}

/// #32 — `WS_EX_TOOLWINDOW`: ẩn khỏi Alt-Tab/task switcher. Predicate đọc lại
/// style (cùng mẫu assert_ui_2 trong hepi-core assertions).
pub fn apply_task_switcher_hidden<R: Runtime>(app: &AppHandle<R>, hide: bool) -> bool {
    let Some(hwnd) = main_hwnd(app) else {
        return false;
    };
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next = if hide {
            ex | (WS_EX_TOOLWINDOW.0 as isize)
        } else {
            ex & !(WS_EX_TOOLWINDOW.0 as isize)
        };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        let now = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        (now & (WS_EX_TOOLWINDOW.0 as isize) != 0) == hide
    }
}

/// #43 — `WDA_EXCLUDEFROMCAPTURE` cho cửa sổ chính (mẫu assert:
/// `hepi_core::assertions::wda_excluded`). Predicate đọc affinity thật.
pub fn apply_content_protection<R: Runtime>(app: &AppHandle<R>, on: bool) -> bool {
    let Some(hwnd) = main_hwnd(app) else {
        return false;
    };
    let want = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    let Ok(_) = (unsafe { SetWindowDisplayAffinity(hwnd, want) }) else {
        return false;
    };
    if on {
        hepi_core::assertions::wda_excluded(hwnd)
    } else {
        hepi_core::assertions::wda_clear(hwnd)
    }
}
