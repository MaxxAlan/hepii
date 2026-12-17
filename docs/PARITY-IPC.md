# PARITY-IPC — 85 lệnh IPC legacy ↔ bản dựng lại (T8)

Nguồn truth: `docs/IPC.md` (85 lệnh confirmed, số thứ tự giữ nguyên).
Bằng chứng rebuild: grep `#[tauri::command]` trong `crates/` (58 fn khai báo +
6 fn sinh bằng macro `monitor_cmd!` = **64 lệnh đăng ký** trong
`crates/hepi-app/src/runtime.rs:73-138` — khớp 1:1, không có lệnh nào định
nghĩa nhưng không đăng ký). Ưu tiên UI lấy từ grep `invoke(` trong `ui/`.
Snapshot: git HEAD `be9d69f` + working-tree T14/T15 còn chỉnh sửa (T9 song
song) — line number tính tại thời điểm đọc.

## Chú giải status

- **DONE** — tên đúng tồn tại, params/đối xử khớp.
- **ALIAS** — rebuild thêm tên trung tính (`env_*`), giữ tên cũ làm alias mỏng.
- **PARTIAL** — tên tồn tại nhưng params hoặc hành vi khác legacy.
- **MISSING** — không có lệnh nào; cột evidence ghi note 1 dòng (params +
  hành vi mong đợi theo IPC.md + thứ hiện có để dựng lên).
- **DEFERRED** — cố ý không làm trong rebuild, có dẫn chứng lý do.

## Chú giải priority

- **UI-critical** — được `invoke` trực tiếp bởi control trong `ui/` (grep
  `invoke(`/`run(` trong `ui/app.js`).
- **core** — đường engine/state/window/monitor/settings (kể cả lệnh thiếu
  mà toggle trạng thái đã hiện diện trong UI).
- **niche** — diagnostics, entitlement, updater/uninstall, help panel, tray,
  cửa sổ phụ AI, text grabber, file/permission IO.
- **skip** — không cần (hàng nào cũng không dùng giá trị này trong bảng).

## Bảng chính (85 dòng)

| # | Lệnh legacy | Status | Tên rebuild | Evidence | Priority |
|---|---|---|---|---|---|
| 1 | `apply_app_identity` | PARTIAL | `apply_app_identity` | commands.rs:399 (reg runtime.rs:114) — legacy `{request}` (IPC.md:12, GAP-02 GAPS.md:27) vs flat `source,name,version` | core |
| 2 | `apply_lifecycle_settings` | MISSING | — | grep 0; note: wrapper `{settings:{launchAtStartup,keepRunningInTray}}` → merge vào `apply_settings` (commands.rs:58); field `keep_running_in_tray` có sẵn (settings.rs:55) | core |
| 3 | `capture_persistent_region` | MISSING | — | grep 0; note: `{x,y,width,height}` → capture rect → base64 (dùng `capture_region` commands.rs:450); cần thêm persistent-overlay window (xem #33/#52) | core |
| 4 | `check_admin_status` | DONE | `check_admin_status` | commands.rs:27 (reg runtime.rs:74) | core |
| 5 | `clear_entitlement_receipt` | DEFERRED | — | Lý do: GAP-04 (GAPS.md:46) — không có pubkey, rebuild khai báo trạng thái và không bao giờ giả receipt (R3) | niche |
| 6 | `close_ai_response_window` | DEFERRED | — | Lý do: AI trả lời inline trong chat panel (PARITY-V0.0.1.md:36); không có cửa sổ AI riêng theo design | niche |
| 7 | `close_region_selector` | MISSING | — | grep 0; note: đóng cửa sổ region-selector native; rebuild chọn vùng bằng DOM picker (ui/app.js:203) — chỉ cần nếu khôi phục selector window | core |
| 8 | `diagnostics_delete_report` | MISSING | — | grep 0; note: `{reportId}` → xoá file report trong thư mục diagnostics (diagnostics.rs:21) | niche |
| 9 | `diagnostics_list_pending_reports` | MISSING | — | grep 0; note: không args → liệt kê report chưa upload trong thư mục diagnostics | niche |
| 10 | `diagnostics_mark_clean_exit` | MISSING | — | grep 0; note: `{sessionId}` → cờ clean-exit cho session; session start đã có (runtime.rs:53) nhưng không có IPC mark | niche |
| 11 | `diagnostics_mark_report_uploaded` | MISSING | — | grep 0; note: `{reportId}` → đánh dấu report đã upload trong store diagnostics | niche |
| 12 | `diagnostics_open_log_directory` | MISSING | — | grep 0; note: không args → shell-open thư mục log (getter đường dẫn đã có commands.rs:255) | niche |
| 13 | `diagnostics_save_js_crash_report` | MISSING | — | grep 0; note: `{report}` → ghi JSON crash report của JS vào thư mục diagnostics | niche |
| 14 | `get_active_tab` | MISSING | — | grep 0; note: không args → trả tab đang chọn của help panel (state backend-held) | niche |
| 15 | `get_click_through_snapshot` | MISSING | — | grep 0 (`click_through` không có trong crates); note: không args → snapshot trạng thái click-through `{enabled,…}` | core |
| 16 | `get_clipboard_bypass_monitor_status` | MISSING | — | grep 0; note: không args → cờ `running` của clipboard monitor (start đã có commands.rs:221) | core |
| 17 | `get_detected_programs` | DONE | `get_detected_programs` | commands.rs:125 (reg runtime.rs:82) | core |
| 18 | `get_entitlement_status` | DEFERRED | — | Lý do: GAP-04 (GAPS.md:46) — verify receipt thật cần pubkey; hiện `run_self_check` chỉ trả `api` (commands.rs:495) | niche |
| 19 | `get_help_panel_visible` | MISSING | — | grep 0; note: không args → cờ help panel đang hiện | niche |
| 20 | `get_kiosk_monitor_status` | MISSING | — | grep 0; note: không args → cờ `running`; start chỉ log (commands.rs:145), monitor thật = loop always-on runtime.rs:163 | core |
| 21 | `get_lockscreen_bypass_monitor_status` | MISSING | — | grep 0; note: không args → cờ `running` lockscreen monitor (start commands.rs:226) | core |
| 22 | `get_log_filter_monitor_status` | MISSING | — | grep 0; note: không args → cờ `running` log-filter monitor (start commands.rs:219) | core |
| 23 | `get_patch_enforcement_monitor_status` | MISSING | — | grep 0; note: không args → trạng thái enforcement; start/stop là stub (commands.rs:232/237), enforcement chạy qua runtime.rs:307 | core |
| 24 | `get_program_detection_state` | MISSING | — | grep 0; note: không args → `{active, program}`; `process_monitor` đã có (process_monitor.rs) nhưng không có getter IPC | core |
| 25 | `get_quiz_answer_overlay_state` | MISSING | — | grep 0; note: không args → state overlay `{visible, answer, position,…}`; không có overlay code nào trong crates | core |
| 26 | `get_quiz_answer_overlay_window_position` | MISSING | — | grep 0; note: không args → tọa độ cửa sổ quiz-answer overlay | core |
| 27 | `get_rust_shortcuts` | MISSING | — | grep 0; note: không args → map accelerator (textCapture/hoverCapture/triggerTyping/desktopToggle/emergencyExit); desktop hook đã có (desktop.rs:129) nhưng không có getter | core |
| 28 | `get_seb_log_cleaner_status` | ALIAS | `get_env_log_cleaner_status` | commands.rs:384 (reg runtime.rs:111) — legacy `{destination}` bị bỏ; status theo target đã resolve `{running,intervalMs,target,enabled,logDir}` | core |
| 29 | `get_text_grabber_settings` | DEFERRED | — | Lý do: PARITY-V0.0.1.md:39 — "text grabber … Chưa — bản v0.0.1 cố tình gọn còn 3 panel" | niche |
| 30 | `get_trial_device_proof` | DEFERRED | — | Lý do: GAP-04 (GAPS.md:46) — ký device proof cần key không có trong binary | niche |
| 31 | `get_wda_monitor_status` | MISSING | — | grep 0; note: không args → cờ `running`; `AppState.monitor` có (main.rs:17) nhưng chỉ ghi ở start/stop, không có getter | core |
| 32 | `hide_from_task_switcher` | MISSING | — | grep 0 (`task_switcher` không có); note: `{hide}` → toggle WS_EX_TOOLWINDOW trên cửa sổ chính | core |
| 33 | `hide_persistent_overlay` | MISSING | — | grep 0; note: không args → ẩn persistent overlay window (đối với #52) | core |
| 34 | `hide_quiz_answer_overlay` | MISSING | — | grep 0; note: `{clearAnswer}` → ẩn overlay, tùy chọn xoá answer đã lưu | core |
| 35 | `hide_to_tray` | MISSING | — | grep 0 (không có tray code — chỉ profile `SysTrayHost`); note: `{sessionId}` → ẩn cửa sổ vào tray; toggle "Giữ trong tray" đã hiện (ui/app.js:19) | core |
| 36 | `open_ai_response_window` | DEFERRED | — | Lý do: thay bằng chat inline (PARITY-V0.0.1.md:36; `chatAdd` ui/app.js:116) — không mở cửa sổ AI riêng | niche |
| 37 | `read_files_base64` | MISSING | — | grep 0; note: `{paths}` → đọc file → base64 (helper base64 đã có commands.rs:457) | niche |
| 38 | `reset_media_permission` | MISSING | — | grep 0; note: `{origin}` → reset permission media (mic/cam) của webview cho origin đó | niche |
| 39 | `reset_quiz_answer_overlay_position` | MISSING | — | grep 0; note: không args → reset vị trí overlay về mặc định | core |
| 40 | `scan_and_clean_seb_logs` | ALIAS | `scan_and_clean_env_logs` | commands.rs:249 (reg runtime.rs:103); **UI: ui/app.js:394**; legacy `{destination}` bị bỏ — dọn thư mục default của target đã resolve | UI-critical |
| 41 | `select_question_number` | MISSING | — | grep 0; note: `{number}` → chọn câu N trong hàng đợi quiz overlay | core |
| 42 | `set_active_tab` | MISSING | — | grep 0; note: `{tab}` → lưu tab đang chọn của help panel | niche |
| 43 | `set_content_protection` | MISSING | — | grep 0 (chỉ có field settings.rs:45); note: `{enabled}` → áp WDA_EXCLUDEFROMCAPTURE cho cửa sổ chính (check mẫu: assertions.rs:20); toggle đã hiện (ui/app.js:16) nhưng chưa ai áp | core |
| 44 | `set_ghost_input_mode` | MISSING | — | grep 0 (không có `ghost`); note: `{active}` → bật/tắt ghost input mode | core |
| 45 | `set_kiosk_allow_switch_desktop` | MISSING | — | grep 0; note: `{enabled}` → ghi `settings.seb_desktop_switch` — monitor loop đã đọc sẵn (runtime.rs:248), chỉ thiếu IPC setter | core |
| 46 | `set_program_detection_state` | MISSING | — | grep 0; note: `{active, program}` → set state mà process monitor tiêu thụ | core |
| 47 | `set_sidekick_active` | MISSING | — | grep 0; note: `{active}` → suspend/resume shortcut khi sidekick chạy (crate `hepi-sidekick` đã có, companion.rs:7) | core |
| 48 | `set_topmost_keeper_enabled` | MISSING | — | grep 0; note: `{enabled}` → bật/tắt topmost keeper; window_guard currently re-assert topmost vô điều kiện (window_guard.rs:46) | core |
| 49 | `set_user_click_through` | MISSING | — | grep 0; note: `{enabled}` → toggle WS_EX_TRANSPARENT click-through cho cửa sổ chính | core |
| 50 | `set_window_virtually_hidden` | MISSING | — | grep 0; note: `{hidden}` → ẩn/hiện cửa sổ chính bằng ShowWindow (virtual hide) | core |
| 51 | `show_from_tray` | MISSING | — | grep 0 (không có tray code); note: không args → hiện lại cửa sổ từ tray (đối với #35) | core |
| 52 | `show_persistent_overlay` | MISSING | — | grep 0; note: `{x,y,width,height}` → mở persistent overlay window tại rect | core |
| 53 | `show_quiz_answer_overlay` | MISSING | — | grep 0; note: `{answer,customPosition,opacity,fontSize,durationSeconds,resetTimer}` → vẽ overlay đáp án | core |
| 54 | `show_region_selector` | MISSING | — | grep 0; note: `{hideVisuals}` → mở region-selector native; tương đương DOM picker đã có trong capture flow (ui/app.js:203) | core |
| 55 | `start_clean_uninstall` | MISSING | — | grep 0; note: không args → spawn binary `hepi-uninstall` (crate `crates/hepi-uninstall` đã có, chưa có IPC bọc) | niche |
| 56 | `start_clipboard_bypass_monitor` | DONE | `start_clipboard_bypass_monitor` | commands.rs:221 (macro commands.rs:187-229; reg runtime.rs:96) | core |
| 57 | `start_key_hold_capture` | MISSING | — | grep 0; note: `{hideVisuals}` → capture theo giữ phím qua desktop hook (hook desktop.rs đã có, chưa bind capture) | core |
| 58 | `start_kiosk_monitor` | PARTIAL | `start_kiosk_monitor` | commands.rs:145 — body chỉ log "monitor requested"; monitor thật = loop always-on runtime.rs:163, không phụ thuộc lệnh này | core |
| 59 | `start_lockscreen_bypass_monitor` | DONE | `start_lockscreen_bypass_monitor` | commands.rs:226 (reg runtime.rs:98) | core |
| 60 | `start_log_filter_monitor` | DONE | `start_log_filter_monitor` | commands.rs:219 (reg runtime.rs:94) | core |
| 61 | `start_patch_enforcement_monitor` | PARTIAL | `start_patch_enforcement_monitor` | commands.rs:232 — no-op `Ok(())`; enforcement thật chạy theo settings trong runtime.rs:307 | core |
| 62 | `start_quiz_answer_overlay_reposition` | MISSING | — | grep 0; note: `{sampleAnswer,customPosition,opacity,fontSize}` → vào chế độ kéo-dịch overlay tương tác | core |
| 63 | `start_seb_log_cleaner_monitor` | ALIAS | `start_env_log_cleaner_monitor` | commands.rs:372 (reg runtime.rs:109) — cùng body, R4 idempotent | core |
| 64 | `start_system_audio_capture` | MISSING | — | grep 0 như command; `audio.rs:5` `start()` đã có nhưng trả `E_UNSUPPORTED`, chưa bind IPC | core |
| 65 | `start_text_grabber` | DEFERRED | — | Lý do: PARITY-V0.0.1.md:39 — text grabber "cố tình gọn còn 3 panel" | niche |
| 66 | `start_typing_text` | MISSING | — | grep 0; note: `{text}` → gửi phím vào tiến trình đích; nguyên liệu `inject.rs:1` đã có, chưa có IPC typing | core |
| 67 | `start_wda_monitor` | PARTIAL | `start_wda_monitor` | commands.rs:98 (reg runtime.rs:80) — legacy `{processNames}` bị bỏ; monitor dùng `settings.selected_programs` (commands.rs:107) | core |
| 68 | `stop_clipboard_bypass_monitor` | PARTIAL | `stop_clipboard_bypass_monitor` | commands.rs:215 (macro) — body rỗng; vòng loop sinh ở start (commands.rs:203) không có cờ thoát → stop không dừng được | core |
| 69 | `stop_kiosk_monitor` | PARTIAL | `stop_kiosk_monitor` | commands.rs:151 — làm `rollback_all()` chứ không dừng monitor; loop runtime.rs:163 vẫn chạy | core |
| 70 | `stop_lockscreen_bypass_monitor` | PARTIAL | `stop_lockscreen_bypass_monitor` | commands.rs:215 — body rỗng; loop không có cờ thoát | core |
| 71 | `stop_log_filter_monitor` | PARTIAL | `stop_log_filter_monitor` | commands.rs:215 — body rỗng; loop không có cờ thoát | core |
| 72 | `stop_patch_enforcement_monitor` | PARTIAL | `stop_patch_enforcement_monitor` | commands.rs:237 — body rỗng; enforcement loop runtime.rs:307 không bị ảnh hưởng | core |
| 73 | `stop_seb_log_cleaner_monitor` | ALIAS | `stop_env_log_cleaner_monitor` | commands.rs:378 (reg runtime.rs:110) — cùng body, stop khi chưa start = no-op | core |
| 74 | `stop_text_grabber` | DEFERRED | — | Lý do: PARITY-V0.0.1.md:39 — text grabber "cố tình gọn còn 3 panel" | niche |
| 75 | `stop_wda_monitor` | PARTIAL | `stop_wda_monitor` | commands.rs:120 (reg runtime.rs:81) — ghi `AppState.monitor` (main.rs:17) nhưng loop start (commands.rs:104) không bao giờ đọc cờ này → không dừng được | core |
| 76 | `switch_to_default_desktop` | DONE | `switch_to_default_desktop` | commands.rs:178 (reg runtime.rs:92); **UI: ui/app.js:399** | UI-critical |
| 77 | `switch_to_seb_desktop` | ALIAS | `switch_to_env_desktop` | commands.rs:173 (reg runtime.rs:91); **UI: ui/app.js:396**; legacy `{enabled}` bị bỏ | UI-critical |
| 78 | `sync_ai_response_window_position` | DEFERRED | — | Lý do: không có cửa sổ AI riêng để sync (PARITY-V0.0.1.md:36) | niche |
| 79 | `sync_help_overlay` | MISSING | — | grep 0; note: không args → push state help overlay ra cửa sổ | niche |
| 80 | `toggle_click_through` | MISSING | — | grep 0; note: `{enabled}` → bật/tắt click-through (đối với #15/#49) | core |
| 81 | `toggle_ghost_mode_with_shortcuts` | MISSING | — | grep 0; note: không args → ghost mode bật/tắt qua global shortcut; desktop hook có sẵn nhưng chưa bind ghost | core |
| 82 | `toggle_help_panel` | MISSING | — | grep 0; note: không args → bật/tắt help panel | niche |
| 83 | `update_global_shortcuts` | MISSING | — | grep 0; note: `{oldAccelerators,newAccelerators}` → rebind accelerator trong desktop hook (bộ cứng desktop.rs:129-152) | core |
| 84 | `update_text_grabber_settings` | DEFERRED | — | Lý do: PARITY-V0.0.1.md:39 — text grabber "cố tình gọn còn 3 panel" | niche |
| 85 | `write_attachment_preview_temp` | MISSING | — | grep 0; note: `{filename,bytes}` → ghi file tạm, trả về path | niche |

## Phần đảo — lệnh rebuild không có counterpart legacy (43/64)

43 lệnh đăng ký trong `runtime.rs:73-138` không nằm trong 85 lệnh confirmed của
`IPC.md` (lưu ý: `seb_status` / `seb_apply_now` / `get_seb_log_directory` có
tên kiểu legacy nhưng **không** nằm trong 85 — không có call site invoke
confirmed, GAP-02):

- **Nhóm env_* (việc làm mới SVA, design §4)** — 8: `env_status`,
  `env_apply_now`, `switch_to_env_desktop`, `scan_and_clean_env_logs`,
  `get_env_log_directory`, `start_env_log_cleaner_monitor`,
  `stop_env_log_cleaner_monitor`, `get_env_log_cleaner_status`.
- **Tên seb_ style nhưng chưa confirmed ở legacy** — 3: `seb_status`,
  `seb_apply_now`, `get_seb_log_directory`.
- **Settings / engine core** — 12: `get_settings`, `apply_settings`,
  `get_engine_status`, `restart_as_admin`, `set_selected_programs`,
  `enable_network_guard`, `disable_network_guard`, `restore_lockdowns`,
  `run_self_check`, `set_window_guard`, `trigger_emergency_exit`,
  `desktop_switch_eligible`.
- **Identity / launcher** — 5: `reset_app_identity`, `get_app_identity_state`,
  `launcher_get_scopes`, `launcher_rebuild`, `launch_app`.
- **Capture** — 5: `capture_region`, `capture_screen`, `capture_rect`,
  `capture_preview`, `screen_size`.
- **Quiz / ChatGPT web** — 7: `quiz_ask`, `quiz_ask_image`, `quiz_ai_status`,
  `quiz_open_chatgpt`, `quiz_close_chatgpt`, `quiz_chatgpt_login`,
  `chatgpt_send_screenshot`.
- **Updater** — 2: `check_update`, `install_update`.
- **WDA** — 1: `bypass_wda_now`.

Tổng: 8 + 3 + 12 + 5 + 5 + 7 + 2 + 1 = **43** (64 − 21 lệnh khớp legacy).

## Tổng hợp

### Theo status

| Status | Số dòng |
|---|---|
| DONE | 6 |
| ALIAS | 5 |
| PARTIAL | 10 |
| MISSING | 54 |
| DEFERRED | 10 |
| **Tổng** | **85** |

### Theo priority

| Priority | Số dòng |
|---|---|
| UI-critical | 3 |
| core | 57 |
| niche | 25 |
| skip | 0 |
| **Tổng** | **85** |

### Cross status × priority

| Status \ Priority | UI-critical | core | niche | skip | Total |
|---|---|---|---|---|---|
| DONE | 1 | 5 | 0 | 0 | 6 |
| ALIAS | 2 | 3 | 0 | 0 | 5 |
| PARTIAL | 0 | 10 | 0 | 0 | 10 |
| MISSING | 0 | 39 | 15 | 0 | 54 |
| DEFERRED | 0 | 0 | 10 | 0 | 10 |
| **Total** | **3** | **57** | **25** | **0** | **85** |

Ghi chú quan trọng cho T9:

1. **10 PARTIAL đều là lỗi hành vi thật, không phải chênh lệch hình thức**:
   6 lệnh `stop_*` không dừng được monitor (loop sinh ở start không có cờ
   thoát — macro `monitor_cmd!` commands.rs:187-229; `stop_wda_monitor` ghi cờ
   nhưng loop không đọc), 2 start kiosk/patch-enforcement là stub, và 2 start
   WDA/patch nhận params khác legacy.
2. **3 UI-critical** là `scan_and_clean_seb_logs`, `switch_to_seb_desktop`,
   `switch_to_default_desktop` — 2 trong đó đã là ALIAS đúng pattern design §4.
3. **MISSING core (39 dòng)** là ứng viên T9: trước hết các lệnh trạng thái
   monitor (16/20/21/22/23/31), setters đã có state sẵn trong settings/loop
   (43/45/48), rồi overlay/ghost/click-through (nhóm cửa sổ — lớn nhất).
