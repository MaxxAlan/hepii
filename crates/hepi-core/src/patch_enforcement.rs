//! §6.6c — chống SEB đóng app của ta.
//!
//! SEB 3.x có `ApplicationMonitor` dò tiến trình không nằm trong whitelist
//! rồi gửi WM_CLOSE (đã thấy trong log SEB thật: `belongs to not whitelisted
//! process 'hepi.exe'` → `Successfully closed window`). SEB cũng dùng
//! `TerminateProcess` để kết thúc tiến trình lạ.
//!
//! Cơ chế: patch `kernel32!TerminateProcess` ngay trong tiến trình SEB thành
//! `mov eax,1; ret` ⇒ lệnh thành công nhưng không giết ai (khớp legacy v0.20.9).
//!
//! **SVA (T13):** nửa native dùng bảng ứng viên [`SVA_CANDIDATES`] trích từ
//! bảng patch của T12 (`docs/SVA-RECON-2.md` §3). Chỉ ứng viên T12 đánh dấu
//! **STATIC** trên đường dẫn khả thi `sva_browser_host.dll` mới được attempt;
//! mọi ứng viên INFERRED/UNKNOWN giữ `E_UNSUPPORTED` (T13 — "không chắc ⇒ giữ
//! E_UNSUPPORTED", TASKS T13). RAM-only: `WriteProcessMemory` vào tiến trình
//! đích, **không bao giờ ghi file trên đĩa** (R2) ⇒ `WinVerifyTrust` của SVA
//! (kiểm file đã ký, T12 §3 "note on integrity") không thấy gì thay đổi —
//! không trip `file-integrity`. Config-side alternative của T12 (server config
//! §4.2) không có key nào cho hàng rào chặn tiến trình ⇒ không thay thế được.
//!
//! Các dòng T12 §3 khác không thuộc engine này: row 1 (WDA) / row 2 (UIA
//! gate) / row 5 (Wi-Fi join) là STATIC nhưng nhắm engine khác hoặc chưa có
//! owner — để task riêng; row 3 (foreground) INFERRED, row 4 (desktop checks)
//! STATIC nhưng service-owned nên chỉ INFERRED-limit [T12 §3]; row 8 (spawn
//! path) UNKNOWN, row 9 (5 exe Themida) UNKNOWN ⇒ tất cả không attempt.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_ALL_ACCESS};

use crate::seb3::{self, Role};
use crate::sva;
use crate::{log, privs, E, Res};

fn open(pid: u32) -> Res<HANDLE> {
    unsafe { OpenProcess(PROCESS_ALL_ACCESS, false, pid).map_err(|_| E::Access) }
}

/// Độ tin cậy ứng viên patch SVA — đúng bậc evidence của bảng T12 §3
/// (`STATIC` = tồn tại trong binary, string+import cùng chỗ; `INFERRED` = mạnh
/// nhưng chưa truy vết; `UNKNOWN` = không phân giải được tĩnh) [T12 §0].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SvaTier {
    Static,
    Inferred,
    Unknown,
}

/// Một ứng viên patch RAM cho SVA (không bao giờ đụng file — R2).
pub struct SvaCandidate {
    /// id trung tính để log/test.
    pub id: &'static str,
    /// Dòng trong bảng patch T12 §3.
    pub row: u8,
    /// Tên module (tên dll thuần, không phải đường dẫn — R2).
    pub module: &'static str,
    pub symbol: &'static str,
    pub tier: SvaTier,
    /// Chỉ `true` khi T12 đánh dấu **STATIC** và đường dẫn khả thi là
    /// `sva_browser_host.dll` (unpacked, import đầy đủ [T12 §0]). Mỗi `true`
    /// phải kèm `note` trích T12 — guard bằng test `sva_patch_candidate_guard`.
    pub attempt: bool,
    /// Lý do + dẫn chứng T12 (bắt buộc chứa "T12").
    pub note: &'static str,
}

/// Bảng ứng viên patch SVA — trích bảng T12 §3 (đủ dòng liên quan tới
/// patch_enforcement; row 1/2/5 thuộc engine khác — wda/UIA/wifi — nên không
/// có ở đây; row 3/4/8/9 xem doc module).
pub const SVA_CANDIDATES: &[SvaCandidate] = &[
    SvaCandidate {
        id: "host-self-dacl",
        row: 6,
        module: "advapi32.dll",
        symbol: "SetSecurityInfo",
        tier: SvaTier::Static,
        attempt: true,
        note: "T12 §3 row 6 STATIC: import advapi32!SetSecurityInfo (pe:334) \
                + tracer \"SetSecurityInfo(process DACL)\" (dll:3029) — host tự \
                khóa DACL chống \"the candidate's other programs\" (dll:2387); \
                RAM stub NATIVE_TRUE ⇒ hepi mở/patch được host.",
    },
    SvaCandidate {
        id: "host-self-mitigations",
        row: 6,
        module: "kernel32.dll",
        symbol: "SetProcessMitigationPolicy",
        tier: SvaTier::Static,
        attempt: true,
        note: "T12 §3 row 6 STATIC: import (dll:5127) + ProcessImageLoadPolicy/\
                ProcessExtensionPointDisablePolicy (dll:3029); runtime effect trên \
                mitigations do service áp là INFERRED (T12 row 6) — stub chỉ tác \
                động phía host.",
    },
    SvaCandidate {
        id: "terminate-process",
        row: 7,
        module: "kernel32.dll",
        symbol: "TerminateProcess",
        tier: SvaTier::Inferred,
        attempt: false,
        note: "T12 §3 row 7 INFERRED: import có thật (dll:5121) nhưng \"module \
                split unproven\" — log giết việc chạy trong runtime.log với target \
                `sva::proc` (T12 §2.2) nghĩa là killer nhiều khả năng ở \
                sva-runtime (Themida) ⇒ KHÔNG attempt. Thay stance design §3 #6(b) \
                (T5 có attempt); giờ giữ E_UNSUPPORTED.",
    },
];

/// Patch `ApplicationMonitor.BelongsToSafeExamBrowser` → luôn trả `true`.
///
/// Đây là hàm SEB dùng để quyết định "cửa sổ này có thuộc tiến trình SEB
/// không". Trả `true` cho mọi cửa sổ ⇒ SEB **không** gửi `WM_CLOSE` và
/// **không** ẩn cửa sổ của ta.
///
/// Xác minh trên SEB 3.10.2 thật:
/// `SafeExamBrowser.Monitoring.dll` → type
/// `SafeExamBrowser.Monitoring.Applications.ApplicationMonitor` (37 method),
/// method `BelongsToSafeExamBrowser` rva=0x4e04, il_rva=0x4e10, size=114.
fn patch_belongs_to_seb(pid: u32) -> Res<bool> {
    let base = match crate::inject::module_base_addr(pid, seb3::MONITORING_APPS_DLL) {
        Ok(b) => b,
        Err(_) => return Ok(false),
    };
    let handle = open(pid)?;
    let img = crate::dotnet::RemoteImage::new(handle, base);
    let found = crate::dotnet::find_method(
        &img,
        seb3::TYPE_APPLICATION_MONITOR,
        seb3::METHOD_BELONGS_TO_SEB,
    );
    let m = match found {
        Ok(m) => m,
        Err(_) => {
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Ok(false);
        }
    };
    crate::dotnet::log_found(&m);
    let r = crate::il_patch::patch_return_true(handle, base, &m);
    unsafe {
        let _ = CloseHandle(handle);
    }
    r?;
    log::line(
        "PatchEnf",
        "BelongsToSafeExamBrowser patched -> SEB will not close foreign windows",
    );
    Ok(true)
}

/// Stub `symbol` trong tiến trình `pid` thành `NATIVE_TRUE` (`mov eax,1; ret`)
/// — RAM-only, không đụng file (R2). Dùng chung cho SEB và SVA.
///
/// Trả `Ok(false)` khi không resolve được symbol (ứng viên không tồn tại ở
/// tiến trình này — ví dụ import table Themida thu hẹp còn ~1 hàm/DLL
/// [T12 §0]); lỗi thật (quyền mở tiến trình, ghi RAM) thì `Err`.
fn apply_symbol(pid: u32, module: &str, symbol: &str) -> Res<bool> {
    let Ok(addr) = crate::inject::remote_addr(pid, module, symbol) else {
        return Ok(false);
    };
    let handle = open(pid)?;
    let mut head = vec![0u8; 8];
    if crate::dotnet::read_abs(handle, addr as u64, &mut head).is_ok() {
        log::kv(
            "PatchEnf",
            "Symbol original bytes",
            "symbol",
            &format!("{symbol} {}", crate::patch::hex(&head)),
        );
    }
    let patched = crate::dotnet::write_abs(handle, addr as u64, &seb3::NATIVE_TRUE);
    unsafe {
        let _ = CloseHandle(handle);
    }
    patched?;
    log::kv("PatchEnf", "Symbol patched in RAM", "symbol", symbol);
    Ok(true)
}

/// Patch `kernel32!TerminateProcess` trong tiến trình đích `pid` (đường SEB).
///
/// Nửa native, không phụ target: chỉ cần export resolution thành công
/// (`inject::remote_addr`). Dùng cho SEB (design §3 #6(b)); với SVA xem
/// [`apply_now_sva`] — `TerminateProcess` ở đó là ứng viên INFERRED nên không
/// được attempt (T12 §3 row 7).
pub fn apply_for(pid: u32) -> Res<bool> {
    let r = apply_symbol(pid, seb3::KERNEL32_DLL, seb3::SYMBOL_TERMINATE_PROCESS)?;
    if r {
        log::line(
            "PatchEnf",
            "TerminateProcess patched -> SEB cannot terminate processes",
        );
    }
    Ok(r)
}

/// Chặn SEB giết tiến trình + đóng cửa sổ ta, trên mọi tiến trình SEB.
pub fn apply_now() -> Res<bool> {
    let _ = privs::enable_se_debug();
    let mut any = false;
    for (role, pid, _) in seb3::running() {
        // ApplicationMonitor chạy ở client/runtime.
        if role == Role::Browser {
            continue;
        }
        if apply_for(pid)? {
            any = true;
        }
        if patch_belongs_to_seb(pid)? {
            any = true;
        }
    }
    Ok(any)
}

/// Áp ứng viên **STATIC** cho phiên SVA (T13 — bảng [`SVA_CANDIDATES`], T12 §3).
///
/// - **Phạm vi:** chỉ tiến trình **host** (`sva::Role::Browser`) — T12 chứng
///   minh `sva_browser_host.dll` là component unpacked duy nhất, import đầy đủ
///   (đường "viable" duy nhất theo T12 §3); 5 exe Themida còn lại KHÔNG
///   attempt (import table thu hẹp [T12 §0]). `Service`/`Reset` vẫn loại
///   (không phải peer phiên, design §3 #10).
/// - **Ứng viên:** đúng tập `attempt = true` — row 6 (`SetSecurityInfo`,
///   `SetProcessMitigationPolicy`, cả hai STATIC). Row 7 `TerminateProcess`
///   = INFERRED theo T12 ⇒ không attempt, giữ `E_UNSUPPORTED` (ghi chú trong
///   candidate — stance design §3 #6(b) của T5 bị T12 thay thế).
/// - **RAM-only:** `WriteProcessMemory` vào RAM tiến trình đích, không ghi
///   file (R2) ⇒ không trip `file-integrity` của SVA [T12 §3 note on
///   integrity]. Alternative config mà T12 mô tả (server config §4.2) không
///   có key cho hàng rào chặn tiến trình ⇒ không thay thế được ở đây.
/// - Idempotent (R4): `NATIVE_TRUE` ghi lại cùng byte vô hại.
///
/// Trả giá trị trung thực (R5, không fake):
/// - `Ok(true)` — stub được ≥1 ứng viên trên host;
/// - `Err(E::Unsupported)` — có phiên nhưng mọi resolution thất bại, hoặc
///   chưa có host để ứng viên nhắm vào;
/// - `Err(E::NoTarget)` — không có tiến trình phiên nào;
/// - `Err(E::Access)` — thiếu quyền mở host (§8 degrade — DACL của host có
///   thể đã khóa hepi ra, đúng như ứng viên row 6 mô tả).
pub fn apply_now_sva() -> Res<bool> {
    let _ = privs::enable_se_debug();
    let mut patched = false;
    let mut session_seen = false;
    let mut host_seen = false;
    let mut first_err: Option<E> = None;
    for (role, pid, _) in sva::running() {
        if matches!(role, sva::Role::Service | sva::Role::Reset) {
            continue;
        }
        session_seen = true;
        // T13: ứng viên SVA nhắm `sva_browser_host.dll` — chỉ attempt trên host.
        if role != sva::Role::Browser {
            continue;
        }
        host_seen = true;
        for c in SVA_CANDIDATES.iter().filter(|c| c.attempt) {
            match apply_symbol(pid, c.module, c.symbol) {
                Ok(true) => {
                    patched = true;
                    log::kv("PatchEnf", "SVA candidate applied", "id", c.id);
                }
                Ok(false) => {} // resolution fail ở pid này — ghi nhận ở dưới
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
    }
    if patched {
        Ok(true)
    } else if let Some(e) = first_err {
        Err(e)
    } else if session_seen {
        if !host_seen {
            log::line(
                "PatchEnf",
                "sva host not running; candidates need sva_browser_host.dll",
            );
        }
        Err(E::Unsupported)
    } else {
        Err(E::NoTarget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guard bảng ứng viên SVA theo T13/T12 §3: chỉ STATIC mới attempt,
    /// row 7 (INFERRED) phải nằm trong bảng kèm lý do giữ E_UNSUPPORTED,
    /// và mọi ứng viên trỏ vào tên dll thuần (RAM-only, R2).
    #[test]
    fn sva_patch_candidate_guard() {
        let attempted: Vec<&SvaCandidate> = SVA_CANDIDATES.iter().filter(|c| c.attempt).collect();
        assert!(!attempted.is_empty(), "T12 row 6 STATIC phai co ung vien attempt");
        for c in &attempted {
            assert_eq!(
                c.tier,
                SvaTier::Static,
                "chi attempt ung vien STATIC theo T12: {}",
                c.id
            );
            assert!(c.note.contains("T12"), "note phai trich T12: {}", c.id);
            assert!(
                c.module.to_ascii_lowercase().ends_with(".dll"),
                "module ten dll thuần, khong phai path: {}",
                c.module
            );
            assert!(!c.symbol.is_empty());
            // R2: không ứng viên nào là đường dẫn file.
            assert!(!c.module.contains(':'), "module la ten dll, khong co drive: {}", c.module);
        }

        // Row 7 TerminateProcess = INFERRED ⇒ ghi nhận nhưng KHÔNG attempt
        // (giữ E_UNSUPPORTED — TASKS T13 "không chắc ⇒ giữ E_UNSUPPORTED").
        let tp = SVA_CANDIDATES
            .iter()
            .find(|c| c.symbol == "TerminateProcess")
            .expect("row 7 must stay in the table with its reason");
        assert_eq!(tp.row, 7);
        assert_eq!(tp.tier, SvaTier::Inferred);
        assert!(!tp.attempt);
        assert!(tp.note.contains("E_UNSUPPORTED"));

        // Row 6 đúng hai symbol như bảng T12 §3, cả hai attempt.
        let mut r6: Vec<&str> = SVA_CANDIDATES
            .iter()
            .filter(|c| c.row == 6)
            .map(|c| c.symbol)
            .collect();
        r6.sort_unstable();
        assert_eq!(r6, vec!["SetProcessMitigationPolicy", "SetSecurityInfo"]);
        for c in SVA_CANDIDATES.iter().filter(|c| c.row == 6) {
            assert!(c.attempt, "row 6 STATIC phai duoc attempt: {}", c.id);
        }

        // Không ứng viên nào nhắm tiến trình Service/Reset hay đường dẫn cài
        // (R2: không ghi `C:\Program Files\SVA\*`).
        for c in SVA_CANDIDATES {
            assert!(!c.note.to_ascii_lowercase().contains("c:\\program files\\sva"));
        }
    }
}
