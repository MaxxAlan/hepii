//! Kiến thức về SVA 0.7.8 (Secure Virtual App) — target đích mới thay SEB 3.x.
//!
//! Khác SEB: SVA là bộ binary **Rust native** — không có assembly .NET/IL ⇒
//! pipeline `il_patch`/`dotnet` chết với target này [T2 §2]. Kiến thức ở đây
//! tương đương `seb3.rs`: hằng + `Role` + `exe_for`/`running`/`pid_of`.
//!
//! **Caveat Themida [T1 §0]:** cả 5 exe Rust (`sva-service`, `sva-runtime`,
//! `sva-agent`, `sva-launcher`, `sva-reset`) đều đóng gói Themida (section
//! `.themida` ~5–9 MB, raw 0; `.boot` giữ payload) ⇒ chuỗi on-disk gần như vô
//! dụng, import table thu hẹp còn một hàm mỗi DLL. Chỉ `cef\sva_browser_host.exe`
//! là PE bình thường. Không giả định patch theo chuỗi/PE sẽ chạy được trên các
//! exe này — chiến lược native ở task riêng (design §5).
//!
//! **Bẫy tên [T1 §1, W310]:** tiến trình CEF thật là `sva_browser_host.exe`
//! (**gạch dưới**); `sva-browser-host` (**gạch nối**) chỉ là alias kill-list
//! phòng vệ của script repair/remove, KHÔNG phải tiến trình — chỉ dùng để
//! *match*, không bao giờ làm mục tiêu spawn/role.
//!
//! Đánh dấu: **EVIDENCE** = dẫn chứng (§ = mục doc tương ứng);
//! **UNKNOWN** = chưa có bằng chứng — cố tình không khai hằng (R10/§0.4).
//!
//! Trích dẫn: `[T1 §x]` = `docs/SVA-RECON.md` (T1); `[T12 §x]` =
//! `docs/SVA-RECON-2.md` (T12 — deep read-only pass, cùng 11 UNKNOWN);
//! `dll:NNNN` = dòng trong strings dump `sva_browser_host.dll` như cách dẫn
//! của T12; `pe:NN` = dòng `pe_parse.clean.txt`.
//!
//! UNKNOWN treo lại sau T12 (không bịa giá trị, xem design §2.4):
//! - Tên desktop cách ly: discovery qua `desktop::desktop_of_pid()`, không const
//!   — T12 xác nhận tên **tạo lúc runtime**, phát hiện bằng EnumDesktopWindows
//!   [T12 §1 #2], không phải hằng build-time.
//! - Tên pipe service↔runtime↔agent: STILL-UNKNOWN [T12 §1 #8] (vai trò đã
//!   biết: "agent link" + "service link", nhưng không có `\\.\pipe\...` literal).
//! - Hop elevate của `sva-launcher`: STILL-UNKNOWN [T12 §1 #9].
//! - Tác giả `session-<pid>-<unix>.jsonl` (service vs runtime): STILL-UNKNOWN
//!   [T12 §1 #11].
//! - Quy tắc chọn `primary_pid`: PID cha của runtime/agent/browser STILL-UNKNOWN
//!   [T12 §1 #1] ⇒ tạm: pid thấp nhất trong {Runtime, Agent, Browser} — assert
//!   ở T6, không đoán.
//! - Đường `runtime.log` mới chỉ **INFERRED** [T12 §1 #4] — xem
//!   [`runtime_log_dir`], confirm live ở T6.
//!
//! Đã đóng bởi T12 (design §7): class cửa sổ (#3), `runtime.log` (#4, INFERRED),
//! clipboard (#5), lockdown (#6), reaction/filter (#7), `ImeLang` (#10).

use std::path::PathBuf;

// ---------------------------------------------------------------------------
// Tiến trình (EVIDENCE — T1 §1)
// ---------------------------------------------------------------------------

/// Windows service, sở hữu "lockdown" và trạng thái máy; LocalSystem,
/// AUTO_START, session 0 [T1 §1 `sc qc sva-service` live].
pub const SERVICE_EXE: &str = "sva-service.exe";
/// Tên service (đăng ký trong SCM) [T1 §1].
pub const SERVICE_NAME: &str = "sva-service";
/// Tên hiển thị của service [T1 §1, `sva-service.exe.txt`:327768].
pub const SERVICE_DISPLAY_NAME: &str = "SVA service";

/// Vào session cho người dùng, chạy từ shortcut [T1 §1].
pub const LAUNCHER_EXE: &str = "sva-launcher.exe";
/// Điều phối phiên: nói chuyện với service, lấy config, khởi động agent,
/// đóng tiến trình bị từ chối; không elevate [T1 §1 report `process.exe`].
pub const RUNTIME_EXE: &str = "sva-runtime.exe";
/// Chạy phiên trên desktop cách ly, điều khiển window/foreground [T1 §1
/// `starting the agent session agent=… kiosk_desktop=true`].
pub const AGENT_EXE: &str = "sva-agent.exe";
/// Host CEF 154 — cửa sổ bài thi. **Gạch dưới** (bẫy tên W310) [T1 §1
/// audit `image=sva_browser_host.exe`].
pub const BROWSER_HOST_EXE: &str = "sva_browser_host.exe";
/// CLI recovery/repair, yêu cầu SYSTEM [T1 §1, `SVA-remove.ps1`:277-279].
pub const RESET_EXE: &str = "sva-reset.exe";

/// Alias kill-list **gạch nối** — không phải tiến trình; chỉ để match phòng vệ
/// [T1 §1 `SVA-repair.ps1`:84-86, W310]. Không bao giờ là mục tiêu spawn/role.
pub const KILL_LIST_ALIASES: &[&str] = &["sva-browser-host"];

/// Tên legacy SVA 2.x (rseb-*) — chỉ cho di trú `is_sva_name`, không có `Role`
/// [T1 §1 `legacy-cleanup.ps1`:99-101, `SVA-remove.ps1`:381].
pub const LEGACY_RSEB_NAMES: &[&str] = &["rseb-service", "rseb-reset"];

/// Tập tên mặc định cho `settings.target_processes` khi target = Sva
/// (design §1.2). Chỉ tiến trình **phiên**; `sva-service` LOẠI — session 0,
/// AUTO_START, sống qua mọi phiên ⇒ giữ nó sẽ chặn nhận diện kết thúc phiên
/// [T1 §1, design §3 #10].
pub const DEFAULT_TARGET_EXES: &[&str] =
    &[RUNTIME_EXE, AGENT_EXE, BROWSER_HOST_EXE, LAUNCHER_EXE];

/// Tập *match* cho `process_monitor`: tập mặc định + alias gạch nối (chỉ
/// match phòng vệ) [T1 §1 W310].
pub const SESSION_MATCH_EXES: &[&str] = &[
    RUNTIME_EXE,
    AGENT_EXE,
    BROWSER_HOST_EXE,
    LAUNCHER_EXE,
    KILL_LIST_ALIASES[0],
];

// ---------------------------------------------------------------------------
// Đường dẫn dữ liệu (EVIDENCE — T1 §2)
// ---------------------------------------------------------------------------

/// `%ProgramData%\SVA` — cây dữ liệu chính, quan sát live [T1 §2.1].
/// (Giá trị observed: `C:\ProgramData\SVA`; R2: chỉ đọc ngoài phần design §6.7
/// sở hữu.)
pub const DATA_DIR: &str = r"C:\ProgramData\SVA";
/// `DATA_DIR\audit` — audit hash-chained [T1 §2.1].
pub const AUDIT_DIR: &str = r"C:\ProgramData\SVA\audit";
/// `audit\service-audit.jsonl` — ACL chỉ SYSTEM+Administrators; hepi đọc ⇒
/// ACCESS DENIED ⇒ phải kỳ vọng `E_ACCESS` (R6 degrade, §8) [T1 §2.1 icacls live].
pub const SERVICE_AUDIT: &str = r"audit\service-audit.jsonl";
/// `audit\session-<pid>-<unix>.jsonl` (+ đuôi `.head`/`.tmp`/`.writer`;
/// `.head` đọc được) [T1 §2.1, §6.11].
pub const SESSION_AUDIT_GLOB: &str = r"audit\session-<pid>-<unix>.jsonl";
/// `%LOCALAPPDATA%\SVA\Reports` — báo cáo outbound do user sở hữu, hepi đọc
/// được ⇒ nguồn log/trạng thái SVA chính [T1 §2.1]. Biến runtime, không hardcode.
pub fn reports_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var("LOCALAPPDATA").ok()?).join("SVA").join("Reports"))
}
/// `DATA_DIR\install-log` — log cài đặt + `defender-exclusion.txt` [T1 §2.1].
pub const INSTALL_LOG_DIR: &str = r"C:\ProgramData\SVA\install-log";
/// `DATA_DIR\repair-log.txt` — mọi dòng `SVA-repair.ps1` append vào đây
/// [T1 §2.1, `SVA-repair.ps1`:28-37].
pub const REPAIR_LOG: &str = r"C:\ProgramData\SVA\repair-log.txt";
/// `%ProgramData%\rseb-recovery-v1` — snapshot/phục hồi, ACL SYSTEM-only ⇒
/// hepi chỉ đọc, chạm vào = `E_ACCESS` [T1 §2.2].
pub const RECOVERY_STORE: &str = r"C:\ProgramData\rseb-recovery-v1";

/// `%LOCALAPPDATA%\SVA` — thư mục chứa `runtime.log` của SVA. **INFERRED**
/// [T12 §1 #4]: chuỗi `"runtime.log"` xếp cạnh tên file định danh máy
/// (`machine-id`, `c2.bin`… `dll:3050`) và đuôi rotation `".pending"`
/// (`dll:3027`); sau phiên, live-search toàn `%LOCALAPPDATA%`/`%TEMP%`/
/// `%USERPROFILE%` = 0 hit ⇒ file bị xoá khi đuôi đã nhúng vào report.
/// Path quan sát trực tiếp là việc của T6 — chưa thấy file trên đĩa.
pub fn runtime_log_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var("LOCALAPPDATA").ok()?).join("SVA"))
}

/// Tên file log phiên của SVA [T12 §1 #4, `dll:3050`; report
/// `logs[0].name = "runtime.log"` tier A].
pub const RUNTIME_LOG_NAME: &str = "runtime.log";
/// Đuôi rotation của `runtime.log` [T12 §1 #4, `dll:3027`] — remnant trên đĩa
/// thường mang tên `runtime.log.pending`.
pub const RUNTIME_LOG_PENDING_SUFFIX: &str = ".pending";

// UNKNOWN treo lại — cố tình KHÔNG có hằng (không bịa, R10/§0.4):
// - `RECOVER_LOG_078`: bản 0.7.8 của `%ProgramData%\rseb\recover-service.log`
//   (legacy) chưa xác định [T1 §2.1].
// - `runtime.log` mới là INFERRED [T12 §1 #4] — xem `runtime_log_dir()` phía
//   trên; T6 confirm trước khi coi là EVIDENCE đầy đủ.
//   `log_cleaner::default_dir_for(Sva)` giờ trả thư mục này (T13), dọn giới
//   hạn file `runtime.log*` — xem `log_cleaner::clean_dir_for`.

// ---------------------------------------------------------------------------
// Cửa sổ (EVIDENCE — T12 §1 #3)
// ---------------------------------------------------------------------------

/// Class cửa sổ bài thi [T12 §1 #3: `dll:2414` (W string), cạnh chuỗi
/// `"exam window created"` `dll:2415`] — đóng design §7 #3 (trước T1 presumed
/// `Chrome_WidgetWin_1`, nay có giá trị thật).
pub const EXAM_WINDOW_CLASS: &str = "RsebExamWindow";
/// Class thanh trạng thái phiên [T12 §1 #3: `dll:3010`,
/// `"RegisterClassW(rseb_status_bar)"` `dll:3082`, `"SetTimer(rseb_status_bar)"`
/// `dll:3016`].
pub const STATUS_BAR_CLASS: &str = "rseb_status_bar";
/// Title của thanh trạng thái [T12 §1 #3, `dll:3015`].
pub const STATUS_BAR_TITLE: &str = "SVA session bar";
/// Class hộp thoại Wi-Fi của session bar [T12 §1 #3: `dll:3032`, cùng cụm
/// dialog `"Wi-Fi:"` / `"Passphrase (8-63 characters):"` `dll:3033-3036`].
pub const WIFI_PROMPT_CLASS: &str = "rseb_wifi_prompt";

// TODO [T12 §1 #3]: `Chrome_WidgetWin_1` (libcef.dll) vẫn chỉ **presumed** cho
// widget Chromium bên trong — CHƯA xác nhận, cố tình không khai hằng (R10).

// ---------------------------------------------------------------------------
// Phản ứng / filter (EVIDENCE — T12 §1 #7)
// ---------------------------------------------------------------------------

/// Phản ứng của SVA với sự kiện audit — **không tồn tại giá trị `Block`**;
/// thang escalation là Report → Lock → SessionAbort [T12 §1 #7, serde variant
/// `"ReportLockSessionAbort"` `dll:2649`]. Phiên live chỉ thấy `reaction:"Report"`
/// cho mọi event (rep2 seq 1-10); cặp `NetworkEgress` dưới `filter=Enforce`
/// là INFERRED — chưa quan sát [T12 §1 #7].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reaction {
    Report,
    Lock,
    SessionAbort,
}

impl Reaction {
    /// Chuỗi serde đúng như trong binary [T12 §1 #7].
    pub fn as_str(self) -> &'static str {
        match self {
            Reaction::Report => "Report",
            Reaction::Lock => "Lock",
            Reaction::SessionAbort => "SessionAbort",
        }
    }
}

/// Chế độ filter mạng của SVA [T12 §1 #7, serde variant `"OffAuditEnforce"`
/// `dll:2606`; config value `deny`/`narrator-only`/`allow` `dll:2312` là *filter
/// action* — giá trị riêng, không phải mode]. Live: `filter_active=false` trong
/// config intake (rep2) ⇒ không có mode mạnh hơn `Off` được dùng ở phiên quan
/// sát [T12 §1 #7].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterMode {
    Off,
    Audit,
    Enforce,
}

impl FilterMode {
    /// Chuỗi serde đúng như trong binary [T12 §1 #7].
    pub fn as_str(self) -> &'static str {
        match self {
            FilterMode::Off => "Off",
            FilterMode::Audit => "Audit",
            FilterMode::Enforce => "Enforce",
        }
    }
}

// ---------------------------------------------------------------------------
// IME (EVIDENCE — T12 §1 #10)
// ---------------------------------------------------------------------------

/// Giá trị của `ImeLang` — chọn dict của IME built-in SVA (jp/zh/off), cung cấp
/// tại `%ProgramData%\SVA\ime\` [T12 §1 #10, `dll:2421-2422`]. HKLM `ImeLang`
/// rỗng trên máy quan sát ⇒ mặc định `off` [T12 §4.1 tier A].
pub const IME_LANG_VALUES: &[&str] = &["off", "jp", "zh"];
/// Giá trị `ImeLang` mặc định [T12 §1 #10, dòng trạng thái
/// `"ime: switched lang=off dict=none jp=missing zh=missing"` `dll:2422` +
/// HKLM value rỗng tier A].
pub const IME_LANG_DEFAULT: &str = "off";
/// Env override ngôn ngữ IME [T12 §1 #10, `dll:2422` — cùng block env
/// `SVA_IME_DICT_DIR`, log `"ime: lab override from SVA_IME_LANG"`].
pub const IME_LANG_ENV: &str = "SVA_IME_LANG";
/// Env override thư mục dict IME [T12 §1 #10, `dll:2422`].
pub const IME_DICT_ENV: &str = "SVA_IME_DICT_DIR";

// ---------------------------------------------------------------------------
// Registry (EVIDENCE — T1 §2.3)
// ---------------------------------------------------------------------------

/// Key cài đặt — cũng là tín hiệu của `EnvTarget::detect()` [T1 §2.3 live:
/// `InstallDir`, `Version=0.7.8`, `ImeLang`]. Tiền tố `HKLM\` giữ trong hằng
/// (design §2.3); phần mở key bỏ tiền tố ở `env.rs`.
pub const REG_INSTALL: &str = r"HKLM\SOFTWARE\SVA\Install";
/// Key báo cáo — mang `Token` ⇒ **không bao giờ in ra log** (đọc không ghi log)
/// [T1 §2.3].
pub const REG_REPORT: &str = r"HKLM\SOFTWARE\SVA\Report";
/// Key policy máy — runtime đọc; vắng trên máy quan sát [T1 §2.3].
pub const REG_POLICY: &str = r"HKLM\SOFTWARE\SVA\Policy";
/// Mã sản phẩm ARP của SVA 0.7.8 [T1 §2.3].
pub const ARP_PRODUCT: &str = "{FE390765-1433-4069-9365-A233480B5D1C}";
/// UpgradeCode của gói MSI [T1 §5.9].
pub const UPGRADE_CODE: &str = "{1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}";

// ---------------------------------------------------------------------------
// Vai trò
// ---------------------------------------------------------------------------

/// Vai trò tiến trình trong SVA — 6 exe, khác SEB (3 role) [T1 §1, design §2.1].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Service (session 0) — có trong `running()` nhưng KHÔNG phải peer phiên
    /// [T1 §1 SessionId 0, design §2.1].
    Service,
    /// Vào session cho người dùng.
    Launcher,
    /// Điều phối phiên.
    Runtime,
    /// Chạy desktop cách ly.
    Agent,
    /// Host CEF — cửa sổ bài thi (`sva_browser_host.exe`).
    Browser,
    /// Recovery/repair CLI (SYSTEM).
    Reset,
}

/// Tên tiến trình ứng với vai trò.
pub fn exe_for(role: Role) -> &'static str {
    match role {
        Role::Service => SERVICE_EXE,
        Role::Launcher => LAUNCHER_EXE,
        Role::Runtime => RUNTIME_EXE,
        Role::Agent => AGENT_EXE,
        Role::Browser => BROWSER_HOST_EXE,
        Role::Reset => RESET_EXE,
    }
}

fn exe_stem(exe: &str) -> &str {
    exe.strip_suffix(".exe").unwrap_or(exe)
}

/// Vai trò của tên tiến trình — có hoặc không đuôi `.exe`, không phân biệt hoa
/// thường. Alias gạch nối trả `None`: không phải tiến trình [T1 §1, W310].
/// Tên legacy `rseb-*` cũng trả `None` (chỉ dùng để di trú tên, không có role).
pub fn role_of(name: &str) -> Option<Role> {
    let lower = name.to_ascii_lowercase();
    let base = lower.as_str();
    let stem = base.strip_suffix(".exe").unwrap_or(base);
    if stem == exe_stem(SERVICE_EXE) {
        Some(Role::Service)
    } else if stem == exe_stem(LAUNCHER_EXE) {
        Some(Role::Launcher)
    } else if stem == exe_stem(RUNTIME_EXE) {
        Some(Role::Runtime)
    } else if stem == exe_stem(AGENT_EXE) {
        Some(Role::Agent)
    } else if stem == exe_stem(BROWSER_HOST_EXE) {
        Some(Role::Browser)
    } else if stem == exe_stem(RESET_EXE) {
        Some(Role::Reset)
    } else {
        None
    }
}

/// Toàn bộ tiến trình SVA đang chạy, theo vai trò (bao gồm cả `Service` —
/// trạng thái service quan sát riêng, tách khỏi tập phiên [design §3 #10]).
pub fn running() -> Vec<(Role, u32, String)> {
    let mut out = Vec::new();
    let Ok(list) = crate::process_monitor::snapshot() else {
        return out;
    };
    for (pid, name) in list {
        let Some(role) = role_of(&name) else {
            continue;
        };
        out.push((role, pid, name));
    }
    out
}

/// PID của tiến trình theo vai trò (None nếu chưa chạy).
pub fn pid_of(role: Role) -> Option<u32> {
    running()
        .into_iter()
        .find(|(r, _, _)| *r == role)
        .map(|(_, pid, _)| pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mọi hằng chuỗi trong module — dùng cho các guard chung.
    const ALL_STR_CONSTS: &[&str] = &[
        SERVICE_EXE,
        SERVICE_NAME,
        SERVICE_DISPLAY_NAME,
        LAUNCHER_EXE,
        RUNTIME_EXE,
        AGENT_EXE,
        BROWSER_HOST_EXE,
        RESET_EXE,
        DATA_DIR,
        AUDIT_DIR,
        SERVICE_AUDIT,
        SESSION_AUDIT_GLOB,
        INSTALL_LOG_DIR,
        REPAIR_LOG,
        RECOVERY_STORE,
        REG_INSTALL,
        REG_REPORT,
        REG_POLICY,
        ARP_PRODUCT,
        UPGRADE_CODE,
        // T12 (T13): hằng mới đóng design §7.
        EXAM_WINDOW_CLASS,
        STATUS_BAR_CLASS,
        STATUS_BAR_TITLE,
        WIFI_PROMPT_CLASS,
        RUNTIME_LOG_NAME,
        RUNTIME_LOG_PENDING_SUFFIX,
        IME_LANG_VALUES[0],
        IME_LANG_VALUES[1],
        IME_LANG_VALUES[2],
        IME_LANG_DEFAULT,
        IME_LANG_ENV,
        IME_DICT_ENV,
    ];

    #[test]
    fn sva_constants_sane() {
        for exe in [
            SERVICE_EXE,
            LAUNCHER_EXE,
            RUNTIME_EXE,
            AGENT_EXE,
            BROWSER_HOST_EXE,
            RESET_EXE,
        ] {
            assert!(!exe.is_empty(), "empty exe const");
            assert!(exe.to_ascii_lowercase().ends_with(".exe"), "not an exe: {exe}");
        }
        for c in ALL_STR_CONSTS {
            assert!(!c.is_empty(), "empty const");
            // Bẫy tên: không hằng nào bằng alias gạch nối [T1 §1, W310].
            assert!(
                !c.eq_ignore_ascii_case(KILL_LIST_ALIASES[0]),
                "const equals hyphen alias: {c}"
            );
        }
        // Gạch dưới là bắt buộc với host CEF [T1 §1].
        assert!(BROWSER_HOST_EXE.contains('_'), "browser host must use underscore");
        // SERVICE_NAME đúng stem của SERVICE_EXE [T1 §1].
        assert_eq!(SERVICE_EXE.strip_suffix(".exe"), Some(SERVICE_NAME));
        // Registry paths bắt đầu HKLM\SOFTWARE\SVA\ [design §2.3, T1 §2.3].
        for r in [REG_INSTALL, REG_REPORT, REG_POLICY] {
            assert!(
                r.starts_with(r"HKLM\SOFTWARE\SVA\"),
                "registry const not under HKLM\\SOFTWARE\\SVA\\: {r}"
            );
        }
        // R2: không hằng nào là đường dẫn ghi dưới Program Files\SVA.
        for c in ALL_STR_CONSTS {
            assert!(
                !c.to_ascii_lowercase().starts_with(r"c:\program files\sva"),
                "write-path candidate under install dir: {c}"
            );
        }
        // Tập phiên không gồm service [design §3 #10].
        assert!(!DEFAULT_TARGET_EXES.contains(&SERVICE_EXE));
        assert!(!SESSION_MATCH_EXES.contains(&SERVICE_EXE));
    }

    #[test]
    fn sva_role_covers_kill_list() {
        // Kill list T1 §1 (`SVA-repair.ps1`:86, `SVA-remove.ps1`:381) — mỗi tiến
        // trình thật phải map được tới một Role.
        for n in [
            "sva-runtime",
            "sva-agent",
            "sva_browser_host",
            "sva-launcher",
            "sva-service",
            "sva-reset",
        ] {
            assert!(role_of(n).is_some(), "no role for {n}");
            assert!(role_of(&format!("{n}.exe")).is_some(), "no role for {n}.exe");
        }
        // Service có Role riêng nhưng không phải peer phiên.
        assert_eq!(role_of("sva-service"), Some(Role::Service));
        assert_eq!(role_of("SVa-RunTime.EXE"), Some(Role::Runtime)); // không phân biệt hoa thường
        // Alias gạch nối: chỉ trong KILL_LIST_ALIASES, không bao giờ là role.
        assert_eq!(KILL_LIST_ALIASES, &["sva-browser-host"]);
        assert!(role_of("sva-browser-host").is_none());
        assert!(role_of("sva-browser-host.exe").is_none());
        // Tên legacy rseb-*: chỉ di trú tên, không có role [T1 §1].
        assert!(role_of("rseb-service").is_none());
        assert!(is_legacy_rseb("rseb-service"));
    }

    fn is_legacy_rseb(name: &str) -> bool {
        name.to_ascii_lowercase().starts_with("rseb-")
    }

    #[test]
    fn exe_for_roundtrips_role_of() {
        for role in [
            Role::Service,
            Role::Launcher,
            Role::Runtime,
            Role::Agent,
            Role::Browser,
            Role::Reset,
        ] {
            assert_eq!(role_of(exe_for(role)), Some(role));
        }
    }

    /// T13: hằng mới đóng design §7 theo bằng chứng T12 — giá trị đúng như
    /// dẫn chứng `docs/SVA-RECON-2.md`, không khớp typo, không bịa (R10).
    #[test]
    fn sva_t12_constants_evidence() {
        // Cửa sổ [T12 §1 #3] — chốt đúng giá trị trong strings dump.
        assert_eq!(EXAM_WINDOW_CLASS, "RsebExamWindow");
        assert_eq!(STATUS_BAR_CLASS, "rseb_status_bar");
        assert_eq!(STATUS_BAR_TITLE, "SVA session bar");
        assert_eq!(WIFI_PROMPT_CLASS, "rseb_wifi_prompt");
        // `Chrome_WidgetWin_1` vẫn chỉ presumed [T12 §1 #3] — không thành hằng
        // exam window (guard: không ai "upgrade" bí mật giá trị này).
        assert_ne!(EXAM_WINDOW_CLASS, "Chrome_WidgetWin_1");

        // runtime.log [T12 §1 #4 — INFERRED, không phải observed].
        assert_eq!(RUNTIME_LOG_NAME, "runtime.log");
        assert_eq!(RUNTIME_LOG_PENDING_SUFFIX, ".pending");
        let dir = runtime_log_dir().expect("LOCALAPPDATA must be set on Windows");
        assert!(
            dir.ends_with("SVA"),
            "runtime.log dir must be %LOCALAPPDATA%\\SVA, got {}",
            dir.display()
        );
        // Reports là data outbound của SVA [T12 §2.1] — không bao giờ là log dir.
        assert!(!dir.ends_with("Reports"), "Reports is SVA data, not a log dir");

        // Reaction / filter [T12 §1 #7].
        assert_eq!(Reaction::Report.as_str(), "Report");
        assert_eq!(Reaction::Lock.as_str(), "Lock");
        assert_eq!(Reaction::SessionAbort.as_str(), "SessionAbort");
        assert_ne!(Reaction::Report.as_str(), Reaction::Lock.as_str());
        assert_eq!(FilterMode::Off.as_str(), "Off");
        assert_eq!(FilterMode::Audit.as_str(), "Audit");
        assert_eq!(FilterMode::Enforce.as_str(), "Enforce");
        // Không có giá trị `Block` [T12 §1 #7].
        assert_ne!(Reaction::Report.as_str(), "Block");

        // ImeLang [T12 §1 #10].
        assert_eq!(IME_LANG_VALUES, &["off", "jp", "zh"]);
        assert!(IME_LANG_VALUES.contains(&IME_LANG_DEFAULT));
        for v in IME_LANG_VALUES {
            assert!(!v.is_empty(), "empty ime value");
        }
        assert!(!IME_LANG_ENV.is_empty());
        assert!(!IME_DICT_ENV.is_empty());
    }
}
