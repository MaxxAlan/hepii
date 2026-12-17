//! Trạng thái phiên kiosk, phục hồi sau crash.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::env::EnvTarget;
use crate::{log, Res};

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct KioskBypassPersistedState {
    /// Target đã dùng khi lưu [design §1.3]. File cũ không có khoá ⇒ `None`.
    #[serde(default)]
    pub env_target: Option<EnvTarget>,
    /// Giữ khoá JSON `sebDesktopName` — không đổi tên trong T4 [design §1.3].
    #[serde(default)]
    pub seb_desktop_name: String,
    /// PID đã patch — nguồn sự thật duy nhất cho rollback [§7, R1].
    #[serde(default)]
    pub patched_pids: Vec<u32>,
    #[serde(default)]
    pub timestamp_ms: u128,
}

pub fn path() -> Option<PathBuf> {
    let base = std::env::var("APPDATA").ok()?;
    Some(PathBuf::from(base).join("com.easyapp.hepi").join("kiosk_state.json"))
}

fn save_to(p: &Path, st: &KioskBypassPersistedState) -> Res<()> {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let raw = serde_json::to_vec_pretty(st).unwrap_or_default();
    std::fs::write(p, raw).map_err(|_| crate::E::Access)
}

fn load_from(p: &Path) -> Option<KioskBypassPersistedState> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

pub fn save(st: &KioskBypassPersistedState) -> Res<()> {
    let p = path().ok_or(crate::E::Unsupported)?;
    save_to(&p, st)
}

/// Đọc trạng thái và đối chiếu target với target đang phân giải (auto).
///
/// Khi `settings.env_target` là `Some`, T5 gọi [`load_with`] với target đó.
pub fn load() -> Option<KioskBypassPersistedState> {
    load_with(EnvTarget::resolve(None))
}

/// Đọc trạng thái, đối chiếu với `resolved` [design §1.3]:
/// persisted target ≠ target đang phân giải ⇒ `patched_pids` thuộc phiên của
/// target kia — bỏ đi, R1 rollback phải nhắm đúng pid (§7 `patched_pids` là
/// nguồn sự thật duy nhất; trộn pid hai target sẽ hỏng §9.7 teardown).
pub fn load_with(resolved: EnvTarget) -> Option<KioskBypassPersistedState> {
    let st = load_from(&path()?)?;
    Some(reconcile(st, resolved))
}

/// Đối chiếu target — thuần dữ liệu, không I [design §1.3].
///
/// File cũ không có `envTarget` (`None`) tính là thời kỳ `Seb` (thành kiến
/// tương thích ngược, design §1.2) — chỉ discard khi target đã lưu khác target
/// đang phân giải.
pub fn reconcile(
    mut st: KioskBypassPersistedState,
    resolved: EnvTarget,
) -> KioskBypassPersistedState {
    let persisted = st.env_target.unwrap_or(EnvTarget::Seb);
    if persisted != resolved {
        log::line("State", "target mismatch; discarding patched_pids");
        st.patched_pids.clear();
    }
    st
}

pub fn clear() {
    if let Some(p) = path() {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(env_target: Option<EnvTarget>, pids: Vec<u32>) -> KioskBypassPersistedState {
        KioskBypassPersistedState {
            env_target,
            seb_desktop_name: "Kiosk".into(),
            patched_pids: pids,
            timestamp_ms: 1,
        }
    }

    #[test]
    fn state_old_file_loads() {
        // kiosk_state.json trước T4 — chỉ 3 khoá cũ, không envTarget [design §6.1].
        let raw = r#"{"sebDesktopName":"SEB","patchedPids":[101,202],"timestampMs":1700000000000}"#;
        let st: KioskBypassPersistedState = serde_json::from_str(raw).unwrap();
        assert!(st.env_target.is_none());
        assert_eq!(st.seb_desktop_name, "SEB");
        assert_eq!(st.patched_pids, vec![101, 202]);
        assert_eq!(st.timestamp_ms, 1700000000000);

        // Roundtrip có target: khoá envTarget lưu/đọc lại được (camelCase).
        let st2 = KioskBypassPersistedState {
            env_target: Some(EnvTarget::Sva),
            ..st
        };
        let out = serde_json::to_string(&st2).unwrap();
        assert!(out.contains("\"envTarget\":\"sva\""));
        let back: KioskBypassPersistedState = serde_json::from_str(&out).unwrap();
        assert_eq!(back.env_target, Some(EnvTarget::Sva));
        assert_eq!(back.patched_pids, vec![101, 202]);
    }

    #[test]
    fn state_target_mismatch_discards_pids() {
        // persisted Seb + resolved Sva ⇒ discard [design §1.3].
        let out = reconcile(mk(Some(EnvTarget::Seb), vec![101, 202]), EnvTarget::Sva);
        assert!(out.patched_pids.is_empty());
        // Chỉ discard pid, không ghi đè target đã lưu (lần save sau mới ghi).
        assert_eq!(out.env_target, Some(EnvTarget::Seb));

        // persisted Sva + resolved Seb cũng discard (hai chiều).
        let out = reconcile(mk(Some(EnvTarget::Sva), vec![101]), EnvTarget::Seb);
        assert!(out.patched_pids.is_empty());

        // Khớp target ⇒ giữ pid (nguồn sự thật rollback, §7).
        let out = reconcile(mk(Some(EnvTarget::Sva), vec![101, 202]), EnvTarget::Sva);
        assert_eq!(out.patched_pids, vec![101, 202]);

        // File cũ (None) + resolved Seb ⇒ giữ — tương thích ngược [design §1.2].
        let out = reconcile(mk(None, vec![101, 202]), EnvTarget::Seb);
        assert_eq!(out.patched_pids, vec![101, 202]);
    }

    #[test]
    fn state_disk_roundtrip_with_target() {
        let p = std::env::temp_dir().join(format!(
            "hepi_kiosk_state_test_{}.json",
            std::process::id()
        ));
        let st = mk(Some(EnvTarget::Seb), vec![7, 8]);
        save_to(&p, &st).unwrap();
        let back = load_from(&p).expect("state file written above");
        let _ = std::fs::remove_file(&p);
        assert_eq!(back.env_target, Some(EnvTarget::Seb));
        assert_eq!(back.patched_pids, vec![7, 8]);
        assert_eq!(back.seb_desktop_name, "Kiosk");
    }
}
