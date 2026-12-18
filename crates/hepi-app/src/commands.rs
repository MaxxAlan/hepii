//! Toàn bộ IPC. Mỗi lệnh là một bước mỏng gọi engine, không phán đoán.
//!
//! T5 (design §4): thêm tên trung tính `env_*`; tên `seb_*` cũ giữ nguyên là
//! alias mỏng — cùng body, cùng shape, phản hồi thêm khoá `target` (additive).

use hepi_core::settings::Settings;
use hepi_core::env::EnvTarget;
use hepi_core::{
    app_identity, audio, capture, clipboard_image, desktop, entitlement, launcher, log, log_cleaner,
    network_guard, process_monitor, profiles, settings, util, wda_bypass, E,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tauri::{Emitter, Manager, State};
use windows::Win32::Foundation::HWND;

use crate::gpt_web;
use crate::AppState;

fn ok<T: serde::Serialize>(v: T) -> Result<T, String> {
    Ok(v)
}

fn map(e: E) -> String {
    e.code().to_string()
}

#[tauri::command]
pub fn check_admin_status() -> bool {
    util::is_admin()
}

#[tauri::command]
pub fn restart_as_admin() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| "E_NO_TARGET")?;
    let w = hepi_core::util::to_wide(&exe.to_string_lossy());
    let verb = hepi_core::util::to_wide("runas");
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::PCWSTR(verb.as_ptr()),
            windows::core::PCWSTR(w.as_ptr()),
            None,
            None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
    Ok(())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Settings {
    match state.settings.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

/// Ghi settings vào state (nguồn sự thật của các vòng lặp monitor) + xuống
/// đĩa (nguồn sự thật của IPC — cùng [`ipc_target`]). Dùng chung cho
/// `apply_settings` và các setter T9 (#2/#43/#45).
fn store_settings(state: &State<'_, AppState>, patch: Settings) -> Result<(), String> {
    match state.settings.lock() {
        Ok(mut guard) => *guard = patch.clone(),
        Err(poisoned) => *poisoned.into_inner() = patch.clone(),
    }
    let path = crate::runtime::settings_path();
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    std::fs::write(path, serde_json::to_vec_pretty(&patch).unwrap_or_default())
        .map_err(|_| "E_ACCESS".to_string())
}

#[tauri::command]
pub fn apply_settings(state: State<'_, AppState>, patch: Settings) -> Result<(), String> {
    store_settings(&state, patch)
}

// ---- T9: lifecycle + settings-backed setters (#2/#43/#45/#48) -----------------

/// Tham số legacy #2: `{settings:{launchAtStartup,keepRunningInTray}}`
/// (ipc-calls.tsv:2) — object lifecycle; khoá top-level `keepRunningInTray`
/// (IPC.md:13) cũng được nhận.
#[derive(Debug, Default, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LifecyclePatch {
    pub launch_at_startup: Option<bool>,
    pub keep_running_in_tray: Option<bool>,
}

/// Merge lifecycle vào settings hiện có — chỉ hai khoá observed được đụng tới.
fn lifecycle_merge(
    mut current: Settings,
    patch: LifecyclePatch,
    top_level_tray: Option<bool>,
) -> Settings {
    if let Some(v) = patch.launch_at_startup {
        current.launch_at_startup = v;
    }
    // Top-level (nếu có) thắng khoá trong `settings` — cả hai là cùng một
    // giá trị quan sát được, xung đột là bất khả thi từ UI thật.
    if let Some(v) = top_level_tray.or(patch.keep_running_in_tray) {
        current.keep_running_in_tray = v;
    }
    current
}

/// #2 — áp lifecycle: merge vào state + ghi đĩa + bật/tắt autostart NGAY
/// (§5.1 #3). `keepRunningInTray` chỉ được lưu — rebuild chưa có tray, không
/// fake "đã chạy tray" (R5). Autostart fail ⇒ `E_ACCESS` (settings đã lưu,
/// trạng thái áp thật sự nói thật).
#[tauri::command]
pub fn apply_lifecycle_settings(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    settings: Option<LifecyclePatch>,
    keep_running_in_tray: Option<bool>,
) -> Result<(), String> {
    let current = match state.settings.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    let merged = lifecycle_merge(current, settings.unwrap_or_default(), keep_running_in_tray);
    let want_autostart = merged.launch_at_startup;
    store_settings(&state, merged)?;
    use tauri_plugin_autostart::ManagerExt;
    let applied = if want_autostart {
        app.autolaunch().enable()
    } else {
        app.autolaunch().disable()
    };
    applied.map_err(|_| "E_ACCESS".to_string())
}

/// Merge nhỏ cho #45 — chỉ `seb_desktop_switch` đổi.
fn kiosk_allow_merge(mut current: Settings, enabled: bool) -> Settings {
    current.seb_desktop_switch = enabled;
    current
}

/// #45 — cho phép tự chuyển desktop khi phiên chạy: ghi
/// `settings.seb_desktop_switch` — vòng `monitor_loop` trong runtime.rs đã
/// đọc cờ này mỗi chu kỳ, chỉ thiếu IPC setter (PARITY #45). Trả trạng thái
/// đã lưu.
#[tauri::command]
pub fn set_kiosk_allow_switch_desktop(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    let current = match state.settings.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    store_settings(&state, kiosk_allow_merge(current, enabled))?;
    Ok(enabled)
}

/// Merge nhỏ cho #43 — chỉ `content_protection` đổi.
fn content_protection_merge(mut current: Settings, enabled: bool) -> Settings {
    current.content_protection = enabled;
    current
}

/// #43 — content protection: lưu `settings.content_protection` + áp
/// `WDA_EXCLUDEFROMCAPTURE` lên cửa sổ chính. Trả `{enabled, applied}` —
/// `applied` là predicate đọc affinity thật từ cửa sổ (R5: không có cửa sổ
/// hoặc SetWindowDisplayAffinity fail ⇒ `false`, không làm bộ).
#[tauri::command]
pub fn set_content_protection(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<serde_json::Value, String> {
    let current = match state.settings.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    store_settings(&state, content_protection_merge(current, enabled))?;
    let applied = crate::window_guard::apply_content_protection(&app, enabled);
    Ok(serde_json::json!({ "enabled": enabled, "applied": applied }))
}

/// #48 — bật/tắt topmost keeper (window_guard nhấc lại `HWND_TOPMOST` mỗi
/// giây khi bật; lớp chặn `WM_CLOSE` vẫn theo `set_window_guard`). Trả trạng
/// thái sau khi set — legacy giữ cờ này ở frontend, không thêm khoá settings.
#[tauri::command]
pub fn set_topmost_keeper_enabled(enabled: bool) -> bool {
    crate::window_guard::set_topmost_keeper(enabled);
    crate::window_guard::topmost_keeper_enabled()
}

#[tauri::command]
pub fn get_engine_status(state: State<'_, AppState>) -> serde_json::Value {
    let cfg = match state.settings.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    serde_json::json!({
        "admin": util::is_admin(),
        "patchedPids": hepi_core::patch::patched_pids(),
        "openPatches": hepi_core::patch::open_count(),
        "livePids": process_monitor::live_pids(),
        "routes": network_guard::added_count(),
        "unsigned": true,
        "settings": cfg,
    })
}

#[tauri::command]
pub fn bypass_wda_now(state: State<'_, AppState>) -> Result<(), String> {
    let cfg = match state.settings.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    wda_bypass::bypass_now(&cfg.selected_programs).map_err(map)
}

// ---- T9 (#67/#75): WDA monitor — dừng được thật + nhận `processNames` -------

/// Cờ + thế hệ cho monitor (mẫu T14): vòng lặp đọc `alive(gen)` mỗi chu kỳ —
/// `stop` đổi trạng thái, start sau stop sinh thế hệ mới nên vòng cũ thoát ngay
/// khi thức dậy; không bao giờ có hai vòng cùng lúc (R4).
pub struct MonitorCell {
    running: AtomicBool,
    gen: AtomicU64,
}

impl MonitorCell {
    pub const fn new() -> Self {
        Self {
            running: AtomicBool::new(false),
            gen: AtomicU64::new(0),
        }
    }

    /// Chạy ngay từ boot — dùng cho monitor mà vòng lặp thật là `monitor_loop`
    /// always-on trong runtime.rs (kiosk #58, patch-enforcement #61): IPC chỉ
    /// bật/tắt cờ mà vòng lặp đọc, không sinh thread riêng.
    pub const fn started() -> Self {
        Self {
            running: AtomicBool::new(true),
            gen: AtomicU64::new(1),
        }
    }

    /// Idempotent R4: đang chạy ⇒ `None` (không sinh vòng lặp thứ hai);
    /// chưa chạy ⇒ bật cờ, tăng thế hệ, trả thế hệ cho vòng lặp mới.
    pub fn start(&self) -> Option<u64> {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            Some(self.gen.fetch_add(1, Ordering::SeqCst) + 1)
        } else {
            None
        }
    }

    /// Dừng — trả `true` nếu vừa chuyển chạy → dừng. Stop khi chưa start =
    /// no-op, không lỗi (R4).
    pub fn stop(&self) -> bool {
        self.running.swap(false, Ordering::SeqCst)
    }

    /// Vòng lặp thế hệ `gen` còn sống không (đọc cả cờ lẫn thế hệ).
    pub fn alive(&self, gen: u64) -> bool {
        self.running.load(Ordering::Relaxed) && self.gen.load(Ordering::Relaxed) == gen
    }

    pub fn running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    fn generation(&self) -> u64 {
        self.gen.load(Ordering::Relaxed)
    }
}

static WDA_MONITOR: MonitorCell = MonitorCell::new();

/// `processNames` truyền qua `start_wda_monitor` (#67) — `None` ⇒ dùng
/// `settings.selected_programs` như cũ (form cũ không tham số vẫn chạy).
static WDA_PROCESS_NAMES: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);

/// Vòng lặp WDA: sống theo thế hệ — stop làm `alive` false, vòng thoát trong
/// ≤200 ms (trước đây loop sinh ở start không đọc cờ nào — PARITY #75).
fn wda_monitor_loop(
    settings: std::sync::Arc<std::sync::Mutex<Settings>>,
    gen: u64,
) {
    let slices = (settings::TUNING.verify_cycle_ms / 200).max(1);
    while WDA_MONITOR.alive(gen) {
        // `processNames` của lệnh start ưu tiên; thiếu ⇒ settings mỗi chu kỳ
        // (live config như cũ — R8 đọc config, không phán đoán).
        let override_names = match WDA_PROCESS_NAMES.lock() {
            Ok(g) => g.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let cfg = match settings.lock() {
            Ok(g) => g.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        };
        let names = override_names.unwrap_or(cfg.selected_programs);
        let _ = wda_bypass::bypass_now(&names);
        for _ in 0..slices {
            if !WDA_MONITOR.alive(gen) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
}

fn wda_monitor_start(process_names: Option<Vec<String>>) -> Option<u64> {
    *WDA_PROCESS_NAMES
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = process_names;
    WDA_MONITOR.start()
}

fn wda_monitor_stop() {
    WDA_MONITOR.stop();
}

/// #67 — start WDA monitor; legacy truyền `{processNames:[...]}` — danh sách
/// này được dùng thay `settings.selected_programs` cho mọi chu kỳ. Form cũ
/// không tham số (invoke thiếu khoá ⇒ `None`) giữ nguyên hành vi.
#[tauri::command]
pub fn start_wda_monitor(
    state: State<'_, AppState>,
    process_names: Option<Vec<String>>,
) -> Result<(), String> {
    *state.monitor.lock().unwrap() = true;
    if let Some(gen) = wda_monitor_start(process_names) {
        // Clone Arc to share with monitor thread; monitor will re-read settings on each iteration
        let settings = std::sync::Arc::clone(&state.settings);
        std::thread::spawn(move || wda_monitor_loop(settings, gen));
    }
    Ok(())
}

/// #75 — stop WDA monitor: thật sự dừng vòng lặp (cờ + thế hệ). Legacy có thể
/// truyền `processName` — monitor là duy nhất, "dừng" luôn là dừng toàn bộ
/// (param được nhận để invoke không vỡ).
#[tauri::command]
pub fn stop_wda_monitor(state: State<'_, AppState>, process_name: Option<String>) {
    let _ = process_name;
    *state.monitor.lock().unwrap() = false;
    wda_monitor_stop();
}

#[tauri::command]
pub fn get_detected_programs() -> Vec<String> {
    let mut v: Vec<String> = process_monitor::snapshot()
        .unwrap_or_default()
        .into_iter()
        .map(|(_, e)| e)
        .collect();
    v.sort();
    v.dedup();
    v
}

#[tauri::command]
pub fn set_selected_programs(state: State<'_, AppState>, names: Vec<String>) {
    match state.settings.lock() {
        Ok(mut guard) => guard.selected_programs = names,
        Err(poisoned) => poisoned.into_inner().selected_programs = names,
    }
}

static KIOSK_MONITOR: MonitorCell = MonitorCell::started();

/// #58 — start kiosk monitor: cờ bật/tắt cho vòng lặp thật (`monitor_loop` trong
/// runtime.rs — chỉ chạy companion + tự chuyển desktop khi cờ bật). Trước đây
/// body chỉ log (PARITY #58). Idempotent R4.
#[tauri::command]
pub fn start_kiosk_monitor() -> Result<(), String> {
    if KIOSK_MONITOR.start().is_some() {
        log::line("Kiosk", "monitor start");
    }
    Ok(())
}

/// #69 — stop kiosk monitor: TẮT vòng lặp (runtime.rs ngưng phần kiosk ở chu kỳ
/// tiếp theo) và giữ nguyên rollback engine như trước — trước đây lệnh chỉ
/// rollback chứ không dừng monitor (PARITY #69).
#[tauri::command]
pub fn stop_kiosk_monitor() {
    if KIOSK_MONITOR.stop() {
        log::line("Kiosk", "monitor stop");
    }
    hepi_core::patch::rollback_all();
}

/// Body chung của `switch_to_env_desktop` / `switch_to_seb_desktop` (design §4):
/// discovery trên phiên hiện tại — `desktop_of_pid(primary_pid)` đã generic,
/// tên desktop không hardcode (§3 #1/#2).
fn switch_env_desktop_body() -> Result<String, String> {
    let s = process_monitor::current().ok_or("E_NO_TARGET")?;
    let d = desktop::desktop_of_pid(s.primary_pid).map_err(map)?;
    desktop::switch_to(&d).map_err(map)?;
    ok(d)
}

/// Chuyển sang desktop cách ly của phiên hiện tại (tên trung tính mới, §4).
#[tauri::command]
pub fn switch_to_env_desktop() -> Result<String, String> {
    switch_env_desktop_body()
}

/// Tên cũ — alias mỏng của [`switch_to_env_desktop`], cùng body, cùng shape.
#[tauri::command]
pub fn switch_to_seb_desktop() -> Result<String, String> {
    switch_env_desktop_body()
}

#[tauri::command]
pub fn switch_to_default_desktop() -> Result<(), String> {
    desktop::switch_to_default().map_err(map)
}

#[tauri::command]
pub fn desktop_switch_eligible() -> bool {
    !desktop::list_desktops().unwrap_or_default().is_empty()
}

/// Vòng lặp monitor engine dùng chung (macro dưới): chạy `reconcile` mỗi
/// `TUNING.verify_cycle_ms`, ngủ cắt 200 ms để `stop` có hiệu lực sớm; thoát
/// khi bị stop hoặc bị thay thế bằng thế hệ mới ([`MonitorCell::alive`]).
fn engine_monitor_loop(
    flag: &'static MonitorCell,
    gen: u64,
    reconcile: fn() -> hepi_core::Res<bool>,
) {
    let slices = (settings::TUNING.verify_cycle_ms / 200).max(1);
    while flag.alive(gen) {
        // Guard theo target mỗi chu kỳ: đổi target lúc đang chạy thì
        // engine tự tắt/mở lại (R8 — đọc config, không phán đoán).
        if ipc_target() != EnvTarget::Sva {
            let _ = reconcile();
        }
        for _ in 0..slices {
            if !flag.alive(gen) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
}

/// `start` sinh vòng lặp sống theo thế hệ; `stop` thật sự dừng (trước đây body
/// rỗng — vòng lặp start không bao giờ thoát, PARITY #68/#70/#71).
macro_rules! monitor_cmd {
    ($start:ident, $stop:ident, $reconcile:path, $flag:ident) => {
        #[tauri::command]
        pub fn $start() -> Result<(), String> {
            if ipc_target() == EnvTarget::Sva {
                // Engine IL không có trên SVA — một dòng log trung tính, vòng
                // lặp no-op (R4, design §3 #11; trả mã qua env_apply_now).
                log::line(
                    "Env",
                    concat!(
                        "monitor start=",
                        stringify!($start),
                        " target=sva result=E_UNSUPPORTED"
                    ),
                );
            }
            if let Some(gen) = $flag.start() {
                std::thread::spawn(move || engine_monitor_loop(&$flag, gen, $reconcile));
            }
            Ok(())
        }

        #[tauri::command]
        pub fn $stop() {
            $flag.stop();
        }
    };
}

static LOG_FILTER_MONITOR: MonitorCell = MonitorCell::new();
static CLIPBOARD_MONITOR: MonitorCell = MonitorCell::new();
static LOCKSCREEN_MONITOR: MonitorCell = MonitorCell::new();

monitor_cmd!(
    start_log_filter_monitor,
    stop_log_filter_monitor,
    hepi_core::log_filter::apply_now,
    LOG_FILTER_MONITOR
);
monitor_cmd!(
    start_clipboard_bypass_monitor,
    stop_clipboard_bypass_monitor,
    hepi_core::clipboard_bypass::apply_now,
    CLIPBOARD_MONITOR
);
monitor_cmd!(
    start_lockscreen_bypass_monitor,
    stop_lockscreen_bypass_monitor,
    hepi_core::lockscreen_bypass::apply_now,
    LOCKSCREEN_MONITOR
);

static PATCH_ENFORCEMENT_MONITOR: MonitorCell = MonitorCell::started();

/// #61 — wiring thật: vòng enforcement là `monitor_loop` trong runtime.rs —
/// đọc cờ này (cùng `settings.seb_patch_enforcement`) mỗi chu kỳ. Trước đây
/// body là no-op `Ok(())` (PARITY #61).
#[tauri::command]
pub fn start_patch_enforcement_monitor() -> Result<(), String> {
    if PATCH_ENFORCEMENT_MONITOR.start().is_some() {
        log::line("PatchEnforcement", "monitor start");
    }
    Ok(())
}

/// #72 — dừng vòng enforcement: runtime.rs ngưng áp patch ở chu kỳ kế tiếp
/// (trước đây body rỗng, không ảnh hưởng vòng lặp — PARITY #72).
#[tauri::command]
pub fn stop_patch_enforcement_monitor() {
    if PATCH_ENFORCEMENT_MONITOR.stop() {
        log::line("PatchEnforcement", "monitor stop");
    }
}

/// Cờ cho `runtime.rs::monitor_loop` đọc (kiosk #58/#69).
pub fn kiosk_monitor_running() -> bool {
    KIOSK_MONITOR.running()
}

/// Cờ cho `runtime.rs::monitor_loop` đọc (patch-enforcement #61/#72).
pub fn patch_enforcement_monitor_running() -> bool {
    PATCH_ENFORCEMENT_MONITOR.running()
}

// ---- T9: trạng thái monitor (IPC #16/#20/#21/#22/#23/#31) ---------------------
// Shape chung `{running, enabled, intervalMs}`: `running` = cờ thật của vòng
// lặp, `enabled` = cờ engine trong settings, `intervalMs` = chu kỳ thật của
// vòng đó — không giá trị nào làm bộ (R5). (Form legacy `enabled` đọc được ở
// ipc-calls.tsv:20/23; shape đầy đủ GAP-02.)

fn monitor_status(flag: &MonitorCell, enabled: bool, interval_ms: u64) -> serde_json::Value {
    serde_json::json!({
        "running": flag.running(),
        "enabled": enabled,
        "intervalMs": interval_ms,
    })
}

#[tauri::command]
pub fn get_log_filter_monitor_status() -> serde_json::Value {
    monitor_status(
        &LOG_FILTER_MONITOR,
        ipc_settings().seb_log_filter,
        settings::TUNING.verify_cycle_ms,
    )
}

#[tauri::command]
pub fn get_clipboard_bypass_monitor_status() -> serde_json::Value {
    monitor_status(
        &CLIPBOARD_MONITOR,
        ipc_settings().seb_clipboard_bypass,
        settings::TUNING.verify_cycle_ms,
    )
}

#[tauri::command]
pub fn get_lockscreen_bypass_monitor_status() -> serde_json::Value {
    monitor_status(
        &LOCKSCREEN_MONITOR,
        ipc_settings().seb_lockscreen_bypass,
        settings::TUNING.verify_cycle_ms,
    )
}

#[tauri::command]
pub fn get_wda_monitor_status() -> serde_json::Value {
    monitor_status(
        &WDA_MONITOR,
        ipc_settings().wda_bypass,
        settings::TUNING.verify_cycle_ms,
    )
}

#[tauri::command]
pub fn get_kiosk_monitor_status() -> serde_json::Value {
    monitor_status(
        &KIOSK_MONITOR,
        ipc_settings().seb_kiosk_bypass,
        settings::TUNING.process_monitor_cycle_ms as u64,
    )
}

#[tauri::command]
pub fn get_patch_enforcement_monitor_status() -> serde_json::Value {
    monitor_status(
        &PATCH_ENFORCEMENT_MONITOR,
        ipc_settings().seb_patch_enforcement,
        settings::TUNING.process_monitor_cycle_ms as u64,
    )
}

/// Body chung của `scan_and_clean_*` (#40): `destination` của legacy — truyền
/// thì dọn ĐÚNG thư mục đó (phạm vi vẫn theo target qua `clean_dir_for` —
/// R2 không đụng file ngoài scope); thiếu/rỗng ⇒ thư mục mặc định của target
/// (máy không có ⇒ `E_NO_TARGET`). Destination không tồn tại ⇒ `E_NO_TARGET`
/// — không bao giờ báo dọn thành công khi không dọn gì (R5).
fn scan_clean_body(destination: Option<String>) -> Result<usize, String> {
    let target = ipc_target();
    let dir = match destination
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => {
            let path = std::path::PathBuf::from(p);
            if !path.is_dir() {
                return Err("E_NO_TARGET".to_string());
            }
            path
        }
        None => log_cleaner::default_dir_for(target).ok_or("E_NO_TARGET")?,
    };
    log_cleaner::clean_dir_for(target, &dir).map_err(map)
}

/// Dọn log theo target (tên trung tính mới, design §4). SVA: thư mục
/// `%LOCALAPPDATA%\SVA` (INFERRED T12 §1 #4) — chỉ file `runtime.log*` được
/// dọn, data SVA (`Reports\`, `files-version`) nguyên vẹn (T13); không có
/// thư mục ⇒ `E_NO_TARGET`.
#[tauri::command]
pub fn scan_and_clean_env_logs() -> Result<usize, String> {
    scan_clean_body(None)
}

/// Tên cũ — alias mỏng của [`scan_and_clean_env_logs`], nhận thêm
/// `destination` của legacy (IPC #40): truyền đích thì dọn đúng đích đó.
#[tauri::command]
pub fn scan_and_clean_seb_logs(destination: Option<String>) -> Result<usize, String> {
    scan_clean_body(destination)
}

/// Thư mục log theo target — SVA: `%LOCALAPPDATA%\SVA` (INFERRED T12 §1 #4)
/// khi tồn tại, ngược lại `None` (additive, §4).
#[tauri::command]
pub fn get_env_log_directory() -> Option<String> {
    log_cleaner::default_dir_for(ipc_target()).map(|p| p.to_string_lossy().to_string())
}

/// Tên cũ — alias mỏng của [`get_env_log_directory`].
#[tauri::command]
pub fn get_seb_log_directory() -> Option<String> {
    get_env_log_directory()
}

// ---- T14: dọn log định kỳ (monitor IPC) --------------------------------------

/// Trạng thái monitor dọn log — một bit chung cho mọi lệnh start/stop/status.
/// `true` = đúng một vòng lặp đang chạy (R4: start×2 ≡ ×1; stop khi chưa
/// start là no-op, không lỗi).
static LOG_CLEANER_MONITOR: AtomicBool = AtomicBool::new(false);

/// Thế hệ của vòng lặp: start sau stop sinh thế hệ mới, thread thế hệ cũ
/// thoát ngay khi thức dậy — không bao giờ có hai thread cùng dọn một lúc
/// (start/stop/start thật sự idempotent về mặt hành vi).
static LOG_CLEANER_MONITOR_GEN: AtomicU64 = AtomicU64::new(0);

/// Đọc settings từ đĩa — đĩa là nguồn sự thật của IPC (cùng [`ipc_target`]).
fn ipc_settings() -> Settings {
    Settings::load_or_default(
        std::fs::read_to_string(crate::runtime::settings_path()).ok().as_deref(),
    )
}

/// Một chu kỳ của monitor: gated `cfg.seb_log_cleaner`, dọn theo target.
/// `default_dir_for` = `None` (máy không có thư mục log target) ⇒ bỏ qua với
/// **một** dòng log trung tính (`skip_logged`), không lặp log mỗi chu kỳ.
/// SVA: `%LOCALAPPDATA%\SVA` (INFERRED T12 §1 #4) nhưng `runtime.log` thường
/// đã bị xoá sau phiên ⇒ dọn remnant chủ yếu là no-op; phạm vi vẫn chặt
/// `runtime.log*` (T13 — data SVA không bị đụng).
fn log_cleaner_monitor_cycle(skip_logged: &mut bool) {
    let cfg = ipc_settings();
    if !cfg.seb_log_cleaner {
        return; // toggle tắt ⇒ không dọn, không báo "đã chạy" (R5)
    }
    let target = EnvTarget::resolve(cfg.env_target);
    match log_cleaner::default_dir_for(target) {
        Some(d) => {
            let _ = log_cleaner::clean_dir_for(target, &d);
            *skip_logged = false;
        }
        None => {
            if !*skip_logged {
                log::line(
                    "LogCleaner",
                    "periodic clean skipped: no log dir for target",
                );
                *skip_logged = true;
            }
        }
    }
}

/// Vòng lặp monitor. Ngủ `TUNING.log_cleaner_cycle_ms` **trước** chu kỳ đầu
/// (chu kỳ đều; start không đụng đĩa ngay lập tức), ngủ cắt từng 1 s để
/// `stop` có hiệu lực sớm. Thread thoát khi bị stop hoặc bị thay thế bằng
/// thế hệ mới ([`LOG_CLEANER_MONITOR_GEN`]).
fn log_cleaner_monitor_loop(gen: u64) {
    let slices = (settings::TUNING.log_cleaner_cycle_ms / 1000).max(1);
    let alive =
        |g: u64| LOG_CLEANER_MONITOR.load(Ordering::Relaxed) && LOG_CLEANER_MONITOR_GEN.load(Ordering::Relaxed) == g;
    let mut skip_logged = false;
    while alive(gen) {
        for _ in 0..slices {
            if !alive(gen) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        log_cleaner_monitor_cycle(&mut skip_logged);
    }
}

/// Bật monitor dọn log định kỳ (tên trung tính, design §4). Idempotent R4:
/// start×2 ≡ ×1 — chỉ một vòng lặp nào đó tồn tại.
#[tauri::command]
pub fn start_env_log_cleaner_monitor() -> Result<(), String> {
    if LOG_CLEANER_MONITOR
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let gen = LOG_CLEANER_MONITOR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || log_cleaner_monitor_loop(gen));
        log::line("LogCleaner", "monitor start");
    }
    Ok(())
}

/// Tắt monitor — chưa start ⇒ no-op, không lỗi (R4).
#[tauri::command]
pub fn stop_env_log_cleaner_monitor() {
    if LOG_CLEANER_MONITOR.swap(false, Ordering::SeqCst) {
        log::line("LogCleaner", "monitor stop");
    }
}

/// Body chung của trạng thái monitor dọn log (#28): `destination` của legacy —
/// truyền thì `logDir` trỏ đúng thư mục mà `scan_and_clean_seb_logs` sẽ dọn
/// khi truyền đích đó (cùng `destination` echo về, `null` khi không truyền).
fn log_cleaner_status_body(destination: Option<String>) -> serde_json::Value {
    let cfg = ipc_settings();
    let target = EnvTarget::resolve(cfg.env_target);
    let dest = destination
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let log_dir = match dest {
        Some(p) => Some(p.to_string()),
        None => log_cleaner::default_dir_for(target).map(|p| p.to_string_lossy().to_string()),
    };
    serde_json::json!({
        "running": LOG_CLEANER_MONITOR.load(Ordering::Relaxed),
        "intervalMs": settings::TUNING.log_cleaner_cycle_ms,
        "target": target.as_str(),
        "enabled": cfg.seb_log_cleaner,
        "logDir": log_dir,
        "destination": destination.filter(|s| !s.trim().is_empty()),
    })
}

/// Trạng thái monitor — trung thực: `running` là bit thật của vòng lặp,
/// `intervalMs`/`target`/`enabled`/`logDir` đọc từ cấu hình hiện tại; không
/// có giá trị nào làm bộ (R5).
#[tauri::command]
pub fn get_env_log_cleaner_status() -> serde_json::Value {
    log_cleaner_status_body(None)
}

/// Tên cũ — alias mỏng của [`start_env_log_cleaner_monitor`] (design §4).
#[tauri::command]
pub fn start_seb_log_cleaner_monitor() -> Result<(), String> {
    start_env_log_cleaner_monitor()
}

/// Tên cũ — alias mỏng của [`stop_env_log_cleaner_monitor`].
#[tauri::command]
pub fn stop_seb_log_cleaner_monitor() {
    stop_env_log_cleaner_monitor()
}

/// Tên cũ — alias mỏng của [`get_env_log_cleaner_status`]: cùng body, nhận
/// thêm `destination` của legacy (IPC #28).
#[tauri::command]
pub fn get_seb_log_cleaner_status(destination: Option<String>) -> serde_json::Value {
    log_cleaner_status_body(destination)
}

#[tauri::command]
pub fn enable_network_guard() -> Result<(), String> {
    network_guard::enable().map_err(map)
}

#[tauri::command]
pub fn disable_network_guard() {
    network_guard::teardown();
}

/// Gộp tham số legacy `{request:{source,name,version}}` (IPC #1; GAP-02: shape
/// `request` chưa xác nhận ⇒ đọc ba khoá chuẩn) với form phẳng cũ
/// `source,name,version`. Form phẳng có giá trị ⇒ thắng; thiếu mới lấy từ
/// `request` — hai form phải cho kết quả giống hệt nhau (test roundtrip).
fn identity_args(
    request: Option<&serde_json::Value>,
    source: Option<String>,
    name: Option<String>,
    version: Option<String>,
) -> (String, String, String) {
    let mut src = source.unwrap_or_default();
    let mut nm = name.unwrap_or_default();
    let mut ver = version.unwrap_or_default();
    if let Some(serde_json::Value::Object(r)) = request {
        let pick = |cur: &mut String, k: &str| {
            if cur.is_empty() {
                if let Some(v) = r.get(k).and_then(|v| v.as_str()) {
                    *cur = v.to_string();
                }
            }
        };
        pick(&mut src, "source");
        pick(&mut nm, "name");
        pick(&mut ver, "version");
    }
    (src, nm, ver)
}

/// #1 — legacy truyền `{request:{...}}` (ipc-calls.tsv:1); form phẳng cũ
/// `source,name,version` vẫn nhận — hai form hoà vào cùng một hàm apply.
#[tauri::command]
pub fn apply_app_identity(
    request: Option<serde_json::Value>,
    source: Option<String>,
    name: Option<String>,
    version: Option<String>,
) -> Result<app_identity::IdentityState, String> {
    let (source, name, version) = identity_args(request.as_ref(), source, name, version);
    // Giữ nguyên hình dạng IPC: `name` chọn profile, `source` là tệp visual,
    // `version` không còn dùng (đọc từ PE của nguồn) nhưng vẫn nhận để không
    // phá frontend cũ.
    let _ = version;
    let profile = profiles::by_name(&name).unwrap_or_else(|| {
        profiles::by_name(profiles::DEFAULT_PROFILE).expect("default profile")
    });
    let visual = if source.trim().is_empty() { None } else { Some(source.as_str()) };
    app_identity::apply(profile, visual).map_err(map)
}

#[tauri::command]
pub fn reset_app_identity() -> Result<(), String> {
    app_identity::reset().map_err(map)
}

#[tauri::command]
pub fn get_app_identity_state() -> Option<app_identity::IdentityState> {
    app_identity::load()
}

#[tauri::command]
pub fn launcher_get_scopes() -> Vec<String> {
    launcher::scopes()
}

#[tauri::command]
pub fn launcher_rebuild() -> Result<Vec<launcher::Entry>, String> {
    launcher::rebuild().map_err(map)
}

#[tauri::command]
pub fn launch_app(path: String) -> Result<(), String> {
    launcher::launch(&path).map_err(map)
}

/// Ảnh capture gần nhất (data URL) — fallback cho `chatgpt_send_screenshot`
/// khi UI không truyền `dataUrl` (T15: cache nhỏ, chỉ ảnh mới nhất).
static LAST_CAPTURE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn remember_capture(b64: &str) {
    *LAST_CAPTURE.lock().unwrap_or_else(|p| p.into_inner()) =
        Some(format!("data:image/png;base64,{b64}"));
}

#[tauri::command]
pub fn capture_region(x: i32, y: i32, w: i32, h: i32) -> Result<String, String> {
    let png = capture::grab(x, y, w, h).map_err(map)?;
    let b64 = base64(&png);
    remember_capture(&b64);
    Ok(b64)
}

fn base64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[tauri::command]
pub fn trigger_emergency_exit() -> Result<(), String> {
    hepi_core::patch::rollback_all();
    network_guard::teardown();
    desktop::remove_hook();
    hepi_core::state::clear();
    let _ = desktop::switch_to_default();
    log::line("Kiosk", "emergency exit");
    Ok(())
}

#[tauri::command]
pub fn restore_lockdowns() {
    hepi_core::patch::rollback_all();
    network_guard::teardown();
}

#[tauri::command]
pub fn run_self_check() -> serde_json::Value {
    serde_json::json!({
        "wda": hepi_core::assertions::rewrite_sample_ok(),
        "teardownClean": hepi_core::assertions::teardown_clean(),
        "clipboard": hepi_core::assertions::clipboard_readable(),
        "admin": util::is_admin(),
        "api": entitlement::base_url(),
    })
}

// ---- Quiz: AI + ChatGPT web ---------------------------------------------------

/// Hỏi Gemini. Rỗng khi chưa có `GEMINI_API_KEY` trong `.env`.
#[tauri::command]
pub async fn quiz_ask(prompt: String, system: Option<String>) -> Result<String, String> {
    let client = hepi_core::gemini::Client::from_env().map_err(map)?;
    let sys = system.as_deref();
    client.chat(sys, &prompt).map_err(map)
}

/// Trạng thái nguồn AI: khoá Gemini có trong `.env` không (không gọi mạng).
#[tauri::command]
pub fn quiz_ai_status() -> serde_json::Value {
    serde_json::json!({
        "geminiKey": hepi_core::gemini::Client::key_present(),
        "geminiModel": hepi_core::gemini::DEFAULT_MODEL,
    })
}

const WEBVIEW_CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Mở ChatGPT web trong cửa sổ riêng (webview ngoài).
#[tauri::command]
pub fn quiz_open_chatgpt(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
    if let Some(w) = app.get_webview_window("chatgpt") {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let url = "https://chatgpt.com/"
        .parse::<url::Url>()
        .map_err(|_| "E_NO_TARGET".to_string())?;
    WebviewWindowBuilder::new(&app, "chatgpt", WebviewUrl::External(url))
        .title("ChatGPT")
        .user_agent(WEBVIEW_CHROME_UA)
        .inner_size(1100.0, 800.0)
        .position(80.0, 60.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Đóng cửa sổ ChatGPT web nếu đang mở.
#[tauri::command]
pub fn quiz_close_chatgpt(app: tauri::AppHandle) -> bool {
    match app.get_webview_window("chatgpt") {
        Some(w) => w.close().is_ok(),
        None => false,
    }
}

/// Mở Gemini web (free, không cần API key) trong cửa sổ riêng.
#[tauri::command]
pub fn quiz_open_gemini(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
    if let Some(w) = app.get_webview_window("gemini") {
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let url = "https://gemini.google.com/"
        .parse::<url::Url>()
        .map_err(|_| "E_NO_TARGET".to_string())?;
    WebviewWindowBuilder::new(&app, "gemini", WebviewUrl::External(url))
        .title("Gemini")
        .user_agent(WEBVIEW_CHROME_UA)
        .inner_size(1100.0, 800.0)
        .position(180.0, 120.0)
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Đóng cửa sổ Gemini web nếu đang mở.
#[tauri::command]
pub fn quiz_close_gemini(app: tauri::AppHandle) -> bool {
    match app.get_webview_window("gemini") {
        Some(w) => w.close().is_ok(),
        None => false,
    }
}

/// Trạng thái đăng nhập Gemini web: đọc cookie phiên Google của webview.
#[tauri::command]
pub fn quiz_gemini_login(app: tauri::AppHandle) -> serde_json::Value {
    let Some(win) = app.get_webview_window("main") else {
        return serde_json::json!({ "loggedIn": false, "reason": "no window" });
    };
    let Ok(url) = "https://gemini.google.com/".parse::<url::Url>() else {
        return serde_json::json!({ "loggedIn": false });
    };
    match win.cookies_for_url(url) {
        Ok(cookies) => {
            let logged = cookies.iter().any(|c| {
                let n = c.name();
                n == "__Secure-1PSID" || n == "SID" || n == "SAPISID"
            });
            serde_json::json!({ "loggedIn": logged, "cookies": cookies.len() })
        }
        Err(e) => serde_json::json!({ "loggedIn": false, "reason": e.to_string() }),
    }
}

/// Chụp vùng màn hình → trả base64 PNG (dùng cho nút "Chụp màn hình").
#[tauri::command]
pub fn capture_screen() -> Result<String, String> {
    let (w, h) = hepi_core::capture::screen_size();
    let png = hepi_core::capture::grab(0, 0, w, h).map_err(map)?;
    let b64 = base64(&png);
    remember_capture(&b64);
    Ok(b64)
}

/// Chụp vùng màn hình theo tọa độ (0,0,w,h) → base64 PNG.
#[tauri::command]
pub fn capture_rect(x: i32, y: i32, w: i32, h: i32) -> Result<String, String> {
    let png = hepi_core::capture::grab(x, y, w, h).map_err(map)?;
    let b64 = base64(&png);
    remember_capture(&b64);
    Ok(b64)
}

/// Hỏi Gemini kèm ảnh chụp màn hình (vision).
#[tauri::command]
pub async fn quiz_ask_image(
    prompt: String,
    image_b64: String,
    system: Option<String>,
) -> Result<String, String> {
    let client = hepi_core::gemini::Client::from_env().map_err(map)?;
    client
        .chat_image(system.as_deref(), &prompt, &image_b64)
        .map_err(map)
}

/// Kích thước màn hình hiện tại (dùng cho vùng chụp).
#[tauri::command]
pub fn screen_size() -> serde_json::Value {
    let (w, h) = hepi_core::capture::screen_size();
    serde_json::json!({ "width": w, "height": h })
}

/// Chụp vùng đang chọn (do người dùng kéo trên overlay) → trả về ảnh để xem trước.
#[tauri::command]
pub fn capture_preview(x: i32, y: i32, w: i32, h: i32) -> Result<String, String> {
    if w <= 0 || h <= 0 {
        return Err("E_STATE".to_string());
    }
    let png = hepi_core::capture::grab(x, y, w, h).map_err(map)?;
    let b64 = base64(&png);
    remember_capture(&b64);
    Ok(b64)
}

/// Trạng thái đăng nhập ChatGPT web: đọc cookie phiên của webview.
#[tauri::command]
pub fn quiz_chatgpt_login(app: tauri::AppHandle) -> serde_json::Value {
    // Cookie của ChatGPT nằm trong profile WebView2 của app.
    // Đọc qua webview chính (cùng profile ⇒ cùng cookie store).
    let Some(win) = app.get_webview_window("main") else {
        return serde_json::json!({ "loggedIn": false, "reason": "no window" });
    };
    let Ok(url) = "https://chatgpt.com/".parse::<url::Url>() else {
        return serde_json::json!({ "loggedIn": false });
    };
    match win.cookies_for_url(url) {
        Ok(cookies) => {
            // `__Secure-next-auth.session-token` là cookie phiên của ChatGPT web.
            let logged = cookies.iter().any(|c| {
                let n = c.name();
                n.contains("session-token") || n == "__Secure-next-auth.session-token"
            });
            serde_json::json!({ "loggedIn": logged, "cookies": cookies.len() })
        }
        Err(e) => serde_json::json!({ "loggedIn": false, "reason": e.to_string() }),
    }
}

// ---- T15: ảnh capture → ChatGPT web -----------------------------------------

/// Body thuần của `chatgpt_send_screenshot` — mọi side effect qua closure để
/// test được không cần cửa sổ/clipboard thật. Thứ tự có chủ đích: convert
/// (thuần) → mở/focus cửa sổ → đặt clipboard → gửi phím — không đụng clipboard
/// khi chưa chắc sẽ gửi được (không phá nội dung người dùng một cách vô ích).
/// Lỗi ⇒ `{ok:false, reason}` với lý do thật, không nuốt, không fake `ok`.
fn chatgpt_send_body<C, O, S, P>(
    capture: Option<&str>,
    convert: C,
    open_focus: O,
    set_clip: S,
    paste: P,
) -> serde_json::Value
where
    C: FnOnce(&str) -> Result<Vec<u8>, String>,
    O: FnOnce() -> Result<isize, String>,
    S: FnOnce(&[u8]) -> Result<(), String>,
    P: FnOnce(isize) -> Result<(), String>,
{
    let fail = |reason: &str| serde_json::json!({ "ok": false, "reason": reason });
    let Some(url) = capture else {
        return fail("no_capture");
    };
    let dib = match convert(url) {
        Ok(d) => d,
        Err(r) => return fail(&r),
    };
    let hwnd = match open_focus() {
        Ok(h) => h,
        Err(r) => return fail(&r),
    };
    if let Err(r) = set_clip(&dib) {
        return fail(&r);
    }
    if let Err(r) = paste(hwnd) {
        return fail(&r);
    }
    serde_json::json!({ "ok": true })
}

/// Mở cửa sổ "chatgpt" nếu chưa có (cùng logic `quiz_open_chatgpt`: URL
/// `https://chatgpt.com/`), rồi focus và **verify** nó thật sự là foreground
/// trước khi trả hwnd (R10: assert — không trả hwnd khi chưa chắc chắn; fail
/// ⇒ `focus_failed` trung thực, không gửi phím vào cửa sổ khác).
fn chatgpt_open_focus(app: &tauri::AppHandle) -> Result<isize, String> {
    use tauri::{WebviewUrl, WebviewWindowBuilder};
    let win = match app.get_webview_window("chatgpt") {
        Some(w) => w,
        None => {
            let url = "https://chatgpt.com/"
                .parse::<url::Url>()
                .map_err(|_| "E_NO_TARGET".to_string())?;
            WebviewWindowBuilder::new(app, "chatgpt", WebviewUrl::External(url))
                .title("ChatGPT")
                .inner_size(1100.0, 800.0)
                .position(80.0, 60.0)
                .build()
                .map_err(|e| e.to_string())?;
            // Webview cần thời gian dựng cửa sổ — poll tối đa 5 s rồi E_NO_TARGET.
            let mut ready = None;
            for _ in 0..50 {
                if let Some(w) = app.get_webview_window("chatgpt") {
                    ready = Some(w);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            ready.ok_or_else(|| "E_NO_TARGET".to_string())?
        }
    };
    if win.is_minimized().unwrap_or(false) {
        let _ = win.unminimize();
    }
    let _ = win.set_focus();
    // HWND thô (tauri/windows khác phiên ⇒ khác kiểu tuple) — quy về isize
    // thuần cho closure/test; quy ngược khi gửi phím.
    let h = win.hwnd().map_err(|_| "E_NO_TARGET".to_string())?.0 as isize;
    let target = HWND(h as _);
    // Verify tối đa 2 s: foreground phải thật sự là cửa sổ chatgpt trước khi
    // đặt clipboard/gửi phím (assert §9-style — không cảm nhận, không gửi mù).
    for _ in 0..20 {
        if clipboard_image::foreground_is(target) {
            return Ok(h);
        }
        clipboard_image::set_foreground(target);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err("focus_failed".to_string())
}

/// Gửi ảnh capture gần nhất vào cửa sổ ChatGPT web (T15, chatgpt.com thuần —
/// không API): PNG data URL → `CF_DIB` → clipboard → focus cửa sổ "chatgpt"
/// (mở trước nếu thiếu) → `Ctrl+V` (SendInput) khi đã verify foreground.
///
/// Ảnh lấy từ `dataUrl` (UI truyền) hoặc cache ảnh chụp gần nhất (fallback).
/// Trả `{ok:true}` hoặc `{ok:false, reason}` — mọi lỗi đều nói thật.
#[tauri::command]
pub fn chatgpt_send_screenshot(
    app: tauri::AppHandle,
    data_url: Option<String>,
) -> serde_json::Value {
    let cached = LAST_CAPTURE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let capture = data_url
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(cached.as_deref());
    chatgpt_send_body(
        capture,
        |u| clipboard_image::png_data_url_to_dib(u).map_err(|e| e.code().to_string()),
        move || chatgpt_open_focus(&app),
        |dib| clipboard_image::set_dib_on_clipboard(dib).map_err(|e| e.code().to_string()),
        |hwnd| {
            clipboard_image::paste_when_focused(HWND(hwnd as _)).map_err(|e| e.code().to_string())
        },
    )
}

// ---- T16: hỏi ChatGPT web (quiz_ask_chatgpt) ---------------------------------

/// Eval JS vào webview "chatgpt" và **đọc kết quả** — không fire-and-forget:
/// `eval_with_callback` có kênh trả về (Rust nhận JSON của giá trị biểu thức).
/// Webview chết/không trả về trong [`gpt_web::EVAL_TIMEOUT_MS`] ⇒ lỗi
/// `eval_unavailable` trung thực — command này KHÔNG tự fallback âm thầm, UI
/// tự chọn đường clipboard+SendInput (T15) nếu muốn.
fn gpt_eval(app: &tauri::AppHandle, js: &str) -> Result<String, String> {
    let win = app
        .get_webview_window("chatgpt")
        .ok_or_else(|| "E_NO_TARGET".to_string())?;
    let (tx, rx) = std::sync::mpsc::channel();
    win.eval_with_callback(js.to_string(), move |s| {
        let _ = tx.send(s);
    })
    .map_err(|e| format!("{} ({e})", gpt_web::EVAL_UNAVAILABLE))?;
    rx.recv_timeout(std::time::Duration::from_millis(gpt_web::EVAL_TIMEOUT_MS))
        .map_err(|_| format!("{} (no callback)", gpt_web::EVAL_UNAVAILABLE))
}

/// Thân `quiz_ask_chatgpt` — mọi side effect qua closure của [`gpt_web::ask_body`]
/// (test được bằng fake eval, không cần cửa sổ ChatGPT thật).
fn quiz_ask_chatgpt_blocking(
    app: tauri::AppHandle,
    prompt: String,
    use_last_capture: Option<bool>,
) -> Result<String, String> {
    // Ảnh (LAST_CAPTURE, T15) khi prompt rỗng; `useLastCapture=false` chặn
    // chủ động. Prompt rỗng + chặn ảnh ⇒ `no_prompt` (JS không bao giờ fake).
    let want_image = prompt.trim().is_empty() && use_last_capture.unwrap_or(true);
    let mode = if want_image {
        gpt_web::AskMode::Image
    } else {
        gpt_web::AskMode::Text
    };
    let cached = LAST_CAPTURE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let input = gpt_web::AskInput {
        mode,
        prompt: &prompt,
        capture: cached.as_deref(),
    };
    gpt_web::ask_body(
        &input,
        || chatgpt_open_focus(&app),
        |u| clipboard_image::png_data_url_to_dib(u).map_err(|e| e.code().to_string()),
        |dib| clipboard_image::set_dib_on_clipboard(dib).map_err(|e| e.code().to_string()),
        |hwnd| {
            clipboard_image::paste_when_focused(HWND(hwnd as _)).map_err(|e| e.code().to_string())
        },
        |js| gpt_eval(&app, js),
        |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
    )
}

/// Hỏi ChatGPT web (T16 — chatgpt.com thuần, không API, không tên miền khác):
/// mở/focus cửa sổ "chatgpt" ([`chatgpt_open_focus`]) → inject payload tự soạn
/// (tìm composer 16 selector → dán prompt qua `InputEvent`/`execCommand` → chờ
/// nut Send enable → click → đợi stream xong → scrape text) → poll rendezvous
/// `window.__hepiiAsk` tới khi xong (≤ ~135 s). Prompt rỗng + `useLastCapture`
/// ⇒ đường ảnh: ảnh LAST_CAPTURE → clipboard (T15) → focus composer → `Ctrl+V`
/// → submit + đợi trả lời.
///
/// Trả về text câu trả lời; lỗi nói thật (`not_logged_in`, `no_composer`,
/// `timeout`, `send_failed`, `paste_failed`, `busy`, `no_capture`,
/// `eval_unavailable — dùng clipboard path`, …) — không fake kết quả.
///
/// Chạy qua `spawn_blocking`: vòng poll + `recv_timeout` của eval không được
/// chặn event loop chính (eval cần main thread bơm message ⇒ blocking trên
/// main sẽ self-deadlock), và UI chính không được đóng băng ~135 s.
#[tauri::command]
pub async fn quiz_ask_chatgpt(
    app: tauri::AppHandle,
    prompt: String,
    use_last_capture: Option<bool>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        quiz_ask_chatgpt_blocking(app, prompt, use_last_capture)
    })
    .await
    .map_err(|e| format!("task_failed: {e}"))?
}

// ---- Updater ------------------------------------------------------------------

/// Kiểm tra có bản cập nhật nào không (self-host: GitHub Releases của repo này).
///
/// Kết quả: `{ available, version, currentVersion, notes, url }`.
#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?;
    Ok(match update {
        Some(u) => serde_json::json!({
            "available": true,
            "version": u.version,
            "currentVersion": u.current_version,
            "notes": u.body,
            "date": u.date.map(|d| d.to_string()),
        }),
        None => serde_json::json!({ "available": false }),
    })
}

/// Tải + cài bản cập nhật. App tự thoát sau khi installer chạy.
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?;
    let Some(update) = update else {
        return Err("E_NO_TARGET".to_string());
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())
}

// ---- Env dispatch (design §3 + §4) -------------------------------------------

/// Target đã phân giải từ settings trên đĩa — `apply_settings` ghi ngay xuống
/// đĩa nên đĩa là nguồn sự thật của IPC. Đọc nhỏ mỗi lệnh, không cần cửa sổ
/// ⇒ test được (design §4).
fn ipc_target() -> EnvTarget {
    EnvTarget::resolve(ipc_settings().env_target)
}

/// Body của `env_status` / `seb_status` (design §4): dispatch theo target,
/// giữ nguyên mọi khoá cũ (`processes`, `patchedPids`, `openPatches`, `admin`,
/// `windowGuard`, `logDir`) và thêm khoá `target` (additive — UI cũ đọc tốt).
/// `processes` key theo role thường của target (`client`/`runtime`/… của SEB,
/// `runtime`/`agent`/`browser`/… của SVA). Thuần đọc ⇒ test được không cửa sổ.
fn status_body(target: EnvTarget) -> serde_json::Value {
    let mut procs = serde_json::Map::new();
    let running: Vec<(String, u32, String)> = match target {
        EnvTarget::Seb => hepi_core::seb3::running()
            .into_iter()
            .map(|(role, pid, name)| (format!("{role:?}"), pid, name))
            .collect(),
        EnvTarget::Sva => hepi_core::sva::running()
            .into_iter()
            .map(|(role, pid, name)| (format!("{role:?}"), pid, name))
            .collect(),
    };
    for (role, pid, name) in running {
        procs.insert(
            role.to_lowercase(),
            serde_json::json!({ "pid": pid, "name": name }),
        );
    }
    serde_json::json!({
        "processes": procs,
        "patchedPids": hepi_core::patch::patched_pids(),
        "openPatches": hepi_core::patch::open_count(),
        "admin": util::is_admin(),
        "windowGuard": crate::window_guard::enabled(),
        "logDir": log_cleaner::default_dir_for(target)
            .map(|p| p.to_string_lossy().to_string()),
        "target": target.as_str(),
    })
}

/// Hàm engine mà [`apply_body`] gọi — tách side effect khỏi thân để test
/// không đụng tiến trình thật (test chỉ pass stub).
#[derive(Clone, Copy)]
struct Engines {
    log_filter: fn() -> hepi_core::Res<bool>,
    clipboard: fn() -> hepi_core::Res<bool>,
    lockscreen: fn() -> hepi_core::Res<bool>,
    patch_enforcement: fn() -> hepi_core::Res<bool>,
}

impl Engines {
    /// Hàm thật theo target (command dùng): nửa native của patch_enforcement
    /// đổi theo target — `apply_now_sva` cho SVA (design §3 #6(b)).
    fn real(target: EnvTarget) -> Self {
        Self {
            log_filter: hepi_core::log_filter::apply_now,
            clipboard: hepi_core::clipboard_bypass::apply_now,
            lockscreen: hepi_core::lockscreen_bypass::apply_now,
            patch_enforcement: match target {
                EnvTarget::Seb => hepi_core::patch_enforcement::apply_now,
                EnvTarget::Sva => hepi_core::patch_enforcement::apply_now_sva,
            },
        }
    }
}

/// Body của `env_apply_now` / `seb_apply_now` (design §4).
///
/// - `Seb`: giữ nguyên hành vi cũ — boolean cho cả 4 engine, kể cả `false`
///   (tên cũ "same behavior", zero regression).
/// - `Sva`: `logFilter` / `clipboard` / `lockscreen` = chuỗi `"E_UNSUPPORTED"`
///   — engine IL chết với target native, guard ngay tại dispatch, không fake
///   `false`/`true` (R5, design §3 #3/#4/#5). `patchEnforcement` = nửa native
///   thật (§3 #6(b)): `true` nếu patch được, ngược lại mã §4 — **không bao
///   giờ `false`**.
fn apply_body(target: EnvTarget, engines: Engines) -> serde_json::Value {
    match target {
        EnvTarget::Seb => serde_json::json!({
            "logFilter": (engines.log_filter)().unwrap_or(false),
            "clipboard": (engines.clipboard)().unwrap_or(false),
            "lockscreen": (engines.lockscreen)().unwrap_or(false),
            "patchEnforcement": (engines.patch_enforcement)().unwrap_or(false),
            "target": "seb",
        }),
        EnvTarget::Sva => {
            // Guard tại dispatch: một dòng log trung tính mỗi engine
            // unsupported (§2 từ vựng, R9 một dòng ASCII).
            for engine in ["log_filter", "clipboard_bypass", "lockscreen_bypass"] {
                log::line(
                    "Env",
                    &format!("engine={engine} target=sva result=E_UNSUPPORTED"),
                );
            }
            serde_json::json!({
                "logFilter": "E_UNSUPPORTED",
                "clipboard": "E_UNSUPPORTED",
                "lockscreen": "E_UNSUPPORTED",
                "patchEnforcement": sva_enforcement_value((engines.patch_enforcement)()),
                "target": "sva",
            })
        }
    }
}

/// Kết quả nửa native trên SVA — luôn `true` hoặc mã §4, không bao giờ `false`
/// (R5: thiếu capability ⇒ mã trạng thái, không fake "đã chạy").
fn sva_enforcement_value(r: hepi_core::Res<bool>) -> serde_json::Value {
    match r {
        Ok(true) => serde_json::json!(true),
        Ok(false) => serde_json::json!("E_UNSUPPORTED"),
        Err(e) => serde_json::json!(e.code()),
    }
}

/// Trạng thái engine theo target đã phân giải (tên trung tính mới, design §4).
#[tauri::command]
pub fn env_status() -> serde_json::Value {
    status_body(ipc_target())
}

/// Tên cũ — alias mỏng của [`env_status`]: cùng body, cùng shape, khoá
/// `target` thêm vào (additive, design §4).
#[tauri::command]
pub fn seb_status() -> serde_json::Value {
    env_status()
}

/// Áp engine theo target ngay lập tức (tên trung tính mới, design §4).
#[tauri::command]
pub fn env_apply_now() -> serde_json::Value {
    let target = ipc_target();
    apply_body(target, Engines::real(target))
}

/// Tên cũ — alias mỏng của [`env_apply_now`], cùng body, cùng shape.
#[tauri::command]
pub fn seb_apply_now() -> serde_json::Value {
    env_apply_now()
}

/// Bật/tắt lớp tự vệ cửa sổ (chặn tiến trình đích đóng app — dùng chung
/// cho cả SEB lẫn SVA, design §3 #8).
#[tauri::command]
pub fn set_window_guard(enabled: bool) -> bool {
    crate::window_guard::set_enabled(enabled);
    crate::window_guard::enabled()
}

// ---- T9: cửa sổ + shortcut + nhận diện tiến trình (#15/#24/#27/#32/#47/#49/#50/#80)

fn window_toggle_state(requested: bool, applied: bool) -> serde_json::Value {
    serde_json::json!({ "enabled": requested, "applied": applied })
}

/// #15 — snapshot click-through: `enabled` = trạng thái đã yêu cầu (cờ của
/// app), `applied` = trạng thái THẬT đọc từ style cửa sổ (R5 — không có cửa
/// sổ ⇒ `false`, không làm bộ).
#[tauri::command]
pub fn get_click_through_snapshot(app: tauri::AppHandle) -> serde_json::Value {
    let enabled = crate::window_guard::click_through_enabled();
    let applied = crate::window_guard::click_through_actual(&app).unwrap_or(false);
    window_toggle_state(enabled, applied)
}

/// Body chung của #49/#80: áp click-through, phát `click-through-state-changed`
/// với snapshot thật, trả `{enabled, applied}`.
fn set_click_through_inner(app: &tauri::AppHandle, on: bool) -> serde_json::Value {
    let applied = crate::window_guard::apply_click_through(app, on);
    crate::window_guard::set_click_through_state(on);
    let state = window_toggle_state(on, applied);
    let _ = app.emit("click-through-state-changed", state.clone());
    state
}

/// #49 — bật/tắt click-through (`WS_EX_TRANSPARENT|WS_EX_LAYERED`) cho cửa sổ
/// chính. Legacy truyền `{enabled}`.
#[tauri::command]
pub fn set_user_click_through(
    app: tauri::AppHandle,
    enabled: bool,
) -> serde_json::Value {
    set_click_through_inner(&app, enabled)
}

/// #80 — toggle click-through (đối của #49/#15): truyền `enabled` thì set
/// đúng giá trị; thiếu ⇒ lật trạng thái hiện tại (hành vi toggle cổ điển).
#[tauri::command]
pub fn toggle_click_through(
    app: tauri::AppHandle,
    enabled: Option<bool>,
) -> serde_json::Value {
    let next = enabled.unwrap_or_else(|| !crate::window_guard::click_through_enabled());
    set_click_through_inner(&app, next)
}

/// #50 — virtual hide: ẩn/hiện cửa sổ chính bằng `ShowWindow`. Predicate:
/// trạng thái thật của cửa sổ sau khi gọi (`IsWindowVisible == !hidden`).
/// `hidden=true` thì guard sẽ KHÔNG bật lại cửa sổ (ensure_visible tôn trọng
/// cờ VIRTUALLY_HIDDEN).
#[tauri::command]
pub fn set_window_virtually_hidden(
    app: tauri::AppHandle,
    hidden: bool,
) -> serde_json::Value {
    let applied = crate::window_guard::apply_virtual_hidden(&app, hidden);
    window_toggle_state(hidden, applied)
}

/// #32 — ẩn khỏi Alt-Tab/task switcher (`WS_EX_TOOLWINDOW` trên cửa sổ chính).
/// Predicate đọc lại style thật sau khi ghi.
#[tauri::command]
pub fn hide_from_task_switcher(app: tauri::AppHandle, hide: bool) -> serde_json::Value {
    let applied = crate::window_guard::apply_task_switcher_hidden(&app, hide);
    window_toggle_state(hide, applied)
}

// ---- nhận diện tiến trình (#24/#46) -------------------------------------------

/// State mà `set_program_detection_state` (#46) ghi và
/// `get_program_detection_state` (#24) đọc — `runtime::monitor_loop` đồng bộ
/// mỗi chu kỳ qua [`sync_program_detection`] để process monitor tiêu thụ.
static PROGRAM_DETECTION: std::sync::Mutex<(bool, Option<String>)> =
    std::sync::Mutex::new((false, None));

fn program_detection_json() -> serde_json::Value {
    let (active, program) = match PROGRAM_DETECTION.lock() {
        Ok(g) => g.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    serde_json::json!({ "active": active, "program": program })
}

/// Đồng bộ state nhận diện từ vòng lặp monitor (gọi mỗi chu kỳ — không phải
/// IPC, không đăng ký trong invoke handler).
pub fn sync_program_detection(active: bool, program: Option<String>) {
    let mut g = match PROGRAM_DETECTION.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    *g = (active, program);
}

/// #24 — trạng thái nhận diện tiến trình `{active, program}` (đọc state mà
/// #46 ghi; process monitor thật vẫn chạy theo settings như cũ).
#[tauri::command]
pub fn get_program_detection_state() -> serde_json::Value {
    program_detection_json()
}

/// #46 — set state mà process monitor tiêu thụ: `{active, program}`. Trả state
/// sau khi ghi (echo trung thực).
#[tauri::command]
pub fn set_program_detection_state(
    active: bool,
    program: Option<String>,
) -> serde_json::Value {
    sync_program_detection(active, program);
    program_detection_json()
}

// ---- shortcut (#27/#47) -------------------------------------------------------

/// #27 — accelerator map của rebuild: **rỗng** — desktop hook cài hotkey riêng
/// (desktop.rs `install_hook`) nhưng KHÔNG đăng ký accelerator kiểu legacy
/// (textCapture/hoverCapture/triggerTyping/desktopToggle/emergencyExit).
/// Trả `{}` trung thực — không bịa giá trị phím (R5).
#[tauri::command]
pub fn get_rust_shortcuts() -> serde_json::Value {
    serde_json::json!({})
}

/// Hotkey đã lưu khi sidekick active (#47) — `None` = không có gì phải khôi
/// phục (dừng khi chưa suspend là no-op, R4).
static SIDEKICK_SAVED: std::sync::Mutex<Option<desktop::Hotkeys>> = std::sync::Mutex::new(None);

/// #47 — sidekick active thì TẠM DỪNG hotkey của host (tắt hết), sidekick
/// dừng thì KHÔI PHỤC đúng giá trị trước đó. Trả trạng thái sau khi set.
#[tauri::command]
pub fn set_sidekick_active(active: bool) -> bool {
    let mut saved = match SIDEKICK_SAVED.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    if active && saved.is_none() {
        *saved = Some(desktop::hotkeys());
        desktop::set_hotkeys(desktop::Hotkeys {
            capture: false,
            hover: false,
            typing: false,
            toggle: false,
        });
    } else if !active {
        if let Some(prev) = saved.take() {
            desktop::set_hotkeys(prev);
        }
    }
    active
}

// ---- #64 — system audio capture ----------------------------------------------

/// #64 — bind IPC vào `audio::start()` thật (khung WASAPI §5.4). Hôm nay
/// `start()` trả `E_UNSUPPORTED` (chưa bind thiết bị) — IPC chuyển thẳng mã
/// đó (R5: không báo "đang chạy" khi chưa chạy gì).
#[tauri::command]
pub fn start_system_audio_capture() -> Result<(), String> {
    audio::start().map_err(map)
}

// ---- Implemented UI & Overlay Lifecycle Commands ----------------------------

#[tauri::command]
pub fn hide_to_tray(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    if let Ok(mut ui) = state.ui_features.lock() {
        ui.in_tray = true;
    }
    let _ = app.emit("tray-state-changed", serde_json::json!({ "inTray": true }));
    Ok(true)
}

#[tauri::command]
pub fn show_from_tray(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
    if let Ok(mut ui) = state.ui_features.lock() {
        ui.in_tray = false;
    }
    let _ = app.emit("tray-state-changed", serde_json::json!({ "inTray": false }));
    Ok(false)
}

#[tauri::command]
pub fn show_region_selector(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::RegionOverlayState, String> {
    let snapshot = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.region_overlay.selector_open = true;
        ui.region_overlay.clone()
    };
    let _ = app.emit("region-selector-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn close_region_selector(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::RegionOverlayState, String> {
    let snapshot = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.region_overlay.selector_open = false;
        ui.region_overlay.clone()
    };
    let _ = app.emit("region-selector-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn show_persistent_overlay(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: Option<i32>,
    y: Option<i32>,
    w: Option<i32>,
    h: Option<i32>,
) -> Result<crate::RegionOverlayState, String> {
    let snapshot = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.region_overlay.persistent_visible = true;
        if let Some(v) = x { ui.region_overlay.x = v; }
        if let Some(v) = y { ui.region_overlay.y = v; }
        if let Some(v) = w { ui.region_overlay.w = v.max(16); }
        if let Some(v) = h { ui.region_overlay.h = v.max(16); }
        ui.region_overlay.clone()
    };
    let _ = app.emit("region-selector-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn hide_persistent_overlay(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::RegionOverlayState, String> {
    let snapshot = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.region_overlay.persistent_visible = false;
        ui.region_overlay.clone()
    };
    let _ = app.emit("region-selector-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn capture_persistent_region(
    state: State<'_, AppState>,
) -> Result<String, String> {
    let (x, y, w, h) = {
        let ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        (
            ui.region_overlay.x,
            ui.region_overlay.y,
            ui.region_overlay.w.max(64),
            ui.region_overlay.h.max(64),
        )
    };
    let png = capture::region_png(x, y, w, h).map_err(map)?;
    Ok(util::b64(&png))
}

#[tauri::command]
pub fn get_quiz_answer_overlay_state(
    state: State<'_, AppState>,
) -> Result<crate::QuizOverlayState, String> {
    let ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
    Ok(ui.quiz_overlay.clone())
}

#[tauri::command]
pub fn get_quiz_answer_overlay_window_position(
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
    Ok(serde_json::json!({
        "x": ui.quiz_overlay.x,
        "y": ui.quiz_overlay.y,
        "customPosition": ui.quiz_overlay.custom_position
    }))
}

#[tauri::command]
pub fn reset_quiz_answer_overlay_position(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<crate::QuizOverlayState, String> {
    let snapshot = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.quiz_overlay.custom_position = false;
        ui.quiz_overlay.x = 80;
        ui.quiz_overlay.y = 80;
        ui.quiz_overlay.clone()
    };
    let _ = app.emit("quiz-overlay-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn hide_quiz_answer_overlay(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clear_answer: Option<bool>,
) -> Result<crate::QuizOverlayState, String> {
    let snapshot = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.quiz_overlay.visible = false;
        if clear_answer.unwrap_or(false) {
            ui.quiz_overlay.answer.clear();
        }
        ui.quiz_overlay.clone()
    };
    let _ = app.emit("quiz-overlay-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn select_question_number(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    number: Option<u32>,
) -> Result<crate::QuizOverlayState, String> {
    let snapshot = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.quiz_overlay.question_number = number.unwrap_or(1).max(1);
        ui.quiz_overlay.clone()
    };
    let _ = app.emit("quiz-overlay-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_ghost_input_mode(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    active: Option<bool>,
) -> Result<bool, String> {
    let next = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.ghost_input_mode = active.unwrap_or(!ui.ghost_input_mode);
        ui.ghost_input_mode
    };
    let _ = app.emit("ghost-mode-updated", serde_json::json!({ "ghostInputMode": next }));
    Ok(next)
}

#[tauri::command]
pub fn open_ai_response_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("ai-response") {
        let _ = win.show();
        let _ = win.set_focus();
    } else {
        let _ = app.emit("open-ai-response-window", serde_json::json!({}));
    }
    Ok(())
}

#[tauri::command]
pub fn sync_help_overlay(app: tauri::AppHandle, visible: Option<bool>) -> Result<bool, String> {
    let next = visible.unwrap_or(false);
    let _ = app.emit("help-overlay-updated", serde_json::json!({ "visible": next }));
    Ok(next)
}

#[tauri::command]
pub fn show_quiz_answer_overlay(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    answer: Option<String>,
    custom_position: Option<bool>,
    opacity: Option<f64>,
    font_size: Option<f64>,
    duration_seconds: Option<f64>,
    reset_timer: Option<bool>,
) -> Result<crate::QuizOverlayState, String> {
    let _ = (duration_seconds, reset_timer);
    let snapshot = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.quiz_overlay.visible = true;
        if let Some(a) = answer {
            ui.quiz_overlay.answer = a;
        }
        if let Some(cp) = custom_position {
            ui.quiz_overlay.custom_position = cp;
        }
        if let Some(op) = opacity {
            ui.quiz_overlay.opacity = op.clamp(0.1, 1.0);
        }
        if let Some(fs) = font_size {
            ui.quiz_overlay.font_size = fs.clamp(10.0, 36.0);
        }
        ui.quiz_overlay.clone()
    };
    let _ = app.emit("quiz-overlay-updated", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn start_quiz_answer_overlay_reposition(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    sample_answer: Option<String>,
    custom_position: Option<bool>,
    opacity: Option<f64>,
    font_size: Option<f64>,
) -> Result<crate::QuizOverlayState, String> {
    show_quiz_answer_overlay(
        app,
        state,
        sample_answer.or_else(|| Some("Đáp án mẫu: A".to_string())),
        custom_position.or(Some(true)),
        opacity,
        font_size,
        None,
        None,
    )
}

#[tauri::command]
pub fn toggle_ghost_mode_with_shortcuts(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let next = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        ui.ghost_mode = !ui.ghost_mode;
        ui.ghost_mode
    };
    let _ = app.emit("ghost-mode-updated", serde_json::json!({ "ghostMode": next }));
    Ok(next)
}

#[tauri::command]
pub fn update_global_shortcuts(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    shortcuts: Option<std::collections::BTreeMap<String, String>>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let next = {
        let mut ui = state.ui_features.lock().map_err(|_| "E_LOCK".to_string())?;
        if let Some(map) = shortcuts {
            ui.shortcuts = map;
        }
        ui.shortcuts.clone()
    };
    let _ = app.emit("shortcuts-updated", &next);
    Ok(next)
}

// Remaining hardware-specific stubs that require unimplemented native hooks
macro_rules! unsupported_cmd {
    ($name:ident) => {
        #[tauri::command]
        pub fn $name() -> Result<(), String> {
            Err("E_UNSUPPORTED".to_string())
        }
    };
}

unsupported_cmd!(start_key_hold_capture);
unsupported_cmd!(start_typing_text);

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Serialize mọi test đọc/ghi `APPDATA` (env là process-global, test chạy
    /// song song trong cùng process).
    static DISK_LOCK: Mutex<()> = Mutex::new(());

    fn lock_disk() -> std::sync::MutexGuard<'static, ()> {
        DISK_LOCK.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Trỏ `APPDATA` vào thư mục tạm trong phạm vi test; trả lại giá trị cũ
    /// và dọn temp khi drop (kể cả khi test panic giữa chừng).
    struct AppdataGuard {
        old: String,
        dir: std::path::PathBuf,
    }

    impl AppdataGuard {
        fn new(tag: &str) -> Self {
            let old = std::env::var("APPDATA").unwrap_or_default();
            let dir =
                std::env::temp_dir().join(format!("hepi_t5_{tag}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::create_dir_all(&dir);
            std::env::set_var("APPDATA", &dir);
            Self { old, dir }
        }
    }

    impl Drop for AppdataGuard {
        fn drop(&mut self) {
            if self.old.is_empty() {
                std::env::remove_var("APPDATA");
            } else {
                std::env::set_var("APPDATA", &self.old);
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn write_settings(json: &str) {
        let p = crate::runtime::settings_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        std::fs::write(p, json).expect("write test settings");
    }

    /// Tên cũ là alias mỏng: cùng shape, cùng kết quả, khoá `target` có mặt
    /// (design §4 — "old name = alias to same fn", response thêm `target`).
    #[test]
    fn alias_status_same_shape_and_target_key() {
        let _lock = lock_disk();
        let new = env_status();
        let old = seb_status(); // alias — gọi thẳng env_status()
        assert_eq!(old, new, "seb_status must be a thin alias of env_status");
        for k in [
            "processes",
            "patchedPids",
            "openPatches",
            "admin",
            "windowGuard",
            "logDir",
            "target",
        ] {
            assert!(old.get(k).is_some(), "missing key: {k}");
        }
        let t = old["target"].as_str().expect("target must be a string");
        assert!(t == "seb" || t == "sva", "unexpected target: {t}");
        assert!(old["processes"].is_object());
    }

    /// Design §6.1 `env_apply_now_reports_unsupported_not_false`: dưới SVA,
    /// 3 engine IL trả chuỗi `"E_UNSUPPORTED"` — không bao giờ là `false`/`true`
    /// giả làm "đã chạy" (R5). Enforcement là stub ⇒ không đụng tiến trình
    /// thật; 3 engine IL là stub panic ⇒ chứng minh guard tại dispatch (không
    /// gọi vào engine chết).
    #[test]
    fn env_apply_now_reports_unsupported_not_false() {
        fn panic_engine() -> hepi_core::Res<bool> {
            panic!("IL engine must never run under target=sva");
        }
        let stubs: Vec<fn() -> hepi_core::Res<bool>> =
            vec![|| Err(E::Unsupported), || Err(E::NoTarget), || Ok(true), || Ok(false)];
        for enforcement in stubs {
            let v = apply_body(
                EnvTarget::Sva,
                Engines {
                    log_filter: panic_engine,
                    clipboard: panic_engine,
                    lockscreen: panic_engine,
                    patch_enforcement: enforcement,
                },
            );
            assert_eq!(v["target"], "sva");
            for k in ["logFilter", "clipboard", "lockscreen"] {
                assert_eq!(
                    v[k],
                    serde_json::json!("E_UNSUPPORTED"),
                    "key {k} under SVA must be the string E_UNSUPPORTED, got {}",
                    v[k]
                );
            }
            // patchEnforcement: true (patch được) hoặc mã §4 — không bao giờ false.
            let pe = &v["patchEnforcement"];
            assert_ne!(*pe, serde_json::json!(false), "never fake false under SVA");
            assert!(
                *pe == serde_json::json!(true)
                    || pe.as_str().is_some_and(|s| s.starts_with("E_")),
                "patchEnforcement must be true or an E_* code, got {pe}"
            );
        }
    }

    /// Đường SEB không regress: giữ boolean như cũ, thêm khoá `target`.
    #[test]
    fn apply_body_seb_keeps_legacy_shape() {
        fn ok_true() -> hepi_core::Res<bool> {
            Ok(true)
        }
        fn ok_false() -> hepi_core::Res<bool> {
            Ok(false)
        }
        let yes = Engines {
            log_filter: ok_true,
            clipboard: ok_true,
            lockscreen: ok_true,
            patch_enforcement: ok_true,
        };
        let v = apply_body(EnvTarget::Seb, yes);
        assert_eq!(v["target"], "seb");
        for k in ["logFilter", "clipboard", "lockscreen", "patchEnforcement"] {
            assert_eq!(v[k], serde_json::json!(true), "key {k}");
        }
        let no = Engines {
            log_filter: ok_false,
            clipboard: ok_false,
            lockscreen: ok_false,
            patch_enforcement: ok_false,
        };
        let v2 = apply_body(EnvTarget::Seb, no);
        // Boolean `false` cũ của SEB được giữ nguyên (tên cũ = same behavior).
        for k in ["logFilter", "clipboard", "lockscreen", "patchEnforcement"] {
            assert_eq!(v2[k], serde_json::json!(false), "key {k}");
        }
        assert_eq!(v2["target"], "seb");
    }

    /// Roundtrip settings `envTarget` qua lớp IPC, không cần cửa sổ: ghi
    /// settings.json → `env_status`/`get_env_log_directory`/`scan_and_clean_*`
    /// dispatch theo target đã lưu (design §1.2 + §4).
    #[test]
    fn settings_env_target_roundtrips_through_ipc() {
        let _lock = lock_disk();
        let _g = AppdataGuard::new("roundtrip");

        write_settings(r#"{"envTarget":"sva"}"#);
        let s = env_status();
        assert_eq!(s["target"], "sva", "settings.envTarget must drive IPC target");
        // T13 (đóng design §7 #4 theo T12 §1 #4): SVA logDir =
        // `%LOCALAPPDATA%\SVA` (INFERRED) khi thư mục tồn tại, ngược lại null —
        // so với cùng nguồn, không hardcode (máy-dependent nhưng nhất quán).
        let sva_dir = log_cleaner::default_dir_for(EnvTarget::Sva);
        let sva_dir_json =
            serde_json::json!(sva_dir.as_ref().map(|p| p.to_string_lossy().to_string()));
        assert_eq!(s["logDir"], sva_dir_json, "SVA logDir must follow default_dir_for");
        assert_eq!(
            get_env_log_directory(),
            sva_dir.as_ref().map(|p| p.to_string_lossy().to_string())
        );
        // Clean: không thư mục ⇒ E_NO_TARGET; có thư mục ⇒ Ok — nhưng chỉ gọi
        // thật khi KHÔNG có file `runtime.log*` (test không đụng dữ liệu live
        // của phiên SVA đang chạy — dọn là việc của engine, không của test).
        match &sva_dir {
            None => assert_eq!(scan_and_clean_env_logs(), Err("E_NO_TARGET".to_string())),
            Some(d) => {
                let cleanable = std::fs::read_dir(d)
                    .map(|rd| {
                        rd.flatten().any(|e| {
                            e.file_name()
                                .to_string_lossy()
                                .starts_with("runtime.log")
                        })
                    })
                    .unwrap_or(false);
                if !cleanable {
                    assert_eq!(scan_and_clean_env_logs(), Ok(0));
                    assert_eq!(scan_and_clean_seb_logs(None), Ok(0));
                }
            }
        }

        write_settings(r#"{"envTarget":"seb"}"#);
        let s2 = env_status();
        assert_eq!(s2["target"], "seb");
        // SEB: logDir giữ nguyên đường dẫn cũ (zero regression).
        assert_eq!(
            s2["logDir"],
            serde_json::json!(
                log_cleaner::default_dir().map(|p| p.to_string_lossy().to_string())
            )
        );
        assert_eq!(get_env_log_directory(), get_seb_log_directory());
        // Alias đồng nhất trên cả hai target.
        assert_eq!(seb_status(), env_status());
    }

    /// Alias desktop: cùng body — không có phiên ⇒ cả hai tên cùng E_NO_TARGET.
    #[test]
    fn switch_desktop_alias_same_result() {
        let a = switch_to_env_desktop();
        let b = switch_to_seb_desktop();
        assert_eq!(a, b, "switch_to_seb_desktop must be a thin alias");
        assert_eq!(a, Err("E_NO_TARGET".to_string()));
    }

    /// T14: monitor start/stop/start idempotent (R4) — start×2 ≡ ×1, stop khi
    /// chưa start là no-op không lỗi; status trung thực (running/interval/target),
    /// không giá trị nào làm bộ (R5).
    #[test]
    fn log_cleaner_monitor_start_stop_idempotent() {
        let _lock = lock_disk();
        let _g = AppdataGuard::new("logmon");
        write_settings(r#"{"envTarget":"sva"}"#);

        // Chưa start ⇒ dừng; stop khi chưa start = no-op, không lỗi (R4).
        stop_env_log_cleaner_monitor();
        let s0 = get_env_log_cleaner_status();
        assert_eq!(s0["running"], serde_json::json!(false));
        assert_eq!(s0["target"], "sva");
        assert_eq!(
            s0["intervalMs"],
            serde_json::json!(settings::TUNING.log_cleaner_cycle_ms)
        );

        // start ×2 ≡ ×1: trạng thái sau hai lần start giống hệt sau một lần.
        start_env_log_cleaner_monitor().expect("start");
        let s1 = get_env_log_cleaner_status();
        start_env_log_cleaner_monitor().expect("start again");
        let s2 = get_env_log_cleaner_status();
        assert_eq!(s1, s2, "start x2 must equal start x1 (R4)");
        assert_eq!(s1["running"], serde_json::json!(true));
        assert_eq!(s1["target"], "sva");

        // stop ×2 ≡ ×1.
        stop_env_log_cleaner_monitor();
        stop_env_log_cleaner_monitor();
        assert_eq!(
            get_env_log_cleaner_status()["running"],
            serde_json::json!(false)
        );

        // start/stop/start ⇒ bật lại được, status vẫn trung thực.
        start_env_log_cleaner_monitor().expect("restart");
        assert_eq!(
            get_env_log_cleaner_status()["running"],
            serde_json::json!(true)
        );
        stop_env_log_cleaner_monitor();
        assert_eq!(
            get_env_log_cleaner_status()["running"],
            serde_json::json!(false)
        );
    }

    /// T14: alias tên legacy — cùng body, cùng shape với tên trung tính
    /// (design §4: "old name = alias to same fn").
    #[test]
    fn log_cleaner_monitor_alias_same_status() {
        let _lock = lock_disk();
        let _g = AppdataGuard::new("logmon_alias");
        write_settings(r#"{"envTarget":"seb"}"#);

        // Cùng trạng thái trước khi start.
        assert_eq!(get_seb_log_cleaner_status(None), get_env_log_cleaner_status());

        // Start qua alias ⇒ status mới vẫn giống nhau trên cả hai tên.
        start_seb_log_cleaner_monitor().expect("start alias");
        assert_eq!(get_seb_log_cleaner_status(None), get_env_log_cleaner_status());
        assert_eq!(
            get_env_log_cleaner_status()["running"],
            serde_json::json!(true)
        );

        // Stop trung tính, kiểm tra bằng alias; stop alias lần nữa = no-op.
        stop_env_log_cleaner_monitor();
        assert_eq!(
            get_seb_log_cleaner_status(None)["running"],
            serde_json::json!(false)
        );
        stop_seb_log_cleaner_monitor();
        assert_eq!(get_seb_log_cleaner_status(None), get_env_log_cleaner_status());
    }

    /// T15: đường lỗi không có ảnh / không có cửa sổ / ảnh hỏng — không đụng
    /// clipboard, không gửi phím (closure panic nếu bị gọi), lý do trung thực.
    #[test]
    fn chatgpt_send_errors_without_capture_or_window() {
        // Không capture ⇒ early-return; mọi side effect phải KHÔNG chạy.
        let v = chatgpt_send_body(
            None,
            |_| panic!("convert must not run without capture"),
            || panic!("window must not open without capture"),
            |_| panic!("clipboard must not be touched without capture"),
            |_| panic!("paste must not run without capture"),
        );
        assert_eq!(v, serde_json::json!({ "ok": false, "reason": "no_capture" }));

        // Có ảnh nhưng không mở/focus được cửa sổ ⇒ lỗi; clipboard không đụng.
        let png = hepi_core::capture::encode_png(&[255u8, 0, 0, 255], 1, 1).expect("tiny png");
        let url = format!("data:image/png;base64,{}", base64(&png));
        let v2 = chatgpt_send_body(
            Some(&url),
            |u| clipboard_image::png_data_url_to_dib(u).map_err(|e| e.code().to_string()),
            || Err("E_NO_TARGET".to_string()),
            |_| panic!("clipboard must not be touched when window is missing"),
            |_| panic!("paste must not run when window is missing"),
        );
        assert_eq!(v2, serde_json::json!({ "ok": false, "reason": "E_NO_TARGET" }));

        // Ảnh rác ⇒ lỗi convert, chưa từng tới bước cửa sổ.
        let v3 = chatgpt_send_body(
            Some("data:image/png;base64,not-png"),
            |u| clipboard_image::png_data_url_to_dib(u).map_err(|e| e.code().to_string()),
            || panic!("window must not open on bad image"),
            |_| panic!("clipboard must not be touched on bad image"),
            |_| panic!("paste must not run on bad image"),
        );
        assert_eq!(v3, serde_json::json!({ "ok": false, "reason": "E_STATE" }));
    }

    // ==== T9 — PARTIAL #68-#72/#75: stop phải DỪNG thật ========================

    /// MonitorCell: start/stop/generation — vòng lặp sống theo thế hệ, stop
    /// làm `alive(gen)` false ngay, start sau stop sinh thế hệ mới; start×2
    /// không sinh vòng thứ hai (R4).
    #[test]
    fn monitor_cell_generation_stops_loop() {
        let m = MonitorCell::new();
        assert!(!m.running(), "new cell starts stopped");

        let g1 = m.start().expect("first start must yield a generation");
        assert!(m.running());
        assert!(m.alive(g1), "running cell must be alive for its generation");

        // R4: start×2 ≡ ×1 — không thế hệ mới, không vòng thứ hai.
        assert_eq!(m.start(), None, "second start must be a no-op (R4)");
        assert_eq!(m.generation(), g1, "idempotent start must not bump generation");

        // Stop thật: cờ tắt + vòng thế hệ g1 không còn sống (đây là thứ
        // stop_* trước đây không làm được — PARITY #68/#70/#71/#75).
        assert!(m.stop(), "running → stopped returns true");
        assert!(!m.running());
        assert!(!m.alive(g1), "stopped cell must kill its loop generation");
        assert!(!m.stop(), "stop when already stopped = no-op, false (R4)");

        // Start sau stop ⇒ thế hệ mới — vòng cũ (g1) đã chết, không trùng.
        let g2 = m.start().expect("restart must yield a new generation");
        assert_ne!(g2, g1, "restart must be a new generation");
        assert!(m.alive(g2));
        assert!(!m.alive(g1), "old generation must stay dead after restart");
        m.stop();
    }

    /// #68/#70/#71 — ba monitor engine: stop thật dừng vòng lặp (generation
    /// quan sát được), start/stop idempotent; + proof thread thoát thật cho
    /// `engine_monitor_loop` (join trả về = vòng lặp đã đọc stop và thoát).
    /// Settings `envTarget=sva` ⇒ vòng skip reconcile (guard design §3 #11),
    /// không đụng engine thật trong test.
    #[test]
    fn engine_monitors_honor_stop() {
        let _lock = lock_disk();
        let _g = AppdataGuard::new("t9_engine_mon");
        write_settings(r#"{"envTarget":"sva"}"#);

        // #71 log-filter: start → stop → restart, quan sát generation.
        start_log_filter_monitor().expect("start");
        let g1 = LOG_FILTER_MONITOR.generation();
        assert!(LOG_FILTER_MONITOR.running());
        start_log_filter_monitor().expect("start x2");
        assert_eq!(LOG_FILTER_MONITOR.generation(), g1, "R4: start x2 = x1");
        stop_log_filter_monitor();
        assert!(!LOG_FILTER_MONITOR.running(), "stop_log_filter must stop (#71)");
        assert!(
            !LOG_FILTER_MONITOR.alive(g1),
            "loop generation must observe stop (#71)"
        );
        start_log_filter_monitor().expect("restart");
        assert_ne!(
            LOG_FILTER_MONITOR.generation(),
            g1,
            "restart must spawn a new generation"
        );
        stop_log_filter_monitor();

        // #68 clipboard — spawn THẬT vòng lặp, stop, join: thread thoát bằng
        // chứng (nếu stop không hoạt động, join treo ⇒ test fail).
        let gc = CLIPBOARD_MONITOR.start().expect("clipboard start");
        let h = std::thread::spawn(move || {
            engine_monitor_loop(&CLIPBOARD_MONITOR, gc, hepi_core::clipboard_bypass::apply_now)
        });
        CLIPBOARD_MONITOR.stop();
        assert!(!CLIPBOARD_MONITOR.alive(gc), "stop must kill clipboard loop (#68)");
        h.join().expect("clipboard loop must exit after stop (#68)");

        // #70 lockscreen — cờ + thế hệ (vòng dùng chung engine_monitor_loop
        // đã chứng minh thoát ở trên).
        start_lockscreen_bypass_monitor().expect("start");
        let gl = LOCKSCREEN_MONITOR.generation();
        stop_lockscreen_bypass_monitor();
        assert!(!LOCKSCREEN_MONITOR.running(), "stop_lockscreen must stop (#70)");
        assert!(!LOCKSCREEN_MONITOR.alive(gl), "lockscreen generation observes stop (#70)");
        start_lockscreen_bypass_monitor().expect("restart");
        assert_ne!(LOCKSCREEN_MONITOR.generation(), gl);
        stop_lockscreen_bypass_monitor();

        // R4: stop khi chưa start = no-op, không lỗi.
        assert!(!LOG_FILTER_MONITOR.running());
        stop_log_filter_monitor();
        stop_clipboard_bypass_monitor();
        stop_lockscreen_bypass_monitor();
    }

    /// #75 — WDA monitor: stop thật (generation), `processNames` được nhận và
    /// lưu (#67); vòng lặp thật thoát sau stop (join bằng chứng).
    #[test]
    fn wda_monitor_stops_and_honors_process_names() {
        let _lock = lock_disk();
        let _g = AppdataGuard::new("t9_wda");
        write_settings(r#"{"envTarget":"sva"}"#);

        wda_monitor_stop();
        let g0 = WDA_MONITOR.generation();
        assert!(!WDA_MONITOR.running());

        // #67: nhận processNames — lưu làm override cho mọi chu kỳ.
        let g1 = wda_monitor_start(Some(vec!["not_running_xyz.exe".into()]))
            .expect("first start must yield a generation");
        assert_ne!(g1, g0);
        assert_eq!(
            *WDA_PROCESS_NAMES.lock().unwrap_or_else(|p| p.into_inner()),
            Some(vec!["not_running_xyz.exe".to_string()]),
            "processNames from #67 must be stored"
        );
        // R4 idempotent: start×2 không sinh vòng thứ hai — nhưng danh sách
        // mới vẫn được ghi (legacy restart với tên khác phải có hiệu lực).
        assert_eq!(
            wda_monitor_start(Some(vec!["other_xyz.exe".into()])),
            None,
            "second start must be a no-op (R4)"
        );
        assert_eq!(
            *WDA_PROCESS_NAMES.lock().unwrap_or_else(|p| p.into_inner()),
            Some(vec!["other_xyz.exe".to_string()])
        );

        // Spawn vòng thật với thế hệ g1 → stop → join: thread thoát thật
        // (trước đây vòng start không đọc cờ nào — không bao giờ thoát).
        let arc = std::sync::Arc::new(std::sync::Mutex::new(Settings::load_or_default(None)));
        let h = std::thread::spawn({
            let arc = std::sync::Arc::clone(&arc);
            move || wda_monitor_loop(arc, g1)
        });
        wda_monitor_stop();
        assert!(!WDA_MONITOR.alive(g1), "stop must kill WDA loop generation (#75)");
        h.join().expect("WDA loop must exit after stop (#75)");

        // Restart không danh sách ⇒ quay về fallback settings.selected_programs.
        let g2 = wda_monitor_start(None).expect("restart");
        assert_ne!(g2, g1, "restart must be a new generation");
        assert_eq!(
            *WDA_PROCESS_NAMES.lock().unwrap_or_else(|p| p.into_inner()),
            None,
            "None ⇒ loop falls back to settings.selected_programs (old form)"
        );
        wda_monitor_stop();
        assert!(!WDA_MONITOR.running());
    }

    /// #58/#69 + #61/#72 — kiosk & patch-enforcement: mặc định chạy (vòng
    /// always-on trong runtime.rs), stop TẮT cờ mà vòng đọc, start bật lại
    /// với generation mới; stop_kiosk giữ nguyên rollback_all như cũ.
    #[test]
    fn kiosk_and_patch_monitor_toggle_real_flags() {
        let _lock = lock_disk();

        // #58/#61: đang chạy từ boot (started()).
        assert!(kiosk_monitor_running(), "kiosk monitor runs from boot (#58)");
        assert!(patch_enforcement_monitor_running(), "enforcement runs from boot (#61)");
        let gk = KIOSK_MONITOR.generation();
        let gp = PATCH_ENFORCEMENT_MONITOR.generation();

        // #69: stop thật — runtime.rs ngưng companion/desktop-switch.
        stop_kiosk_monitor();
        assert!(!kiosk_monitor_running(), "stop_kiosk must stop (#69)");
        stop_kiosk_monitor(); // idempotent, không lỗi
        assert!(!kiosk_monitor_running());

        // #72: stop thật — runtime.rs ngưng áp patch ở chu kỳ kế tiếp.
        stop_patch_enforcement_monitor();
        assert!(!patch_enforcement_monitor_running(), "stop_patch must stop (#72)");
        stop_patch_enforcement_monitor();

        // Start lại — không sinh vòng nào (runtime loop đã chạy), chỉ bật cờ;
        // generation vẫn tăng để quan sát được thay đổi trạng thái.
        start_kiosk_monitor().expect("restart kiosk");
        assert!(kiosk_monitor_running());
        assert_ne!(KIOSK_MONITOR.generation(), gk, "restart must bump generation");
        start_patch_enforcement_monitor().expect("restart patch");
        assert!(patch_enforcement_monitor_running());
        assert_ne!(
            PATCH_ENFORCEMENT_MONITOR.generation(),
            gp,
            "restart must bump generation"
        );
        // start×2 ≡ ×1 (R4).
        start_kiosk_monitor().expect("start x2");
        assert_eq!(KIOSK_MONITOR.generation(), gk + 1, "R4: start x2 must not bump again");
    }

    // ==== T9 — param legacy: destination / processNames / request ==============

    /// #40 — `destination` được HONOR: truyền đích thì dọn đúng đích đó;
    /// đích không tồn tại ⇒ E_NO_TARGET (không báo dọn thành công khi không
    /// dọn gì — R5); không truyền ⇒ đường alias cũ (kiểm ở test khác).
    #[test]
    fn scan_and_clean_honors_destination_param() {
        let _lock = lock_disk();
        let _g = AppdataGuard::new("t9_dest");
        write_settings(r#"{"envTarget":"seb"}"#);

        let dir = std::env::temp_dir().join(format!("hepi_t9_dest_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dest dir");
        let file = dir.join("client.log");
        std::fs::write(&file, "hello\nClipboard bypass engaged\nbye\n").expect("write log");

        // Dọn đúng thư mục truyền vào: 1 file đổi nội dung (marker biến mất).
        let dest = dir.to_string_lossy().to_string();
        assert_eq!(scan_and_clean_seb_logs(Some(dest.clone())), Ok(1));
        let content = std::fs::read_to_string(&file).expect("read cleaned");
        assert!(content.contains("hello"), "non-marker lines survive");
        assert!(!content.contains("Clipboard"), "marker line must be gone");
        // File sạch lần hai ⇒ không còn gì để đổi — không lỗi, không làm bộ.
        assert_eq!(scan_and_clean_seb_logs(Some(dest.clone())), Ok(0));

        // Đích không tồn tại ⇒ E_NO_TARGET.
        let missing = dir.join("nope").to_string_lossy().to_string();
        assert_eq!(
            scan_and_clean_seb_logs(Some(missing)),
            Err("E_NO_TARGET".to_string())
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #28 — `destination` echo trong status: `logDir` trỏ đúng đích mà
    /// `scan_and_clean_seb_logs` sẽ dọn; không truyền ⇒ null + alias đồng
    /// nhất với tên trung tính.
    #[test]
    fn log_cleaner_status_honors_destination_param() {
        let _lock = lock_disk();
        let _g = AppdataGuard::new("t9_dest_status");
        write_settings(r#"{"envTarget":"seb"}"#);

        let d = "C:\\temp\\some_log_dir".to_string();
        let with = get_seb_log_cleaner_status(Some(d.clone()));
        assert_eq!(with["destination"], serde_json::json!(d), "destination echoed (#28)");
        assert_eq!(with["logDir"], serde_json::json!(d), "logDir follows destination (#28)");
        assert_eq!(with["target"], serde_json::json!("seb"));
        assert!(with.get("running").is_some());
        assert!(with.get("intervalMs").is_some());

        // Không truyền ⇒ null, giống hệt tên trung tính (alias #28).
        let without = get_seb_log_cleaner_status(None);
        assert_eq!(without["destination"], serde_json::Value::Null);
        assert_eq!(without, get_env_log_cleaner_status(), "alias with no param");

        // Khoảng trắng ⇒ coi như không truyền (không nhận "giả").
        let blank = get_seb_log_cleaner_status(Some("   ".to_string()));
        assert_eq!(blank, without, "blank destination = no destination");
    }

    /// #1 — hai form tham số legacy `{request:{...}}` và phẳng
    /// `source,name,version` phải cho kết quả giống hệt nhau; form phẳng có
    /// giá trị thì thắng, thiếu mới lấy từ request.
    #[test]
    fn identity_args_request_and_flat_forms_equal() {
        let req = serde_json::json!({
            "source": "vis.bin",
            "name": "win11",
            "version": "9.9.9"
        });

        // Form request ≡ form phẳng.
        let via_request = identity_args(Some(&req), None, None, None);
        let via_flat = identity_args(
            None,
            Some("vis.bin".to_string()),
            Some("win11".to_string()),
            Some("9.9.9".to_string()),
        );
        assert_eq!(via_request, via_flat, "two legacy forms must be equal");

        // Form phẳng có giá trị ⇒ thắng; khoá trống ⇒ lấy từ request.
        let mixed = identity_args(Some(&req), Some("flat.bin".to_string()), None, None);
        assert_eq!(mixed.0, "flat.bin", "flat value wins");
        assert_eq!(mixed.1, "win11", "empty field falls back to request");
        assert_eq!(mixed.2, "9.9.9", "empty field falls back to request");

        // Không có gì ⇒ rỗng — không bịa giá trị (R5).
        assert_eq!(
            identity_args(None, None, None, None),
            (String::new(), String::new(), String::new())
        );
    }

    // ==== T9 — settings-backed setters (#2/#45) + trạng thái ====================

    /// #2 — lifecycle merge chỉ đụng đúng hai khoá quan sát được
    /// (`launchAtStartup`, `keepRunningInTray`), top-level thắng khoá trong
    /// `settings`; mọi khoá khác nguyên vẹn.
    #[test]
    fn lifecycle_merge_touches_only_two_fields() {
        let base = Settings::load_or_default(None);
        let before = serde_json::to_value(&base).expect("serialize base");

        let merged = lifecycle_merge(
            base.clone(),
            LifecyclePatch {
                launch_at_startup: Some(true),
                keep_running_in_tray: Some(false),
            },
            None,
        );
        assert_eq!(merged.launch_at_startup, true, "launchAtStartup applied (#2)");
        assert_eq!(merged.keep_running_in_tray, false, "keepRunningInTray applied (#2)");

        // Đúng hai khoá đổi giá trị — không khoá nào khác bị đụng tới.
        let after = serde_json::to_value(&merged).expect("serialize merged");
        let b = before.as_object().expect("settings object");
        let a = after.as_object().expect("settings object");
        let diff: Vec<&String> = b
            .keys()
            .filter(|k| b.get(*k) != a.get(*k))
            .chain(a.keys().filter(|k| !b.contains_key(*k)))
            .collect();
        assert_eq!(diff.len(), 2, "exactly two lifecycle keys may change: {diff:?}");
        for k in &diff {
            assert!(
                *k == "launchAtStartup" || *k == "keepRunningInTray",
                "unexpected changed key: {k}"
            );
        }

        // Top-level keepRunningInTray thắng khoá trong settings object.
        let top = lifecycle_merge(
            base.clone(),
            LifecyclePatch {
                launch_at_startup: None,
                keep_running_in_tray: Some(false),
            },
            Some(true),
        );
        assert_eq!(top.keep_running_in_tray, true, "top-level tray wins (#2)");

        // Không patch ⇒ giữ nguyên.
        let none = lifecycle_merge(base.clone(), LifecyclePatch::default(), None);
        assert_eq!(
            serde_json::to_value(&none).unwrap(),
            before,
            "empty patch must be identity"
        );

        // #45 — chỉ seb_desktop_switch đổi, còn lại nguyên vẹn.
        let k = kiosk_allow_merge(base.clone(), true);
        assert_eq!(k.seb_desktop_switch, true, "#45 setter flips the flag");
        assert_eq!(k.launch_at_startup, base.launch_at_startup, "unrelated field untouched");
        assert_eq!(
            serde_json::to_value(&k).unwrap()["envTarget"],
            before["envTarget"],
            "unrelated field untouched"
        );
        assert_eq!(content_protection_merge(base.clone(), true).content_protection, true);
    }

    /// #24/#46 — set → get roundtrip; state luôn phản ánh giá trị đã ghi.
    #[test]
    fn program_detection_state_roundtrip() {
        let v = set_program_detection_state(true, Some("SafeExamBrowser.exe".to_string()));
        assert_eq!(v["active"], serde_json::json!(true));
        assert_eq!(v["program"], serde_json::json!("SafeExamBrowser.exe"));
        assert_eq!(get_program_detection_state(), v, "get must read what set wrote (#24)");

        let v2 = set_program_detection_state(false, None);
        assert_eq!(v2["active"], serde_json::json!(false));
        assert_eq!(v2["program"], serde_json::Value::Null);
        assert_eq!(get_program_detection_state(), v2);
    }

    // ==== T9 — trung thực E_UNSUPPORTED (#3/#7/.../#64/#66/#81/#83) ============

    /// Lệnh không có năng lực tương ứng ⇒ `E_UNSUPPORTED` thật, không bịa
    /// trạng thái (R5); #64 bind vào `audio::start()` thật (hôm nay trả
    /// E_UNSUPPORTED — IPC chuyển thẳng mã); #27 trả accelerator map RỖNG
    /// trung thực (rebuild không đăng ký accelerator nào).
    #[test]
    fn unsupported_commands_report_honest_error() {
        let u = || Err("E_UNSUPPORTED".to_string());
        // #3/#7/#54 — persistent region / region selector.
        assert_eq!(capture_persistent_region(), u(), "#3");
        assert_eq!(close_region_selector(), u(), "#7");
        assert_eq!(show_region_selector(), u(), "#54");
        // #33/#51/#52 — overlay + tray không tồn tại trong rebuild.
        assert_eq!(hide_persistent_overlay(), u(), "#33");
        assert_eq!(show_persistent_overlay(), u(), "#52");
        assert_eq!(hide_to_tray(), u(), "#35");
        assert_eq!(show_from_tray(), u(), "#51");
        // #57/#66/#83 — capture theo phím / typing / rebind shortcut.
        assert_eq!(start_key_hold_capture(), u(), "#57");
        assert_eq!(start_typing_text(), u(), "#66");
        assert_eq!(update_global_shortcuts(), u(), "#83");
        // #81 — ghost qua shortcut.
        assert_eq!(toggle_ghost_mode_with_shortcuts(), u(), "#81");
        // Lệnh có tham số legacy: vẫn nhận, cùng lỗi trung thực.
        assert_eq!(set_ghost_input_mode(Some(true)), u(), "#44");
        assert_eq!(hide_quiz_answer_overlay(Some(true)), u(), "#34");
        assert_eq!(select_question_number(Some(3)), u(), "#41");
        assert_eq!(
            show_quiz_answer_overlay(Some("A".into()), None, None, None, None, None),
            u(),
            "#53"
        );
        assert_eq!(
            start_quiz_answer_overlay_reposition(Some("A".into()), None, None, None),
            u(),
            "#62"
        );
        assert_eq!(get_quiz_answer_overlay_state(), u(), "#25");
        assert_eq!(get_quiz_answer_overlay_window_position(), u(), "#26");
        assert_eq!(reset_quiz_answer_overlay_position(), u(), "#39");

        // #64 — audio bind thật: engine hôm nay chưa hỗ trợ ⇒ IPC nói đúng.
        assert_eq!(
            start_system_audio_capture(),
            Err("E_UNSUPPORTED".to_string()),
            "#64 must surface the engine's real verdict, never fake Ok"
        );

        // #27 — không có accelerator nào được đăng ký ⇒ map rỗng, không bịa.
        assert_eq!(get_rust_shortcuts(), serde_json::json!({}));
    }

    // ==== T9 — trạng thái không cần cửa sổ (#47/#48) ============================

    /// #47 — sidekick active ⇒ suspend hotkey host (tất cả tắt), dừng ⇒
    /// khôi phục đúng giá trị trước đó; #48 — topmost keeper set/get.
    #[test]
    fn sidekick_and_topmost_state_roundtrip() {
        let before = desktop::hotkeys();

        assert!(set_sidekick_active(true), "#47 returns the new state");
        let suspended = desktop::hotkeys();
        assert!(
            !suspended.capture && !suspended.hover && !suspended.typing && !suspended.toggle,
            "sidekick active must suspend all host hotkeys (#47)"
        );

        assert!(!set_sidekick_active(false), "#47 resume returns new state (false)");
        let after = desktop::hotkeys();
        assert_eq!(after.capture, before.capture, "capture restored (#47)");
        assert_eq!(after.hover, before.hover, "hover restored (#47)");
        assert_eq!(after.typing, before.typing, "typing restored (#47)");
        assert_eq!(after.toggle, before.toggle, "toggle restored (#47)");

        // Dừng khi chưa suspend = no-op, không mất trạng thái (R4).
        set_sidekick_active(false);
        let again = desktop::hotkeys();
        assert_eq!(again.capture, before.capture, "double resume is a no-op");

        // #48 — setter trả đúng trạng thái đã đặt (mặc định bật — zero
        // regression với vòng cửa sổ cũ).
        assert!(crate::window_guard::topmost_keeper_enabled(), "default on");
        assert!(!set_topmost_keeper_enabled(false));
        assert!(!crate::window_guard::topmost_keeper_enabled());
        assert!(set_topmost_keeper_enabled(true), "restored default-on (#48)");

        // Shape {enabled, applied} cho nhóm cửa sổ — applied là predicate đọc
        // từ cửa sổ, không phải echo (R5).
        assert_eq!(
            window_toggle_state(true, false),
            serde_json::json!({ "enabled": true, "applied": false })
        );
    }

    /// #16/#20/#21/#22/#23/#31 — status getter shape `{running, enabled,
    /// intervalMs}`; `running` phải trùng CỜ THẬT của monitor tương ứng
    /// (không giá trị nào làm bộ — R5).
    #[test]
    fn monitor_status_getters_report_real_flags() {
        let _lock = lock_disk();
        let _g = AppdataGuard::new("t9_status");
        write_settings(r#"{"envTarget":"seb"}"#);

        let values = [
            get_log_filter_monitor_status(),
            get_clipboard_bypass_monitor_status(),
            get_lockscreen_bypass_monitor_status(),
            get_wda_monitor_status(),
            get_kiosk_monitor_status(),
            get_patch_enforcement_monitor_status(),
        ];
        let flags: [&MonitorCell; 6] = [
            &LOG_FILTER_MONITOR,
            &CLIPBOARD_MONITOR,
            &LOCKSCREEN_MONITOR,
            &WDA_MONITOR,
            &KIOSK_MONITOR,
            &PATCH_ENFORCEMENT_MONITOR,
        ];
        for (v, flag) in values.iter().zip(flags.iter()) {
            for key in ["running", "enabled", "intervalMs"] {
                assert!(v.get(key).is_some(), "missing key {key} in {v}");
            }
            assert_eq!(
                v["running"],
                serde_json::json!(flag.running()),
                "running must equal the real monitor flag (R5): {v}"
            );
            assert!(v["intervalMs"].as_u64().unwrap_or(0) > 0, "interval must be real");
        }
        // Kiosk/patch dùng chu kỳ process_monitor (vòng always-on).
        assert_eq!(
            get_kiosk_monitor_status()["intervalMs"],
            serde_json::json!(settings::TUNING.process_monitor_cycle_ms as u64)
        );
    }
}
