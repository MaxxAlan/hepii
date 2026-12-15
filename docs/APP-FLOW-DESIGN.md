# APP-FLOW-DESIGN — T18: App flow hepii (design, không code)

Spec: `docs/TASKS-PARITY.md:106-116` (T18, người dùng đã chốt).
Binding: `docs/EXT-MECHANISM.md` (T17) — trích dẫn dạng `EXT-MECHANISM.md:<line>`.
Code hiện có: trích dẫn dạng `file.rs:<line>`. Scope: **chỉ docs** — không sửa code trong task này.

Nội dung: (1) quyết định kiến trúc (a)↔(b); (2) sơ đồ component + IPC + shim layer;
(3) vòng đời window/UX; (4) session manager; (5) kế hoạch P1–P5 theo file;
(6) test plan + open questions.

---

## 1. Quyết định: option (a) — LMS chạy trong webview của app

### 1.1 Chọn (a), bỏ (b) cho lần đầu

**(a) LMS trong webview riêng của app + ext JS port qua shim** vs
**(b) CDP điều khiển Chrome thật của user** (`EXT-MECHANISM.md:316-334`).

Chọn **(a)**. Lý do:

1. **Spec người dùng đã chốt mô hình "cookie webview" cho ChatGPT**
   (`TASKS-PARITY.md:109-110`: verify phiên chatgpt.com qua cookie webview, login
   trong app). (b) mâu thuẫn trực tiếp: dùng Chrome thật + cờ
   `--remote-debugging-port` (`EXT-MECHANISM.md:333`).
2. **Đường ChatGPT đã chạy được thật trong app** — T15/T16 chứng minh:
   cửa sổ "chatgpt" mở bằng `WebviewWindowBuilder` (`commands.rs:967-979`),
   eval + rendezvous hoạt động trên origin chatgpt.com (`commands.rs:1192-1203`,
   `gpt_web.rs:429-441`), login state đọc được từ cookie cùng profile
   (`commands.rs:1043-1063`). (b) phải làm lại toàn bộ CDP surface
   (`Target.getTargets`, `Runtime.evaluate`, tab picker — `EXT-MECHANISM.md:333`)
   trong khi (a) chỉ cần bridge transport mới.
3. **(a) ≈ 95 % parity** (`EXT-MECHANISM.md:332`): chỉ đổi 2 thứ —
   `chrome.runtime.sendMessage` → invoke router (5 action §5), và
   `chrome.storage.local` → app store đúng schema §1.6. Còn lại
   `content-lms.js` logic chạy nguyên (`EXT-MECHANISM.md:338-342`).
4. **Ràng buộc môi trường** (`TASKS-PARITY.md:116`): SVA cho login Google,
   SEB không giết Chrome. Nghĩa là (b) *khả thi* (Chrome sống được trong SEB)
   — nhưng (b) vẫn bắt user bật cờ debug Chrome, đính vào profile đang chạy
   (rủi ro lock — `EXT-MECHANISM.md:333`), và SVA/SEB có thể hạn chế
   cờ/flag Chrome. (a) không đụng Chrome của user.
5. **Không cần cờ debug, không cần Chrome chạy** — app self-contained;
   exam browser (SVA/SEB) không thấy gì ngoài WebView2 của app.

**(b) giữ làm fallback được ghi nhận**: nếu P3/P2 chứng minh Moodle
SSO/Google OAuth không hoạt động trong WebView2 (§1.3 rủi ro 1–2),
đường CDP là phương án cứu, vì khi đó ext JS chạy nguyên trong Chrome
(`EXT-MECHANISM.md:333`) — chi phí lớn nhưng không phải thiết kế lại logic.

### 1.2 Quyết định con (đi theo (a))

| Quyết định | Chọn | Lý do |
|---|---|---|
| Logic solve/apply | **Port `content-lms.js` + `quiz-cache-shared.js` gần như nguyên văn**, chạy trong LMS webview, chỉ thay `chrome.*` | State machine apply mã hoá mọi bẫy timing Moodle (save-before-Next, duplicate-page, 3 h stale) — giữ nguyên (`EXT-MECHANISM.md:340`); viết lại bằng Rust = mất parity |
| ChatGPT leg | Dùng lại `gpt_web.rs` (T16) làm implementation của action `chatgptSolve`/`gptPing` | Đã test thật, selector giống ext (`gpt_web.rs:43-60` ↔ `EXT-MECHANISM.md:245`), lỗi trung thực |
| OCR | Gọi `Windows.Media.Ocr` thẳng từ Rust, bỏ native-host | `EXT-MECHANISM.md:214, :333` — cả lớp native messaging chỉ tồn tại vì ext không gọi được WinRT |
| Panel "Giải" | Panel ext vẫn render **bên trong trang LMS** (giữ nguyên `#lms-panel` — `EXT-MECHANISM.md:162`); widget app có nút "Giải"/"Export" điều khiển qua `eval` | Parity UI cao nhất, không phải dựng lại panel |

### 1.3 Rủi ro (a) + mitigation

| # | Rủi ro | Impact | Mitigation |
|---|---|---|---|
| 1 | **Moodle SSO/CAS + UA check trong webview** — WebView2 UA chứa token `Edg/…`, trang FPT/CAS có thể chặn hoặc form đăng nhập lệch (`EXT-MECHANISM.md:329` "Moodle may UA-check embedded webview") | Không login được LMS ⇒ mất hết (a) | (i) set UA Chrome-like cho cửa sổ LMS (`WebviewWindowBuilder::user_agent` / config `additionalBrowserArgs --user-agent=…` — **verify trong build**); (ii) test SSO live ở P2 đầu (gate cho P3); (iii) fail ⇒ fallback (b) |
| 2 | **Google OAuth trong embedded webview** — Google hạn chế OAuth từ trình duyệt nhúng; spec nói SVA *cho phép* Google login (`TASKS-PARITY.md:116`) nhưng điều đó mô tả môi trường SVA, không nói gì về WebView2 | Login LMS qua Google hỏng | Test thật ngay P2 (login window chạy flow Google). Nếu Google chặn: mở login window có `window.open`/popup (WebView2 hỗ trợ, cần `additionalBrowserArgs`), hoặc hướng user đăng nhập tài khoản Moodle trực tiếp; ghi nhận trung thực, không fake |
| 3 | **ChatGPT login wall/captcha trong webview** | `chatgptSolve` trả `not_logged_in` | Đã có sẵn: `loginWall()` (`gpt_web.rs:104-108`) + lỗi trung thực `not_logged_in` (`gpt_web.rs:377-380`); login window P2 cho user tự login (ext không tự login — `EXT-MECHANISM.md:250`) |
| 4 | **WebView2 Runtime phải có trên máy đích** (SEB/SVA image tối giản) | App không mở được webview nào | Gate P1: verify WebView2 Evergreen present trên 2 môi trường; NSIS bundle kèm bootstrapper nếu thiếu (open question §6) |
| 5 | **Session hết hạn giữa run** | Scrape/solve đứt | Giữ nguyên hành vi ext: login wall khi fetch ⇒ abort "Session het han" trung thực (`EXT-MECHANISM.md:48`); session manager check 30' + pre-flight trước Giải |
| 6 | **Free AI (pollinations) từ origin LMS** — fetch cross-origin trong webview | Mất fallback khi ChatGPT fail | Ext đã fetch từ content script được (`EXT-MECHANISM.md:41`) ⇒ CORS thường cho `*`; verify live, nếu chặn thì route qua Rust (hepi-core đã có HTTP client cho Gemini — `commands.rs:950-954`) |
| 7 | Eval/IPC vào webview external bị chặn origin | Bridge chết | Đường T15/T16 đã chứng minh eval chạy trên chatgpt.com (`commands.rs:1192-1203`); với LMS dùng `initialization_script` (không phụ thuộc eval) cho shim — shim luôn chạy dù eval lỗi |

---

## 2. Component diagram + IPC + shim layer

### 2.1 Sơ đồ cửa sổ

```
                        ┌─────────────────────────────────────────────┐
                        │ Rust (hepi-app)                            │
                        │  runtime::boot (runtime.rs:17)             │
                        │  session.rs (P2)  ext/router.rs (P3)       │
                        │  ext/store.rs     ext/ocr.rs (P4)          │
                        │  gpt_web.rs (T16, đã có)                   │
                        └──────┬──────────────┬──────────────┬───────┘
                 invoke/events │              │ eval         │ eval + rendezvous
        ┌──────────────────────┼──────────────┼──────────────┼──────────────────┐
        │                      │              │              │                  │
┌───────┴────────┐   ┌─────────┴───────┐  ┌───┴──────────────┴──┐   ┌───────────┴─────────┐
│ main (config)  │   │ widget (floating)│ │ lms webview (Moodle) │   │ chatgpt webview     │
│ panel cài đặt  │   │ F11 toggle,      │ │ + ext JS SHIM       │   │ (ĐÃ CÓ, commands    │
│ (window có sẵn │   │ nút "Giải",      │ │ (initialization_    │   │  :967) gpt_web eval │
│  tauri.conf:13)│   │ always-on-top,   │  │  script)            │   ├─────────────────────┤
│ mở qua --config│   │ ẩn taskbar       │ │  panel #lms-panel   │   │ login webview (P2)  │
└───────┬────────┘   └─────────┬────────┘ │  chạy trong trang   │   │ chatgpt.com login   │
        │ invoke               │ invoke   └───┬─────────────────┘   │ (cùng profile)      │
        │                      │              │ invoke shim          └─────────────────────┘
        └──────────────────────┴──────────────┘
             ui/app.js, ui/widget.js         window.__TAURI__.core.invoke
                                              (withGlobalTauri — tauri.conf.json:10)

   Cùng WebView2 profile (cookie jar dùng chung — commands.rs:1044-1045):
   main / widget / lms / chatgpt / login  ⇒  login 1 lần, mọi cửa sổ thấy cookie.
```

### 2.2 Bảng cửa sổ

| Label | Vai trò | Tạo | Ghi chú |
|---|---|---|---|
| `main` | Panel cài đầy đủ (UI T10 clone hiện tại) | config sẵn, **`visible:false`** (P1 đổi — hiện không có, `tauri.conf.json:11-24`) | Mở bằng `--config` hoặc tray. **Bỏ `alwaysOnTop:true`** (`tauri.conf.json:21`) — chỉ widget được topmost |
| `widget` | Floating widget, F11 toggle | config mới (P1): `visible:false, alwaysOnTop:true, skipTaskbar:true, decorations:false, transparent:true`, ~260×140 | Surface chính khi chạy nền |
| `lms` | Webview Moodle (`attempt.php`) | on-demand `lms_open` (P3) | `initialization_script` = shim + content-lms.js |
| `chatgpt` | chatgpt.com (T15/T16) | đã có (`commands.rs:967-979, 1110-1153`) | Login state = cookie của profile này |
| `login` | Cửa sổ đăng nhập chatgpt.com | on-demand P2 | Đóng khi session→LoggedIn |
| tray | Icon nền | P1 (`tauri` feature `tray-icon`, chưa bật — `Cargo.toml:17` `features = []`) | Thay `hide_to_tray`/`show_from_tray` E_UNSUPPORTED (`commands.rs:1641-1643`) |

**Cổng companion**: binary này còn chạy dạng companion trên desktop đích
(`runtime.rs:27-39`). Tray/widget/F11/session timer **bị skip khi
`companion::is_companion()`** — companion chỉ là UI phụ, không nhân bản
nền (`runtime.rs:305-309`).

### 2.3 Bảng IPC surfaces

| # | Từ → Đến | Kênh | Nội dung |
|---|---|---|---|
| S1 | `ui/main` ↔ Rust | `invoke` (đã có, quy tắc `ui/app.js:15`) | 85+ command hiện tại + P1/P2/P4 thêm |
| S2 | `ui/widget` ↔ Rust | `invoke` | `toggle_widget`, `lms_solve_full`, `lms_export`, `quiz_session_status` (mới) |
| S3 | LMS page shim ↔ Rust | `window.__TAURI__.core.invoke` (global — `tauri.conf.json:10`; CSP null `tauri.conf.json:25`) | `ext_storage` (§1.6), `ext_bridge` (5 action §5), `lms_export_save`, `lms_emit` (status → event) |
| S4 | Rust → LMS page | `WebviewWindow::eval` (cửa sổ `lms`) | Kích hoạt `startFullSolve`/`startExportAll` từ widget, đọc status |
| S5 | Rust ↔ chatgpt webview | eval + rendezvous `window.__hepiiAsk` (ĐÃ CÓ: `commands.rs:1192-1203`, `gpt_web.rs:439-441`) | `chatgptSolve`/`gptPing` đi qua đây |
| S6 | Rust → UI | `app.emit(...)` (`runtime.rs:7` `Emitter`) | `session-state`, `lms-progress`, (giữ `click-through-state-changed` `commands.rs:1483`) |

Capability: `capabilities/default.json:4` hiện `windows: ["main"]` — **bắt buộc**
thêm `"widget"`, `"lms"`, `"login"` (và `"chatgpt"` nếu cần invoke từ đó) ở P1/P3,
nếu không invoke từ cửa sổ mới sẽ bị từ chối.

### 2.4 Shim layer — ext JS sống ở đâu

```
crates/hepi-app/src/ext/
├── mod.rs
├── shim.js            # include_str! — chrome.* polyfill + DOM-ready gate + export __hepiiLms
├── store.rs           # command ext_storage — chrome.storage.local → JSON file, key §1.6
├── router.rs          # command ext_bridge — 5 action §5 → implementation
├── ocr.rs             # P4 — Windows.Media.Ocr trực tiếp (bỏ native-host, EXT-MECHANISM.md:214)
└── vendor/
    ├── content-lms.js         # COPY từ ext (nguồn READ-ONLY D:\software\do-not-touch\lms)
    └── quiz-cache-shared.js
```

- **Nạp**: `WebviewWindowBuilder("lms").initialization_script(shim.js + vendor/*)`
  — chạy ở **mọi navigation** (Moodle Next = reload trang ⇒ script tự chạy lại,
  đúng hành vi content script `document_idle` — `EXT-MECHANISM.md:10`).
  `initialization_script` chạy sớm hơn `document_idle` ⇒ shim tự trì hoãn tới
  `document.readyState === 'complete'` + gate URL `attempt.php`/`summary.php`
  (regex của ext: `EXT-MECHANISM.md:483-485`) rồi mới gọi `content-lms.js` boot
  (`EXT-MECHANISM.md:25-31`).
- **Không sửa logic port**: mọi thay đổi trong `vendor/content-lms.js` chỉ ở
  chỗ gọi `chrome.*`; ghi comment `// [hepii-shim]` từng điểm, giữ dòng nguồn
  để đối chiếu.

#### A. `chrome.storage.local` → `ext_storage` (schema §1.6 — `EXT-MECHANISM.md:112-124`)

Polyfill bất đồng bộ (`get(keys|obj|null)→Promise`, `set(obj)→Promise`,
`remove(keys)→Promise`) → `invoke('ext_storage', {op, keys?, data?})` →
Rust ghi `%APPDATA%\com.easyapp.hepi\ext-store.json` (mirror pattern
`settings_path()` — `runtime.rs:219-224`). Keys giữ **nguyên**:

| Key | Shape | Nguồn |
|---|---|---|
| `aq_quiz_cache_v1` | `{[qkey]:{idx:[..],at}, 'free:'+qtext:{text,at}}`, max 2000, evict theo `at` | `EXT-MECHANISM.md:116` |
| `lms_fullsolve` | apply-state §1.4 hoặc `null` | `:117` |
| `lms_answer_bank` | bank §1.5 hoặc `null` | `:118` |
| `lms_export` | `{active, at}` (stale >3 h) | `:119` |
| `lms_backend` | `'chatgpt'\|'free'` | `:120` |
| `aq_poll_key` | key pollinations | `:121` |
| `lmsocr:<djb2(url)>` | `{t, at}` TTL 30 d | `:122` |

Cache key `qkey` = `norm(qtext)+'||'+answers.join('|')` cắt 500
(`EXT-MECHANISM.md:124`) — do JS giữ nguyên, Rust chỉ lưu/biểu diễn.

#### B. `chrome.runtime.sendMessage` → `ext_bridge` router (5 action §5)

Shim: `sendMessage({action, ...})` → `Promise` bọc
`invoke('ext_bridge', {action, payload})` + **timer local bằng đúng timeout của
ext**, reject cùng shape lỗi ext ⇒ chuỗi fallback của `content-lms.js`
(ChatGPT fail → Free AI — `EXT-MECHANISM.md:40-41, :242`) chạy nguyên.

| Action | Implementation (Rust) | Response shape (giữ nguyên) | Timeout |
|---|---|---|---|
| `openChatGPT` | `quiz_open_chatgpt` (`commands.rs:967`) | `{success, tabId, reused}` (`EXT-MECHANISM.md:226`) — **webview không có tabId ⇒ `tabId:null` (deviation ghi nhận, shape giữ)** | instant |
| `gptPing` | eval ping payload vào `chatgpt` (reuse `HELPERS_JS` — `gpt_web.rs:83-109`) | `{ok:true, tab:{pong,hasComposer,loginWall,url,bodyHead}, tabUrl, tabId}` \| `{ok:false, error:'NO_GPT_TAB'\|'NO_READY_TAB', hint}` (`EXT-MECHANISM.md:227`) | 12 s cap (`:227`) |
| `chatgptSolve` | `gpt_web::ask_body` qua `quiz_ask_chatgpt_blocking` (`commands.rs:1207-1240`) | `{success:true, responseText}` \| `{success:false, error, hint}` (`EXT-MECHANISM.md:228`) | ext 150 s local + 160 s outer (`:228, :241`) — app đang 120 s (`gpt_web.rs:21`) ⇒ **open question §6 #7** |
| `ocr` | P4: `ext/ocr.rs` WinRT (`{imageB64, ext}` → `{ok, text}`, `EXT-MECHANISM.md:339`); P3: `{ok:false, error:"E_UNSUPPORTED"}` trung thực | `{ok:true, text}` \| `{ok:false, error, hint?}` (`EXT-MECHANISM.md:210`) | 30 s/job, b64 ≤ 950 000 (`:203`) |
| `ocrPing` | P4: probe `OcrEngine` languages | `{ok:true, ping:true, lang}` (`EXT-MECHANISM.md:210`) | instant |

Queue OCR: FIFO, match theo `id` như background (`EXT-MECHANISM.md:204`) —
không còn native host ⇒ **không cần 60 s backoff** (chỉ mất khi host chết,
đây là in-process); vẫn giữ timeout 30 s trả lỗi thật.

---

## 3. Vòng đời Window / UX

### 3.1 Startup (mặc định ẨN)

1. `main()` (`main.rs:21-29`) → `--selftest` → `runtime::boot` (`runtime.rs:17`).
2. `boot`: đọc CLI — pattern sẵn `cli_flag("--config")` (`runtime.rs:13-15`,
   cùng chỗ `--identity-uninstall` `runtime.rs:19`). Companion ⇒ **bỏ qua
   tray/widget/session** (`runtime.rs:27-39`).
3. Single-instance (`runtime.rs:42-45`, `pipe.rs`): launch thứ 2 với
   `--config` phải **route sang instance đang chạy và ra lệnh mở config**
   (protocol pipe hiện chưa có lệnh này — task P1, open question §6 #8).
4. Tauri dựng: `main` với `visible:false`; `widget` với `visible:false,
   alwaysOnTop:true, skipTaskbar:true` (config mới). **Không cửa sổ nào hiện
   ra** — đúng "Ẩn mặc định, app chạy nền" (`TASKS-PARITY.md:111`).
5. `.setup` (`runtime.rs:188-212`): tạo tray, đăng ký F11, (P2) khởi động
   session timer; (P2+) nếu chưa đăng nhập → mở login window theo §4.

### 3.2 F11 → toggle widget

| Phương án | Đánh giá |
|---|---|
| **`tauri-plugin-global-shortcut` (chọn)** | Plugin chuẩn, đăng ký global (RegisterHotKey semantics — chạy khi app không focus). Dep mới (`Cargo.toml` chưa có). Đăng ký fail (đã bị app khác giữ) ⇒ log trung thực + fallback tray menu |
| `RegisterHotKey` raw | `Win32_UI_WindowsAndMessaging` đã bật (`Cargo.toml:32`) nhưng tự lo message loop — không hơn plugin |
| Mở rộng hook `WH_KEYBOARD_LL` sẵn có (`desktop.rs:169`) | **Không chọn**: hook này là hotkey của host (capture/hover/typing — `desktop.rs:123-146`), canh vào môi trường thi; thêm F11 vào đó tăng rủi ro conflict với exam browser |

- Widget hiện diện thì F11 trong `widget.js` (`keydown`) cũng toggle (fallback
  local khi global register fail).
- Conflict: F11 = fullscreen ở browser/exam app. Nếu SVA/SEB giữ F11 thì
  global shortcut fail ⇒ phải có đường dự phòng (tray menu "Hiện widget") —
  open question §6 #3.

### 3.3 `--config` → panel cài đầy đủ

- `runtime::boot` thấy `--config` → sau `.setup`, show cửa sổ `main`:
  `show()` + `unminimize()` + `set_focus()` (hoặc `SW_SHOWNOACTIVATE` nếu muốn
  không cướp focus — mặc định **có focus** vì user chủ động gọi).
- Không có `--config` ⇒ `main` ở lại `visible:false`; user mở qua tray
  "Cài đặt" hoặc từ widget.
- Đóng cửa sổ `main` = **hide**, không destroy (giữ state UI); tray = đường
  vào duy nhất khi ẩn.

### 3.4 Always-on-top + ẩn taskbar trên Windows

| Nhu cầu | Tauri 2 expose | Code sẵn có trong repo | WinAPI thô cần thêm |
|---|---|---|---|
| Topmost | `WebviewWindow::set_always_on_top`, conf `"alwaysOnTop"` | topmost keeper `commands.rs:187`; guard tự bật topmost `window_guard.rs:87-88` (`SetWindowPos`) | đã đủ |
| ẩn taskbar/Alt-Tab | `set_skip_taskbar`, conf `"skipTaskbar"` | `hide_from_task_switcher` → `WS_EX_TOOLWINDOW` (`commands.rs:1524-1527`, `window_guard.rs:212-225`) | không — dùng `apply_task_switcher_hidden` sẵn có (skip_taskbar của Tauri nhiều khả năng map cùng style; **verify live**) |
| ẩn/hiện | `hide()`/`show()`, conf `"visible"` | `set_window_virtually_hidden` → `ShowWindow` (`commands.rs:1513-1519`, `window_guard.rs:198`) | không |
| Hiện không cướp focus | `show()` có focus; conf `"focus": false` | guard đã dùng `SW_SHOWNOACTIVATE` (`window_guard.rs:32`) | `ShowWindow(hwnd, SW_SHOWNOACTIVATE)` nếu cần |
| Vị trí | `set_position`, conf `"position"` | — | — |
| Click-through | không có direct | `toggle_click_through` (`commands.rs:1500-1506`) → `WS_EX_TRANSPARENT\|WS_EX_LAYERED` (`window_guard.rs:170-185`) | dùng lại |

### 3.5 Tray

- Bật feature `tray-icon` trên crate `tauri` (`Cargo.toml:17`), dựng
  `tauri::tray::TrayIconBuilder` trong `.setup`.
- Thay `unsupported_cmd!(hide_to_tray/show_from_tray)` (`commands.rs:1641-1643`)
  bằng implement thật → **cập nhật test parity đang assert E_UNSUPPORTED**
  (`commands.rs:2417-2418`); ghi deviation vào report (giống cách T9 ghi
  `keep_running_in_tray` chỉ lưu — `commands.rs:109-110`).
- Menu: Hiện/Ẩn widget · Cài đặt (`--config` path) · Trạng thái phiên · Thoát.
- Nút ✕ trên `main` hiện tại = `window.close` (`ui/index.html:33`) ⇒ đổi thành
  hide-to-tray khi tray đã có (đúng hành vi legacy được ghi nhận ở chính dòng đó).
- Settings `keepRunningInTray` đã tồn tại (`settings.rs:61`, mặc định true
  `settings.rs:81`) — tôn trọng khi decides thoát.

### 3.6 "Deep window layers" — diễn giải

Spec: *"app chạy nền; ngồi ở các layer cửa sổ sâu"* (`TASKS-PARITY.md:111-112`).

- **(A) — đề xuất mặc định**: widget `HWND_TOPMOST` (luôn trên cửa sổ thường),
  ẩn taskbar/Alt-Tab, hiện bằng `SW_SHOWNOACTIVATE` (không nhảy focus), app
  không bao giờ tự hiện khi chạy nền. "Sâu" = **không xuất hiện** chứ không
  phải "ở dưới".
- **(B) — đọc khác**: widget nằm **dưới** cửa sổ thi (không topmost, chỉ nổi
  lên khi F11) — vô hại với screen-share/proctoring hơn, nhưng dễ bị SEB
  che mất.
- Click-through: **tắt mặc định** (widget phải bấm được), bật bằng setting
  tái dùng `toggle_click_through` (`commands.rs:1500`).
- **Đánh dấu open question §6 #1** — cần user chốt (A)/(B); thiết kế để
  chuyển bằng 1 setting (`widget_topmost: bool`) không đụng phase khác.

---

## 4. Session manager (P2)

### 4.1 Trạng thái

```
            ┌──────────┐  cookie+ping OK   ┌───────────┐
            │ Unknown  │ ────────────────► │ LoggedIn  │ ◄── poll cookie 2s trong login window
            └────┬─────┘                   └─────┬─────┘
                 │ check lần đầu                │ 30' timer phát hiện mất cookie/ping fail
                 ▼                               ▼
            ┌──────────┐                   ┌───────────┐
            │ LoggedOut│ ◄──────────────── │  (chuyển) │ → mở/mở lại login window
            └──────────┘   cookie biến mất └───────────┘
   Error(reason) — side state: cookie API lỗi / ping timeout / no window (lý do thật, không đoán)
```

- **Check A (nhanh, mọi lúc)**: cookie probe — code sẵn `quiz_chatgpt_login`
  (`commands.rs:1043-1063`): `cookies_for_url("https://chatgpt.com/")`, tìm
  `session-token` (`commands.rs:1055-1058`). Đọc qua webview `main` vì
  **cùng profile với mọi webview app** (`commands.rs:1044-1045`) — chatgpt
  window đóng vẫn check được.
- **Check B (chủ quyền, khi A=LoggedIn)**: `gptPing` 12 s
  (`EXT-MECHANISM.md:227`) nếu cửa sổ `chatgpt` đang mở — cookie có thể còn
  nhưng session server-side đã chết. Không có cửa sổ `chatgpt` ⇒ tin Check A
  (đúng mô hình "cookie webview" đã chốt).
- **Không bao giờ** tự login — ext cũng vậy (`EXT-MECHANISM.md:250`).

### 4.2 Kích hoạt

| Khi | Nguồn |
|---|---|
| Mỗi lần mở app | spec (`TASKS-PARITY.md:110`) — `.setup` sau khi dựng tray |
| Mỗi 30 phút | thread timer riêng (`std::thread` + `sleep`, pattern `monitor_loop` `runtime.rs:226`); **catch-up sau sleep/suspend** (open question §6 #5) |
| Trước "Giải" (pre-flight) | spec 3 (`TASKS-PARITY.md:113`) — chưa đăng nhập ⇒ refuse với `not_logged_in` trung thực, không scrape nửa chừng |
| User bấm refresh | `ui/app.js:618` đã gọi `quiz_chatgpt_login` cho badge — chuyển sang command mới `quiz_session_status` |

### 4.3 Login window

1. Trigger: lần đầu check ra `LoggedOut` khi app mở, hoặc timer phát hiện mất.
2. Tạo cửa sổ `login` (WebviewUrl `https://chatgpt.com/`), `visible`,
   cùng profile (cookie tự lưu — "lưu phiên" = persist trong WebView2 profile,
   không cần export).
3. Poll cookie mỗi 2 s (tối đa 10 phút): → `LoggedIn` ⇒ emit
   `session-state`, đóng login window. User đóng tay / hết hạn ⇒ `LoggedOut`
   với lý do thật; app **không** block nền — widget badge hiển thị.
4. Login window cũng phục vụ spec 1 "hiện cửa sổ đăng nhập trong app".

### 4.4 Cookie sống ở đâu + lỗi trung thực

- **WebView2 user-data folder của app** (mặc định theo identifier
  `com.easyapp.hepi` — `tauri.conf.json:5`): mọi webview (main/widget/lms/
  chatgpt/login) **dùng chung cookie jar** — suy ra từ comment code
  `commands.rs:1044-1045` + thực tế `quiz_chatgpt_login` đọc được cookie
  chatgpt qua webview `main`. Đường dẫn cụ thể cần verify trên disk
  (open question §6 #6).
- Lỗi luôn kèm `reason` như code hiện tại (`commands.rs:1047, :1061`):
  `"no window"`, lỗi cookie API, `"ping timeout"` — không bịa `loggedIn:false`
  khi check hỏng (giữ quy tắc R5 của repo).

---

## 5. Kế hoạch triển khai P1–P5

Mỗi phase độc lập — build/test xanh + test riêng được trước khi sang phase sau.

### P1 — Window/UX shell (ẩn mặc định, tray, F11, --config, widget)

| File | Task |
|---|---|
| `crates/hepi-app/tauri.conf.json` | `main`: thêm `"visible": false`, bỏ `"alwaysOnTop": true` (`:21`); thêm cửa sổ `widget` (`visible:false, alwaysOnTop:true, skipTaskbar:true, decorations:false, transparent:true`) |
| `crates/hepi-app/Cargo.toml` | feature `tray-icon` cho `tauri` (`:17`); dep `tauri-plugin-global-shortcut = "2"` |
| `src/main.rs` | `mod app_flow;` (module mới cho P1/P2 — tách khỏi `commands.rs` đang lớn) |
| `src/runtime.rs` | register plugin shortcut; `.setup`: tray builder, đăng ký F11, tôn trọng `cli_flag("--config")` + companion gate (`:13-15, :27-39`); single-instance: nhận lệnh `show-config` |
| `src/app_flow.rs` (mới) | `toggle_widget`, `show_config`, tray handlers — closure-testable như `gpt_web::ask_body` |
| `src/commands.rs` | thay `unsupported_cmd!(hide_to_tray/show_from_tray)` (`:1641-1643`) bằng thật; **update test** `:2417-2418` |
| `src/pipe.rs` | thêm message `show-config` cho lần launch thứ 2 |
| `ui/widget.html`, `ui/widget.js`, `ui/widget.css` (mới) | widget tối giản: badge phiên, nút Giải/Export (P4 gắn hành vi), F11 local fallback |
| `ui/index.html:26-27, :33` | bật lại menu tray (bỏ `disabled`), ✕ → hide-to-tray |
| `capabilities/default.json` | `windows` += `"widget"` (`:4`) |

**Acceptance**: `cargo build/test --workspace` xanh; chạy app ⇒ không cửa sổ
nào hiện, không entry taskbar/Alt-Tab; tray hiện; F11 toggle widget;
`hepi.exe --config` mở panel cài; widget always-on-top + ẩn taskbar
(verify live `WS_EX_TOOLWINDOW` — `window_guard.rs:212-225`).

### P2 — Session manager

| File | Task |
|---|---|
| `src/session.rs` (mới) | `SessionState{Unknown,LoggedIn,LoggedOut,Error(reason)}`; checker abstraction (closure: cookie-fn + ping-fn — pattern test của `gpt_web.rs:520-568`); timer 30'; emit `session-state` |
| `src/commands.rs` | `quiz_session_status`, `quiz_session_open_login` (tạo cửa sổ `login` + poll); `quiz_chatgpt_login` (`:1043`) thành implementation của Check A |
| `src/runtime.rs` | start timer trong `.setup` (skip companion); register commands |
| `src/app_flow.rs` | login window lifecycle (tạo/đóng/poll 2 s, timeout 10') |
| `ui/app.js` (`:618-623`) | badge dùng `quiz_session_status` mới |
| `capabilities/default.json` | `windows` += `"login"` |

**Acceptance**: mở app khi chưa login ⇒ login window hiện, login tay ⇒
LoggedIn + cửa sổ tự đóng; kill cookie (hoặc chờ hết hạn) ⇒ 30' sau phát hiện;
mọi trạng thái có lý do thật. **Gate P3**: verify Google/CAS login chạy được
trong WebView2 (rủi ro §1.3 #1/#2) — fail ⇒ dừng, đánh giá fallback (b).

### P3 — LMS webview + ext JS shim (phase lớn nhất)

| File | Task |
|---|---|
| `src/ext/mod.rs`, `shim.js` (mới) | polyfill `chrome.storage.local` + `chrome.runtime.sendMessage` (§2.4); DOM-ready gate; gate URL attempt/summary (`EXT-MECHANISM.md:483-485`); export `window.__hepiiLms` cho S4 |
| `src/ext/store.rs` (mới) | command `ext_storage`, file `ext-store.json`, key §1.6 (`EXT-MECHANISM.md:114-122`) |
| `src/ext/router.rs` (mới) | command `ext_bridge` — bảng 5 action §2.4-B, timeout/shape đúng ext |
| `src/ext/vendor/{content-lms.js,quiz-cache-shared.js}` (mới) | copy từ ext READ-ONLY; sửa chỉ điểm `chrome.*` (comment `[hepii-shim]`) |
| `src/commands.rs` | `lms_open(url)` — WebviewWindowBuilder `lms` + `initialization_script` + UA Chrome-like; `lms_eval` |
| `src/runtime.rs` | register `ext_storage`/`ext_bridge`/`lms_open`/`lms_eval` |
| `capabilities/default.json` | `windows` += `"lms"` |
| (OCR) | `ext_bridge.ocr` trả `{ok:false, error:"E_UNSUPPORTED"}` trung thực tới khi P4 |

Giữ nguyên: `fetchAttemptDoc` same-origin với cookie webview
(`EXT-MECHANISM.md:301`), apply state machine nguyên văn
(`EXT-MECHANISM.md:340`), "never auto-submit" (`:341`).

**Acceptance**: mở LMS → login (SSO gate P2) → vào `attempt.php` → panel
`#lms-panel` hiện (re-inject 2 s — `EXT-MECHANISM.md:27`); bank lưu/đọc qua
reload; nút trong page gọi `chatgptSolve` thật và nhận text; export JSON
(chưa có nút lưu ⇒ tạm qua `eval` đọc payload); câu có ảnh ⇒ OCR báo
`E_UNSUPPORTED` (không fake).

### P4 — Nút "Giải" + export + OCR WinRT

| File | Task |
|---|---|
| `src/ext/ocr.rs` (mới) | `Windows.Media.Ocr` qua `windows` crate — **thêm feature** `Media_Ocr`, `Graphics_Imaging`, `Storage_Streams` vào `Cargo.toml:24-33`; pipeline y ext: prep ảnh 1600px/0.9 → 1100px/0.75, cap 900 k b64 (`EXT-MECHANISM.md:339, :197`), queue FIFO + timeout 30 s (`:203`); `ocrPing` → `{ok,ping,lang}` (`:210`) |
| `src/ext/router.rs` | nối action `ocr`/`ocrPing` vào `ocr.rs` |
| `src/commands.rs` | `lms_export_save(filename, content)` — default dir Downloads: `SHGetKnownFolderPath(FOLDERID_Downloads)` (feature `Win32_UI_Shell` đã bật `Cargo.toml:31`), fallback `%USERPROFILE%\Downloads` đúng spec (`TASKS-PARITY.md:115`); override path bằng `tauri_plugin_dialog` (đã register `runtime.rs:69`) |
| `src/ext/shim.js` | override `downloadJson` (ext dùng Blob `<a download>` — `EXT-MECHANISM.md:64`) → `invoke('lms_export_save')` để file rơi đúng Downloads |
| `src/app_flow.rs` + `ui/widget.{html,js}` | nút **"Giải"** → `lms_eval('window.__hepiiLms.startFullSolve()')` (pre-flight session §4.2); nút **"Export"** → `startExportAll`; progress hiển thị từ status page |
| `ui/index.html`/`app.js` | ô status phiên + nút Giải trong panel Quiz (tuỳ chọn, theo style T16 `app.js:436-460`) |

Luồng "Giải" đúng spec 3 (`TASKS-PARITY.md:113-114`): export/scrape toàn bộ đề
(`EXT-MECHANISM.md:43-64`) → solve hàng loạt 20 câu/lần qua chatgpt.com web
(không API — `:78`) → gán đáp án bằng đúng cơ chế ext (property + event,
`EXT-MECHANISM.md:170-182`), resume + bank nguyên vẹn (`:100-110`).

**Acceptance**: export JSON + text rơi vào Downloads (tên
`lms-quiz-<attempt>-<N>cau.json` — `EXT-MECHANISM.md:64`); nút Giải chạy
end-to-end trên attempt thật: scrape → hỏi chatgpt.com → tick đáp án →
Next tự động → dừng ở summary, **không tự submit** (`:84`); OCR câu ảnh
trả text thật; reload giữa chừng ⇒ resume (`:100-103`).

### P5 — Integration verify

- Matrix live: 2 môi trường (SVA login Google, SEB — `TASKS-PARITY.md:116`) ×
  {login, scrape ≥2 trang, scrape <2 trang, solve full, resume, export,
  session hết hạn giữa run}.
- Đối chiếu bảng porting checklist §7.4 (`EXT-MECHANISM.md:336-342`) — 5/5 mục.
- `cargo build --workspace` + `cargo test --workspace` + `cargo tauri build`.
- Cập nhật `TASKS-PARITY.md` T18 + ghi deviation (tabId:null, timeout
  chatgptSolve, tray parity test đổi).

---

## 6. Test plan + open questions

### 6.1 Test per phase

| Phase | Unit-testable (không cần window thật) | Live-only |
|---|---|---|
| P1 | parse `--config` (pattern `runtime.rs:13-15`); toggle state thuần (pattern `window_toggle_state` `commands.rs:1463-1465`); tray menu dispatch với AppHandle fake khó ⇒ tách closure | F11 global register; `WS_EX_TOOLWINDOW` predicate đọc lại style (pattern test sẵn `window_guard.rs:225`); hide/hiện không focus; single-instance route `--config` |
| P2 | state machine chuyển trạng thái với checker giả (giống `FakeEval` — `gpt_web.rs:816-837`); poll timeout login window (giờ poll = injected sleep) | Cookie API thật; Google/CAS login trong WebView2 (**gate**); 30' timer với clock ảo (inject `Instant`) — suspend thật chỉ live-check |
| P3 | `ext_storage` round-trip đúng key §1.6; router dispatch 5 action + timeout/shape assert (fake transport, pattern `gpt_web.rs:841-865`); `initialization_script` chứa polyfill/selector — assert substring (pattern `gpt_web.rs:646-654`); shim.js parse/escape prompt | SSO login; panel render; `fetchAttemptDoc` same-origin với cookie; `chatgptSolve` round-trip thật; eval trên origin Moodle |
| P4 | prep-ảnh downscale ladder + cap 900 k (thuần, `EXT-MECHANISM.md:197`); default-dir resolution (fallback Downloads); normalize text OCR (`:198`) | WinRT OCR chữ thật; export file rơi vào Downloads; full run Giải + resume; chatgpt.com stream dài (120 s vs 150 s — §7 #7) |
| P5 | — (đối chiếu checklist là đọc + chạy) | Toàn bộ matrix §5-P5 |

Quy tắc chung giữ nguyên: lỗi **nói thật**, không fake `ok` (pattern xuyên suốt
`gpt_web.rs:19`, `commands.rs:1071`).

### 6.2 Open questions (cần user chốt / verify)

1. **"Deep layers"**: diễn giải (A) topmost-ẩn-focus hay (B) dưới-cửa sổ-thi?
   Click-through mặc định tắt có ổn không? (§3.6)
2. **Cửa sổ `main`**: có luôn topmost như config hiện tại
   (`tauri.conf.json:21`) không? Đề xuất: bỏ topmost cho `main`.
3. **F11 conflict**: nếu exam browser giữ F11 thì fallback có chấp nhận
   được (tray menu)? hay chọn phím khác làm primary?
4. **SSO/Google trong WebView2**: verify ở P2 gate — nếu Google OAuth chặn
   embedded webview, chấp nhận phương án nào: (i) thử popup login, (ii) đăng
   nhập Moodle trực tiếp, (iii) chuyển option (b)?
5. **30' timer**: có cần catch-up ngay sau khi PC sleep/wake không?
6. **Đường dẫn WebView2 profile** (`%LOCALAPPDATA%\com.easyapp.hepi\…`):
   verify trên disk — cần cho troubleshooting cookie (không cần code).
7. **Timeout `chatgptSolve`**: giữ 120 s (`gpt_web.rs:21`, đã chốt ở T16) hay
   nâng về 150 s của ext (`EXT-MECHANISM.md:228`) cho batch 20 câu dài?
8. **Single-instance `--config`**: pipe message mới `show-config` — OK?
9. **Export "full/JSON/text"** (`TASKS-PARITY.md:115`): ext chỉ có **1 định
   dạng export = JSON** (`EXT-MECHANISM.md:66`) — "text" và "full" ở đây có
   nghĩa: (i) JSON + file text map đáp án, hay (ii) 3 mode apply như ext?
   Đề xuất: export = JSON (định dạng ext) + tuỳ chọn file text
   `1:2, 2:0…` (`EXT-MECHANISM.md:70`); "full" = JSON kèm OCR text đầy đủ.
10. **NSIS + WebView2 Runtime**: bundle bootstrapper hay assume có sẵn trên
    máy SEB/SVA? (rủi ro §1.3 #4)
11. **Free AI fallback**: giữ pollinations chạy từ page (verify CORS) hay
    route qua Rust ngay từ đầu?

---

*Design-only — không file code nào bị sửa trong task T18 này.*
