# T10-REPORT — Clone UI theo LEGACY-UI.md §1–§5

Ngày: 2026-12-15 · Task: `docs/TASKS-PARITY.md` §T10 · Input: `docs/LEGACY-UI.md` (T7),
`docs/T9-REPORT.md` · Baseline: 62 test xanh → **vẫn 62 test xanh, 0 sửa assertion**.

Chỉ đụng `ui/index.html`, `ui/app.js`, `ui/styles.css` + báo cáo này.
**Không đụng Rust** — mọi lệnh invoke đã có sẵn trong `runtime.rs::generate_handler!`
(không thêm registration nào).

## 1. Acceptance output

```
> cargo build --workspace
   Compiling hepi v0.0.1 (D:\project\hepii\crates\hepi-app)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.87s
   (0 warnings)

> cargo test --workspace
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; ... (3 crates rỗng)
   (0 warnings)

> node --check ui/app.js
(clean — exit 0)
```

### 1.1 Invoke-name verification (mọi `invoke("...")` trong `ui/app.js`)

Script đối chiếu 58 tên (30 literal + 28 tên động trong `TOGGLE_SETTERS`,
`syncLogCleanerMonitor`, `MONITORS[]`, `run(cmd)`) với `commands::<tên>` trong
`crates/hepi-app/src/runtime.rs`:

```
checked: 58
ALL REGISTERED        ← 0 tên missing
```

| Nguồn tên | Tên lệnh | Trong runtime.rs? |
|---|---|---|
| literal | `get_settings`, `apply_settings`, `apply_lifecycle_settings`, `set_content_protection`, `set_kiosk_allow_switch_desktop`, `set_topmost_keeper_enabled`, `hide_from_task_switcher`, `set_window_virtually_hidden`, `toggle_click_through`, `get_click_through_snapshot`, `get_program_detection_state`, `get_detected_programs`, `get_rust_shortcuts`, `get_app_identity_state`, `apply_app_identity`, `reset_app_identity`, `set_sidekick_active`, `launcher_rebuild`, `launcher_get_scopes`, `seb_status`, `get_engine_status`, `get_seb_log_cleaner_status`, `scan_and_clean_seb_logs`, `switch_to_seb_desktop`, `switch_to_default_desktop`, `trigger_emergency_exit`, `seb_apply_now`*, `restart_as_admin`, `quiz_ask`, `quiz_ask_image`, `quiz_ai_status`, `quiz_open_chatgpt`, `quiz_close_chatgpt`, `quiz_chatgpt_login`, `capture_preview`, `chatgpt_send_screenshot`, `check_update`, `install_update` | ✓ 58/58 |
| động (`run()`) | `seb_apply_now`, `scan_and_clean_seb_logs`, `switch_to_seb_desktop`, `switch_to_default_desktop`, `trigger_emergency_exit`, `quiz_open_chatgpt`, `quiz_close_chatgpt`, `restart_as_admin` | ✓ |
| động (toggle) | `set_content_protection`, `set_kiosk_allow_switch_desktop` | ✓ |
| động (log cleaner — **đổi sang tên legacy**, §6.2) | `start_seb_log_cleaner_monitor`, `stop_seb_log_cleaner_monitor`, `get_seb_log_cleaner_status` | ✓ |
| động (monitor §3.8 ×6) | `get/start/stop_wda_monitor`, `get/start/stop_kiosk_monitor`, `get/start/stop_log_filter_monitor`, `get/start/stop_clipboard_bypass_monitor`, `get/start/stop_lockscreen_bypass_monitor`, `get/start/stop_patch_enforcement_monitor` | ✓ |

\* `seb_apply_now` nằm trong cả hai nhóm (literal trong `run("seb_apply_now")`).

**Tên không đăng ký = 0** — không có invoke nào trỏ tới lệnh chưa có.

## 2. Bảng G-01…G-28 — làm / bỏ + lý do

| # | Tính năng | Trạng thái | Chi tiết |
|---|---|---|---|
| G-01 | Help panel nổi 350px blur slideIn + kbd | **DONE (local)** | `.help-panel` fixed bottom-right, `backdrop-filter: blur(16px)`, `@keyframes slideIn .3s`, F1/toggle. **Bỏ sync backend**: `toggle_help_panel`/`get_help_panel_visible`/`sync_help_overlay` chưa đăng ký (T9 §5 bỏ nhóm help-panel ×5) → state local, ghi rõ |
| G-02 | Tab pill + indicator trượt + `set_active_tab` | **DONE (local)** | `.tabs` pill radius 20 + `.active-indicator` `transition .3s cubic-bezier(.4,0,.2,1)`; **`set_active_tab`/`get_active_tab` chưa đăng ký** → chuyển tab local, không sync backend (ghi chú trong `app.js`) |
| G-03 | Guidance panel | **PARTIAL** | 2 nút trong help panel (`toggle_guidance_panel`, `sync_help_overlay`) — lệnh **chưa đăng ký** → disabled + tag `chưa có lệnh` |
| G-04 | Header 46px drag + nút tròn 28px + dropdown | **DONE** | `.header min-height:46px` + `data-tauri-drag-region`; `.control-btn 28×28 border-radius:999`; dropdown blur 12px radius 12px, item 7px/13px; **mục "Hồ sơ…" disabled** (`/profile` không có — G-06) |
| G-05 | Tray Show/Exit | **SKIPPED (trung thực)** | `hide_to_tray`/`show_from_tray` registered nhưng **E_UNSUPPORTED** (T9 #35/#51 — chưa có tray) → mục "Ẩn vào tray" disabled + tooltip đúng mã lỗi; nút Close dùng window API `win.close()` (đúng hạn "window API only") |
| G-06 | Trang `/login`,`/onboarding`,`/language-select` | **SKIPPED** | Rebuild 1 window 1 trang, không có route/command tương ứng → ghi vào khối "Chưa có trong bản rebuild" (không giả có) |
| G-07 | Cửa sổ AI response riêng | **PARTIAL** | Nút "Cửa sổ trả lời AI" disabled + `chưa có lệnh` (`open_ai_response_window` không đăng ký) |
| G-08 | Region selector cửa sổ riêng + persistent overlay | **PARTIAL** | `show_region_selector`, `show/hide_persistent_overlay` = **E_UNSUPPORTED** (T9 #54/#52/#33) → 2 nút disabled + tag `không hỗ trợ`; đường chụp thật giữ DOM picker `capture_preview` (đúng tên, có thật) |
| G-09 | Quiz answer overlay | **PARTIAL** | `show/hide_quiz_answer_overlay` = E_UNSUPPORTED (#53/#34) → 2 nút disabled; state/reposition (#25/#26/#39/#62) không có nút standalone trong evidence → không thêm |
| G-10 | Launcher | **PARTIAL** | Wired thật: `launcher_rebuild`, `launcher_get_scopes`; `launcher_toggle/hide/get_status/apply_settings` **chưa đăng ký** → nút disabled `chưa có lệnh`; shortcut Ctrl+Space bỏ (không có lệnh backing) |
| G-11 | Question selection | **PARTIAL** | `select_question_number` registered = E_UNSUPPORTED (#41) → nút "Chọn số câu" disabled + tag |
| G-12 | Text grabber | **SKIPPED (control)** | `start/stop/get/update_text_grabber_*` **chưa đăng ký** → nút disabled `chưa có lệnh`; event `text-captured` không có emitter → không listen |
| G-13 | Typing service | **PARTIAL** | `start_typing_text` = E_UNSUPPORTED (#66) → nút disabled + tag |
| G-14 | Ghost mode + click-through | **PARTIAL** | Click-through **wired thật**: `toggle_click_through`/`get_click_through_snapshot` + listen event `click-through-state-changed` (runtime.rs emit thật, grep `.emit`); `set_user_click_through` có sẵn (không cần nút riêng — toggle dùng #80); Ghost: `toggle_ghost_mode_with_shortcuts` = E_UNSUPPORTED (#81) → nút disabled; `set_ghost_input_mode` (#44) không có nút standalone |
| G-15 | Hotkey editor | **DONE (read) + honest** | `get_rust_shortcuts` wired — rebuild trả `{}` (T9 #27) → UI ghi đúng "không đăng ký accelerator, không bịa phím"; nút "Lưu phím tắt" disabled (`update_global_shortcuts` = E_UNSUPPORTED #83) |
| G-16 | History hội thoại/quiz | **SKIPPED** | `history_*` chưa đăng ký (T9 §5) → ghi vào khối "Chưa có trong bản rebuild" |
| G-17 | Diagnostics | **SKIPPED** | `diagnostics_*` ×6 chưa đăng ký → ghi vào khối "Chưa có"; log dir vẫn hiện qua `seb_status.logDir` |
| G-18 | Entitlement 9 mã | **SKIPPED** | `get_entitlement_status`… chưa đăng ký → ghi vào khối "Chưa có" (không hiển thị mã giả) |
| G-19 | Always-on-top + topmost keeper | **DONE** | Nút "Topmost keeper" → `set_topmost_keeper_enabled` (tsv r48); trạng thái mặc định "bật" theo T9 #48 |
| G-20 | Program detection display | **DONE (read)** | `get_program_detection_state` + `get_detected_programs` → Status panel + `.context-hint` help panel + status bar. `set_program_detection_state` (#46) **không làm nút** — backend tự sync mỗi tick, không thấy evidence nút standalone |
| G-21 | Status bar kbd | **DONE** | `.status` flex space-between, `kbd` 18px/radius 4px/font 10px — F1, Ctrl+Tab, Ctrl+Enter, Ctrl+Alt+Q |
| G-22 | Auto-resize 620 | **PARTIAL** | Nội dung ghim `max-width:620px` (hình học legacy); **bỏ đổi size cửa sổ thật**: `tauri.conf.json` `minWidth:900` + constraint chỉ được đụng `ui/` → ghi nhận, không đụng conf |
| G-23 | Theme `data-theme` light/dark | **DONE** | `<html data-theme>` + override `:root[data-theme=light]` + persist `localStorage` + mục menu dropdown |
| G-24 | Cửa sổ phụ | **SKIPPED** | Không có lệnh mở cửa sổ phụ nào đăng ký → các control legacy ứng với cửa sổ phụ đã hiện (với disabled trung thực) ở G-07/G-08/G-09 |
| G-25 | Sidekick | **PARTIAL** | Toggle → `set_sidekick_active` wired thật; `is_sidekick_installed`/`restore_sidekick` chưa đăng ký → ghi chú inline |
| G-26 | Audio capture | **PARTIAL** | `start_system_audio_capture` registered nhưng engine trả E_UNSUPPORTED (T9 #64) → nút disabled + `không hỗ trợ`; event `system-audio-chunk` không emitter → không listen |
| G-27 | App identity / About | **DONE** | `apply_app_identity {request:{source,name,version}}`, `reset_app_identity`, `get_app_identity_state` → khối "App identity / About" |
| G-28 | KaTeX render | **SKIPPED** | Không có asset KaTeX local; cấm CDN/CDN-resources → ghi nhận (cần vendor thư viện nếu muốn) |

Tổng: **DONE 10** (G-01/02/04/15/19/20/21/23/27 + G-05 xử lý trung thực) ·
**PARTIAL 11** (G-03/07/08/09/10/11/13/14/22/25/26) · **SKIPPED 7** (G-05* /06/12/16/17/18/24/28 —
G-05 tính là skipped nhưng có control honest).

## 3. Bảng §6.2 (tên khác) — đã đổi / giữ

| `ui/` trước | Xử lý T10 | Lý do |
|---|---|---|
| `start/stop_env_log_cleaner_monitor`, `get_env_log_cleaner_status` | **ĐỔI** sang `start/stop_seb_log_cleaner_monitor`, `get_seb_log_cleaner_status` | Tên legacy (tsv r63/r73/r28) — cả 6 tên đều registered, đổi 1-1 |
| `apply_settings`/`get_settings` | **GIỮ** | Legacy không thấy lệnh chung (GAP-SET-01, grep 0 match) — đây là đường rebuild có thật; riêng 2 khoá lifecycle đổi sang `apply_lifecycle_settings` (tsv r2) và 2 khoá setter đổi sang `set_content_protection`/`set_kiosk_allow_switch_desktop` (tsv r43/r45) |
| `seb_status`/`get_engine_status` | **GIỮ** + bù | Legacy không có status tổng hợp → thêm bảng monitor theo cơ chế bằng đúng 6 `get_*_monitor_status` + `get_detected_programs` + `get_program_detection_state` (đúng tên legacy) |
| `quiz_ask`/`capture_preview`/`chatgpt_*` | **GIỮ** | Cố ý khác (mục 4 dưới) — legacy flow `show_region_selector` được thêm như nút disabled trung thực |
| `check_update`/`install_update` | **GIỮ** | Legacy dùng chunk frontend `checkForUpdates`, tên lệnh 🔶 không chắc → giữ tên rebuild, đã có thật |
| nút Close | **GIỮ** window API | Legacy close→tray ước tính nhưng tray = E_UNSUPPORTED → `win.close()` + tooltip giải thích |
| polling 4s | **GIỮ** | Rebuild chỉ emit 2 event thật (`session-ended`, `click-through-state-changed`) — cả 2 đã được listen; phần còn lại vẫn polling (ghi chú trong code) |

## 4. Cố ý khác — GIỮ (không đổi, xem `app.js` header comment)

1. **Panel ChatGPT web** + `quiz_ask`/`quiz_ask_image`/`capture_preview`/`btn-send-chatgpt`/`chatgpt_*` — vắng trong 85 lệnh legacy (user-mandated, T15).
2. **Copy tiếng Việt** toàn bộ (`lang="vi"`).
3. **3 nhóm Quiz/Private/Status** giữ nguyên (đánh số 1/2/3) — trình bày đóng thành tab theo G-02; grouping khác legacy 1 cột.
4. **Palette base GitHub dark + brand "Hepi"/v0.0.1** (§6.4) — chỉ *thêm* token `--status-info/progress/warning/success/error` + `--app-opacity`/`--fg-rgb`/`--accent-rgb` theo §2.6 cho chrome/status.
5. **Polling 4s** thay event-driven (rebuild thiếu emitter).

Khác biệt an toàn (bổ sung, ghi rõ trong UI): nút "Ẩn ảo cửa sổ" tự hiện lại sau 20 giây —
bản rebuild không có phím tắt khôi phục như legacy (ghost-nav), tránh kẹt cửa sổ vô hình.

## 5. Điều khiển §3 đã nối lệnh thật (tóm tắt)

| Nhóm §3 | Lệnh wired |
|---|---|
| §3.1 help/tabs | state local (lệnh chưa đăng ký — xem G-01/G-02); context dùng `get_program_detection_state` |
| §3.2 region | `capture_preview` (chụp thật); nút legacy `show_region_selector`/`show_persistent_overlay` disabled E_UNSUPPORTED |
| §3.3 quiz overlay | `show/hide_quiz_answer_overlay`, `select_question_number` → disabled E_UNSUPPORTED |
| §3.7 settings | `apply_lifecycle_settings`, `set_content_protection`, `set_kiosk_allow_switch_desktop`, `set_topmost_keeper_enabled`, `hide_from_task_switcher`, `set_window_virtually_hidden`, `get_rust_shortcuts`(+`update_global_shortcuts` disabled), `apply/reset/get_app_identity_state`, `restart_as_admin`; nhóm toggle còn lại qua `apply_settings` (GAP-SET-01) |
| §3.8 SEB | `scan_and_clean_seb_logs`, `switch_to_seb/…default_desktop`, `trigger_emergency_exit`, 6 cặp `start/stop_*_monitor` + 6 `get_*_monitor_status`, `start/stop/get_seb_log_cleaner_monitor/status`, `get_detected_programs`, `set_window_virtually_hidden` — display "Admin" có qua `seb_status.admin` (`check_admin_status` registered nhưng không invoke riêng, cùng thông tin) |
| §3.9 ghost/click-through | `toggle_click_through`, `get_click_through_snapshot`, event `click-through-state-changed`; ghost disabled E_UNSUPPORTED |
| §3.12 sidekick/updater | `set_sidekick_active`, `check_update`, `install_update` |
| §3.6 launcher | `launcher_rebuild`, `launcher_get_scopes` |

Không nối được (lệnh **chưa đăng ký** trong `runtime.rs`, không invoke được):
`toggle/get/set_help_panel*`, `sync_help_overlay`, `set/get_active_tab`, `open/close_ai_response_window`,
`start/stop/get/update_text_grabber*`, `launcher_toggle/hide/get_status/apply_settings`,
`history_*` (G-16), `diagnostics_*` (G-17), `get/refresh/clear_entitlement*` (G-18),
`check/reset_media_permission`, `backup_seb_logs`, `open_seb_log_directory`,
`is_sidekick_installed`, `restore_sidekick` — tất cả hiện trong UI bằng nút disabled
+ tag `chưa có lệnh` hoặc khối ghi chú trung thực; **không có nút nào giả thành công**.

## 6. Events §4 + hotkeys §5

- **Toast**: chưa có lib trong `ui/` → toast plain JS (`.toast.success/error/info`, auto-dismiss ~3.2s) đúng kiểu sonner; lỗi invoke đi qua `toastErr()` — `E_UNSUPPORTED` dịch thành "không hỗ trợ trong bản rebuild" (không nuốt).
- **Event listen** (chỉ event `runtime.rs` thật sự emit — grep `.emit` trong crates = 2): `click-through-state-changed` (cập nhật snapshot), `session-ended` (toast). Các event legacy khác (`help-panel-changed`, `active-tab-changed`, `text-captured`, `seb-*-patched`, `wda-bypass-*`, …) **không listen** — không có emitter.
- **Hotkeys frontend** (chỉ phần backing có thật): `F1` toggle help (local), `Ctrl+Tab`/`Ctrl+Shift+Tab` chuyển tab (local), `Ctrl+Enter` hỏi (local), `Ctrl+Alt+Q` → `trigger_emergency_exit` (lệnh registered). **Bỏ** Ctrl+E/F3/Ctrl+Shift+C/F4/Ctrl+Space/Ctrl+Shift+V (E_UNSUPPORTED hoặc chưa có lệnh) — liệt kê trong help panel mục "Không hỗ trợ" với `kbd.off`.

## 7. Files changed

| File | Đổi gì |
|---|---|
| `ui/index.html` | Viết lại: header 46px + dropdown + nút tròn 28px (G-04/05/23), tab bar pill + indicator (G-02), 3 tab-content theo 3 panel cũ, status bar kbd (G-21), help panel 350px (G-01/03), khối controls mới theo §3, 17 nút disabled trung thực, toast container, sửa bug picker nằm ngoài `</html>` |
| `ui/styles.css` | Viết lại: token §2.6 (`--status-*`, `--app-opacity`, `--fg-rgb`), theme light (G-23), `.header/.control-btn/.dropdown-*` (§2.1), `.tabs/.active-indicator` (§2.2), `.status/kbd` (§2.3), `.help-panel + slideIn` (§2.4), `.unsup-tag`, `.mon-row`, `.hotkey-*`, `.toast`, nội dung 620px (G-22 partial) |
| `ui/app.js` | Viết lại: toast, toggle wiring theo lệnh legacy, monitor §3.8, window-protection/click-through + event, launcher/sidekick, program detection, hotkey editor, identity, tabs/help/theme/hotkeys, header comment 5 mục cố ý khác |
| `docs/T10-REPORT.md` | báo cáo này |

Không đụng: Rust (`crates/*`), `docs/PARITY-IPC.md`, `docs/LEGACY-UI.md`, `docs/T9-REPORT.md`, `docs/SVA-*`, `tauri.conf.json`.

## 8. Giới hạn còn lại (nói thật)

1. G-02/G-01 sync backend (`set_active_tab`, `toggle_help_panel`, guidance) chờ lệnh đăng ký — hiện state local, mất đồng bộ đa-window (rebuild cũng 1 window).
2. G-22 không đổi được kích thước cửa sổ thật (`minWidth:900` trong conf — ngoài phạm vi file được đụng).
3. G-28 KaTeX cần vendor asset local (cấm CDN) — bỏ.
4. Nút "Ẩn ảo cửa sổ" tự restore sau 20s (deviation an toàn, §4) — nếu T11 có hotkey khôi phục backend thì bỏ timer.
5. Nhãn nút tiếng Việt theo evidence ⚠️ MED (legacy không trích được HTML) — đúng mức chắc chắn của LEGACY-UI §7.
