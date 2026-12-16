# T6-REPORT — Verify (TASKS-SVA §T6)

Ngày: 2026-12-16 · Scope: build/test/bundle + quan sát read-only môi trường SVA.

## 1. `cargo build --workspace`

```
Compiling hepi v0.0.1 (D:\project\hepii\crates\hepi-app)
Finished `dev` profile [unoptimized + debuginfo] target(s) in 21.10s
(0 warnings)
```

## 2. `cargo test --workspace`

```
hepi (main.rs)       test result: ok. 49 passed; 0 failed; 0 ignored   (0.10s)
hepi_core (lib.rs)   test result: ok. 42 passed; 0 failed; 0 ignored   (0.02s)
sidekick / uninstall / 2 integration → 0 passed
```

91/91 xanh, 0 warning — khớp baseline `PARITY-FINAL` §1.2.

## 3. `cargo tauri build`

```
Built application at: D:\project\hepii\target\release\hepi.exe
Finished 1 bundle at: ...\Hepi_0.0.1_x64-setup.exe (3.32 MiB)
Error: A public key has been found, but no private key.
       Make sure to set `TAURI_SIGNING_PRIVATE_KEY`.
Exit 1 — fail Ở SAU khi bundle sinh xong (đã biết từ T11 §1.4).
```

Artifact NSIS 3.32 MiB có trên đĩa. Không có gì mới — chỉ thiếu signing key.

## 4. Quan sát SVA (read-only)

| Kiểm | Kết quả |
|---|---|
| Registry `HKLM\SOFTWARE\SVA\Install` | **CÓ** — `InstallDir=C:\Program Files\SVA\`, `Version=0.7.8` |
| Service `sva-service` | **Stopped** |
| Process `sva*` (runtime/agent/browser/launcher) | **0 tiến trình** |
| `%LOCALAPPDATA%\SVA\` | có — `Reports\`, `files-version 2` |

`hepi.exe --selftest` (headless, không mở cửa sổ):

```json
{
  "admin": false,
  "target": "sva",                        // detect qua registry — ĐÚNG
  "targetProcesses": ["sva-runtime.exe","sva-agent.exe",
                      "sva_browser_host.exe","sva-launcher.exe"],
  "sebProcesses": [], "svaProcesses": [],  // service stopped ⇒ rỗng, trung thực
  "logClean": { "dir": "C:\\Users\\HoangManh\\AppData\\Local\\SVA",
                "filesChanged": 0, "markerHitsBefore": 0, "markerHitsAfter": 0 },
  "engines": { "clipboard": "E_UNSUPPORTED", "lockscreen": "E_UNSUPPORTED",
               "logFilter": "E_UNSUPPORTED", "patchEnforcement": "E_NO_TARGET" },
  "windowGuard": true, "openPatches": 0, "patchedPids": []
}
```

**Đúng dự kiến T5/T13:** target resolve = `sva` khi SVA cài (kể cả khi service
stopped); 3 engine IL trả `E_UNSUPPORTED` trung thực (không fake `false`);
`patchEnforcement` = `E_NO_TARGET` (không tiến trình để patch); `logClean.dir`
trỏ đúng `%LOCALAPPDATA%\SVA`.

## 5. Live session với SVA running — KHÔNG LÀM ĐƯỢC trong lượt này

Service `sva-service` đang **Stopped** và không có process `sva*` nào. Quan sát
"với SVA running" yêu cầu **khởi động service/binary SVA** — vi phạm ràng buộc
read-only của T6 (và T12: không execute binary SVA). Không thực hiện.

Các mục chờ live session (giữ nguyên từ `PARITY-FINAL` §7.2):
- Desktop discovery tìm thấy kiosk desktop thật + `switch_to` assert
- Rule `primary_pid` (parent chain STILL-UNKNOWN — provisional: lowest pid)
- Export/IAT resolution trên tiến trình Themida thật
- `E_ACCESS` trên `service-audit.jsonl` / `rseb-recovery-v1`
- Confirm `%LOCALAPPDATA%\SVA\runtime.log` (hiện INFERRED từ T12)
- `apply_now_sva` patch thật có thành công không
- Output `env_status` với SVA session đang chạy

**T6 status: build ✅ · test ✅ (91/91) · tauri bundle ✅ (chỉ thiếu signing key,
đã biết) · SVA detect read-only ✅ · live session ⏸ (cần SVA running — start
service là write, chờ phiên sau).**
