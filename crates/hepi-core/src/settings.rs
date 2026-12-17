use serde::{Deserialize, Serialize};

use crate::env::{is_seb3_name, EnvTarget};
use crate::sva;

/// §10 — mọi ngưỡng, cố định. AI thực thi không chọn.
pub struct Tuning {
    pub process_monitor_cycle_ms: u32,
    pub verify_cycle_ms: u64,
    pub remote_thread_timeout_ms: u32,
    pub patch_retry_max: u32,
    pub patch_retry_delay_ms: u64,
    pub verify_delay_ms: u64,
    pub session_end_empty_cycles: u8,
    pub version_check_ms: u64,
    pub diag_backoff_s: [u64; 3],
    /// Venice HTTP — connect và toàn bộ trao đổi.
    pub http_connect_timeout_ms: u32,
    pub http_timeout_ms: u32,
    /// T14 — chu kỳ dọn log định kỳ (monitor IPC + vòng lặp phiên đang chạy).
    /// §10 không quy định chu kỳ này; chọn 5 phút: đủ thưa để không spam I/O
    /// (mỗi chu kỳ đọc toàn bộ file log), đủ dày để log không tích tụ giữa
    /// hai phiên. R4: mỗi chu kỳ là một `clean_dir` độc lập, chạy lại vô hại.
    pub log_cleaner_cycle_ms: u64,
}

pub const TUNING: Tuning = Tuning {
    process_monitor_cycle_ms: 1000,
    verify_cycle_ms: 2000,
    remote_thread_timeout_ms: 3000,
    patch_retry_max: 5,
    patch_retry_delay_ms: 500,
    verify_delay_ms: 300,
    session_end_empty_cycles: 2,
    version_check_ms: 600_000,
    diag_backoff_s: [30, 120, 600],
    http_connect_timeout_ms: 10_000,
    http_timeout_ms: 30_000,
    log_cleaner_cycle_ms: 300_000,
};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Target môi trường (design §1.2). `None` = auto — khoá JSON `envTarget`,
    /// thiếu khoá trong settings cũ ⇒ `None` (§7 missing-key, không từ chối).
    /// 7 cờ `seb_*` bên dưới giữ nguyên như cờ engine chung (không nhân bản
    /// thành `sva_*` — hai nguồn sự thật sẽ mâu thuẫn).
    #[serde(default)]
    pub env_target: Option<EnvTarget>,
    pub content_protection: bool,
    pub wda_bypass: bool,
    pub seb_kiosk_bypass: bool,
    pub seb_desktop_switch: bool,
    pub seb_log_filter: bool,
    pub seb_patch_enforcement: bool,
    pub seb_clipboard_bypass: bool,
    pub seb_lockscreen_bypass: bool,
    pub seb_log_cleaner: bool,
    pub launch_at_startup: bool,
    pub keep_running_in_tray: bool,
    pub selected_programs: Vec<String>,
    pub target_processes: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // None = auto (chưa chọn) — env::resolve() phân giải sau [design §1.2].
            env_target: None,
            content_protection: true,
            wda_bypass: true,
            seb_kiosk_bypass: true,
            seb_desktop_switch: true,
            seb_log_filter: true,
            seb_patch_enforcement: true,
            seb_clipboard_bypass: true,
            seb_lockscreen_bypass: true,
            seb_log_cleaner: true,
            launch_at_startup: false,
            keep_running_in_tray: true,
            selected_programs: Vec::new(),
            // SEB 3.x (CefSharp): không còn seb.exe/xul.exe — cùng nguồn với
            // `env::EnvTarget::Seb.exe_set()` (một nguồn sự thật).
            target_processes: EnvTarget::Seb
                .exe_set()
                .iter()
                .map(|n| (*n).to_string())
                .collect(),
        }
    }
}

impl Settings {
    /// Đọc khoá sai kiểu ⇒ mặc định + log. Không bao giờ từ chối vì settings.
    ///
    /// Di trú `target_processes` theo target đã phân giải [design §1.2], thứ tự
    /// quy tắc quan trọng:
    /// 1. danh sách rỗng ⇒ tập mặc định của target đã phân giải;
    /// 2. đích `Sva` + còn tên SEB 3.x hoặc SEB 2.x cũ ⇒ thay bằng tập SVA;
    /// 3. đích `Seb` + còn tên SEB 2.x cũ ⇒ thay bằng tập SEB 3.x (hành vi cũ).
    pub fn load_or_default(raw: Option<&str>) -> Self {
        let mut s: Settings = raw
            .and_then(|r| serde_json::from_str(r).ok())
            .unwrap_or_default();
        let resolved = EnvTarget::resolve(s.env_target);
        if s.target_processes.is_empty() {
            s.target_processes = resolved
                .exe_set()
                .iter()
                .map(|n| (*n).to_string())
                .collect();
        } else if resolved == EnvTarget::Sva
            && s
                .target_processes
                .iter()
                .any(|n| is_seb3_name(n) || is_legacy_seb_name(n))
        {
            // Cấu hình còn tên SEB trong khi đích là SVA ⇒ giữ danh sách riêng
            // của người dùng không thể dùng được ⇒ thay bằng tập mặc định SVA
            // (mẫu của migrates_legacy_target_processes, design §1.2 quy tắc 2).
            s.target_processes = sva::DEFAULT_TARGET_EXES
                .iter()
                .map(|n| (*n).to_string())
                .collect();
        } else if s.target_processes.iter().any(|n| is_legacy_seb_name(n)) {
            // Cấu hình cũ (SEB 2.x) còn tên `seb.exe`/`xul.exe` ⇒ vô dụng với
            // SEB 3.x. Giữ danh sách riêng của người dùng không thể giữ được
            // ⇒ thay bằng danh sách SEB 3.x.
            s.target_processes = Settings::default().target_processes;
        }
        s
    }
}

/// Tên tiến trình của SEB **2.x** — không tồn tại trong SEB 3.x.
fn is_legacy_seb_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "seb.exe" | "xul.exe" | "seb_xulrunner.exe" | "seb_x64.exe" | "seb.exe.exe"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_target_processes() {
        let raw = r#"{"targetProcesses":["seb.exe","xul.exe"],"keepRunningInTray":false}"#;
        let s = Settings::load_or_default(Some(raw));
        assert_eq!(s.target_processes, Settings::default().target_processes);
        assert!(!s.keep_running_in_tray);
    }

    #[test]
    fn keeps_seb3_target_processes() {
        let raw = r#"{"targetProcesses":["SafeExamBrowser.Client.exe"]}"#;
        let s = Settings::load_or_default(Some(raw));
        assert_eq!(s.target_processes, vec!["SafeExamBrowser.Client.exe".to_string()]);
    }

    #[test]
    fn empty_falls_back_to_default() {
        let s = Settings::load_or_default(Some(r#"{"targetProcesses":[]}"#));
        assert_eq!(s.target_processes, Settings::default().target_processes);
    }

    // --- T4: envTarget + di trú (design §6.1) ---

    #[test]
    fn old_settings_without_env_target_loads() {
        // settings.json trước T4 — không có khoá envTarget ⇒ None (§7 missing-key).
        let raw = r#"{"sebKioskBypass":true,"targetProcesses":[],"keepRunningInTray":false}"#;
        let s = Settings::load_or_default(Some(raw));
        assert!(s.env_target.is_none());
        assert!(!s.keep_running_in_tray);
        assert!(s.seb_kiosk_bypass);
        // auto trên máy chưa cài SVA (CI) và trên máy cả hai target cùng cài
        // (thành kiến Seb, design §1.2) ⇒ tập SEB 3.x — không đổi so với cũ.
        assert_eq!(s.target_processes, Settings::default().target_processes);
    }

    #[test]
    fn sva_target_migrates_seb3_names() {
        let raw = r#"{"envTarget":"sva","targetProcesses":["SafeExamBrowser.Client.exe","CefSharp.BrowserSubprocess.exe"]}"#;
        let s = Settings::load_or_default(Some(raw));
        assert_eq!(s.env_target, Some(EnvTarget::Sva));
        let want: Vec<String> = sva::DEFAULT_TARGET_EXES.iter().map(|n| n.to_string()).collect();
        assert_eq!(s.target_processes, want);
    }

    #[test]
    fn sva_target_migrates_legacy_seb2_names() {
        let raw = r#"{"envTarget":"sva","targetProcesses":["seb.exe","xul.exe"]}"#;
        let s = Settings::load_or_default(Some(raw));
        let want: Vec<String> = sva::DEFAULT_TARGET_EXES.iter().map(|n| n.to_string()).collect();
        assert_eq!(s.target_processes, want);
    }

    #[test]
    fn sva_target_keeps_sva_names() {
        let stored = vec![
            "sva-runtime.exe".to_string(),
            "sva_browser_host.exe".to_string(),
            "sva-agent.exe".to_string(),
        ];
        let raw = format!(
            r#"{{"envTarget":"sva","targetProcesses":{}}}"#,
            serde_json::to_string(&stored).unwrap()
        );
        let s = Settings::load_or_default(Some(&raw));
        assert_eq!(s.target_processes, stored);
    }

    #[test]
    fn legacy_seb2_names_still_migrate_under_seb_target() {
        let raw = r#"{"envTarget":"seb","targetProcesses":["seb.exe","xul.exe"]}"#;
        let s = Settings::load_or_default(Some(raw));
        assert_eq!(s.env_target, Some(EnvTarget::Seb));
        assert_eq!(s.target_processes, Settings::default().target_processes);
    }

    #[test]
    fn seb_target_keeps_seb3_names_explicit() {
        let raw = r#"{"envTarget":"seb","targetProcesses":["SafeExamBrowser.Client.exe"]}"#;
        let s = Settings::load_or_default(Some(raw));
        assert_eq!(s.target_processes, vec!["SafeExamBrowser.Client.exe".to_string()]);
    }
}
