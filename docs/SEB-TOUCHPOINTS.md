# SEB Touchpoints Inventory (T2)

Source scan: `crates/**/*.rs` for `SafeExamBrowser|seb_|SEB|CefSharp|seb3` (case-insensitive cross-check), plus `ui/` for UI text/IPC usage.
No code was modified. Line numbers are exact at time of scan (commit on 2026-12-14).

**Category values**: `process-name` · `.NET method` · `log path` · `desktop` · `setting flag` · `IPC command` · `UI text` — plus one extension: **`native export`** (Win32 export/IAT patch sites: `EmptyClipboard`, `TerminateProcess`, `ShowWindow`). These do not fit any preset category and are marked separately rather than misfiled.

**Difficulty** = effort to generalize to the new target SVA (native Rust, no .NET):
- **easy** — pure name/path/label substitution or already-target-agnostic code
- **medium** — mechanism ports, but requires new target knowledge (T1) or dispatch changes
- **hard** — depends on unknown SVA internals (log format, kiosk surface) not yet evidenced
- **IMPOSSIBLE-via-IL** — logic only exists because target is .NET/managed; IL patching cannot apply to a native binary. Needs a different strategy (byte-pattern / export / IAT) or must return `E_UNSUPPORTED` (R5).

---

## 1. Full table (every match site)

### crates/hepi-core/src/seb3.rs — knowledge module (single source of SEB truth)

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/seb3.rs:1-11 | module doc (SEB 3.x / CefSharp / .NET) | UI text | easy | Doc only; template for future `sva.rs` (T3/T4). |
| hepi-core/src/seb3.rs:14 | `CLIENT_EXE = "SafeExamBrowser.Client.exe"` | process-name | easy | Swap for SVA client/agent exe (T1). |
| hepi-core/src/seb3.rs:16 | `BROWSER_SUBPROCESS_EXE = "CefSharp.BrowserSubprocess.exe"` | process-name | easy | CefSharp = SEB's Chromium host; SVA browser host name from T1. |
| hepi-core/src/seb3.rs:18 | `RUNTIME_EXE = "SafeExamBrowser.exe"` | process-name | easy | SVA runtime host name from T1. |
| hepi-core/src/seb3.rs:21 | `SERVER_DLL = "SafeExamBrowser.Server.dll"` | process-name | medium | Assembly only exists in .NET target; native SVA may have no equivalent module (T1). |
| hepi-core/src/seb3.rs:23 | `MONITORING_DLL = "SafeExamBrowser.Monitoring.dll"` | process-name | medium | Same as above. |
| hepi-core/src/seb3.rs:26-27 | `TYPE_REQUEST_SESSION_LOCK` / `METHOD_REQUEST_SESSION_LOCK` | .NET method | IMPOSSIBLE-via-IL | `Coordinator.RequestSessionLock` in `SafeExamBrowser.Client.exe`. |
| hepi-core/src/seb3.rs:29-30 | `TYPE_SHOW_LOCK_SCREEN` / `METHOD_SHOW_LOCK_SCREEN` | .NET method | IMPOSSIBLE-via-IL | Fallback type `ClientResponsibility.ShowLockScreen`. |
| hepi-core/src/seb3.rs:33-35 | `TYPE_LOG_REQUEST` / `TYPE_LOCKSCREEN_REQUEST` / `METHOD_TRY_EXECUTE` | .NET method | IMPOSSIBLE-via-IL | `Requests.LogRequest.TryExecute`, `Requests.LockScreenRequest.TryExecute`. |
| hepi-core/src/seb3.rs:38-39 | `TYPE_KEYBOARD_INTERCEPTOR` / `METHOD_KEYBOARD_HOOK_CALLBACK` | .NET method | IMPOSSIBLE-via-IL | `Monitoring.Keyboard.KeyboardInterceptor.KeyboardHookCallback`. |
| hepi-core/src/seb3.rs:42-43 | `USER32_DLL` / `SYMBOL_EMPTY_CLIPBOARD` | native export | easy | Language-agnostic — same IAT/inline patch works on native target. |
| hepi-core/src/seb3.rs:47-48 | `KERNEL32_DLL` / `SYMBOL_TERMINATE_PROCESS` | native export | easy | Language-agnostic. |
| hepi-core/src/seb3.rs:51 | `MONITORING_APPS_DLL` (duplicate of `MONITORING_DLL`) | process-name | medium | Assembly name; no native equivalent assumed. |
| hepi-core/src/seb3.rs:62-63 | `TYPE_APPLICATION_MONITOR` | .NET method | IMPOSSIBLE-via-IL | Full type name `SafeExamBrowser.Monitoring.Applications.ApplicationMonitor`. |
| hepi-core/src/seb3.rs:64 | `METHOD_BELONGS_TO_SEB = "BelongsToSafeExamBrowser"` | .NET method | IMPOSSIBLE-via-IL | Verified RVA on SEB 3.10.2 (rva=0x4e04). |
| hepi-core/src/seb3.rs:69 | `SYMBOL_SHOW_WINDOW` | native export | easy | Language-agnostic. |
| hepi-core/src/seb3.rs:72 | `SW_HIDE = 0` | native export | easy | Generic Win32 constant. |
| hepi-core/src/seb3.rs:75 | `NATIVE_TRUE: [u8;6] = mov eax,1; ret` | native export | easy | Stub bytes reusable for ANY native target (incl. SVA). |
| hepi-core/src/seb3.rs:78-95 | `enum Role {Client,Runtime,Browser}`, `exe_for()` | process-name | easy | Generalize to `EnvTarget {Seb, Sva}` role map (T3). |
| hepi-core/src/seb3.rs:97-116 | `running()` — process snapshot → roles | process-name | easy | Driven entirely by the 3 exe consts; add `sva::running()` or parameterize. |
| hepi-core/src/seb3.rs:118-124 | `pid_of(role)` | process-name | easy | Same. |
| hepi-core/src/lib.rs:33 | `pub mod seb3;` | process-name | easy | Add `pub mod sva;` alongside (T4). |

### crates/hepi-core/src/settings.rs — flags + target-process migration

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/settings.rs:38 | `pub seb_kiosk_bypass: bool` | setting flag | easy | serde `camelCase` → stored key `sebKioskBypass`; keep old key for back-compat or migrate on load. |
| hepi-core/src/settings.rs:39 | `pub seb_desktop_switch: bool` | setting flag | easy | idem. |
| hepi-core/src/settings.rs:40 | `pub seb_log_filter: bool` | setting flag | easy | idem. |
| hepi-core/src/settings.rs:41 | `pub seb_patch_enforcement: bool` | setting flag | easy | idem. |
| hepi-core/src/settings.rs:42 | `pub seb_clipboard_bypass: bool` | setting flag | easy | idem. |
| hepi-core/src/settings.rs:43 | `pub seb_lockscreen_bypass: bool` | setting flag | easy | idem. |
| hepi-core/src/settings.rs:44 | `pub seb_log_cleaner: bool` | setting flag | easy | idem. |
| hepi-core/src/settings.rs:56-62 | defaults (`true` ×7) | setting flag | easy | |
| hepi-core/src/settings.rs:66-71 | default `target_processes` = `seb3::{CLIENT_EXE,RUNTIME_EXE,BROWSER_SUBPROCESS_EXE}` | process-name | easy | Single choke point for process list — swap/extend per env target. |
| hepi-core/src/settings.rs:82-83 | `load_or_default`: empty list → default | setting flag | easy | |
| hepi-core/src/settings.rs:84-89 | `load_or_default`: legacy-SEB-2.x name check → replace list | setting flag | easy | **Migration pattern to copy** for SVA (T4 explicitly cites this, §settings). |
| hepi-core/src/settings.rs:94-100 | `is_legacy_seb_name()` — `seb.exe/xul.exe/seb_xulrunner.exe/seb_x64.exe/seb.exe.exe` | process-name | easy | Template for `is_seb_name()` when target list switches to SVA. |
| hepi-core/src/settings.rs:107-125 | tests `migrates_legacy_target_processes`, `keeps_seb3_target_processes`, `empty_falls_back_to_default` | process-name | easy | Mirror these tests for SVA migration (T4 acceptance). |

### crates/hepi-core/src/state.rs — persisted session state

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/state.rs:12 | `pub seb_desktop_name: String` (serde `sebDesktopName`) | desktop | easy | Rename OK but persisted `kiosk_state.json` (state.rs:17-19) must migrate or keep alias. |

### crates/hepi-core/src/process_monitor.rs — session detection

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/process_monitor.rs:64 | log `"SEB session ended; resetting verifier state"` | UI text | easy | Text only; detection logic generic (driven by `settings.target_processes`). |
| hepi-core/src/process_monitor.rs:79 | log `"Tracking new SEB session (primary_pid)"` | UI text | easy | idem. |
| hepi-core/src/process_monitor.rs:43-82 | `find_by_names()` / `tick()` | process-name | easy | Fully name-agnostic — SVA works once `target_processes` lists SVA exes. |

### crates/hepi-core/src/log_cleaner.rs — on-disk log scrubbing

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/log_cleaner.rs:10-11 | doc: `%LOCALAPPDATA%\SafeExamBrowser\Logs\*_Client.log`, SEB 3.10.2 markers | log path | easy | Doc; evidence base for marker set. |
| hepi-core/src/log_cleaner.rs:13-19 | `MARKERS = ["ApplicationMonitor","WindowGuard","KeyboardInterceptor","Clipboard","LockScreen"]` | log path | **hard** | SEB log vocabulary. SVA log lines unknown → needs T1 strings evidence before reuse. |
| hepi-core/src/log_cleaner.rs:21-29 | `default_dir()` → `%LOCALAPPDATA%\SafeExamBrowser\logs` | log path | easy | Path const swap (T1: SVA likely `%ProgramData%\SVA\…`). |
| hepi-core/src/log_cleaner.rs:53,73,85,87 | log tag `"SebLogCleaner"` (kv lines) | UI text | easy | Cosmetic. |
| hepi-core/src/log_cleaner.rs:81 | log code `SEB_LOG_CLEANER_TIMESTAMP_RESTORE_FAILED` | UI text | easy | Cosmetic. |

### crates/hepi-core/src/log_filter.rs — block SEB log egress

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/log_filter.rs:1-4 | doc (`LogRequest.TryExecute` in `SafeExamBrowser.Server.dll`) | .NET method | IMPOSSIBLE-via-IL | |
| hepi-core/src/log_filter.rs:14 | `use crate::seb3::{self, Role}` | process-name | easy | Import swap once env target exists. |
| hepi-core/src/log_filter.rs:65-67 | patch `SERVER_DLL` + `TYPE_LOG_REQUEST` + `METHOD_TRY_EXECUTE` | .NET method | IMPOSSIBLE-via-IL | Managed metadata lookup + IL write. |
| hepi-core/src/log_filter.rs:73-75 | patch `SERVER_DLL` + `TYPE_LOCKSCREEN_REQUEST` + `METHOD_TRY_EXECUTE` | .NET method | IMPOSSIBLE-via-IL | idem. |
| hepi-core/src/log_filter.rs:82-87 | `apply_now()` loops `seb3::running()` | process-name | easy | Dispatch site; engine body itself is IL-only. |

### crates/hepi-core/src/lockscreen_bypass.rs — block screen lock

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/lockscreen_bypass.rs:1-5 | doc (`Coordinator.RequestSessionLock` in `SafeExamBrowser.Client.exe`) | .NET method | IMPOSSIBLE-via-IL | Notes SEB does NOT export `LockWorkStation`. |
| hepi-core/src/lockscreen_bypass.rs:13,16 | `use seb3`, open-process helper | process-name | easy | Helper generic. |
| hepi-core/src/lockscreen_bypass.rs:58-60 | patch `CLIENT_EXE` + `TYPE_REQUEST_SESSION_LOCK` + `METHOD_REQUEST_SESSION_LOCK` | .NET method | IMPOSSIBLE-via-IL | |
| hepi-core/src/lockscreen_bypass.rs:70-72 | patch `CLIENT_EXE` + `TYPE_SHOW_LOCK_SCREEN` + `METHOD_SHOW_LOCK_SCREEN` | .NET method | IMPOSSIBLE-via-IL | Fallback path. |
| hepi-core/src/lockscreen_bypass.rs:80-84 | `apply_now()` → `seb3::pid_of(Role::Client)` | process-name | easy | Dispatch site. |

### crates/hepi-core/src/clipboard_bypass.rs — clipboard + shortcut unlock

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/clipboard_bypass.rs:1-8 | doc (Layer A `user32!EmptyClipboard`, Layer B `SafeExamBrowser.Monitoring.dll`) | .NET method | mixed | Layer A easy, Layer B IMPOSSIBLE-via-IL — see rows below. |
| hepi-core/src/clipboard_bypass.rs:23-25 | Layer A: `remote_addr(pid, USER32_DLL, SYMBOL_EMPTY_CLIPBOARD)` | native export | easy | Language-agnostic inline patch. |
| hepi-core/src/clipboard_bypass.rs:45 | `dotnet::write_abs(...NATIVE_TRUE)` | native export | easy | Despite module name, `write_abs` is generic remote memory write — reusable for SVA. |
| hepi-core/src/clipboard_bypass.rs:56-65 | Layer B: `MONITORING_DLL` + `TYPE_KEYBOARD_INTERCEPTOR` + `METHOD_KEYBOARD_HOOK_CALLBACK` | .NET method | IMPOSSIBLE-via-IL | |
| hepi-core/src/clipboard_bypass.rs:86-101 | `apply()` / `apply_now()` → `seb3::pid_of(Role::Client)` | process-name | easy | Dispatch site. |

### crates/hepi-core/src/patch_enforcement.rs — stop SEB killing/closing hepi

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/patch_enforcement.rs:1-11 | doc (ApplicationMonitor / WM_CLOSE / TerminateProcess) | UI text | easy | |
| hepi-core/src/patch_enforcement.rs:21-30 | doc: `BelongsToSafeExamBrowser` rva=0x4e04, il_rva=0x4e10, size=114 (SEB 3.10.2 evidence) | .NET method | IMPOSSIBLE-via-IL | |
| hepi-core/src/patch_enforcement.rs:31-41 | `patch_belongs_to_seb(pid)` — `module_base_addr` + `TYPE_APPLICATION_MONITOR` + `METHOD_BELONGS_TO_SEB` | .NET method | IMPOSSIBLE-via-IL | Core of window-close defense. |
| hepi-core/src/patch_enforcement.rs:60 | log `"BelongsToSafeExamBrowser patched -> …"` | UI text | easy | |
| hepi-core/src/patch_enforcement.rs:65-70 | `patch_terminate_process`: `KERNEL32_DLL` + `SYMBOL_TERMINATE_PROCESS` | native export | easy | Language-agnostic. |
| hepi-core/src/patch_enforcement.rs:85 | `dotnet::write_abs(...NATIVE_TRUE)` | native export | easy | Generic remote write. |
| hepi-core/src/patch_enforcement.rs:90 | log `"TerminateProcess patched -> …"` | UI text | easy | |
| hepi-core/src/patch_enforcement.rs:94-98 | `apply_now()` loops `seb3::running()` | process-name | easy | Dispatch site. |

### crates/hepi-core/src/il_patch.rs — managed-method patch engine

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/il_patch.rs:1-8 | module doc + design (JIT'd native vs raw IL bodies) | .NET method | IMPOSSIBLE-via-IL | Entire premise = .NET target. |
| hepi-core/src/il_patch.rs:16-25 | `NATIVE_FALSE/NATIVE_TRUE/IL_FALSE/IL_TRUE` stubs | .NET method | mixed | `IL_*` dead for native target; `NATIVE_*` (`mov eax,0/1; ret`) reusable for any native function. |
| hepi-core/src/il_patch.rs:28-35 | `looks_native()` heuristic | .NET method | IMPOSSIBLE-via-IL | |
| hepi-core/src/il_patch.rs:41-60+ | `patch_return_false()` (RVA + IL header walk) | .NET method | IMPOSSIBLE-via-IL | Whole function. |

### crates/hepi-core/src/dotnet.rs — .NET metadata reader

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/dotnet.rs:1-8 | doc (`RequestSessionLock`, `LogRequest.TryExecute`, `KeyboardHookCallback`; `#~` stream, `TypeDef`/`MethodDef`) | .NET method | IMPOSSIBLE-via-IL | |
| hepi-core/src/dotnet.rs | metadata parse: `find_method`, `ManagedMethod`, `#Strings` heap walk | .NET method | IMPOSSIBLE-via-IL | No .NET metadata in native SVA binary. |
| hepi-core/src/dotnet.rs:20-25,46-60+ | `Image` trait, `parse_sections`, `read_abs`/`write_abs`, `RemoteImage` | native export | easy | Generic PE + remote-memory utilities — **keep and reuse** for SVA byte-pattern patching (misnamed module, not .NET-specific). |

### crates/hepi-core/src/desktop.rs — isolated desktop handling

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/desktop.rs:197-213 | `attach_thread_to()` doc mentions `desktop SEB` | desktop | easy | Mechanism (`SetThreadDesktop`) generic. |
| hepi-core/src/desktop.rs:215-228 | `seb_desktop_of(pids)` — first non-`Default` desktop of target pids | desktop | easy | Logic already target-agnostic (only name says "seb"); rename + verify SVA creates a desktop (T1 question). |
| hepi-core/src/desktop.rs:217-218 | doc `SEB 3 tạo desktop riêng (CreateNewDesktop)…` | desktop | easy | Doc. |

### crates/hepi-core/src/inject.rs

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-core/src/inject.rs:84 | doc comment `… (dùng cho engine SEB 3.x)` on `module_base_addr` | process-name | easy | Function generic (Toolhelp/module snapshot). |

### crates/hepi-app/src/window_guard.rs — self-defense window layer

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-app/src/window_guard.rs:1-16 | doc (SEB ApplicationMonitor, real SEB log excerpt, legacy ShowWindow filter) | desktop | easy | Doc only. |
| hepi-app/src/window_guard.rs:74-88 | `install()` blocks `WM_CLOSE` (`CloseRequested`) | desktop | easy | **Fully target-agnostic** — works against any WM_CLOSE sender incl. SVA. |
| hepi-app/src/window_guard.rs:90-102 | topmost/visibility keeper thread (1s loop) | desktop | easy | Target-agnostic. |
| hepi-app/src/window_guard.rs:28-37 | `KEEP_TOPMOST` flag, `set_enabled`/`enabled` | setting flag | easy | Generic. |

### crates/hepi-app/src/companion.rs — UI on isolated desktop

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-app/src/companion.rs:1-16 | doc (SEB `CreateNewDesktop`, legacy `sidekick.exe` model) | desktop | easy | Doc. |
| hepi-app/src/companion.rs:21-34 | `ARG_COMPANION`/`ARG_DESKTOP`, `desktop_arg()`, `is_companion()` | desktop | easy | CLI flags generic. |
| hepi-app/src/companion.rs:36-58 | `spawn_companion()`; log `"Spawned companion UI on SEB desktop"` | desktop / UI text | easy | Mechanism generic; log string cosmetic. |

### crates/hepi-app/src/runtime.rs — boot + monitor loop

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-app/src/runtime.rs:24-38 | boot: attach thread to SEB desktop before Tauri window | desktop | easy | Generic (`--desktop` arg). |
| hepi-app/src/runtime.rs:85 | registered IPC `switch_to_seb_desktop` | IPC command | easy | Keep name for back-compat (T3 mapping table). |
| hepi-app/src/runtime.rs:88-95 | registered IPC `start/stop_log_filter_monitor`, `start/stop_clipboard_bypass_monitor`, `start/stop_lockscreen_bypass_monitor`, `start/stop_patch_enforcement_monitor` | IPC command | medium | Names generic; bodies target-specific (IL-only for 3 of 4). |
| hepi-app/src/runtime.rs:96-97 | registered IPC `scan_and_clean_seb_logs`, `get_seb_log_directory` | IPC command | easy | Alias candidates. |
| hepi-app/src/runtime.rs:110-112 | registered IPC `seb_status`, `seb_apply_now`, `set_window_guard` | IPC command | easy/medium | `set_window_guard` fully generic; `seb_status` needs `sva::running()`; `seb_apply_now` medium (which engines apply). |
| hepi-app/src/runtime.rs:130-132 | setup: `window_guard::install` (comment: SEB 3.x closes foreign windows) | desktop | easy | |
| hepi-app/src/runtime.rs:151-153 | monitor locals `companion_desktop`/`companion_pid` (comment `Desktop SEB`) | desktop | easy | |
| hepi-app/src/runtime.rs:167-169 | `if !cfg_current.seb_kiosk_bypass { continue; }` | setting flag | easy | Master gate on SEB flag; needs env-target decision (T3). |
| hepi-app/src/runtime.rs:179-198 | companion spawn on `desktop::seb_desktop_of(&s.pids)` | desktop | easy | Generic once desktop found. |
| hepi-app/src/runtime.rs:200-204 | `cfg_current.seb_desktop_switch` → `desktop::switch_to` | setting flag | easy | |
| hepi-app/src/runtime.rs:207-220 | gates: `seb_log_filter`, `seb_clipboard_bypass`, `seb_lockscreen_bypass`, `seb_patch_enforcement` → engine `apply_now()` | setting flag | medium | Flags easy; engine applicability to SVA uncertain (T1/T5). |
| hepi-app/src/runtime.rs:227 | log `"SEB session ended; resetting verifier state"` | UI text | easy | |
| hepi-app/src/runtime.rs:233-237 | `cfg.seb_log_cleaner` → `log_cleaner::clean_dir` | setting flag | easy | |

### crates/hepi-app/src/commands.rs — Tauri IPC surface

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-app/src/commands.rs:144-147 | `stop_kiosk_monitor` → `patch::rollback_all()` | IPC command | easy | Generic (kiosk wording). |
| hepi-app/src/commands.rs:149-155 | `switch_to_seb_desktop` (uses `desktop_of_pid(primary_pid)`) | IPC command | easy | Body already generic — name only. |
| hepi-app/src/commands.rs:203-207 | `scan_and_clean_seb_logs` → `log_cleaner::default_dir()` + `clean_dir` | IPC command | easy | Body generic; dir/markers target-specific. |
| hepi-app/src/commands.rs:209-212 | `get_seb_log_directory` | IPC command | easy | |
| hepi-app/src/commands.rs:286-295 | `trigger_emergency_exit` (comment/log `"Kiosk"`) | IPC command | easy | Generic. |
| hepi-app/src/commands.rs:297-301 | `restore_lockdowns` → `rollback_all` | IPC command | easy | Generic. |
| hepi-app/src/commands.rs:466 | section comment `---- SEB 3.x ----` | UI text | easy | |
| hepi-app/src/commands.rs:469-487 | `seb_status()` → `seb3::running()`, JSON keys `processes/patchedPids/openPatches/admin/windowGuard/logDir`, role keys `client/runtime/browser` | IPC command | easy | Add `sva_status` or generalize; keep old command returning same shape. |
| hepi-app/src/commands.rs:489-502 | `seb_apply_now()` → log_filter/clipboard/lockscreen/patch_enforcement `apply_now()` | IPC command | medium | 3 of 4 engines are IL-only → SVA path may return `E_UNSUPPORTED` (R5) instead of faking. |
| hepi-app/src/commands.rs:504-509 | `set_window_guard(enabled)` | IPC command | easy | Fully generic. |
| hepi-app/src/commands.rs:183-193 | `monitor_cmd!` bindings → `log_filter/clipboard_bypass/lockscreen_bypass::apply_now` | IPC command | medium | Bodies IL-only. |

### crates/hepi-app/src/selftest.rs — headless E2E

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-app/src/selftest.rs:1-7 | doc (engine chống SEB 3.x; runs while SEB owns screen) | UI text | easy | |
| hepi-app/src/selftest.rs:11,19-25 | `use seb3`; `seb3::running()` → JSON | process-name | easy | |
| hepi-app/src/selftest.rs:27-31 | applies log_filter/clipboard/lockscreen/enforcement | IPC command | medium | Same engine applicability question. |
| hepi-app/src/selftest.rs:62 | JSON key `"sebProcesses"` | UI text | easy | Frontend reads this key (ui/app.js) — rename needs UI update or alias. |
| hepi-app/src/selftest.rs:87-107 | `count_marker_hits` over `log_cleaner::MARKERS` | log path | **hard** | Inherits SEB log-vocabulary dependency. |
| hepi-app/src/selftest.rs:112-196 | `verify_patches()` — `dotnet::find_method` on `SERVER_DLL/CLIENT_EXE/MONITORING_DLL/MONITORING_APPS_DLL` + IL head bytes (`0x16`/`0x17`/`0xB8`) | .NET method | IMPOSSIBLE-via-IL | Verification machinery is metadata-based; needs byte-pattern analog for SVA. |
| hepi-app/src/selftest.rs:120-145 | check table incl. `"belongsToSeb"` label + `METHOD_BELONGS_TO_SEB` | .NET method | IMPOSSIBLE-via-IL | |

### crates/hepi-app/src/main.rs — boot entry

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-app/src/main.rs:20-28 | `main()` → `selftest::maybe_run_cli()` (`--selftest`), then `runtime::boot()` | IPC command | easy | **No direct SEB strings in main.rs** — SEB enters via `runtime::boot` (settings + monitor) and `selftest`. Boot order unchanged for SVA. |

### crates/hepi-uninstall / hepi-sidekick

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| hepi-uninstall/src/main.rs:10 | `patch::rollback_all()` | IPC command | easy | Indirect touchpoint: rolls back any SEB patches on uninstall; target-agnostic. |
| hepi-sidekick/src/main.rs | — | — | — | **Zero matches** for `SafeExamBrowser|seb_|SEB|CefSharp|seb3`. |

### ui/ (frontend — bonus scan, outside `crates/` but part of T2 "UI text" category)

| File | Symbol/const/flag | Category | Difficulty | Notes |
|---|---|---|---|---|
| ui/app.js:9-15 | setting labels `["sebKioskBypass","Chặn SEB (kiosk bypass)"]`, `sebPatchEnforcement`, `sebLogFilter`, `sebLogCleaner`, `sebClipboardBypass`, `sebLockscreenBypass`, `sebDesktopSwitch` | UI text | easy | Keys must stay in sync with `settings.rs` serde names. |
| ui/app.js:247-253 | `invoke("seb_status")` → fills `#st-seb-client/runtime/browser` | IPC command | easy | New command must keep old name or update UI. |
| ui/app.js:315-318 | `invoke("seb_apply_now")`, `invoke("scan_and_clean_seb_logs")`, `invoke("switch_to_seb_desktop")` | IPC command | easy | |
| ui/app.js:2,213,245 | comments mentioning SEB / desktop SEB | UI text | easy | |
| ui/index.html:74,79,90-91 | `Chống SEB, dọn log, đổi màn hình`, `<h2>Chống SEB</h2>`, `Dọn log SEB`, `Vào desktop đích` | UI text | easy | Copy changes only. |
| ui/index.html:103,119,123-125 | `AI, SEB, engine`, `<h2>SEB</h2>`, `#st-seb-client/runtime/browser` | UI text | easy | |

---

## 2. IL/.NET-only — cannot port to a native Rust target

Everything below resolves managed .NET metadata or writes IL/JIT'd bodies. A native Rust SVA binary has no `#~` stream, no `TypeDef`/`MethodDef` tables, no `il_rva` — **these code paths cannot run against SVA at all**. Two options per item: (a) replace with a native strategy (byte-pattern scan in `.text`, export/IAT hook, proxy DLL), or (b) return `E_UNSUPPORTED` (R5: graceful degradation, no fake success).

| Site | What it does | Consequence for SVA |
|---|---|---|
| `hepi-core/src/il_patch.rs` (entire module, esp. :41-60 `patch_return_false`, :16-25 `IL_FALSE/IL_TRUE`) | Patches IL or JIT'd body found via metadata RVA | **Dead for SVA.** `NATIVE_TRUE/FALSE` byte stubs survive (reusable in a new native patcher). |
| `hepi-core/src/dotnet.rs` metadata half (`find_method`, `ManagedMethod`, `#~`/`#Strings` parsing, doc :1-8) | Locates managed method by type+method name | **Dead for SVA.** PE/remote-memory half (`Image`, `parse_sections`, `read_abs`/`write_abs`, `RemoteImage`) is generic — keep. |
| `seb3.rs:26-39` `TYPE_*/METHOD_*` (RequestSessionLock, ShowLockScreen, LogRequest/LockScreenRequest.TryExecute, KeyboardHookCallback) | Names of managed methods to patch | Need SVA equivalents (symbols/byte patterns) from T1, else `E_UNSUPPORTED`. |
| `seb3.rs:62-64` `TYPE_APPLICATION_MONITOR` + `METHOD_BELONGS_TO_SEB` | Window-whitelist check to stop WM_CLOSE | Same; SVA window-monitor strategy unknown (T1). Fallback already exists: `window_guard.rs` (app-side, target-agnostic). |
| `seb3.rs:21,23,51` `SERVER_DLL`, `MONITORING_DLL`, `MONITORING_APPS_DLL` | .NET assemblies as patch hosts | Native SVA may not have equivalent modules. |
| `patch_enforcement.rs:31-63` `patch_belongs_to_seb()` | Metadata lookup + IL patch | **IMPOSSIBLE-via-IL.** TerminateProcess half (:65-92) is native export → ports fine. |
| `log_filter.rs:60-80` both `TryExecute` patches | Metadata lookup + IL patch | **IMPOSSIBLE-via-IL.** Needs SVA log-egress mechanism (T1) or `E_UNSUPPORTED`. |
| `lockscreen_bypass.rs:50-78` RequestSessionLock + ShowLockScreen patches | Metadata lookup + IL patch | **IMPOSSIBLE-via-IL.** If SVA calls `LockWorkStation` natively, IAT hook on that export is the native analog (easy mechanically, needs T1 confirmation). |
| `clipboard_bypass.rs:50-70` Layer B `KeyboardHookCallback` | Metadata lookup + IL patch | **IMPOSSIBLE-via-IL.** Layer A (`EmptyClipboard`, :23-45) is native → ports fine. |
| `selftest.rs:112-196` `verify_patches()` | Reads patched IL head bytes via `dotnet::find_method` | **IMPOSSIBLE-via-IL.** Needs byte-pattern verification analog for SVA (T5). |
| `commands.rs:491-502` `seb_apply_now()` — 3 of 4 engines | Invokes IL-only engines | On SVA: either new native engines or return `E_UNSUPPORTED` per engine; must not fake `true` (R5). |

**Native-strategy replacement note (for T3):** the machinery already present is reusable — `patch.rs` (inline patch + rollback registry), `inject.rs` (`module_base_addr`, `remote_addr`), `dotnet.rs::write_abs/read_abs`, `seb3.rs::NATIVE_TRUE` stub, and the three native-export patches (`EmptyClipboard`, `TerminateProcess`, `ShowWindow`) prove the pipeline works without .NET. What's missing is *target-side identification*: how to find SVA's equivalent functions (export table? byte signature? IAT slot?) — that's T1 output.

---

## 3. Easy wins — pure name/path/label substitutions

No behavior change; mechanical swaps that de-risk the SVA port:

1. **Knowledge module** — create `crates/hepi-core/src/sva.rs` mirroring `seb3.rs`: process-name consts (`sva3` role enum + `running()`/`pid_of()`), log dir const, module/export consts. Register in `lib.rs:33` next to `pub mod seb3;`.
2. **Process lists** — `settings.rs:66-71` default `target_processes` (single choke point) and `seb3.rs:98-116 running()` (name matching only). Copy the `is_legacy_seb_name` migration pattern (`settings.rs:84-100`) to migrate stored configs: legacy `SafeExamBrowser.*` names → SVA names (T4).
3. **Setting flags** — `seb_*` 7 flags (`settings.rs:38-44`) are pure booleans; either keep keys with env-target dispatch inside (back-compat with `ui/app.js:9-15`) or add `sva_*` aliases + load-time migration (serde `rename_all = "camelCase"` already isolates storage names).
4. **IPC command aliases** — `switch_to_seb_desktop` (commands.rs:149), `scan_and_clean_seb_logs` (:203), `get_seb_log_directory` (:209), `seb_status` (:469), `set_window_guard` (:504): bodies are already target-generic (they call generic `desktop`/`log_cleaner`/`seb3::running`). Keep old names, add `sva_*` aliases or make `seb_status` dispatch on env target (T3 mapping table).
5. **Log directory** — `log_cleaner.rs:21-29 default_dir()`: one path join (`%LOCALAPPDATA%\SafeExamBrowser\logs` → SVA path from T1). `scan_and_clean_seb_logs`/`get_seb_log_directory`/`seb_status.logDir`/`on_session_end` cleanup all inherit it automatically.
6. **Desktop logic** — `desktop.rs:219 seb_desktop_of()` (non-`Default` desktop detection), `companion.rs` (spawn `--companion --desktop`), `window_guard.rs` (WM_CLOSE block + topmost keeper) contain **zero SEB-specific code** — only comments/strings. Works against SVA as-is if SVA also uses `CreateNewDesktop` (T1 question).
7. **Log/UI strings** — `process_monitor.rs:64,79`, `runtime.rs:227`, `commands.rs` log lines, `SebLogCleaner` tags (`log_cleaner.rs:53-87`), companion log (`companion.rs:53`): cosmetic renames.
8. **UI copy** — `ui/index.html:74,79,90,103,119` headings/buttons and `ui/app.js` labels; `ui/app.js:247-318` invokes keep working unchanged if IPC names are preserved.
9. **Persisted state** — `state.rs:12 seb_desktop_name`: rename with `serde(alias)` or keep key (file: `%APPDATA%\com.easyapp.hepi\kiosk_state.json`, `state.rs:17-19`).
10. **Selftest plumbing** — `selftest.rs` engine-apply loop and `sebProcesses` JSON key are trivial; only `verify_patches()` (:112-196) is blocked (IL-only, section 2).

**Not easy (defer):** `log_cleaner::MARKERS` (SEB log vocabulary — hard, needs T1 strings evidence), the 4 engine bodies in section 2 (IMPOSSIBLE-via-IL), `seb_apply_now` engine set (medium — decide per-engine: native patch vs `E_UNSUPPORTED`).
