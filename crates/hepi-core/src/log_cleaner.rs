//! §6.7 — dọn nội dung log trên đĩa, giữ nguyên mtime.

use std::fs;
use std::path::{Path, PathBuf};

use crate::env::EnvTarget;
use crate::sva;
use crate::{log, E, Res};

/// Marker dòng log cần loại bỏ.
///
/// Đo trên log SEB **3.10.2** thật (`%LOCALAPPDATA%\SafeExamBrowser\Logs\*_Client.log`):
/// `CBT`/`Screenshot`/`LockScreen` (marker của SEB 2.x) **không xuất hiện**;
/// dòng ghi hành vi giám sát mang các marker dưới đây.
pub const MARKERS: [&str; 5] = [
    "ApplicationMonitor",
    "WindowGuard",
    "KeyboardInterceptor",
    "Clipboard",
    "LockScreen",
];

/// Marker dòng log **SVA** cho `runtime.log` (T13 — vocabulary T12 §2.2/§2.3).
///
/// Phạm vi có chủ đích, tương đương vai trò marker SEB (dòng ghi *hành vi
/// cưỡng chế* của target) + dòng privacy mà T12 tự đánh dấu "privacy-sensitive
/// for log_cleaner" [T12 §5]:
/// - `refused programs are running` / `refused application terminated` /
///   `closing refused programs` — `sva::proc` diệt tiến trình bị từ chối,
///   tier A trong runtime.log [T12 §2.2, dump:42-44];
/// - `ForegroundEscape` / `NetworkEgress` — kind audit quan sát được
///   [T12 §2.3]; design §3 #7 đã đưa vào provisional list cho engine #7;
/// - `google-req url=` / `google-resp status=` / `google-cookies origin=` —
///   Google-flow logging (URL/cookie) [T12 §2.2 `dll:2627,2637-2640`].
///
/// **Không nằm trong phạm vi dọn:** `Reports\*.json` (data outbound của SVA,
/// T12 §2.1 — R2: không hại dữ liệu bên thứ ba vượt hợp đồng engine),
/// `session-*.jsonl` (hash-chained ở `%ProgramData%\SVA\audit` — dọn sẽ gãy
/// chuỗi hash, và ACL cũng chặn hepi).
pub const SVA_MARKERS: [&str; 8] = [
    "refused programs are running",
    "refused application terminated",
    "closing refused programs",
    "ForegroundEscape",
    "NetworkEgress",
    "google-req url=",
    "google-resp status=",
    "google-cookies origin=",
];

pub fn default_dir() -> Option<PathBuf> {
    let base = std::env::var("LOCALAPPDATA").ok()?;
    let p = Path::new(&base).join("SafeExamBrowser").join("logs");
    if p.exists() {
        Some(p)
    } else {
        None
    }
}

/// Thư mục dọn log theo target đã phân giải (design §3 #7, cập nhật T13/T12).
///
/// - `Seb`: thư mục quan sát được của SEB 3 — hành vi cũ, không đổi.
/// - `Sva`: `%LOCALAPPDATA%\SVA` — vị trí `runtime.log` **INFERRED** từ T12
///   [T12 §1 #4, đóng design §7 #4], chỉ trả về khi thư mục tồn tại (cùng
///   lô-gic `default_dir()`). File `runtime.log` thường đã bị SVA xoá sau
///   phiên (live-search = 0 hit [T12 §1 #4]) ⇒ dọn phần remnant thường là
///   no-op. Phạm dọn chặt hơn dir: [`clean_dir_for`] chỉ đụng file
///   `runtime.log*` — `Reports\`/`files-version` là data SVA, nguyên vẹn.
pub fn default_dir_for(target: EnvTarget) -> Option<PathBuf> {
    match target {
        EnvTarget::Seb => default_dir(),
        EnvTarget::Sva => sva::runtime_log_dir().filter(|p| p.exists()),
    }
}

/// Rule §6.7 bước 2: bỏ các dòng chứa marker, giữ nguyên line ending style.
pub fn rewrite(content: &str) -> String {
    rewrite_with(content, &MARKERS)
}

/// [`rewrite`] với tập marker tùy chọn (SVA dùng [`SVA_MARKERS`]).
fn rewrite_with(content: &str, markers: &[&str]) -> String {
    // Detect original line ending (CRLF vs LF)
    let uses_crlf = content.contains("\r\n");
    let line_ending = if uses_crlf { "\r\n" } else { "\n" };

    content
        .lines()
        .filter(|l| !markers.iter().any(|m| l.contains(m)))
        .map(|l| format!("{}{}", l, line_ending))  // Preserve original ending style
        .collect()
}

pub fn clean_dir(dir: &Path) -> Res<usize> {
    clean_dir_with(dir, &MARKERS, &|_| true, "SebLogCleaner")
}

/// Dọn log theo target (T13): dispatch tập marker **và** phạm vi file.
///
/// - `Seb`: [`MARKERS`], mọi file trong dir — [`clean_dir`] cũ, không đổi.
/// - `Sva`: [`SVA_MARKERS`], chỉ file tên bắt đầu `runtime.log` (gồm
///   `runtime.log` và remnant rotation `runtime.log.pending`
///   [T12 §1 #4 `dll:3027`]). Thư mục `Reports\` bị bỏ qua (không phải file);
///   `files-version` không khớp tên ⇒ data SVA không bị đụng (R2, hợp đồng
///   §6.7 chỉ sở hữu "log rewrite with restored mtime").
pub fn clean_dir_for(target: EnvTarget, dir: &Path) -> Res<usize> {
    match target {
        EnvTarget::Seb => clean_dir(dir),
        EnvTarget::Sva => clean_dir_with(
            dir,
            &SVA_MARKERS,
            &|name: &str| name.starts_with(sva::RUNTIME_LOG_NAME),
            "SvaLogCleaner",
        ),
    }
}

fn clean_dir_with(
    dir: &Path,
    markers: &[&str],
    accept: &dyn Fn(&str) -> bool,
    tag: &str,
) -> Res<usize> {
    let entries = fs::read_dir(dir).map_err(|_| E::NoTarget)?;
    let mut changed = 0usize;
    let mut skipped = 0usize;

    for entry_result in entries {
        let entry = match entry_result {
            Ok(e) => e,
            Err(err) => {
                log::kv(tag, "Skipped entry due to error", "error", &err.to_string());
                skipped += 1;
                continue;
            }
        };
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        // Phạm vi file theo target (SVA: chỉ runtime.log* — data SVA nguyên vẹn).
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !accept(name) {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else { continue };
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let next = rewrite_with(&text, markers);
        if next == text {
            continue;
        }
        let tmp = path.with_extension("hepi.tmp");
        let wrote_tmp = fs::write(&tmp, next.as_bytes()).is_ok()
            && fs::rename(&tmp, &path).is_ok();
        if !wrote_tmp {
            let _ = fs::remove_file(&tmp);
            log::kv(tag, "Atomic replacement unavailable, retrying in place", "file", &path.display().to_string());
            if fs::write(&path, next.as_bytes()).is_err() {
                continue;
            }
        }
        let ft = filetime::FileTime::from_last_modification_time(&meta);
        let fa = filetime::FileTime::from_last_access_time(&meta);
        if filetime::set_file_times(&path, fa, ft).is_err() {
            log::line(tag, "SEB_LOG_CLEANER_TIMESTAMP_RESTORE_FAILED");
        }
        changed += 1;
    }
    log::kv(tag, "Cleaned files", "count", &changed.to_string());
    if skipped > 0 {
        log::kv(tag, "Skipped entries", "count", &skipped.to_string());
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_cleaner_seb_markers_unchanged() {
        // Design §3 #7: MARKERS là hằng "hard" của SEB — T13 chỉ THÊM mảng
        // SVA_MARKERS riêng cho SVA, không sửa mảng này (test cũ giữ nguyên).
        assert_eq!(MARKERS.len(), 5);
        assert!(MARKERS.contains(&"ApplicationMonitor"));
        assert!(MARKERS.contains(&"WindowGuard"));
        assert!(MARKERS.contains(&"KeyboardInterceptor"));
        assert!(MARKERS.contains(&"Clipboard"));
        assert!(MARKERS.contains(&"LockScreen"));

        // rewrite(): bỏ dòng có marker, giữ dòng thường, giữ nguyên line ending
        // (§6.7 — assert mtime/content không đổi khi clean thật).
        let crlf = "keep one\r\nApplicationMonitor bad\r\nkeep two\r\n";
        assert_eq!(rewrite(crlf), "keep one\r\nkeep two\r\n");
        let lf = "WindowGuard x\nClipboard y\nplain\n";
        assert_eq!(rewrite(lf), "plain\n");
        // Không marker ⇒ không đổi gì (idempotent).
        assert_eq!(rewrite("a\nb\n"), "a\nb\n");
    }

    #[test]
    fn log_cleaner_dir_dispatch() {
        // T13 (đóng design §7 #4 theo T12 §1 #4 — INFERRED): SVA không còn
        // luôn `None` — trả `%LOCALAPPDATA%\SVA` khi thư mục tồn tại, cùng
        // lô-gic `default_dir()` (không bịa giá trị khi LOCALAPPDATA thiếu).
        // Máy không cài SVA ⇒ thư mục không có ⇒ vẫn None ⇒ caller E_NO_TARGET.
        let sva_dir = sva::runtime_log_dir().filter(|p| p.exists());
        assert_eq!(default_dir_for(EnvTarget::Sva), sva_dir);
        if let Some(d) = &sva_dir {
            assert!(d.ends_with("SVA"), "unexpected sva dir: {}", d.display());
            // Reports là data outbound của SVA [T12 §2.1] — không phải log dir.
            assert!(!d.ends_with("Reports"), "Reports is SVA data, not a log dir");
        }
        // SEB: giữ nguyên đường dẫn cũ — zero regression (test cũ còn xanh).
        assert_eq!(default_dir_for(EnvTarget::Seb), default_dir());
    }

    #[test]
    fn log_cleaner_sva_scoped_to_runtime_log() {
        // Phạm vi SVA (T13): chỉ file `runtime.log*` với SVA_MARKERS —
        // `files-version` và `Reports\` (data SVA bên thứ ba) nguyên vẹn (R2).
        let dir = std::env::temp_dir().join(format!("hepi_t13_sva_clean_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Reports")).expect("mk temp");

        std::fs::write(
            dir.join("runtime.log"),
            "keep one\r\nrefused application terminated pid=1\r\ngoogle-req url=https://x\r\nkeep two\r\n",
        )
        .expect("write runtime.log");
        std::fs::write(
            dir.join("runtime.log.pending"),
            "closing refused programs round=1\nplain\n",
        )
        .expect("write pending");
        // File KHÔNG thuộc phạm vi — dẫu chứa marker cũng không được đụng.
        std::fs::write(
            dir.join("files-version"),
            "refused application terminated\nclosing refused programs\n",
        )
        .expect("write files-version");
        std::fs::write(
            dir.join("Reports").join("1.json"),
            "ForegroundEscape NetworkEgress google-cookies origin=x",
        )
        .expect("write report");

        let changed = clean_dir_for(EnvTarget::Sva, &dir).expect("clean sva");
        assert_eq!(changed, 2, "chỉ runtime.log + runtime.log.pending được sửa");
        assert_eq!(
            std::fs::read_to_string(dir.join("runtime.log")).unwrap(),
            "keep one\r\nkeep two\r\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("runtime.log.pending")).unwrap(),
            "plain\n"
        );
        // Data SVA không bị đụng (R2).
        assert_eq!(
            std::fs::read_to_string(dir.join("files-version")).unwrap(),
            "refused application terminated\nclosing refused programs\n"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("Reports").join("1.json")).unwrap(),
            "ForegroundEscape NetworkEgress google-cookies origin=x"
        );
        // Idempotent (R4): lượt hai không còn gì để sửa.
        assert_eq!(clean_dir_for(EnvTarget::Sva, &dir).expect("clean again"), 0);

        // Hai tập marker rời nhau — dọn SVA không vô tình dùng marker SEB và ngược lại.
        for m in SVA_MARKERS {
            assert!(!MARKERS.contains(&m), "marker overlap: {m}");
        }

        // Đường SEB trên cùng thư mục: marker SEB không khớp dòng SVA ⇒ không đổi gì.
        assert_eq!(clean_dir_for(EnvTarget::Seb, &dir).expect("clean seb"), 0);
        assert_eq!(
            std::fs::read_to_string(dir.join("runtime.log")).unwrap(),
            "keep one\r\nkeep two\r\n"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
