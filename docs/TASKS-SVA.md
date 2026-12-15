# TASKS — Tích hợp hepi với SVA 0.7.8

Mục tiêu: hepi nhận diện và hoạt động với môi trường đích mới (SVA — Secure Virtual App,
Rust, thay SEB 3.x) song song với SEB cũ.

Nguồn tư liệu:
- MSI đã bung: `C:\Users\HoangManh\AppData\Local\Temp\opencode\SVA-0.7.8\SVA\`
- Strings dump (ASCII + UTF-16): `C:\Users\HoangManh\AppData\Local\Temp\opencode\sva-strings\*.txt`
- Scripts đi kèm: `SVA\legacy-cleanup.ps1`, `SVA\tools\SVA-repair.ps1`, `SVA\tools\SVA-remove.ps1`
- Máy đang chạy: service `sva-service`, cài ở `C:\Program Files\SVA`

Quy ước: tuân R1–R10 trong `app-flow.txt`. Từ vựng theo §2. Không sửa file cài SVA (R2).

## T1 — Recon SVA (không code)

Phân tích strings dump + scripts, trả về `docs/SVA-RECON.md`:
- Tiến trình theo vai trò (service / runtime / agent / launcher / browser host), quan hệ cha-con
- Đường dẫn dữ liệu: `%ProgramData%\SVA\`, log, snapshot phục hồi, registry keys
- Desktop cách ly: SVA có CreateNewDesktop/switch desktop không? Tên desktop, class cửa sổ
- Surface can thiệp từng engine hepi: kiosk, clipboard, lockscreen, log ghi ra đâu,
  window whitelist/monitor, network guard
- Ghi chú kỹ thuật: sva-agent đóng gói Themida (W311), service chạy LocalSystem
Acceptance: mỗi mục có dẫn chứng offset/chuỗi trong file strings.

## T2 — Inventory touchpoint SEB trong hepi (không code)

Quét `crates/**/*.rs`, trả về `docs/SEB-TOUCHPOINTS.md`:
- Bảng: file → symbol/hằng → loại (tên tiến trình, method .NET, đường dẫn log, desktop,
  setting, IPC command) → mức độ cần tổng quát hoá cho SVA
- Đánh dấu phần chỉ dùng được với .NET/IL (il_patch, dotnet.rs) — SVA là Rust native ⇒
  cần chiến lược patch khác (byte pattern / export), ghi rõ chỗ nào KHÔNG tương thích
Acceptance: liệt kê đủ mọi chỗ match `SafeExamBrowser|seb_|SEB|CefSharp`.

## T3 — Thiết kế (sau T1+T2)

`docs/SVA-DESIGN.md`:
- Abstract `EnvTarget { Seb, Sva }` — đặt ở đâu, ảnh hưởng settings/commands/monitor
- Module kiến thức `sva.rs` (tương đương `seb3.rs`): hằng tiến trình, service, log dir
- Chiến lược patch cho target native Rust (nếu T2 xác định cần)
- Bảng ánh xạ IPC command hiện hữu → command mới/đổi tên (giữ tương thích ngược)
Acceptance: mỗi quyết định có lý do dựa trên bằng chứng T1/T2.

## T4 — Code: module kiến thức + nhận diện (sau T3)

- `crates/hepi-core/src/sva.rs`: hằng + parse trạng thái
- `settings.rs`: flag môi trường, migrate config cũ (mô hình `is_legacy_seb_name` §settings)
- Process monitor nhận diện session SVA
Acceptance: `cargo build --workspace` + `cargo test` qua.

## T5 — Code: adapt engine/commands (sau T4)

- `commands.rs`: status/apply cho SVA, giữ tên command cũ chạy được
- Log cleaner + desktop switch + window guard: mở rộng theo bằng chứng T1
- Những gì không làm được với SVA ⇒ trả `E_UNSUPPORTED` (R5/suy giảm êm), không fake
Acceptance: `cargo build --workspace` + `cargo test` qua; không regress SEB path (test cũ còn xanh).

## T6 — Verify (sau T5)

- `cargo build --workspace`, `cargo test --workspace`
- `cargo tauri build` nếu môi trường có cargo-tauri
- Kiểm tra thực tế: SVA đang cài trên máy — quan sát hepi status với SVA running (chỉ đọc)

## T12 — Deep RE SVA: trả UNKNOWN + chất liệu patch (không code)

Mục: đóng 11 UNKNOWN của T1 + lấy vocabulary log + candidate pattern, để hepii
hoạt động thật với SVA.

Nguồn tĩnh (không execute SVA binary):
- Strings dump: `C:\Users\HoangManh\AppData\Local\Temp\opencode\sva-strings\*.txt` (mỏng do Themida)
- PE phân tích section/resource của 5 exe trong temp (python nếu có, script trong temp)
- Scripts đã đọc: legacy-cleanup / SVA-repair / SVA-remove

Nguồn sống (READ-ONLY, không ghi):
- `%LOCALAPPDATA%\SVA\Reports\*.json` — event vocabulary thật của SVA
- `%ProgramData%\SVA\audit\`, `%ProgramData%\SVA\install-log\`, `repair-log.txt`
- Registry `HKLM\SOFTWARE\SVA\{Install,Report,Policy}` — policy config
- `%ProgramData%\rseb-recovery-v1` — thử đọc được thì ghi (chắc chắn chỉ SYSTEM đọc)

Đầu ra `docs/SVA-RECON-2.md`:
1. Trả lời từng UNKNOWN (tên desktop kiosk, window class, pipe, runtime.log path,
   launcher WTSQueryUserToken, parent chain…) — hoặc ghi rõ vẫn UNKNOWN + vì sao.
2. Vocabulary log/audit event đầy đủ (dùng cho log_cleaner MARKERS + log_filter).
3. Byte-pattern/export candidate cho native patch (design §5) — ghi rõ static hay suy luận.
4. Policy registry: SVA chặn gì/cho gì (dùng cho engine table sửa đổi nếu cần).
Acceptance: mọi câu trả lời trích nguồn; không execute file SVA; không ghi ngoài repo.

## T13 — Code: dùng kết quả T12 (sau T12)

- Đóng UNKNOWN vào `sva.rs`, thêm MARKERS cho log_cleaner theo vocabulary T12
- native patch candidates vào patch_enforcement nếu đủ chắc (không chắc ⇒ giữ E_UNSUPPORTED)
- test + cập nhật DESIGN/RECON docs
Acceptance: build + test xanh.

## Thứ tự

T1 ∥ T2 → T3 → T4 → T5 → T6
T12 → T13 (độc lập T7–T11, song song được)
