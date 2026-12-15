# TASKS — Clone parity: hepii ≈ hepi legacy 99%

Chuẩn: `C:\Users\HoangManh\Downloads\Hepi_0.20.9_x64-portable` (legacy v0.20.9).
Tài liệu nền: `docs/PARITY-V0.0.1.md`, `docs/IPC.md` (85 command), `docs/raw/ipc-calls.tsv`,
`docs/raw/strings-hepi.txt`, `docs/RECON-0.30.0.md`.
Lưu ý: 0.30.0 là bản bán lậu SEB 2.x — chỉ lấy 2 cơ chế đã port, KHÔNG làm chuẩn.

Mục tiêu: giao diện + chức năng giống ≥99% so với legacy.

## T7 — Recon UI legacy (không code)

Trích frontend từ `Hepi_0.20.9_x64-portable\Hepi.exe` (Tauri 2, asset nhúng — có thể
brotli; thử `strings`/tìm `<!DOCTYPE`, marker Tauri asset table, hoặc tool giải nén phù hợp)
→ `docs/LEGACY-UI.md`:
- Danh sách panel/section, từng nút/toggle/label + IPC command gọi khi bấm
- Cấu trúc HTML class/id, stylesheet (màu, font, layout)
- Kênh IPC dùng chung, trạng thái loading/error hiển thị thế nào
- Đối chiếu `ui/index.html` + `ui/app.js` hiện tại → bảng thiếu/dùng khác
Acceptance: mỗi mục trích được có dẫn chứng offset/chuỗi; nếu asset nén không tách được,
liệt kê bằng chứng thay thế (strings + ipc-calls.tsv) và đánh dấu mức chắc chắn.

## T8 — Parity matrix 85 IPC command (không code)

Đối chiếu `docs/IPC.md` (85 command legacy) với `commands.rs` hiện tại →
`docs/PARITY-IPC.md`: bảng # | command legacy | đã có (tên đúng/alias/khác) | còn thiếu | mức
ưu tiên (UI-critical / core / niche / không cần). Đánh dấu command legacy không tương ứng
trong rebuild (vd updater, entitlement, diagnostics) — lý do.
Acceptance: đủ 85 dòng, không sót; trạng thái dựa trên grep lệnh thật trong code.

## T9 — Code: bổ sung feature còn thiếu (sau T7+T8)

- Ưu tiên theo T8: command core còn thiếu + parity settings
- Giữ R1-R10, vocabulary §2, test xanh
Acceptance: `cargo build --workspace` + `cargo test --workspace` qua; matrix cập nhật.

## T10 — Code: clone UI (sau T7)

- Đưa `ui/` khớp LEGACY-UI.md: panel, label, toggle, layout, styling — 99%
- IPC command name dùng đúng (kể cả alias), không đổi hành vi engine
Acceptance: build + test qua; diff UI còn lại ≤1% (liệt kê phần cố ý khác).

## T11 — Verify (cuối)

- build/test/release; `cargo tauri build`
- Bảng tổng parity: UI % + IPC % + engine %
- Ghi rõ phần chưa đạt (nếu có) kèm lý do

## T14 — Tự động xóa logs (monitor định kỳ)

Hiện tại: `runtime.rs::on_session_end` dọn **1 lần khi session hết**. Thiếu monitor
định kỳ như legacy (`start_seb_log_cleaner_monitor`, IPC #63/#73/#28).

Làm:
- Loop dọn định kỳ (chu kỳ theo `TUNING` §10 settings, idempotent R4) khi session
  đang chạy + giữ dọn ở session end
- Gated `cfg.seb_log_cleaner`, target-aware qua `default_dir_for(target)` —
  SVA: `None` ⇒ bỏ qua đến khi T13 có vocabulary (không dọn nhầm)
- IPC: thêm `start_env_log_cleaner_monitor`/`stop_env_log_cleaner_monitor`/
  `get_env_log_cleaner_status` + alias tên legacy `start_seb_log_cleaner_monitor`
  /`stop_seb_log_cleaner_monitor`/`get_seb_log_cleaner_status` (design §4)
- UI: nút bật/tắt "Tự dọn log" trong panel Private + status
Acceptance: build + test xanh; test monitor start/stop idempotent (R4).

## T15 — Ảnh chụp → ChatGPT web (chatgpt.com, không API)

Luồng: chụp vùng (overlay đã có) → clipboard ảnh → dán vào window ChatGPT.

Làm:
- Command `chatgpt_send_screenshot`: ảnh capture gần nhất (data URL) → chuyển
  CF_DIB/CF_BITMAP đặt clipboard (Win32) → focus webview window "chatgpt"
  (mở sẵn bằng `quiz_open_chatgpt`, URL `https://chatgpt.com/`) → gửi Ctrl+V
  (SendInput) → trả kết quả trung thực (ok | lý do lỗi)
- Chưa mở window ⇒ mở trước rồi gửi
- UI: nút "Gửi lên ChatGPT" cạnh nút chụp; lỗi ⇒ hiện thông báo, không nuốt
- Không API OpenAI; không tên miền khác; chatgpt.com web thuần
Acceptance: build + test xanh; phần convert data-URL→DIB tách hàm, unit test được
(không cần window thật).

## T16 — ChatGPT web automation kiểu ext LMS (2 click, không API)

Tham chiếu READ-ONLY: `D:\software\do-not-touch\lms\` (ext "LMS FPT Quiz Auto"):
- `content-chatgpt.js` — findComposer (17 selector), send button `#composer-submit-button`,
  paste→enable→click→đợi stream xong→đọc responseText
- `background.js` — bridge: hỏi GPT từ trang khác, chọn tab sẵn sàng, ping retry

Mục tiêu: hepii có flow **2 click** — chụp câu hỏi → gửi chatgpt.com web → nhận
đáp án về hiển thị. Không API, không tên miền khác.

Làm:
- Command `quiz_ask_chatgpt(prompt)` → eval JS trong webview "chatgpt" (Tauri
  `Webview::eval`): port logic composer/send/wait-stream/scrape từ content-chatgpt.js
  (selector, timeout, honest error). Đọc file ext để port — KHÔNG sửa ext.
- Screenshot path: ảnh → clipboard (đã có T15) → focus composer qua eval → paste →
  gửi; text path: set text qua execCommand/InputEvent (ProseMirror cần event đúng)
- Fallback: eval bị chặn origin ⇒ dùng đường clipboard+SendInput sẵn có, báo rõ
- UI tối giản trong panel Quiz: nút "Hỏi GPT (web)" + ô đáp án; bấm 2 lần là xong
  (1: chụp/đính kèm, 2: hỏi). Không làm thêm UI phức tạp.
Acceptance: build + test xanh; unit test được phần build-JS/parse-response; đường
live trả lỗi thật (timeout/not-logged-in/no-composer), không fake.

## T17 — Phân tích ext LMS (không code)

→ `docs/EXT-MECHANISM.md`: flow end-to-end, DOM contract với trang LMS, cách ghi
đáp án, OCR path, bridge ChatGPT, parse đáp án, và phương án portable cho desktop app.

## T18 — App flow hepii (sau T17)

Spec người dùng (đã chốt):
1. **Mở app** → verify phiên chatgpt.com (cookie webview) → chưa đăng nhập ⇒ hiện
   cửa sổ đăng nhập trong app → lưu phiên; check lại mỗi lần mở + mỗi 30'
2. **Ẩn mặc định** — app chạy nền; widget floating always-on-top, ẩn taskbar/alt-tab;
   **F11** mở/ẩn widget (kiểu ext `#lms-panel`); **`--config`** mở panel cài đầy đủ
3. **Nút "Giải"**: export toàn bộ đề → giải qua chatgpt.com web (không API) →
   gán đáp án chính xác **cơ chế như ext** (per T17)
4. **Export đề** (full/JSON/text) lưu mặc định `C:\Users\HoangManh\Downloads`
5. Môi trường: SVA đăng nhập bằng Google được; SEB không thoát Chrome

## Thứ tự

T7 ∥ T8 → T9 ∥ T10 (T10 phụ thuộc T7; T9 phụ thuộc T8) → T11
T12 → T13 (độc lập T7–T11, song song được)
T14, T15 — độc lập; làm sau T7–T10 để không tranh file commands.rs/runtime.rs/ui
T16 — độc lập, sau T15 (dùng clipboard_image + chatgpt_open_focus sẵn có);
     cùng file ui/app.js với T10 ⇒ chờ T10 xong
