# LEGACY-UI.md — Recon UI legacy (T7)

Mục tiêu: mô tả đủ để clone UI legacy 99% (T10). Mỗi mục có dẫn chứng + mức chắc chắn.

## 0. Phương pháp, nguồn bằng chứng, caveats

### 0.1 Nguồn

| Nguồn | Đường dẫn | Vai trò |
|---|---|---|
| Strings binary legacy | `docs/raw/strings-hepi.txt` (154.770 dòng) | **Chính**. Trích từ `D:\software\Hepi\hepi.exe` (39.854.080 B) bằng `docs/tools/strings_extract.py` (ASCII-run + UTF-16LE, kèm offset file). Dòng `L{line}` = dòng trong file, `{hex}` = offset file |
| IPC snippets | `docs/raw/ipc-calls.tsv` (85 dòng) | **Chính**. Mỗi dòng = 1 lệnh `invoke` thật + đoạn JS minified quanh call site (trích từ asset frontend legacy — file asset đã mất khỏi đĩa) |
| Runtime logs | `docs/raw/runtime/logs/*.log` | **Chính**. Log webview có `function@file:line` → lifecycle, luồng khởi động, kích thước cửa sổ, sự kiện |
| Settings mẫu | `docs/raw/runtime/appdata/settings.json` | Shape cài đặt 8 nhóm (R-08) |
| Asset 0.30.0 (SECONDARY) | `%TEMP%\opencode\t7_frontend\` (227 file + `_manifest.json`) | **Phụ** — chỉ để lấp chỗ trống, luôn ghi rõ `SECONDARY` |
| Binary 0.30.0 | `D:\project\hepii\Hepi_0.30.0_x64-portable\Hepi.exe` | Nguồn asset SECONDARY |

### 0.2 Caveats (đọc trước khi dùng tài liệu này)

1. **Binary vàng `Hepi_0.20.9_x64-portable` KHÔNG tồn tại** (đã verify). Strings lấy từ bản `D:\software\Hepi\hepi.exe`, chuỗi version nội bộ là **`0.20.8`** (offset `01c31c40`, `025dfd40`, `025dfe64`); log runtime cũng ghi `current=0.20.8` (log `Hepi_2026-11-10_06-02-35.log:18`). Chênh lệch 0.20.8↔0.20.9 không xác định được → mục nào nhạy version đánh dấu **ESTIMATE**.
2. **Không tách được HTML shell của trang legacy.** Đã thử: (a) quét `<!DOCTYPE` trong binary → không có; (b) giải nén brotli theo cặp `[32B hash][path][brotli]` trên 0.30.0 → chỉ `/onboarding.html` (offset `019f15ff` trong 0.30.0) có HTML thật; quét toàn bộ 43.653 vị trí `0x1b` → chỉ 1 trang HTML. Các trang khác không lưu brotli-after-path. ⇒ **Cấu trúc HTML class/id ở dưới là dựng lại** từ: CSS SvelteKit (0.30.0, SECONDARY), snippets ipc-calls.tsv, strings, log. Mức chắc chắn ghi từng mục.
3. **Extractor ASCII bỏ sót tiếng Việt UTF-8** (byte ≥0x80 cắt run). Nhưng log chứng minh UI có i18n tiếng Việt: `Hepi_2026-11-10_06-02-35.log:30` → `Ph�m t?t da du?c kh?i t?o th�nh c�ng` ("Phím tắt đã được khởi tạo thành công"), và log `Hepi_2026-11-05_17-06-19.log:54` → `No language set, navigating to /language-select`. ⇒ **Nhãn UI legacy là tiếng Anh (base) + bản dịch runtime**; chuỗi tiếng Việt KHÔNG xuất hiện trong strings-hepi.txt là giới hạn của extractor, không phải UI không có tiếng Việt.
4. File `ui/index.html`, `ui/app.js`, `ui/styles.css` đang có sửa đổi chưa commit của người dùng — bảng đối chiếu §6 đọc theo trạng thái hiện tại trên đĩa.

### 0.3 Ký hiệu mức chắc chắn

- ✅ **HIGH** — chuỗi/snippet trực tiếp trong strings hoặc ipc-calls.tsv.
- ⚠️ **MED** — suy ra gián tiếp (log + snippet + CSS 0.30.0 khớp nhau).
- 🔶 **ESTIMATE** — chỉ có bằng chứng phụ (0.30.0) hoặc phán đoán; có thể sai ở 0.20.8/0.20.9.

---

## 1. Trang, cửa sổ, luồng khởi động

### 1.1 Danh sách trang (SvelteKit multi-page, mỗi trang 1 `.html` nhúng) ✅ HIGH

Tất cả chuỗi path nằm trong strings-hepi.txt (offset = trích trực tiếp):

| Route | Offset strings | Ghi chú |
|---|---|---|
| `/index.html` | `01a657a4` (L135160) | Cửa sổ chính. Node `nodes/2.*.js` (log) |
| `/fullscreen-overlay.html` | `01a13f1f` (L134526) | Overlay toàn màn hình |
| `/region-selector.html` | `01b5a891` (L137120) | Chọn vùng chụp (cửa sổ riêng) |
| `/region-overlay.html` | `01aaf893` (L135769) | Overlay vùng đã chụp |
| `/ai-response.html` | `01a867a7` (L135446) | Cửa sổ trả lời AI (speech) |
| `/launcher.html` | `01aaed7e` (L135764) | Launcher app (Ctrl+Space) |
| `/quiz-answer-overlay.html` | `01bac031` (L137763) | Overlay đáp án quiz |
| `/language-select.html` | `01af965f` (L136345) | Node `nodes/5.*.js` (log `:71`) |
| `/login.html` | `01b08117` (L136461) | Node `nodes/6.*.js` (log `:92`) — đăng nhập thiết bị |
| `/onboarding.html` | `01b7542e` (L137342) | Sau login nếu chưa onboard |
| `/profile.html` | `01a92bd6` (L135559) | Trang hồ sơ (dropdown header) |
| `/settings.html` | `01ad7311` (L136103) | Trang cài đặt |
| `/diagnostics-dev.html` | `01ad6e0e` (L136102) | Dev/diagnostics |
| `/seb-guide.html` | `01af965f` (L136345) | Hướng dẫn SEB |
| `/update-required.html` | `019c4980` (L133873) | Ép nâng cấp |

Cũng có: `/_app/version.json` (L136878), asset KaTeX (L135413) → **render toán/markdown trong câu trả lời** ⚠️ MED.

### 1.2 Luồng khởi động (log, HIGH)

Từ `Hepi_2026-11-05_17-06-19.log` + `Hepi_2026-11-10_06-02-35.log`:

1. `nodes/2` mount → `Main window mounted and ready` (log 11-05 `:16`, 11-10 `:17`).
2. `ye.checkVersionMigration` → migration settings giữa 2 version (`:18`, `:20`).
3. `loadAndApply` (settings) — nếu chưa có entitlement → **ERROR** `Failed to load settings: ENTITLEMENT_REQUIRED` (11-10 `:24`); nếu OK → `Settings loaded with taskbar hiding deferred until services are initialized` (11-05 `:26`).
4. Init service theo thứ tự (tất cả gating bằng entitlement): TypingService → ShortcutService (`registerCaptureRegionShortcut Ctrl+E`, `registerKeyHoldShortcut F3`, movement Ctrl+↑↓←→) → TauriService → KeyHoldCaptureService → ProgramDetection → WdaBypass → SEB bypasses (kiosk/log filter/log cleaner/patch/clipboard/lockscreen — log `:36-41` 11-10: *"...enabled but entitlement is unavailable - skipping auto-start"*) → GhostMode → TextGrabber (auto-start `:47`) → QuestionSelection → HoverCaptureGuidance → **`Navigate-to-tab listener initialized`** (`:50`).
5. Cổng onboarding/auth: `Language, early access, authentication, and onboarding verified, continuing to app` (11-10 `:60`, `nodes/2:34210`). Nếu chưa có ngôn ngữ → `/language-select` (11-05 `:54`); login bằng **device-code** → `Verification URL: https://app.easyquiz.cc/login?app=hepi&login_code=…` (11-05 `:92`, `nodes/6:4368`), poll `AUTHORIZATION_PENDING` → token (`:103-132`); sau login `postLoginOnboardingCompleted: false` → redirect `/onboarding` (`:165-166`).
6. Update check: `Checking for updates...` → `No updates available` (chunk `C7YUT9VL.js`/`XOqDxkT6.js`, `:59/:83` 11-05).

### 1.3 Hình học cửa sổ chính ⚠️ MED (log HIGH, diễn giải MED)

Log `nodes/2:32927/33124` liên tục:

- **Rộng cố định `775px` physical @ `scale=1.25`** ⇒ **620 logical px**.
- **Cao tự khớp nội dung**: `content=170px (logical) = 213px (physical) → target=775x213`; các mốc cao thấy trong log: 213, 242, 530, 538, 588, 615, 619, 632, 642, 647, 692, 750 (physical). Collapsed = 170 logical.
- Threshold bỏ qua resize < ~5px (`Skipped resize ... < threshold`).
- Kích hoạt qua `Window resize requested via eventBus` (`nodes/2:41207`) ⇒ UI tự báo `eventBus` → backend resize.
- `applyDeferredPrivacySettings` (`nodes/2:30905`) — áp taskbar-privacy sau khi service init.

⇒ **Legacy: 1 cửa sổ dọc, rộng 620 logical, cao co giãn theo nội dung — KHÔNG phải 3 cột static như `ui/` hiện tại.** 🔶 (0.20.9 có thể giống; ESTIMATE phần "3 cột không phải layout legacy").

---

## 2. Bố cục & chrome (dựng lại — HTML shell không tách được)

Nguồn phụ: CSS SvelteKit trích từ 0.30.0 (`%TEMP%\opencode\t7_frontend\`) + snippets tsv. **SECONDARY** — nhưng cùng dòng codebase SvelteKit nên ⚠️ MED cho 0.20.8.

### 2.1 Header/titlebar ⚠️ MED (SECONDARY CSS)

`_app/immutable/assets/2.MXPkw9Vc.css` (0.30.0):

- `.header` — `display:flex; justify-content:space-between; padding:7px; min-height:46px; -webkit-app-region:drag` ⇒ **header 46px kéo được cửa sổ**.
- `.controls` (`app-region:no-drag`) chứa `.control-btn` — `width:28px; height:28px; border-radius:round; background:transparent`, hover `rgb(var(--fg-rgb)/.1)` ⇒ **nút window tròn 28×28** (tối thiểu 2 nút: minimize/close; số nút 🔶 ESTIMATE).
- `.dropdown-container` / `.dropdown-menu` (absolute, `top:calc(100%+4px); right:0`, `backdrop-filter:blur(12px)`, `min-width:150px`, radius 12px) + `.dropdown-item` (`padding:7px 12px; font-size:13px; radius:8px`) + `.dropdown-item.danger` (hover `#ff6464`) ⇒ **dropdown header (menu hồ sơ)** — khớp snippet tsv r35: `await ue("/profile"), … j.emit("header:dropdown-toggl…")` ✅ HIGH (sự kiện + điều hướng `/profile`).
- Theme: `:root[data-theme=light]` override ⇒ **2 theme sáng/tối, đổi bằng attr `data-theme`** ⚠️ MED.

### 2.2 Thanh tab ⚠️ MED (SECONDARY CSS) + HIGH (IPC)

- CSS `2.MXPkw9Vc.css`: `.tabs` — pill `border-radius:20px; background:rgb(var(--fg-rgb)/.08); padding:2px; gap:2px`, `.tab` — `font-size:12px; padding:5px 12px; min-width:60px`, `.active-indicator` trượt `transform .3s cubic-bezier(.4,0,.2,1)` ⇒ **tab bar dạng viên thuốc, có indicator trượt**.
- IPC xác nhận tab tồn tại: `get_active_tab`, `set_active_tab {tab}` (tsv r14, r42), event `active-tab-changed` (strings L139839, offset `01c35e40`), `navigate-to-tab` (L140333, `01c5b6cd`), snippet r42: `set_active_tab({tab:Y}) … Failed to sync active tab to backend from layout` ⇒ **tab state sync backend, đổi tab phát `navigate-to-tab`** ✅ HIGH.
- Số tên tab: 🔶 không thấy chuỗi nhãn tab trong strings (vd "Quiz"/"Private"). r82 thấy shortcut `switchTab` (action name `01c5b9c8`). Tên tab = ESTIMATE.

### 2.3 Vùng nội dung + status bar ⚠️ MED (SECONDARY CSS)

- `3.rwRJ2b3p.css` (0.30.0): `.content-area` (`flex:1; min-height:0`), `.status-bar` (theme light `#fff`), `.settings-button`, `.source-btn.active`, `.history-panel` (`height:480px` + scroll custom6px), `.tab-content` / `.tab-content.active` (`display:none/flex`) ⇒ **mỗi tab 1 `.tab-content`, panel history cao 480px**.
- `2.MXPkw9Vc.css`: `.status` — `padding:8px 12px; background:#1e1e2133; border-top; display:flex; justify-content:space-between` chứa `.shortcuts` + `.shortcuts-grid` + `kbd` (18px, radius 4px, font 10px Segoe UI) + `.shortcut-label` ⇒ **dưới cùng có status bar hiển thị phím tắt dạng `kbd`**.

### 2.4 Help panel ⚠️ MED (SECONDARY CSS) + ✅ HIGH (IPC)

CSS `13.BC53yEdM.css` (0.30.0):

- `.help-panel` — `position:fixed; bottom:8px; right:8px; width:350px; background:rgba(20,20,23,var(--app-opacity,.9)); border-radius:12px; backdrop-filter:blur(16px); z-index:9998` + animation `slideIn .3s` (translateX 30px→0).
- `.panel-header` (`padding:10px 16px`, `h3` 13px/600) + `.toggle-shortcut` (nút bật/tắt có phím tắt).
- `.panel-content` (`padding:12px 16px`) chứa `.context-hint` (`background:#dadada1a; radius:4px; font-size:12px`), `.shortcut-category` (`h4` 11px uppercase), `.shortcut-item` (mô tả trái / `kbd` phải).

IPC ✅ HIGH: `get_help_panel_visible`, `toggle_help_panel` (tsv r19, r82), event `help-panel-changed` (tsv r14; strings L139844 `01c35fe8` là `guidance-panel-changed`, `help-panel-visible` key tại L139063 `01c22460`), snippet r14: `Help panel initialized: visible=…, tab=…` + lắng nghe `help-panel-changed` và `active-tab-c…`. Log `Help overlay synced` (11-05 `:41`).

### 2.5 Guidance panel ✅ HIGH

- Keys settings: `help_panel_visible`, `guidance_panel_visible` (L139063, `01c22460`).
- Commands: `get_guidance_panel_visible`, `toggle_guidance_panel`, `set_guidance_panel_visible` (L139488 blob).
- Event `guidance-panel-changed` (L139844, `01c35fe8`).
- Log: `Hover capture guidance listener initialized` (11-10 `:49`).
- Gợi ý capture: snippet r3 `(l("Starting manual region selection..."), await g("show_region_selector",{hideVisuals:n}))`.

### 2.6 Bảng màu, font

- ✅ HIGH — icon preset (identity) tại L141516–141524 (`01c806c0`–`01c80a4d`): `#4B5563`, `#0078D7`, `#50E6FF`, `#3B4252`, `#185ABD`, `#202020`, `#ffffff` — nằm cạnh `src\modules\app_identity\presets.rs` (L141515) ⇒ đây là **icon identity preset**, không chắc là palette chính ⚠️ MED.
- ⚠️ MED (SECONDARY, 0.30.0 CSS): biến theme `--fg-rgb`, `--panel-rgb`, `--accent-rgb`, `--color-ui-50..500`, `--app-opacity`; màu trạng thái `:root{--status-info:#4fc3f7; --status-progress:#60a5fa; --status-warning:#fbbf24; --status-success:#10b981; --status-error:#ef4444}`; launcher dùng accent vàng `#fde68a`/`#facc15`.
- Font: `kbd`/UI dùng `-apple-system, BlinkMacSystemFont, Segoe UI, sans-serif` (SECONDARY); KaTeX fonts nhúng (L135413) ⇒ **font hệ thống + KaTeX cho phản hồi** ⚠️ MED.
- So với `ui/styles.css` hiện tại (GitHub dark `#0d1117`, accent `#2f81f7`, Segoe UI): **cùng họ dark+Segoe, khác token màu** → xem §6.4.

### 2.7 Tray ✅ HIGH

- Menu tray: `tray-show Show` / `tray-exit Exit` (L139124, `01c231a0`), tên window `hepi-native-persistent-overlay`.
- Commands: `hide_to_tray`, `show_from_tray` (tsv r35, r51; blob L138980), `exit_app {code}` (tsv r35, blob `01c20015`) — trước khi thoát: `diagnostics_mark_clean_exit` rồi `exit_app {code:0}` (r35).
- Rà close: `… [Window] Prevented close on auxiliary window '` (L138981, `01c2036b`) ⇒ **cửa sổ phụ bị chặn close mặc định** ⚠️ MED.

---

## 3. Panel/section + điều khiển → IPC

Lưu ý: bảng dưới là "điều khiển legacy" trích từ ipc-calls.tsv (call site thật) + blob lệnh strings. Nhãn nút tiếng Việt/base ⚠️ MED (không có HTML).

### 3.1 Help panel (tab phím tắt) — ✅ HIGH

| Điều khiển | IPC / event | Dẫn chứng |
|---|---|---|
| Bật/tắt help panel | `toggle_help_panel`, `get_help_panel_visible` | tsv r82, r19; blob L139488 |
| Chuyển tab | `set_active_tab {tab}` / `get_active_tab` | tsv r42, r14 |
| Đồng bộ overlay | `sync_help_overlay` | tsv r79 |
| Trạng thái | event `help-panel-changed`, `active-tab-changed` | tsv r14; L139839 `01c35e40` |
| Chương trình đang chạy (context) | `get_program_detection_state`, event `program-detection-state-changed`, `auth-state-changed` | tsv r24 |
| Guidance panel | `toggle_guidance_panel`, `get/set_guidance_panel_visible`, event `guidance-panel-changed` | L139488, L139844 |
| Shortcut help | `toggleHelp` action (accelerator) | L140342 `01c5b9c8` |

### 3.2 Region capture — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Bắt đầu chọn vùng | `show_region_selector {hideVisuals}` | tsv r3, r54 |
| Đóng bộ chọn | `close_region_selector` | tsv r7 |
| Chụp vùng đã lưu | `capture_persistent_region {x,y,width,height}` | tsv r3 |
| Overlay giữ vùng | `show_persistent_overlay {x,y,width,height}` / `hide_persistent_overlay` | tsv r52, r33 |
| Key-hold capture | `start_key_hold_capture {hideVisuals}`, `complete_key_hold_capture`, `cancel_key_hold_capture` | tsv r57; blob L139488 |
| Lỗi kích thước | chuỗi `Region too small` | L139387 `01c2b228` |
| Tên window | `hepi-native-region-selector`, `hepi-native-keyhold-overlay` | L139387 `01c2b228` |
| Shortcut mặc định | `CommandOrControl+Space` (region) ⚠️ — nằm cạnh chuỗi trên; tách khỏi launcher cần verify | L139387 |
| Event lỗi/hủy | `region-capture-failed`, `region-selection-cancelled`, `region-processing-started` | RECON-0.30.0 §4.4 + strings `01c4ee5e` |

### 3.3 Quiz answer overlay — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Hiện overlay | `show_quiz_answer_overlay {answer, customPosition, opacity, fontSize, durationSeconds, resetTimer}` | tsv r53; blob L139488 |
| Ẩn | `hide_quiz_answer_overlay {clearAnswer}` | tsv r34 |
| Đọc trạng thái | `get_quiz_answer_overlay_state {overlayState}`, `get_quiz_answer_overlay_window_position` | tsv r25, r26; blob L138980 |
| Dời/reset vị trí | `start_quiz_answer_overlay_reposition {sampleAnswer,…}`, `finish_…`, `reset_quiz_answer_overlay_position` | tsv r39, r62; blob L139488 |
| Nhãn | `Quiz Answer Overlay` | L139798 `01c354d0` |
| Sync qua DOM | event `quiz-answer-overlay:update` → `window.__applyQuizAnswerOverlay?.(…)` | L140127 `01c4e99e` |

### 3.4 Question selection (chọn số câu) — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Chọn số câu | `select_question_number {number}` — log `Question {n} selected` | tsv r41 |
| Hủy | `cancel_question_selection` — `Question selection …` | tsv r41 |
| Đăng ký shortcut | `register_question_selection_shortcuts` / `unregister_…` | L138992 `01c2090f` |
| Settings nhóm | `hepiSettings.quiz` (settings.json) | R-08 |

### 3.5 AI response window (speech) — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Mở cửa sổ trả lời | `open_ai_response_window` | tsv r36, blob L139488 |
| Đóng / sync vị trí | `close_ai_response_window`, `sync_ai_response_window_position` | tsv r6, r78 |
| Focus/blur | `focus_main_window`, `blur_window` | blob L139488 |
| Điều kiện lỗi | `m.error(O())` khi `SpeechService: No responses generated, not opening window` | tsv r36 |

### 3.6 Launcher — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Mở/đóng/ẩn | `launcher_toggle`, `launcher_hide`, `launcher_rebuild` | L138980 `01c20015` |
| Trạng thái/quyền | `launcher_get_status`, `launcher_get_access_status`, `launcher_get_scopes` | L138980 |
| Cài đặt launcher | `launcher_apply_settings {settings}` | L138980 |
| RPC nội bộ | `LauncherRequest::{Handshake,Search,Recent,Thumbnail,Activate,CancelShellActivation,RequestDefaultDesktopSwitch,CompleteShellActivation}` | L148524 `01d9c1ac` |
| Shortcut | `rustShortcut.launcher` = `CommandOrControl+Space` | settings.json:2; L140104 `01c4e1a2` |
| Cấu hình | `LauncherSettings {fileSearchEnabled, scopes, shortcut, opacity, exclusions}` | L139063 `01c22460` |

### 3.7 Settings (trang `/settings.html`) — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Apply lifecycle | `apply_lifecycle_settings {settings:{launchAtStartup,keepRunningInTray}}` → toast `Application lifecycle settings applied` / lỗi `Failed to apply application lifecy…` | tsv r2 |
| Hotkey editor | `get_rust_shortcuts` (trả `[{accelerator,name,status}]`, status `reg…`/`disabled (unbound)`) | tsv r27 |
| Lưu hotkey | `update_global_shortcuts {oldAccelerators, newAccelerators}` → toast reset-defaults | tsv r83 |
| Always-on-top | `set_topmost_keeper_enabled {enabled: window.alwaysOnTop && topmostKeeperEnabled}` | tsv r48 |
| Text grabber | `get_text_grabber_settings`, `update_text_grabber_settings {settings}` (log `enabled=…, autoSubmit=…`) | tsv r29, r84, r74 |
| Chống SEB (từng cái) | `set_content_protection {enabled}`, `hide_from_task_switcher {hide}`, `set_kiosk_allow_switch_desktop {enabled}` | tsv r43, r32, r45 |
| Identity | `apply_app_identity {request}`, `reset_app_identity` | tsv r1; L140021 `01c4b7e8` (`AboutMetadata` 11 field: version, authors, copyright, license, website…) |
| Mic permission | `check_microphone_permission_status {origin}`, `reset_media_permission {origin}` | blob L139488; tsv r38 |
| Nhóm settings (8) | `general, hotkeys, launcher, meeting, privacy, quiz, textGrabber, window` | settings.json; R-08 |
| Keys chống SEB | `contentProtection, wdaBypass, sebKioskBypass, sebDesktopSwitch, sebDesktopLauncher, sebLogFilter, sebPatchEnforcement, sebClipboardBypass, sebLockscreenBypass, sebLogCleaner` | L138569 `01c134d0` |
| Keys khác | `saveHistory`, `privacy.hideRegionCaptureVisuals`, `showSearching`, `durationSeconds`, `rustShortcut.emergencyExit`, `topmostKeeperEnabled`, `restart_as_admin`, `route` | L140104 `01c4e1a2`, L138980 |

**GAP-SET-01 ⚠️**: không thấy lệnh `get_settings`/`save_settings`/`apply_settings` trong strings (grep 0 match) ⇒ đường đọc/ghi settings chung của frontend legacy **chưa xác định**. Suy đoán (MED): đọc lúc `loadAndApply` (log nodes/2) bằng lệnh chưa trúng strings; ghi incremental qua từng `set_*`/`update_*`; backend phát `settings change emitted to all windows` (log 11-05 `:167`, `nodes/2:28824`).

### 3.8 SEB status & thao tác nhanh — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Dọn log | `scan_and_clean_seb_logs`, `backup_seb_logs {destination}`, `open_seb_log_directory` | tsv r40, r28 |
| Monitor dọn log | `start/stop_seb_log_cleaner_monitor`, `get_seb_log_cleaner_status` | tsv r63, r73, r28 |
| Monitor từng cơ chế | `start/stop/` + `get_` cho `wda`, `kiosk`, `lockscreen`, `log_filter`, `patch_enforcement`, `clipboard_bypass` (mẫu `start_wda_monitor {processNames}` → log `[WdaBypass] Monitor started for ${n} process name(s)`) | tsv r4, r16, r20–23, r56, r58–62, r67–75 |
| Đổi desktop | `switch_to_seb_desktop`, `switch_to_default_desktop` | tsv r76, r69 |
| Admin | `check_admin_status {processNames}` → boolean | tsv r4 |
| Phát hiện chương trình | `get_detected_programs`, `get_program_detection_state`, `set_program_detection_state {active, program}` | tsv r17, r24, r46 |
| Thoát khẩn | `trigger_emergency_exit` | L138980; L138824 `01c1b5b0` |
| Ẩn ảo cửa sổ | `set_window_virtually_hidden {hidden}` | tsv r50, r32 |

Lỗi đặc quyền: `handlePrivilegedError` → `reason` (`CLIENT_OUTDATED` → `"outdated"` …) (tsv r5) ⇒ UI hiển thị lý do riêng khi thiếu quyền/updater cũ.

### 3.9 Ghost mode / click-through — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Bật tắt ghost | `toggle_ghost_mode_with_shortcuts` — log `Ghost Mode activated (stealth - no focus)` + `blur_window` | tsv r81 |
| Trạng thái | `get_ghost_mode_state`, `set_ghost_mode`, `set_ghost_input_mode {active}` | blob L139488, L138822–138823 |
| DOM class | `classList.add("ghost-mode-input-active")` (textarea hoặc wrapper) | tsv r44 |
| Click-through | `toggle_click_through`, `set_user_click_through {enabled}`, `get_click_through_snapshot` + event `click-through-state-changed` | tsv r80, r49, r15 |
| Shortcut điều hướng ghost | `register_ghost_navigation_shortcuts` | L138992 `01c2090f` |

### 3.10 Text grabber / typing — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Bật/tắt | `start_text_grabber` / `stop_text_grabber` → toast `Text Grabber started/stopped` | tsv r65, r74 |
| Cài | `update_text_grabber_settings {settings}` (`enabled`, `autoSubmit`) | tsv r84 |
| Nhận text | event `text-captured` `{method ("uia"), append_mode}` | tsv r29 |
| Gõ phím | `start_typing_text {text}` → `Typing started successfully` / lỗi | tsv r66 |
| Log | `Text grabber started automatically` | log 11-10 `:47` |

### 3.11 History / hội thoại — ✅ HIGH

`history_list_conversations`, `history_get_conversation`, `history_save_conversation {conversation}`, `history_delete_conversation`; `history_list_quiz_items {before}`, `history_save_quiz_item {item}`, `history_delete_quiz_item` (blob L139488, L138824 `01c1b5b0`). RPC `HistoryRequest::{Handshake,ListConversations,GetConversation,SaveConversation,DeleteConversation,ListQuizItems,SaveQuizItem,DeleteQuizItem}` (L148524). CSS `.history-panel` cao 480px (SECONDARY).

### 3.12 Diagnostics / entitlement / updater — ✅ HIGH

| Điều khiển | IPC | Dẫn chứng |
|---|---|---|
| Crash report | `diagnostics_save_js_crash_report {report}`, `diagnostics_list_pending_reports`, `diagnostics_delete_report {reportId}`, `diagnostics_mark_report_uploaded {reportId}` | tsv r13, r9, r8, r11 |
| Log | `diagnostics_open_log_directory`, `diagnostics_mark_clean_exit {sessionId}` | tsv r12, r10 |
| Session | `diagnostics_start_session`, `diagnostics_delete_…` | L138833 `01c1ba90` |
| Entitlement | `get_entitlement_status`, `refresh_entitlement_receipt`, `clear_entitlement_receipt`, `get_trial_device_proof {nonce}` | tsv r18, r5, r30 |
| Chuỗi lỗi | `ENTITLEMENT_REQUIRED`, `ENTITLEMENT_AUTH_REQUIRED`, `ENTITLEMENT_CONFIG_ERROR`, `ENTITLEMENT_STORAGE_ERROR`, `ENTITLEMENT_FINGERPRINT_ERROR` | L139491 `01c30568`, L140755 `01c6bfc7` |
| Updater | frontend `ye.checkForUpdates` (chunk `C7YUT9VL/XOqDxkT6`) + trang `/update-required.html` | log 11-05 `:59`; L133878 `019c4980` |
| Sidekick | `set_sidekick_active {active}`, `is_sidekick_installed`, `restore_sidekick` | tsv r47, r45 |

### 3.13 Trang login/onboarding/language — ⚠️ MED (log HIGH)

- Login: device-code qua `https://app.easyquiz.cc/login?app=hepi&login_code=…`, poll token (log 11-05 `:92–132`), node `nodes/6`.
- Onboarding: redirect `/onboarding` khi `postLoginOnboardingCompleted:false` (`:165–166`).
- Language: `/language-select` + IP geolocation (`[Language Select] IP data …country:"Vietnam"` `:71`) → **gợi ý có VN**; `No language set, navigating to /language-select` (`:54`).

---

## 4. Kênh IPC dùng chung (events) + hiển thị loading/error

### 4.1 Events frontend ↔ backend (tất cả ✅ HIGH trừ ghi chú)

| Event | Hướng | Dẫn chứng |
|---|---|---|
| `help-panel-changed`, `active-tab-changed` | BE → FE | tsv r14; L139839 |
| `guidance-panel-changed` | BE → FE | L139844 |
| `auth-state-changed`, `program-detection-state-changed` | BE → FE | tsv r24 |
| `program-detection-changed {active, program}` | FE internal | tsv r32, r46 |
| `click-through-state-changed` | BE → FE | tsv r15 |
| `shortcut:monitoring-update` | BE → FE | tsv r12 |
| `sidekick-active`, `sidekick-visibility-changed`, `sidekick-click-through-changed` | BE → FE | tsv r47; log 11-05 `:35` |
| `seb-{clipboard,lockscreen,log-filter,enforcement}-bypass-patching/patched` | BE → FE | tsv r16, r21, r22, r72 |
| `wda-bypass-applied`, `wda-bypass-failed` | BE → FE | tsv r31 |
| `text-captured`, `system-audio-chunk` | BE → FE | tsv r29, r64 |
| `quiz-answer-overlay:update`, `region-cap…`, `region-selection-cancelled`, `region-processing-started`, `fullscreen-overlay`, `region-overlay`, `region-selector` | BE → FE | L140127 `01c4e99e`, `01c4ee5e`; RECON-0.30.0 §4.4 |
| `error:global {message, context}` | FE internal → toast | tsv r54 (`context:"regionCapture"`), r57 |
| `global:clearChat` | shortcut → FE | tsv r82 |
| `header:dropdown-toggle` | FE | tsv r35 |
| Settings đổi → broadcast | BE → FE | log `Settings change emitted to all windows` (nodes/2:28824) |

### 4.2 Loading / error / toast ✅ HIGH

- **Toast kiểu sonner**: `st.success(...)`, `st.error(...)`, `u.info(msg,{duration:2000})` (tsv r38, r66), `N.error(...)`, `I.add(e.id); setTimeout(delete,2000)` (tsv r6 — copy-to-clipboard toast 2s), `_e.success(...)` (tsv r83).
- **Console + breadcrumb**: `N.addBreadcrumb(...)`, log INFO/WARN/ERROR qua webview (toàn bộ file log).
- **`error:global {message, context}`** → toast toàn cục (tsv r54, r57).
- **Lỗi đặc quyền** → `handlePrivilegedError` tłumacz lý do (tsv r5) — UI hiện lý do riêng, không nuốt.
- **Gate ENTITLEMENT** → `Failed to load settings: ENTITLEMENT_REQUIRED` (log 11-10 `:24`) → chặn vào app (login/early-access).
- **Inline status**: snippet hay thấy `r(...)`/`i(...)`/`c(...)` = logger write vào UI/status (vd `Question {n} selected`, `[WdaBypass] Monitor started…`).

---

## 5. Hotkeys (UI hiển thị + đăng ký)

### 5.1 Mặc định ✅ HIGH (L138990 `01c205b8`; khớp log)

| Action | Accelerator |
|---|---|
| `textCapture` | `CommandOrControl+Shift+C` |
| `hoverCapture` | `F4` |
| `triggerTyping` | `CommandOrControl+Shift+V` |
| `desktopToggle` | `CommandOrControl+Shift+D` |
| `emergencyExit` | `CommandOrControl+Alt+Q` |
| `launcher` | `CommandOrControl+Space` (settings.json:2) |
| Chuỗi disabled | `Shortcut {name} is disabled (unbound)` |

### 5.2 Action set ✅ HIGH (L140342 `01c5b9c8`, accelerator L140343 `01c5baf0`)

`toggleVisibility`, `focusInput`, `captureRegion`, `keyHoldCapture`, `newChat`, `toggleQuizAnswerOverlay`, `switchTab`, `move{Up,Down,Left,Right}`, `decreaseOpacity`, `increaseOpacity`, `toggleHelp`, `toggleClickThrough`, `toggleGhostMode`, `submit`, `launcher`.

### 5.3 Đăng ký thực tế từ log ⚠️ MED (log HIGH)

`Ctrl+E` capture region, `F3` key-hold, `Ctrl+↑↓←→` move (continuous), `Ctrl+M`, `Ctrl+\`, `Ctrl+G`, `Ctrl+[`, `Ctrl+]`, `Ctrl+Alt+L`, `Ctrl+Tab` (switch tab), `Ctrl+Enter` (submit), `F1` (toggle help), `Ctrl+Shift+O`, `Ctrl+Shift+F` (log 11-06 `:1017–1033` — danh sách unregister khi cleanup). Rust-side còn `update_global_shortcuts {oldAccelerators,newAccelerators}` (tsv r83).

---

## 6. Đối chiếu `ui/` hiện tại (bảng thiếu / khác)

Đọc theo trạng thái hiện tại: `ui/index.html` (175 dòng, 3 panel), `ui/app.js` (462 dòng, TOGGLES 11 mục), `ui/styles.css` (290 dòng).

### 6.1 Legacy CÓ, `ui/` THIẾU (clone T10 phải thêm)

| # | Tính năng legacy | Bằng chứng | Mức |
|---|---|---|---|
| G-01 | Help panel nổi góc phải-dưới (350px, blur, slideIn) + tab phím tắt + `kbd` | CSS 0.30.0 `13.BC53yEdM.css` (SECONDARY) + tsv r14/r19/r82 | ⚠️ MED |
| G-02 | Tab bar pill + `.active-indicator` trượt + sync `set_active_tab` | CSS `2.MXPkw9Vc.css` + tsv r42 + L139839 | ⚠️ MED |
| G-03 | Guidance panel (hover capture) | L139063, L139488, L139844 | ✅ HIGH |
| G-04 | Header 46px drag + nút tròn 28px + dropdown → `/profile` | CSS (SECONDARY) + tsv r35 | ⚠️ MED |
| G-05 | Tray menu `Show/Exit`, close→tray, `hide_to_tray`/`show_from_tray` | L139124, tsv r35/r51 | ✅ HIGH |
| G-06 | Trang `/login` (device-code easyquiz.cc), `/onboarding`, `/language-select` | L136461, L137342, L136345 + log | ✅ HIGH (log HIGH) |
| G-07 | Cửa sổ AI response riêng (`open_ai_response_window`…) | tsv r36/r6/r78 | ✅ HIGH |
| G-08 | Region selector là **cửa sổ riêng** `hepi-native-region-selector` + persistent overlay (không phải picker in-page) | L139387, tsv r3/r52/r54 | ✅ HIGH |
| G-09 | Quiz answer overlay (answer/opacity/fontSize/duration/customPosition, reposition) | tsv r53/r34/r62 + L139798 | ✅ HIGH |
| G-10 | Launcher (Ctrl+Space, search/recent/thumbnail, `launcher_*`) | L138980, L148524 | ✅ HIGH |
| G-11 | Question selection shortcuts (`select_question_number`) | tsv r41, L138992 | ✅ HIGH |
| G-12 | Text grabber (start/stop/settings/`text-captured`) | tsv r29/r65/r84 | ✅ HIGH |
| G-13 | Typing service (`start_typing_text`) | tsv r66 | ✅ HIGH |
| G-14 | Ghost mode + click-through (+ class `ghost-mode-input-active`) | tsv r81/r44/r15/r80 | ✅ HIGH |
| G-15 | Hotkey editor (`get_rust_shortcuts`, `update_global_shortcuts`, hiển thị status `registered/unbound`) | tsv r27/r83 | ✅ HIGH |
| G-16 | History hội thoại/quiz item (panel 480px) | blob L139488 + CSS (SECONDARY) | ✅ HIGH |
| G-17 | Diagnostics (crash report, log dir, clean exit) | tsv r8–r13 | ✅ HIGH |
| G-18 | Entitlement/login status gating (9 mã lỗi ENTITLEMENT_*) | L139491, L140755, log `:24` | ✅ HIGH |
| G-19 | Always-on-top + topmost keeper (`set_topmost_keeper_enabled`) | tsv r48 | ✅ HIGH |
| G-20 | Program detection display (`get/set_program_detection_state`) | tsv r24/r46 | ✅ HIGH |
| G-21 | Status bar dưới cùng hiển thị shortcut dạng `kbd` | CSS `2.MXPkw9Vc.css` (SECONDARY) | ⚠️ MED |
| G-22 | Auto-resize cửa sổ theo nội dung (rộng cố định 620 logical) | log nodes/2:32927 | ⚠️ MED |
| G-23 | 2 theme `data-theme=light/dark` | CSS (SECONDARY) | ⚠️ MED |
| G-24 | Cửa sổ phụ (`fullscreen-overlay`, `region-overlay`, `ai-response`, `/seb-guide`, `/diagnostics-dev`, `/settings`, `/update-required`) | L133873–L137763 | ✅ HIGH |
| G-25 | Sidekick controls (`set_sidekick_active`, `is_sidekick_installed`) | tsv r45/r47 | ✅ HIGH |
| G-26 | Audio capture (`start_system_audio_capture`, event `system-audio-chunk`) | tsv r64 | ✅ HIGH |
| G-27 | Apply identity/About (`apply_app_identity {request}`, `AboutMetadata`) | tsv r1, L140021 | ✅ HIGH |
| G-28 | KaTeX render trong câu trả lời | L135413 | ⚠️ MED |

### 6.2 Cùng mục đích, KHÁC tên / khác hành vi (T10 phải đổi sang tên legacy)

| `ui/` hiện tại (invoke) | Legacy tương ứng | Dẫn chứng | Lưu ý |
|---|---|---|---|
| `apply_settings {patch}` | Không thấy. Legacy: `apply_lifecycle_settings` (chỉ lifecycle) + set_* từng phần | tsv r2; grep `get_settings/save_settings/apply_settings` = 0 trong strings | GAP-SET-01 — cần xác minh lại |
| `get_settings` | (chưa rõ — xem trên) | — | ⚠️ |
| `start/stop_env_log_cleaner_monitor`, `get_env_log_cleaner_status` | `start/stop_seb_log_cleaner_monitor`, `get_seb_log_cleaner_status` | tsv r63, r73, r28 | **Tên khác** (`env_` vs `seb_`) |
| `seb_status`, `get_engine_status` | `get_{wda,kiosk,lockscreen,log_filter,patch_enforcement,clipboard_bypass,seb_log_cleaner}_monitor_status` + `get_detected_programs` + `get_entitlement_status` | tsv r4, r17, r18, r20–23 | Legacy **không có** status tổng hợp 1 lệnh |
| `quiz_ask`, `quiz_ask_image` | Không có trong 85 lệnh. Legacy: text grabber + question selection + `open_ai_response_window` (speech) | tsv r36, r41, r65 | Hành vi khác hẳn |
| `capture_preview` | `show_region_selector` → `handle_region_selection` → `capture_persistent_region` | tsv r3, r54 | Picker in-page ≠ cửa sổ riêng |
| `quiz_open_chatgpt` / `quiz_close_chatgpt` / `chatgpt_send_screenshot` / `quiz_chatgpt_login` / `quiz_ai_status` | **Không có trong 85 lệnh legacy** | IPC.md (85 dòng, không có chatgpt/ai status) | Panel "ChatGPT web" là đặc sản rebuild → đánh dấu "cố ý khác" hoặc bỏ |
| `check_update` / `install_update` | Frontend `checkForUpdates` (chunk) + `/update-required.html`; lệnh update không nằm trong 85 | log 11-05 `:59`; L133878 | Tên lệnh 🔶 chưa rõ |
| Nút `btn-min` → `minimize`, `btn-close` → `close` | Legacy: control-btn 28px; close bị chặn ở auxiliary window; hide→tray | L138981, tsv r35 | Close→tray hay exit 🔶 ESTIMATE |
| Polling `setInterval(refreshStatus, 4000)` | Event-driven (`*-changed` events) + status bar | §4.1 | Cổng khác |

### 6.3 Đã khớp ✅

- `scan_and_clean_seb_logs` (tsv r40) — đúng tên.
- `switch_to_seb_desktop` / `switch_to_default_desktop` (tsv r76/r69) — đúng tên.
- `trigger_emergency_exit` (L138980) — đúng tên.
- Toggle keys `contentProtection, wdaBypass, sebKioskBypass, sebLogFilter, sebLogCleaner, sebClipboardBypass, sebLockscreenBypass, sebDesktopSwitch, launchAtStartup, keepRunningInTray` — khớp keys legacy (L138569, tsv r2).

### 6.4 Cố ý khác (không cần đổi, nhưng ghi vào danh sách ≤1% ở T10)

| Điểm | `ui/` | Legacy |
|---|---|---|
| Ngôn ngữ | Toàn bộ tiếng Việt, `lang="vi"` | Base strings tiếng Anh + i18n runtime (coi caveat 0.2 — tiếng Việt có thể có thật, chỉ không trích được) |
| Bố cục | 3 cột static `grid-template-columns: repeat(3,minmax(300px,1fr))` | 1 cột dọc, tab theo mục, cao tự khớp nội dung (§1.3) |
| Palette | GitHub dark `#0d1117` / accent `#2f81f7` / `#3fb950` / `#d29922` | Token `--fg-rgb/--accent-rgb/--color-ui-*` + status `#4fc3f7/#60a5fa/#fbbf24/#10b981/#ef4444` (SECONDARY), icon preset `#0078D7/#3B4252/#202020` |
| Brand | `.brand "Hepi"` + `v0.0.1` trong titlebar | Không thấy chuỗi brand trong strings (0 match `Hepi` dạng label) 🔶 |
| Panel Quiz/Private/Status | 3 panel số thứ tự `1/2/3` | Không có bằng chứng 3 panel này — rất có thể là sáng tạo của rebuild |

---

## 7. Giới hạn + bằng chứng thay thế (theo acceptance T7)

| Mục cần (T7) | Tách được? | Bằng chứng thay thế | Mức chắc chắn |
|---|---|---|---|
| Danh sách panel/section | **Không** (HTML shell mất) | §3 từ ipc-calls.tsv (85 call site) + blob lệnh strings + log lifecycle | ✅ HIGH cho sự tồn tại/tên lệnh; ⚠️ MED cho vị trí/nhãn |
| Nút/toggle/label + IPC | **Một phần** | §3 bảng — mỗi dòng có offset/row | ✅ HIGH (IPC); ⚠️ MED (nhãn nút — không có chuỗi tiếng Việt/Anh tương ứng trong strings) |
| Cấu trúc HTML class/id | **Không** | Dựng lại từ CSS SvelteKit 0.30.0 (`.header/.tabs/.tab/.help-panel/.status/.dropdown-*/.history-panel/.tab-content`) + class thật thấy trong snippet legacy: `ghost-mode-input-active` (tsv r44), `svelte-*` scoped | ⚠️ MED (SECONDARY); 🔶 cho 0.20.9 |
| Stylesheet (màu/font/layout) | **Không** | §2.6 (SVG preset colors — HIGH nhưng là identity icons; CSS 0.30.0 tokens — SECONDARY); font Segoe UI + KaTeX | ⚠️ MED / 🔶 |
| Kênh IPC dùng chung | **Có** | §4.1 — 20+ event name từ strings + tsv + log | ✅ HIGH |
| Loading/error display | **Có** | §4.2 — toast API (`success/error/info duration:2000`), `error:global`, `handlePrivilegedError`, breadcrumb | ✅ HIGH |
| Bảng đối chiếu `ui/` | **Có** | §6 (28 mục thiếu, 11 mục khác tên, 4 khớp, 4 cố ý khác) | ✅ HIGH |

### 7.1 Nếu cần chắc hơn (đề xuất cho T10)

1. Tìm lại binary `Hepi_0.20.9_x64-portable` (Downloads/…) → trích lại strings để đóng chênh lệch 0.20.8↔0.20.9.
2. Nếu có `docs/raw/frontend/` (280 asset, R-05 — **không còn trên đĩa và không nằm trong git history**): mở trực tiếp `index.html` + CSS → đóng G-01…G-05, G-21…G-23 từ MED lên HIGH.
3. Xác minh GAP-SET-01 (lệnh đọc/ghi settings chung) bằng cách grep thêm blob strings quanh `loadAndApply` hoặc chạy legacy 1 lần với log level DEBUG.

### 7.2 Artefact tạm

- Asset 0.30.0 đã trích: `C:\Users\HoangManh\AppData\Local\Temp\opencode\t7_frontend\` (227 file, 2.6 MB, có `_manifest.json` với offset/kind/finished). Format khung: `[32B hash][path string][brotli stream bắt đầu 0x1b]`; giải bằng feed 64-byte + replay từng byte khi exception, dừng khi `is_finished()`. **SECONDARY — không phải legacy 0.20.x.**
