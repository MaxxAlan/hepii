//! §1 (design T3) — khái niệm target: `EnvTarget`, nhận diện, phân giải.
//!
//! `seb3.rs` / `sva.rs` là kho kiến thức riêng từng target; module này giữ mỗi
//! khái niệm đích + cách nhận diện + cách dispatch sang kiến thức (`exe_set`,
//! `process_names`). Không engine nào ở đây — T5 dispatch theo target.
//!
//! Thứ tự phân giải và thành kiến tương thích ngược theo design §1.2:
//! stored ⇒ máy bất định (cả hai target cài) ⇒ `detect()`.

use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_READ,
};

use crate::{log, process_monitor, sva, util};

/// Target môi trường hepi làm việc.
///
/// `Seb` = Safe Exam Browser 3.x (mặc định tương thích ngược), `Sva` =
/// SVA 0.7.8 (Secure Virtual App, Rust native — kiến thức trong `sva.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnvTarget {
    Seb,
    Sva,
}

/// Tập SEB 3.x — cùng nguồn với `settings::Settings::default()` (một nguồn
/// sự thật cho `target_processes` mặc định).
static SEB3_EXES: &[&str] = &[
    crate::seb3::CLIENT_EXE,
    crate::seb3::RUNTIME_EXE,
    crate::seb3::BROWSER_SUBPROCESS_EXE,
];

impl EnvTarget {
    /// Chuỗi trung tính cho JSON/IPC: `"seb"` | `"sva"`
    /// (khớp `serde(rename_all = "lowercase")`, §2 từ vựng).
    pub fn as_str(self) -> &'static str {
        match self {
            EnvTarget::Seb => "seb",
            EnvTarget::Sva => "sva",
        }
    }

    /// Nhận diện theo bằng chứng (design §1.1):
    /// - key registry `HKLM\SOFTWARE\SVA\Install` mở được ⇒ `Sva` [T1 §2.3, tier A];
    /// - key không tồn tại ⇒ `Seb` (kết luận chắc, chưa cài);
    /// - không đọc được key (bất định) ⇒ tín hiệu phụ là snapshot tiến trình
    ///   `sva-*` [T1 §1] — có ⇒ `Sva`, không ⇒ `Seb`.
    ///
    /// Chỉ đọc: không mạng, không chạy tiến trình SVA (T1 read-only, R2).
    pub fn detect() -> EnvTarget {
        let (target, source) = evidence();
        log::line("Env", &format!("target={} source={}", target.as_str(), source));
        target
    }

    /// Thứ tự phân giải (design §1.2, R8 — xác định, không đoán):
    /// 1. `stored` = `Some` ⇒ người dùng đã chọn, dùng luôn;
    /// 2. `stored` = `None` + cả hai target cùng cài (máy bất định) ⇒ `Seb`
    ///    (thành kiến tương thích ngược) + log `target=? source=auto`;
    /// 3. còn lại ⇒ `detect()`.
    ///
    /// Máy không cài gì ⇒ `Seb` ⇒ hành vi giống hệt trước đây (zero regression).
    pub fn resolve(stored: Option<EnvTarget>) -> EnvTarget {
        if let Some(t) = stored {
            return t;
        }
        let (detected, source) = evidence();
        if detected == EnvTarget::Sva && seb_installed() {
            log::line("Env", "target=? source=auto");
            return EnvTarget::Seb;
        }
        log::line("Env", &format!("target={} source={}", detected.as_str(), source));
        detected
    }

    /// Tập tên mặc định cho `settings.target_processes` (design §1.2).
    pub fn exe_set(self) -> &'static [&'static str] {
        match self {
            EnvTarget::Seb => SEB3_EXES,
            EnvTarget::Sva => sva::DEFAULT_TARGET_EXES,
        }
    }

    /// Tên tiến trình nạp vào `process_monitor::tick` (design §1.4).
    ///
    /// Khác `exe_set` ở SVA: thêm kill-list alias gạch nối — chỉ để *match*
    /// phòng vệ, không bao giờ là mục tiêu spawn/role [T1 §1, W310].
    /// `sva-service` không nằm trong tập phiên của cả hai [design §3 #10].
    pub fn process_names(self) -> &'static [&'static str] {
        match self {
            EnvTarget::Seb => SEB3_EXES,
            EnvTarget::Sva => sva::SESSION_MATCH_EXES,
        }
    }
}

/// Bằng chứng nhận diện, kèm nguồn để log (R9 một dòng ASCII).
fn evidence() -> (EnvTarget, &'static str) {
    match sva_install_registry() {
        Some(true) => (EnvTarget::Sva, "registry"),
        Some(false) => (EnvTarget::Seb, "registry"),
        None if sva_process_present() => (EnvTarget::Sva, "process"),
        None => (EnvTarget::Seb, "process"),
    }
}

/// `Some(true)` = mở được key (SVA đã cài), `Some(false)` = key không tồn tại
/// (chưa cài), `None` = không đọc được (bất định ⇒ dùng tín hiệu tiến trình).
fn sva_install_registry() -> Option<bool> {
    let sub = sva::REG_INSTALL.strip_prefix("HKLM\\").unwrap_or(sva::REG_INSTALL);
    let wide = util::to_wide(sub);
    unsafe {
        let mut key = Default::default();
        let rc = RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wide.as_ptr()), 0, KEY_READ, &mut key);
        if rc.ok().is_ok() {
            let _ = RegCloseKey(key);
            return Some(true);
        }
        if rc == ERROR_FILE_NOT_FOUND {
            return Some(false);
        }
        None
    }
}

/// Tín hiệu phụ: có tiến trình `sva-*` đang chạy không (T1 §1, chỉ đọc snapshot).
fn sva_process_present() -> bool {
    process_monitor::snapshot()
        .map(|list| list.iter().any(|(_, name)| is_sva_name(name)))
        .unwrap_or(false)
}

/// Máy có cài SEB không — cần cho thành kiến "cả hai cùng cài ⇒ Seb" (design
/// §1.2) nhưng design không nêu cách nhận diện SEB. Dùng thư mục cài mặc định
/// của SEB (`%ProgramFiles%\SafeExamBrowser`, layout Application/Configuration/
/// Reset/Service quan sát trực tiếp trên máy T4). Xem `docs/SVA-T4-NOTES.md`.
pub fn seb_installed() -> bool {
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(var) {
            if std::path::Path::new(&base).join("SafeExamBrowser").is_dir() {
                return true;
            }
        }
    }
    false
}

/// Tên tiến trình SVA (design §1.2 — theo mẫu `is_legacy_seb_name`): 6 exe
/// [T1 §1] + alias gạch nối kill-list (chỉ match) [T1 §1, W310] + tên legacy
/// `rseb-*` [T1 §1 `legacy-cleanup.ps1`:99-101] để cấu hình cũ tự di trú.
pub fn is_sva_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let base = lower.as_str();
    let stem = base.strip_suffix(".exe").unwrap_or(base);
    [
        sva::SERVICE_EXE,
        sva::LAUNCHER_EXE,
        sva::RUNTIME_EXE,
        sva::AGENT_EXE,
        sva::BROWSER_HOST_EXE,
        sva::RESET_EXE,
    ]
    .iter()
    .any(|exe| stem == exe.strip_suffix(".exe").unwrap_or(exe))
        || sva::KILL_LIST_ALIASES.iter().any(|alias| stem == *alias)
        || stem.starts_with("rseb-")
}

/// Tên tiến trình SEB **3.x** (design §1.2): `SafeExamBrowser.*` /
/// `CefSharp.BrowserSubprocess.exe`.
pub fn is_seb3_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("safeexambrowser.") || n == "cefsharp.browsersubprocess.exe"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_target_serde_lowercase() {
        assert_eq!(serde_json::to_string(&EnvTarget::Seb).unwrap(), "\"seb\"");
        assert_eq!(serde_json::to_string(&EnvTarget::Sva).unwrap(), "\"sva\"");
        let t: EnvTarget = serde_json::from_str("\"sva\"").unwrap();
        assert_eq!(t, EnvTarget::Sva);
        assert_eq!(t.as_str(), "sva");
    }

    #[test]
    fn resolve_prefers_stored_value() {
        // stored Some ⇒ không cần nhận diện, không nghi ngờ (design §1.2).
        assert_eq!(EnvTarget::resolve(Some(EnvTarget::Sva)), EnvTarget::Sva);
        assert_eq!(EnvTarget::resolve(Some(EnvTarget::Seb)), EnvTarget::Seb);
    }

    #[test]
    fn sva_session_set_excludes_service() {
        // Design §3 #10: sva-service session 0, sống qua mọi phiên ⇒ không nằm
        // trong tập phiên (tránh chặn nhận diện kết thúc phiên, §6.1).
        assert!(!EnvTarget::Sva.exe_set().contains(&sva::SERVICE_EXE));
        assert!(!EnvTarget::Sva.process_names().contains(&sva::SERVICE_EXE));
        assert!(EnvTarget::Sva.process_names().contains(&sva::RUNTIME_EXE));
        assert!(EnvTarget::Sva.process_names().contains(&sva::BROWSER_HOST_EXE));
        // Alias gạch nối chỉ trong tập match, không trong tập mặc định [T1 §1].
        assert!(EnvTarget::Sva.process_names().contains(&sva::KILL_LIST_ALIASES[0]));
        assert!(!EnvTarget::Sva.exe_set().contains(&sva::KILL_LIST_ALIASES[0]));
        // SEB giữ nguyên danh sách 3 exe như trước (zero regression).
        assert_eq!(EnvTarget::Seb.exe_set(), SEB3_EXES);
    }

    #[test]
    fn name_helpers_match_design_lists() {
        for n in [
            "sva-service.exe",
            "sva-runtime",
            "sva-agent.exe",
            "sva-launcher.exe",
            "sva_browser_host.exe",
            "sva-reset.exe",
            "sva-browser-host",
            "rseb-service",
            "rseb-reset.exe",
        ] {
            assert!(is_sva_name(n), "expected sva name: {n}");
        }
        assert!(!is_sva_name("SafeExamBrowser.Client.exe"));
        assert!(!is_sva_name("hepi.exe"));

        assert!(is_seb3_name("SafeExamBrowser.Client.exe"));
        assert!(is_seb3_name("SafeExamBrowser.exe"));
        assert!(is_seb3_name("cefsharp.browsersubprocess.exe"));
        assert!(!is_seb3_name("sva-runtime.exe"));
        assert!(!is_seb3_name("seb.exe")); // SEB 2.x không phải SEB 3
    }
}
