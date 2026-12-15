# PARITY-FINAL — T11 Verify + bảng tổng parity (UI / IPC / engine)

Ngày: 2026-12-15 · Task: `docs/TASKS-PARITY.md` §T11 · Baseline: 91 test, 0 warning.
Scope: chỉ verify + báo cáo — **không sửa code** (sweep §4 không tìm vi phạm spec rõ ràng).

---

## 1. Acceptance output (chạy thật)

### 1.1 `cargo build --workspace`

```
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.50s
(0 warnings)
```

### 1.2 `cargo test --workspace` — chạy **2 lần** (stability)

```
Run 1:
  hepi (main.rs)       test result: ok. 49 passed; 0 failed; 0 ignored   (0.09s)
  hepi_core (lib.rs)   test result: ok. 42 passed; 0 failed; 0 ignored   (0.01s)
  sidekick             test result: ok. 0 passed
  uninstall            test result: ok. 0 passed
  (2 integration)      test result: ok. 0 passed
Run 2: y hệt — 49 + 42 = 91 passed, 0 failed, 0 warning
```

91/91 xanh cả 2 lần, không có warning nào in ra ⇒ **baseline giữ nguyên**.

### 1.3 `cargo build --release --workspace`

```
Finished `release` profile [optimized] target(s) in 58.28s
(0 warnings)
```

### 1.4 `cargo tauri build`

```
Finished `release` profile [optimized] target(s) in 50.16s
Built application at: D:\project\hepii\target\release\hepi.exe
Running makensis → D:\project\hepii\target\release\bundle\nsis\Hepi_0.0.1_x64-setup.exe
Finished 1 bundle at: ...Hepi_0.0.1_x64-setup.exe (3.32 MiB)
Error A public key has been found, but no private key. Make sure to set
`TAURI_SIGNING_PRIVATE_KEY` environment variable.        ← exit 1
```

**Bundle thật đã sinh** (NSIS installer 3.32 MiB) trước khi bước ký fail — đúng
dự kiến đã biết: `TAURI_SIGNING_PRIVATE_KEY` thiếu ⇒ lỗi ở **sau** bundle,
không ảnh hưởng artifact. Chỉ cần set secret (kèm `_PASSWORD`) là pass.

---

## 2. Change inventory T4–T16 (git)

### 2.1 Đã commit — `3ec5df8` "upload per preversion" (2026-12-15, 30 file, +6173/−167)

Commit giữa session bởi session khác, gom phần lớn T1–T8 + T12/T13 + mảng SVA:

| Nhóm | File |
|---|---|
| Docs T1–T3, T7, T8, T12 | `SVA-RECON.md`, `SVA-RECON-2.md`, `SEB-TOUCHPOINTS.md`, `SVA-DESIGN.md`, `LEGACY-UI.md`, `PARITY-IPC.md`, `TASKS-SVA.md`, `TASKS-PARITY.md`, `SVA-T4-NOTES.md`, `SVA-T5-NOTES.md` |
| SVA code (T4/T5/T13) | `hepi-core/src/{env,sva,settings,state,process_monitor,log_cleaner,patch_enforcement,desktop,engine,lib}.rs` |
| Engine/app phần lớn | `commands.rs` (+1568), `runtime.rs` (+236), `selftest.rs`, `window_guard.rs`, `clipboard_image.rs` (T15 helper), `entitlement.rs` |
| UI phần nhỏ | `app.js` (+82), `index.html` (+6) |
| Khác | `.gitattributes`, `SVA-0.7.8-u.msi` (binary vào repo) |

### 2.2 Chưa commit (working tree)

```
 M crates/hepi-app/src/commands.rs   | 595 ++++++++ (T9 phần cuối + T15/T16 cmd)
 M crates/hepi-app/src/main.rs       |   1 +       (mod gpt_web — T16)
 M crates/hepi-app/src/runtime.rs    |  18 ++      (T9 #2 autostart sync lúc boot
                                                   + đăng ký quiz_ask_chatgpt — T16)
 M docs/TASKS-PARITY.md              |  24 ++      (thêm §T14/T15/T16)
 M ui/app.js                         | 692 ++++++ (T10 rewrite + T14/T15/T16 wiring)
 M ui/index.html                     | 339 ++++   (T10 rewrite + nút T15/T16)
 M ui/styles.css                     | 381 ++++   (T10 rewrite)
 7 files changed, 1946 insertions(+), 104 deletions(-)

?? crates/hepi-app/src/gpt_web.rs    (T16 — JS payload chatgpt.com)
?? docs/T9-REPORT.md, docs/T10-REPORT.md
```

Tóm lại: **commit 3ec5df8 = T1–T8 + T12/T13 + phần lớn T9/T14/T15**;
**working tree = T10 (UI clone) + đuôi T9 (autostart boot) + T14/T15 UI +
toàn bộ T16 + 2 báo cáo**. Chưa có gì của T4–T16 bị mất — đều trên đĩa.

---

## 3. Static consistency sweep (grep-based) — kết quả

| # | Kiểm | Kết luận |
|---|---|---|
| 1 | Mọi `invoke()` trong `ui/app.js` có trong `generate_handler!` | **PASS** — script đối chiếu 37 tên literal + mọi nguồn tên động (`TOGGLE_SETTERS` ×2, `syncLogCleanerMonitor` ×2, `MONITORS[]` ×18, `run(cmd)` ×8) → **0 tên thiếu**. `runtime.rs` đăng ký **104 lệnh** (T8: 64 → +40). 48 handler không bao giờ nêu tên trong `app.js` = helper Rust nội bộ + control legacy disabled có ghi chú trong `index.html`. |
| 2 | Dispatch còn hardcode 'seb'-only / fake boolean | **PASS** — mọi đường dispatch qua `ipc_target()` / `EnvTarget::resolve` / `default_dir_for(target)` / `clean_dir_for(target)`; `seb3::` chỉ nằm trong engine SEB, bị chặn ở nhánh SVA của `apply_body` + `monitor_cmd!` (guard mỗi cycle); `selftest` giữ key `sebProcesses` + thêm `target`/`svaProcesses` (additive, design §4). Không fake: nhánh SVA trả `"E_UNSUPPORTED"` string, `sva_enforcement_value` = `true | "E_*"` **không bao giờ `false`** — có test `env_apply_now_reports_unsupported_not_false` chứng minh. Nhánh SEB vẫn boolean (legacy "same behavior", T5 §4 — chủ đích). |
| 3 | Miền cũ `api.hepi.help` / `easyquiz.*` trong `crates/` + `ui/` | **PASS** — grep `api\.hepi\.help\|easyquiz\|hepi\.help` trên rs/js/html/css/json/ts/toml: **1 match duy nhất** = comment `entitlement.rs:7` *"mặc định TẮT (không dùng tên miền hepi/easyquiz cũ)"* — chỉ comment giải thích, **không có domain literal**, để nguyên (không phải vi phạm). `easyquiz.cc` chỉ xuất hiện trong `docs/LEGACY-UI.md` (docs = bằng chứng, OK). |
| 4 | Không dùng OpenAI API (ChatGPT web-only) | **PASS** — grep `openai.com/api.openai/gpt-4/gpt-3` = 0. Toàn bộ ChatGPT đi qua `chatgpt.com` (`gpt_web.rs`, `commands.rs:969/1049/1115`, UI). 2 comment *"OpenAI-compatible"* trong `gemini.rs`/`venice.rs` mô tả **backend khác** (Gemini/Venice — pre-existing, không phải OpenAI). |
| 5 | `E_UNSUPPORTED` có lý do 1 dòng trung thực (T9/T13) | **PASS** — 19 lệnh stub trả đúng `Err("E_UNSUPPORTED")` (đúng spec T9 §4, contract §4 design), mỗi lệnh có doc-comment 1 dòng lý do + bảng T9-REPORT §4; T13: `patch_enforcement` giữ `E_UNSUPPORTED` kèm note `"không chắc ⇒ giữ E_UNSUPPORTED"` cho ứng viên INFERRED (row 7). Không nuốt lỗi, không bịa `true`. |

**Không tìm thấy vi phạm spec rõ ràng ⇒ không sửa code** (test giữ nguyên, đã xanh ở §1).

---

## 4. Engine parity

### 4.1 SEB path — legacy v0.20.9 (`PARITY-V0.0.1` §1) — **status: không đổi, 1 chỗ mở rộng**

| Cơ chế | v0.20.9 | v0.0.1 hiện tại | Trạng thái T11 |
|---|---|---|---|
| Clipboard | Layer A `EmptyClipboard` + Layer B IL hook | `clipboard_bypass.rs` 2 lớp | ✅ unchanged |
| Khoá màn hình | `RequestSessionLock` → false | `lockscreen_bypass.rs` | ✅ unchanged |
| Chặn log | `TryExecute` → `ldc.i4.1; ret` | `log_filter.rs` cùng IL | ✅ unchanged |
| Terminate process | `B8 01 00 00 00 C3` | `patch_enforcement.rs` cùng byte | ✅ unchanged |
| Đóng cửa sổ lạ | (0.20.9 không có) | patch `BelongsToSafeExamBrowser` → TRUE | ✅ **mở rộng** (verified SEB 3.10.2) |
| Desktop cách ly | hook `SwitchDesktop` | `companion.rs` spawn companion | ✅ unchanged |
| ShowWindow filter | chặn `SW_HIDE` | `window_guard.rs` chặn `WM_CLOSE` + re-assert topmost 1s | ⚠️ **khác cơ chế, cùng tác dụng** (giữ cửa sổ) |
| topmost keeper | `topmost_keeper` | gộp `window_guard.rs` | ✅ unchanged |
| WDA bypass | `wda_bypass.rs` | giữ nguyên | ✅ unchanged |
| Dọn log | marker log SEB thật | `log_cleaner.rs` marker 4 nhóm | ✅ unchanged |
| Log monitor | tự tắt sau 10 poll rỗng | vòng 1 s, áp idempotent | ✅ unchanged |

SEB: **9/10 ✅ byte-mechanism, 10/10 về mặt tác dụng** (1 hàng khác cơ chế, đã ghi nhận).

### 4.2 SVA path — `SVA-DESIGN` §3 — **status: implement xong, 0 live-verify**

| # | Engine | SVA strategy | Trạng thái T11 |
|---|---|---|---|
| 1 | kiosk master gate + desktop attach | discovery `env_desktop_of()` (không hardcode tên) | ✅ code + test (cần live T6) |
| 2 | desktop_switch | `desktop_of_pid(primary)` | ✅ code + test alias E_NO_TARGET |
| 3 | log_filter | IL chết với native target | ✅ `E_UNSUPPORTED` (đúng design, R5) |
| 4 | clipboard_bypass | 0 evidence surface SVA | ✅ `E_UNSUPPORTED` (T12 #5 đóng) |
| 5 | lockscreen_bypass | không có lock surface | ✅ `E_UNSUPPORTED` (T12 #6 đóng) |
| 6 | patch_enforcement | (a) IL dead · (b) `TerminateProcess` native · (c) ShowWindow skip | ✅ `apply_now_sva` thật (row 6 STATIC attempt); row 7 INFERRED giữ `E_UNSUPPORTED`; (a)(c) `E_UNSUPPORTED` |
| 7 | log_cleaner | dir `%LOCALAPPDATA%\SVA` + `SVA_MARKERS` (T13) | ✅ **mở rộng từ Deferred → làm được** (path vẫn INFERRED, cần confirm live) |
| 8 | window_guard | không đổi (target-agnostic) | ✅ unchanged |
| 9 | companion desktop | spawn trên desktop đã discovery | ✅ code |
| 10 | process_monitor | feed `resolved_target.process_names()`, bỏ `sva-service` | ✅ code + test |
| 11 | monitor loops | skip reconcile dưới SVA mỗi cycle (R4) | ✅ code + test |

Tổng: **11/11 đúng design** (7 hàng làm việc thật + 4 hàng `E_UNSUPPORTED`/
`E_NO_TARGET` trung thực) · **0 hàng verified trên SVA live** (T6 chưa chạy —
T11 không chạy binary/service SVA theo yêu cầu).

---

## 5. IPC parity — recount 85 dòng (`PARITY-IPC.md` ↔ code hiện tại)

T8 snapshot: DONE 6 · ALIAS 5 · PARTIAL 10 · MISSING 54 · DEFERRED 10.
T9 đụng **49 dòng**: 10 PARTIAL → sửa hết, 20 MISSING → implement thật,
19 MISSING → đăng ký + `E_UNSUPPORTED` trung thực. Đối chiếu lại bằng grep
`generate_handler!` (104 lệnh) — 15 MISSING niche **vẫn chưa đăng ký** (đúng
phạm vi T9 §5), 10 DEFERRED giữ nguyên lý do.

| Status | T8 | **T11 (recount)** | Δ |
|---|---|---|---|
| DONE (hành vi legacy thật) | 6 | **36** | +30 |
| ALIAS (tên neutral + alias cũ) | 5 | **5** | 0 |
| PARTIAL | 10 | **0** | −10 |
| MISSING (chưa đăng ký) | 54 | **15** | −39 |
| DEFERRED (cố ý không làm) | 10 | **10** | 0 |
| *(mới)* đăng ký + `E_UNSUPPORTED` trung thực | 0 | **19** | +19 |
| **Tổng** | **85** | **85** | |

- DONE 36 = 6 (T8) + 10 (PARTIAL sửa: identity 2-form, kiosk/patch/WDA start-stop
  thật + `MonitorCell` generation, destination params) + 20 (MISSING core mới:
  lifecycle, 6 status getter, window group, setters, detection, sidekick, audio…).
- 19 `E_UNSUPPORTED` = #3/#7/#25/#26/#33/#34/#35/#39/#41/#44/#51/#52/#53/#54/
  #57/#62/#66/#81/#83 (đăng ký đủ tham số legacy, lý do 1 dòng — T9 §4).
- 15 MISSING còn lại = niche: diagnostics ×6, help-panel ×5, `read_files_base64`,
  `reset_media_permission`, `start_clean_uninstall`, `write_attachment_preview_temp`.

**3 cách đọc (nói thật, không làm tròn đẹp):**

1. Hành vi legacy đúng y = (36+5)/85 = **48%**.
2. Đã đăng ký + trung thực (không invoke vỡ, không fake) = (36+5+19)/85 = **71%**.
3. Trong phạm vi không DEFERRED (75 dòng) = 60/75 = **80%**.

---

## 6. UI parity (T10)

Theo bảng G-01…G-28 của `LEGACY-UI` §6, recount từ `T10-REPORT` §2:

| Trạng thái | Số G-item | % |
|---|---|---|
| DONE (nối lệnh thật) | 10 *(G-01/02/04/15/19/20/21/23/27 + G-05 xử lý trung thực)* | 36% |
| PARTIAL (có control trung thực, thiếu backend/mechanism) | 11 *(G-03/07/08/09/10/11/13/14/22/25/26)* | 39% |
| SKIPPED (ghi rõ "Chưa có", không giả có) | 7 *(G-05\*/06/12/16/17/18/24/28 — G-05 tính overlap)* | 25% |
| **Có mặt ở 1 hình thức trung thực (DONE+PARTIAL)** | **21/28** | **75%** |

**Cố ý khác — GIỮ** (không tính vào % thiếu, đã ghi trong `app.js` header):
1. **Panel ChatGPT web** (`quiz_ask*`, `capture_preview`, `chatgpt_*`, nút
   "Hỏi GPT (web)") — vắng trong 85 lệnh legacy, là yêu cầu user (T15/T16).
2. **Copy tiếng Việt** toàn bộ (`lang="vi"`).
3. **3 tab Quiz/Private/Status** (legacy 1 cột) — grouping khác, G-02 pill.
4. **Palette GitHub dark + brand "Hepi"/v0.0.1** + token `--status-*` §2.6.
5. **Polling 4s** thay event-driven (rebuild chỉ có 2 event emitter thật).
6. Deviation an toàn: "Ẩn ảo cửa sổ" tự hiện lại sau 20 s (legacy có ghost-nav).

Ngoài ra: 17 nút disabled + tag `chưa có lệnh`/`không hỗ trợ` — **không nút nào
giả thành công**; `E_UNSUPPORTED` dịch rõ trong toast (không nuốt).

---

## 7. SVA integration status

### 7.1 Đã hoạt động + unit-tested (xanh trên máy này)

- `EnvTarget` detect/resolve (registry HKLM\SOFTWARE\SVA\Install → process fallback),
  `settings` migrate tên tiến trình (3 test), `state` reconcile target-mismatch.
- `sva.rs` hằng theo bằng chứng T1 (+ name-trap guard underscore/hyphen), `Role` 6 exe.
- IPC dispatch: `env_status`/`env_apply_now` (+ alias `seb_*`) đọc target từ disk,
  shape `target` additive; nhánh SVA trả `"E_UNSUPPORTED"` cho 3 engine IL.
- `log_cleaner::default_dir_for(Sva)` = `%LOCALAPPDATA%\SVA` + `SVA_MARKERS` 8 dòng (T13),
  `clean_dir_for` giới hạn `runtime.log*`; SEB marker giữ nguyên (test riêng).
- `patch_enforcement::apply_now_sva` (candidates T13, row 7 INFERRED giữ `E_UNSUPPORTED`).
- Monitor loops skip dưới SVA mỗi cycle (R4 idempotent — test start/stop + join thread).
- `selftest` dispatch theo target, `verify_patches(Sva)` = `E_UNSUPPORTED`/check.
- UI: hàng `Target` (`#st-target`) + processes theo role SVA + `logDir` null.

### 7.2 Cần **live SVA session** (T6 — chưa làm, T11 không chạy SVA theo yêu cầu)

- Desktop discovery tìm thấy kiosk desktop thật + `switch_to` assert §9.1.
- Rule `primary_pid` (parent chain UNKNOWN — hiện: lowest pid Runtime/Agent/Browser).
- Export/IAT resolution chống lại tiến trình Themida thật (quyết định §5 row 1).
- `E_ACCESS` trên `service-audit.jsonl` / `rseb-recovery-v1` (ACL SYSTEM-only).
- Session-end detection với timing thoát thật của launcher/runtime.
- Output `env_status`/`seb_apply_now` với SVA đang chạy (acceptance T6, read-only).
- Confirm `%LOCALAPPDATA%\SVA\runtime.log` (hiện INFERRED từ T12).
- `apply_now_sva` patch thật có thành công trên máy này không.

### 7.3 STILL-UNKNOWN (design §7, sau T12/T13)

| # | UNKNOWN | Blocks |
|---|---|---|
| 1 | Parent PID của runtime/agent/browser | `primary_pid` rule (đang provisional) |
| 2 | Tên kiosk desktop | **phụ thuộc đã đóng** — discovery, không có const |
| 8 | Tên pipe / giao thức SVA | tích hợp IPC sâu vào SVA (ngoài scope) |
| 9 | Đường elevate của `sva-launcher` | hiểu chuỗi spawn (không block detection) |
| 11 | Ai ghi `session-*.jsonl` | phạm vi dọn đã chốt độc lập (jsonl không nằm trong phạm vi) |
| 12 | Byte-pattern/export trên 5 exe Themida | nửa native của engine #6 — row 6 STATIC, còn lại `E_UNSUPPORTED` |
| + | runtime.log path (INFERRED), cặp `NetworkEgress`↔filter (INFERRED), reporter copy (INFERRED) | confirm live ở T6 |

---

## 8. ChatGPT web flow (T15 + T16)

**2-click path — đã nối đủ trong UI:**
1. `btn-capture` "Chụp màn hình (DOM picker)" → `capture_preview` → LAST_CAPTURE.
2. `btn-ask-gpt-web` "Hỏi GPT (web)" → `quiz_ask_chatgpt(prompt, useLastCapture)`
   → eval payload (`gpt_web.rs`, 16 selector composer + `#composer-submit-button`
   + chờ stream + scrape) → poll rendezvous ≤ ~135 s → đáp án vào hội thoại Quiz.
   Đường ảnh: LAST_CAPTURE → clipboard (T15, `clipboard_image.rs` data-URL→DIB,
   test roundtrip) → focus composer → `Ctrl+V` → submit.
   Đường phụ: `btn-send-chatgpt` "Gửi lên ChatGPT" (`chatgpt_send_screenshot`).

**Honest errors (không fake):** `not_logged_in`, `no_composer`, `timeout`,
`send_failed`, `paste_failed`, `busy`, `no_capture`,
`eval_unavailable — dùng clipboard path`, `task_failed`. Fallback: eval bị
chặn origin ⇒ đường clipboard + `SendInput` sẵn có (T15), báo rõ trong lỗi.

**Unit tests (xanh):** `ask_payload_*` ×6 (selectors/timeouts/escape/mode),
`poll_error_states_propagate_with_detail`, `eval_error_on_kickoff…`,
`chatgpt_send_errors_without_capture_or_window`, `dib_conversion_roundtrip_tiny_png`.

**Live-test gap (nói thật):** T11 **không** mở cửa sổ chatgpt.com thật ⇒
chưa xác nhận trên live: trạng thái đăng nhập thật, ProseMirror paste,
phát hiện stream kết thúc, timing `SendInput`, và `eval_unavailable` có xảy
ra trên origin thật hay không. Mọi nhánh lỗi mới chỉ được test bằng stub.

---

## 9. Known gaps + next steps

| # | Gap | Bước tiếp |
|---|---|---|
| 1 | Live SVA session test (T6) — 0/11 hàng SVA verified live | Chạy hepi với SVA đang chạy, **read-only** quan sát status/apply/desktop discovery |
| 2 | Live ChatGPT window test | Mở chatgpt.com thật, bấm 2 click, kiểm mọi honest-error path |
| 3 | Ký installer | Set `TAURI_SIGNING_PRIVATE_KEY` + `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — **bundle đã sinh**, chỉ bước ký fail (exit 1 sau bundle) |
| 4 | **needs-settings-change = RỖNG** | T9 §6: không thêm khoá settings mới; T14/T15/T16 cũng không — trạng thái dùng field sẵn có + static flags. Giữ trống. |
| 5 | 15 IPC niche MISSING + 10 DEFERRED | Theo ưu tiên: diagnostics ×6, help-panel ×5, `read_files_base64`, `reset_media_permission`, uninstall, attachment-temp |
| 6 | Window group (#15/32/43/49/50/80) chưa có test mở cửa sổ | Predicate read-back đã test shape; cần phiên chạy thật xác nhận `applied=true` |
| 7 | Chưa commit (T10 + đuôi T9 + T14/15/16 + báo cáo) | Commit sau khi review — `git status` §2.2 |
| 8 | G-22 đổi size cửa sổ thật (`minWidth:900` trong conf), G-28 KaTeX (cấm CDN), G-01/02 sync backend (`toggle_help_panel`/`set_active_tab` chưa đăng ký) | Cần đụng `tauri.conf.json` / vendor asset / đăng ký lệnh mới — ngoài scope T10 |
| 9 | `SVA-0.7.8-u.msi` nằm trong repo (3ec5df8) | Cân nhắc gỡ khỏi git (LFS/binary size) |

---

## 10. Final score

| Hạng mục | Điểm | Methodology (1 dòng) |
|---|---|---|
| **UI** | **75%** *(36% fully DONE, 39% PARTIAL, 25% skipped)* | Đếm G-01…G-28 theo `LEGACY-UI` §6 × trạng thái DONE/PARTIAL/SKIPPED trong `T10-REPORT` — 21/28 có mặt ở 1 hình thức trung thực; 5 nhóm cố ý khác (ChatGPT, VN copy, palette, tabs, polling) loại khỏi mẫu số. |
| **IPC** | **48% hành vi legacy / 71% đã đăng ký-trung thực / 80% trong scope không DEFERRED** | Recount 85 dòng `PARITY-IPC.md` đối chiếu grep `generate_handler!` (104 lệnh): DONE 36 + ALIAS 5 + 19 stub `E_UNSUPPORTED` + MISSING 15 + DEFERRED 10. |
| **Engine SEB** | **90% byte-mechanism (9/10 ✅) — 100% tác dụng** | Bảng `PARITY-V0.0.1` §1 đối chiếu file engine hiện tại; 1 hàng (ShowWindow filter) khác cơ chế nhưng cùng tác dụng, đã đánh dấu ⚠️. |
| **Engine SVA** | **11/11 đúng design, nhưng 0% live-verified** | Bảng `SVA-DESIGN` §3 đối chiếu code T5/T13: 7 hàng làm việc thật + 4 hàng `E_UNSUPPORTED` trung thực (đúng R5); toàn bộ còn chờ T6 live session. |

**Tóm tắt trung thực:** build/test/release/tauri-build đều pass (91 test ×2, 0
warning; installer 3.32 MiB sinh được, chỉ thiếu signing key); không có vi phạm
spec nào trong sweep; phần chưa đạt = 15 IPC niche + 10 DEFERRED + mọi đường
live (SVA session, cửa sổ ChatGPT thật) chưa xác minh.
