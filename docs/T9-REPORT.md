# T9-REPORT — IPC parity: sửa 10 PARTIAL + core MISSING (docs/PARITY-IPC.md)

Ngày: 2026-12-15 · Task: `docs/TASKS-PARITY.md` §T9 · Baseline: 50 test xanh →
kết thúc: **62 test xanh (20 bin hepi + 42 hepi-core), 0 failed, 0 warning**.

Matrix `docs/PARITY-IPC.md` KHÔNG sửa (thuộc T8) — báo cáo này là ghi nhận
trạng thái; T8/T11 cập nhật matrix theo đây.

## 1. Acceptance output

```
> cargo build --workspace
   Compiling hepi v0.0.1 (D:\project\hepii\crates\hepi-app)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.44s
   (0 warnings)

> cargo test --workspace
test result: ok. 20 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.08s
test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 0 passed; 0 failed; ... (3 crates rỗng)
   (0 warnings)
```

50 test cũ giữ nguyên (0 sửa assertion); 12 test mới ở §5.

## 2. 10 dòng PARTIAL — sửa xong

| # | Lệnh | Sửa | Bằng chứng |
|---|------|-----|-------------|
| 1 | `apply_app_identity` | `identity_args()` gộp `{request:{source,name,version}}` với form phẳng cũ; form phẳng thắng, thiếu lấy từ request | test #7 — hai form cho tuple giống hệt nhau |
| 58 | `start_kiosk_monitor` | body thật: bật cờ `KIOSK_MONITOR` mà `runtime.rs::monitor_loop` đã đọc (vòng always-on sẵn có — không bịa engine) | test #4 |
| 61 | `start_patch_enforcement_monitor` | bật cờ `PATCH_ENFORCEMENT_MONITOR`; runtime gated cả `settings.seb_patch_enforcement` lẫn cờ này | test #4 |
| 67 | `start_wda_monitor` | nhận `{processNames}` → lưu vào `WDA_PROCESS_NAMES`, mỗi chu kỳ dùng thay `settings.selected_programs`; form không tham số giữ hành vi cũ | test #3 — start×2 vẫn ghi danh sách mới (R4) |
| 68 | `stop_clipboard_bypass_monitor` | `MonitorCell::stop()` — vòng `engine_monitor_loop` đọc `alive(gen)` mỗi 200 ms, thoát thật | test #2 — **join thread bằng chứng** |
| 69 | `stop_kiosk_monitor` | tắt cờ → runtime ngưng companion-spawn + tự chuyển desktop (kèm dọn companion đang spawn); giữ nguyên `rollback_all()` như cũ | test #4 + gate trong `monitor_loop` |
| 70 | `stop_lockscreen_bypass_monitor` | `MonitorCell::stop()` + generation | test #2 |
| 71 | `stop_log_filter_monitor` | `MonitorCell::stop()` + generation (start×2 ≡ ×1) | test #2 |
| 72 | `stop_patch_enforcement_monitor` | tắt cờ → runtime ngưng `patch_enforcement::apply_now*` ở chu kỳ kế tiếp (cả nhánh SEB lẫn SVA) | test #4 + 2 gate trong `monitor_loop` |
| 75 | `stop_wda_monitor` | `WDA_MONITOR` cờ + thế hệ; vòng WDA sinh ở start giờ đọc `alive(gen)`; nhận cả `processName` (legacy) | test #3 — **join thread bằng chứng** |

2 dòng ALIAS còn lại cũng đóng trong phạm vi param:

| # | Lệnh | Sửa |
|---|------|-----|
| 28 | `get_seb_log_cleaner_status` | nhận `{destination}` — echo `destination` + `logDir` trỏ đúng đích; thiếu ⇒ `null` + alias đồng nhất `get_env_log_cleaner_status` |
| 40 | `scan_and_clean_seb_logs` | nhận `{destination}` — dọn **đúng** thư mục truyền vào (phạm vi vẫn theo target qua `clean_dir_for`, R2); đích không tồn tại ⇒ `E_NO_TARGET` (R5: không báo dọn khi không dọn gì) |

## 3. MISSING core — 20 lệnh implement

| # | Lệnh | Cách làm |
|---|------|----------|
| 2 | `apply_lifecycle_settings` | `LifecyclePatch` (`{settings:{launchAtStartup,keepRunningInTray}}` + khoá top-level) → `lifecycle_merge` chỉ đụng 2 khoá → `store_settings` → bật/tắt autostart **ngay**; sync cả mỗi boot trong `setup()` (§5.1 #3). `keepRunningInTray` chỉ lưu — rebuild chưa có tray, không giả "đã chạy tray" |
| 15 | `get_click_through_snapshot` | `{enabled, applied}` — `applied` đọc style cửa sổ thật (`GetWindowLongPtrW`), không có cửa sổ ⇒ `false` |
| 16/20/21/22/23/31 | 6 `get_*_monitor_status` | shape `{running, enabled, intervalMs}` — `running` = cờ thật của `MonitorCell`, `enabled` = cờ engine trong settings, `intervalMs` = chu kỳ thật của vòng đó |
| 24 | `get_program_detection_state` | `{active, program}` đọc state mà #46 ghi |
| 27 | `get_rust_shortcuts` | **map rỗng `{}` trung thực** — rebuild không đăng ký accelerator legacy nào; không bịa giá trị phím |
| 32 | `hide_from_task_switcher` | `{hide}` → `WS_EX_TOOLWINDOW` trên cửa sổ chính, predicate đọc lại style |
| 43 | `set_content_protection` | lưu `settings.content_protection` + `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`, predicate đọc affinity thật (`assertions::wda_excluded/clear`) |
| 45 | `set_kiosk_allow_switch_desktop` | ghi `settings.seb_desktop_switch` — vòng `monitor_loop` đã đọc sẵn, chỉ thiếu IPC setter |
| 46 | `set_program_detection_state` | `{active, program}`; runtime sync mỗi tick từ phát hiện thật (backend truth — state không bao giờ treo giả, R8) |
| 47 | `set_sidekick_active` | active ⇒ lưu + tắt hết `desktop::Hotkeys`; dừng ⇒ khôi phục đúng giá trị trước đó; dừng khi chưa suspend = no-op |
| 48 | `set_topmost_keeper_enabled` | tách cờ `TOPMOST_KEEPER` khỏi lớp chặn `WM_CLOSE`; **mặc định bật** (zero regression — vòng cửa sổ cũ không đổi hành vi) |
| 49 | `set_user_click_through` | `WS_EX_TRANSPARENT\|WS_EX_LAYERED`, predicate đọc style, phát `click-through-state-changed` với snapshot thật |
| 50 | `set_window_virtually_hidden` | `ShowWindow(SW_HIDE/SW_SHOWNOACTIVATE)` + cờ `VIRTUALLY_HIDDEN` — `ensure_visible` của guard KHÔNG bật lại cửa sổ trong trạng thái này |
| 64 | `start_system_audio_capture` | bind IPC vào `audio::start()` thật — engine hôm nay trả `E_UNSUPPORTED` ⇒ IPC chuyển thẳng mã (không fake `Ok`) |
| 80 | `toggle_click_through` | cùng body #49; thiếu `enabled` ⇒ lật trạng thái hiện tại |

Các lệnh nhóm cửa sổ (15/32/43/49/50/80) đều **predicate đọc lại từ cửa sổ
(R10)** — trả `{enabled, applied}`, không echo vui. Unit test headless không
mở được cửa sổ ⇒ test cover shape helper + cờ trạng thái; đường cửa sổ xác
minh bằng predicate design.

## 4. MISSING core — 19 lệnh E_UNSUPPORTED (trung thực, R5)

Mỗi lệnh đăng ký thật trong `runtime.rs`, nhận đúng tham số legacy (nếu có)
để invoke không vỡ, trả `Err("E_UNSUPPORTED")` — không bịa trạng thái:

| # | Lệnh | Lý do (1 dòng) |
|---|------|----------------|
| 3 | `capture_persistent_region` | thiếu persistent-overlay window (#33/#52) — `capture_region` có nhưng không có bề mặt overlay |
| 7 | `close_region_selector` | rebuild chọn vùng bằng DOM picker (`ui/app.js:203`), không dựng lại cửa sổ selector native |
| 25 | `get_quiz_answer_overlay_state` | không có code overlay quiz nào trong crates |
| 26 | `get_quiz_answer_overlay_window_position` | như #25 |
| 33 | `hide_persistent_overlay` | không có persistent overlay window |
| 34 | `hide_quiz_answer_overlay` | không có quiz overlay (nhận `{clearAnswer}`) |
| 35 | `hide_to_tray` | không có code tray trong rebuild (chỉ profile `SysTrayHost`) |
| 39 | `reset_quiz_answer_overlay_position` | không có overlay |
| 41 | `select_question_number` | không có hàng đợi quiz overlay (nhận `{number}`) |
| 44 | `set_ghost_input_mode` | ghost = keyboard hook riêng phát `ghost-input:*`/`ghost-nav:*` (legacy `ghost_mode.rs`), không có hạ tầng rebuild; ngữ nghĩa GAP-02 (nhận `{active}`) |
| 51 | `show_from_tray` | không có tray |
| 52 | `show_persistent_overlay` | thiếu persistent overlay window |
| 53 | `show_quiz_answer_overlay` | không có overlay (nhận đủ 6 tham số legacy) |
| 54 | `show_region_selector` | DOM picker đã có — không dựng lại cửa sổ native |
| 57 | `start_key_hold_capture` | hook desktop có nhưng chưa bind capture theo giữ phím |
| 62 | `start_quiz_answer_overlay_reposition` | không có overlay (nhận đủ 4 tham số legacy) |
| 66 | `start_typing_text` | `inject.rs` là framework patch, không có helper typing phím |
| 81 | `toggle_ghost_mode_with_shortcuts` | hạ tầng ghost không có (như #44) |
| 83 | `update_global_shortcuts` | rebuild không đăng ký accelerator legacy (`get_rust_shortcuts` = `{}`) — hook có binding cố định, không rebind được theo `{oldAccelerators,newAccelerators}` |

`start_system_audio_capture` (#64) **không** nằm trong danh sách này: đã
bind vào engine thật; hôm nay engine trả `E_UNSUPPORTED` — nếu sau này
WASAPI bind xong, IPC tự đúng mà không cần sửa.

## 5. Danh sách bỏ qua (ngoài core — 15 dòng MISSING niche)

Theo T9 spec (ưu tiên core), các dòng niche chưa đụng tới, lý do như matrix
T8: diagnostics ×6 (#8–#13), help-panel ×5 (#14/#19/#42/#79/#82),
`read_files_base64` (#37), `reset_media_permission` (#38),
`start_clean_uninstall` (#55), `write_attachment_preview_temp` (#85).
Các dòng DEFERRED (GAP-04/GAP-05, text grabber, cửa sổ AI riêng…) giữ nguyên
lý do cũ trong matrix.

## 6. needs-settings-change

**Rỗng.** Không thêm khoá settings nào mới — mọi trạng thái dùng field có
sẵn (`content_protection`, `seb_desktop_switch`, `launch_at_startup`,
`keep_running_in_tray`, `env_target`, `selected_programs`, `seb_*`) hoặc
static process-local (`MonitorCell`, `PROGRAM_DETECTION`/`SIDEKICK_SAVED`,
cờ `window_guard`). Không có kho lưu cấu hình song song.

## 7. Test mới (12) + sửa call site

1. `monitor_cell_generation_stops_loop` — start/stop/generation/R4.
2. `engine_monitors_honor_stop` — #68/#70/#71: stop quan sát được + **join
   thread chứng minh vòng lặp thoát** (settings `envTarget=sva` ⇒ skip
   reconcile, không đụng engine thật).
3. `wda_monitor_stops_and_honors_process_names` — #67/#75: `processNames`
   lưu/ghi cả khi start idempotent; join chứng minh vòng WDA thoát.
4. `kiosk_and_patch_monitor_toggle_real_flags` — #58/#69/#61/#72.
5. `scan_and_clean_honors_destination_param` — #40: dọn đúng đích (marker
   biến mất, file sạch lần 2 ⇒ `Ok(0)`), thiếu/mùi ⇒ `E_NO_TARGET`.
6. `log_cleaner_status_honors_destination_param` — #28: echo `destination`,
   `logDir` theo đích, alias `None` đồng nhất tên trung tính.
7. `identity_args_request_and_flat_forms_equal` — #1.
8. `lifecycle_merge_touches_only_two_fields` — #2/#45: đúng 2 khoá đổi,
   top-level thắng, empty patch = identity.
9. `program_detection_state_roundtrip` — #24/#46.
10. `unsupported_commands_report_honest_error` — 19 lệnh + #64 + #27.
11. `sidekick_and_topmost_state_roundtrip` — #47/#48.
12. `monitor_status_getters_report_real_flags` — #16/#20–23/#31: `running`
    trùng cờ thật từng monitor.

Sửa call site do đổi arity (5 chỗ, assertion giữ nguyên — sửa cơ học):
`scan_and_clean_seb_logs()` → `(None)` ×1; `get_seb_log_cleaner_status()`
→ `(None)` ×4 (trong `commands.rs` tests). `start_wda_monitor`/
`stop_wda_monitor`/`apply_app_identity` thêm param **tuỳ chọn** — không có
call site test nào đổi.

## 8. Files changed

| File | Đổi gì |
|------|--------|
| `crates/hepi-app/src/commands.rs` | `MonitorCell` + `engine_monitor_loop` + `monitor_cmd!` (cờ+generation), WDA loop có cờ, kiosk/patch wiring, 6 status getter, `scan_clean_body`/`log_cleaner_status_body` (destination), `identity_args`, `LifecyclePatch`/`lifecycle_merge`/`store_settings`, setters #43/#45/#48, nhóm cửa sổ #15/#32/#49/#50/#80, #24/#46, #27/#47, #64, macro `unsupported_cmd!` + 19 lệnh, 12 test mới |
| `crates/hepi-app/src/window_guard.rs` | tách `TOPMOST_KEEPER` khỏi cờ chặn `WM_CLOSE`; cờ `VIRTUALLY_HIDDEN`/`CLICK_THROUGH`; `apply_click_through`/`click_through_actual`/`apply_virtual_hidden`/`apply_task_switcher_hidden`/`apply_content_protection` (đều predicate đọc lại, R10); `ensure_visible` tôn trọng virtual-hide |
| `crates/hepi-app/src/runtime.rs` | đăng ký 39 lệnh mới; gate companion-spawn + desktop-switch theo `kiosk_monitor_running()`, gate patch-enforcement theo `patch_enforcement_monitor_running()` (cả 2 nhánh target); sync `sync_program_detection` mỗi tick; sync autostart theo settings mỗi boot (§5.1 #3) |
| `crates/hepi-core/src/desktop.rs` | thêm `pub fn hotkeys() -> Hotkeys` (getter cho suspend/resume #47) |

Không đụng: `ui/*`, `docs/PARITY-IPC.md`, `docs/SVA-DESIGN.md`,
`hepi-core/{sva,log_cleaner,patch_enforcement,settings,env}.rs`.

## 9. Giới hạn còn lại (nói thật)

- Nhóm cửa sổ (#15/#32/#43/#49/#50/#80) không có test headless mở được
  cửa sổ — verified bằng predicate read-back design + shape test; cần phiên
  chạy thật để xác nhận `applied=true` trên máy có cửa sổ.
- Shape `request` của #1 đọc ba khoá chuẩn `source/name/version` theo
  GAP-02 (shape legacy chưa xác nhận 100%) — hai form đã test hoà vào nhau.
- Shape `{enabled, applied}` cho nhóm cửa sổ và `{running, enabled,
  intervalMs}` cho status getter theo suy luận từ call site legacy
  (`ipc-calls.tsv`) — GAP-02: nếu T8 xác nhận shape khác, chỉnh tại đây.
