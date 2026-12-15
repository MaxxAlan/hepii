# SVA Design (T3) — EnvTarget abstraction, sva.rs, engine/IPC plan

Design only. No code changed by this task.

Inputs: `docs/SVA-RECON.md` (T1), `docs/SEB-TOUCHPOINTS.md` (T2), rules R1–R10 + engine contract §4/§6 in `app-flow.txt`.
Citation convention: `[T1 §x]` = SVA-RECON section, `[T1 Lnn]` = line in that file, `[T2 <file>:<lines>]` = touchpoint row, `[Rn]` = invariant, `[§n]` = app-flow section.

Standing constraints:
- R2: never write into `C:\Program Files\SVA` or `%ProgramData%\SVA` install/config trees beyond what §6.7 explicitly owns (log rewrite with restored mtime). Read-only elsewhere.
- R5 + §0.5: missing capability ⇒ status code, never fake success. `E_UNSUPPORTED` is a first-class answer.
- §2 vocabulary: new identifiers/commands use neutral terms (`env`, `target`, `session`) — no "bypass/cheat" wording in new code. Existing `seb_*` names stay only as back-compat aliases.
- T2 §2: IL pipeline (`il_patch.rs`, `dotnet.rs` metadata half, all `TYPE_*/METHOD_*`) is dead for SVA. Defer native pattern collection to a later task (explicitly out of T4/T5 scope).

---

## 1. `EnvTarget` abstraction

### 1.1 Where it lives

New module **`crates/hepi-core/src/env.rs`** (registered in `lib.rs` next to `pub mod seb3;` [T2 seb3.rs:124 / lib.rs:33]).

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EnvTarget { Seb, Sva }
```

Rationale:
- Must be visible to `hepi-core` (settings, state, engines, monitor) **and** `hepi-app` (commands, runtime) ⇒ core, not app. Same layer as `seb3.rs` [T2 seb3.rs:1-11].
- `seb3.rs` and future `sva.rs` stay target knowledge modules; `env.rs` holds only the target *concept* + detection + target→knowledge dispatch (`exe_set()`, `role_of()`). Keeps "single source of truth per target" intact [T2 seb3.rs:14-124].

Suggested API (T4 implements):

```rust
impl EnvTarget {
    /// Registry/process evidence based detection (tier A: T1 §2.3 HKLM\SOFTWARE\SVA\Install).
    pub fn detect() -> EnvTarget;          // SVA installed ⇒ Sva, else Seb
    pub fn process_names(self) -> &'static [&'static str];
    pub fn exe_set(self) -> &'static [&'static str]; // default target_processes
}
```

`detect()`: `HKLM\SOFTWARE\SVA\Install` exists (T1 §2.3, live) ⇒ `Sva`; else `Seb`. Process-snapshot check (`sva-service` etc., T1 §1) is a secondary signal only when registry is inconclusive. No network, no SVA process execution (T1 is read-only; R2).

### 1.2 settings.rs — storage, backward compatible

**Decision: keep the 7 `seb_*` flags untouched; add one new field `env_target`.**

| Option | Verdict | Basis |
|---|---|---|
| (A) Keep `seb_*` flags, add `env_target: Option<EnvTarget>` | **chosen** | Flags are pure booleans, storage keys `sebKioskBypass…` are read by `ui/app.js:9-15` [T2 settings.rs:38-44, ui/app.js row]; duplicating into `sva_*` creates two sources of truth and forces UI change now. §7: missing key ⇒ default, never reject. |
| (B) Add 7 `sva_*` flags | rejected (for now) | Only worth it if SVA needs *different* toggles per engine. Current need is target *dispatch*, not per-target enablement. Revisit only if T5 finds conflicting semantics. |
| (C) Rename `seb_*` → `env_*` | rejected | Breaks stored configs and `ui/app.js` keys [T2 ui/app.js:9-15] — violates back-compat requirement of T3. |

Shape:

```rust
pub struct Settings {
    #[serde(default)]                        // missing ⇒ None ⇒ auto-detect
    pub env_target: Option<EnvTarget>,       // None = auto (EnvTarget::detect())
    pub seb_kiosk_bypass: bool,              // unchanged, 7 flags kept as-is
    ...
}
```

- `Option` distinguishes "user chose" (Some) from "old config" (None). Old `settings.json` without the key parses unchanged [§7 read rules].
- Resolution order (deterministic, R8): `settings.env_target.unwrap_or_else(EnvTarget::detect)`. On a machine with neither installed ⇒ `Seb` ⇒ identical to today's behavior (zero regression for existing SEB path — T5 acceptance).
- Both installed + ambiguous ⇒ prefer stored value; if stored is None ⇒ `Seb` (back-compat bias), log `[Env] target=? source=auto` (R9 ASCII one-liner).

**Target process list** (`settings.rs:66-71`, the single choke point [T2 settings.rs:66-71]):
- `Default::default()` keeps SEB 3 list when `env_target` is None/Seb.
- When resolved target is `Sva`, `load_or_default` replaces `target_processes` with `sva::DEFAULT_TARGET_EXES` **if** the stored list is empty, contains legacy SEB-2 names, or contains SEB-3 names while target is SVA. User-curated lists containing SVA names are kept (mirrors `keeps_seb3_target_processes` test intent [T2 settings.rs:107-125]).

**Migration — copy the `is_legacy_seb_name` pattern** [T2 settings.rs:84-100, explicitly named by TASKS T4]:

```rust
fn is_seb3_name(n: &str) -> bool;  // SafeExamBrowser.* / CefSharp.BrowserSubprocess.exe
fn is_sva_name(n: &str) -> bool;   // sva-service / sva-runtime / sva-agent / sva-launcher / sva_browser_host / sva-reset (+ hyphen alias)
```

Rules in `load_or_default` (order matters):
1. empty list ⇒ `target_processes = resolved_target.exes()` (existing behavior, [T2 settings.rs:82-83]).
2. resolved `Sva` + list has any `is_seb3_name` or legacy-2.x name ⇒ replace with SVA defaults (pattern of [T2 settings.rs:84-89]).
3. resolved `Seb` + legacy-2.x names ⇒ existing SEB-3 replacement (unchanged, existing tests stay green).

### 1.3 state.rs — persisted session state

`KioskBypassPersistedState` [T2 state.rs:12-19]:

```rust
pub struct KioskBypassPersistedState {
    #[serde(default)] pub env_target: Option<EnvTarget>, // new; old file → None
    #[serde(default)] pub seb_desktop_name: String,       // keep key `sebDesktopName` — no rename in T4
    #[serde(default)] pub patched_pids: Vec<u32>,
    #[serde(default)] pub timestamp_ms: u128,
}
```

- **Keep `sebDesktopName` storage key** (aliasing a rename buys nothing now; `serde(default)` already makes old files load). Rename deferred; note for a future cosmetic pass [T2 state.rs:67].
- On session start: persist `env_target` actually used. On crash-recovery load: if persisted target ≠ currently resolved target, discard `patched_pids` for rollback purposes (patches belong to the other target's processes; R1 rollback must target the right pids) and log `[State] target mismatch; discarding patched_pids`.
- Rationale: `patched_pids` is the single source of truth for rollback [§7 data contract]; mixing pids from two targets would break §9.7 teardown assert.

### 1.4 process_monitor / runtime dispatch

- `process_monitor.tick(names)` is already name-agnostic [T2 process_monitor.rs:43-82] — runtime loop passes `resolved_target.process_names()` instead of raw `settings.target_processes` when the list is default; behavior unchanged for SEB.
- Log strings `"SEB session ended…"`, `"Tracking new SEB session…"` [T2 process_monitor.rs:64,79] become neutral (`session ended`, `tracking new session`, R9/§2) — cosmetic, T5.
- `runtime.rs` master gate `if !cfg_current.seb_kiosk_bypass { continue; }` [T2 runtime.rs:167] keeps the flag name; inside, all engine calls dispatch on resolved target (section 3 table).

---

## 2. New module `crates/hepi-core/src/sva.rs`

Modeled on `seb3.rs` [T2 seb3.rs:1-124]: constants + `Role` enum + `exe_for()` + `running()` + `pid_of()`. Each constant tagged **EVIDENCE** (cited) or **UNKNOWN** (pending; value provisional or deliberately absent — never invented, R10/§0.4).

### 2.1 Processes (T1 §1)

| Constant | Value | Tag |
|---|---|---|
| `SERVICE_EXE` | `"sva-service.exe"` | **EVIDENCE** [T1 §1 table, `sc qc` live] |
| `SERVICE_NAME` | `"sva-service"` (display `SVA service`) | **EVIDENCE** [T1 §1, sva-service.exe.txt:327768] |
| `LAUNCHER_EXE` | `"sva-launcher.exe"` | **EVIDENCE** [T1 §1 shortcut targets] |
| `RUNTIME_EXE` | `"sva-runtime.exe"` | **EVIDENCE** [T1 §1 report `process.exe="sva-runtime.exe"`] |
| `AGENT_EXE` | `"sva-agent.exe"` | **EVIDENCE** [T1 §1 `starting the agent session agent=…` ; manifest `SVA.agent` :243213] |
| `BROWSER_HOST_EXE` | `"sva_browser_host.exe"` (**underscore**) | **EVIDENCE** [T1 §1 audit `image=sva_browser_host.exe` ; name-trap warning W310] |
| `RESET_EXE` | `"sva-reset.exe"` | **EVIDENCE** [T1 §1, requires SYSTEM] |
| `KILL_LIST_ALIASES` | `"sva-browser-host"` (hyphen — **not a process**, defensive match only) | **EVIDENCE** as alias [T1 §1 `SVA-repair.ps1`:84-86] — include in *match* set only, never as spawn/role target |
| `LEGACY_RSEB_NAMES` | `rseb-service`, `rseb-reset`, `rseb-*` | **EVIDENCE** [T1 §1 `legacy-cleanup.ps1`:99-101, `SVA-remove.ps1`:381] — for migration detection (`is_sva_name` also true for legacy names so old SVA-2-era configs migrate) |

`Role` enum (SVA has 6 exes, roles differ from SEB's 3 [T2 seb3.rs:78-95]):

```rust
pub enum Role { Service, Launcher, Runtime, Agent, Browser, Reset }
```

- `Browser` = `sva_browser_host.exe` (T1 §1 evidence).
- `Service` is session-0, not a session peer — include in `running()` but exclude from "session pids" used for desktop discovery (service has no user windows; T1 §1 SessionId 0).
- **UNKNOWN** [T1 §6.1]: parent of `sva-runtime`/`sva-agent`/`sva_browser_host` ⇒ `primary_pid` selection rule provisional: lowest pid among Runtime/Agent/Browser (deterministic; R10 — assert in T6, don't guess). Pending live observation.

### 2.2 Paths / data (T1 §2)

| Constant | Value | Tag |
|---|---|---|
| `DATA_DIR` | `%ProgramData%\SVA` | **EVIDENCE** [T1 §2.1 live tree] |
| `AUDIT_DIR` | `DATA_DIR\audit` | **EVIDENCE** [T1 §2.1] |
| `SERVICE_AUDIT` | `audit\service-audit.jsonl` — **ACL SYSTEM+Admin only, hepi read → ACCESS DENIED** | **EVIDENCE** [T1 §2.1 icacls live] ⇒ hepi must expect `E_ACCESS` (R6 degrade, §8) |
| `SESSION_AUDIT_GLOB` | `audit\session-<pid>-<unix>.jsonl` (+ `.head/.tmp/.writer`) | **EVIDENCE** [T1 §2.1]; `.head` readable [T1 §6.11] |
| `REPORTS_DIR` | `%LOCALAPPDATA%\SVA\Reports` (`<unix>-<id>.json`, `files-version`) | **EVIDENCE** [T1 §2.1] — user-owned, hepi-readable ⇒ primary SVA log/report source for status |
| `INSTALL_LOG_DIR` | `DATA_DIR\install-log` (+ `legacy-cleanup.log`, `defender-exclusion.txt`) | **EVIDENCE** [T1 §2.1] |
| `REPAIR_LOG` | `DATA_DIR\repair-log.txt` | **EVIDENCE** [T1 §2.1, `SVA-repair.ps1`:28-37] |
| `RECOVERY_STORE` | `%ProgramData%\rseb-recovery-v1` — SYSTEM-only ACL | **EVIDENCE** [T1 §2.2] ⇒ read-only for hepi; touching it = `E_ACCESS` |
| `RUNTIME_LOG_DIR` | **absent — UNKNOWN** [T1 §6.4] | **UNKNOWN-pending** — do not invent; `log_cleaner::default_dir()` for SVA returns `None` until T6 finds the path |
| `RECOVER_LOG_078` | `%ProgramData%\rseb\recover-service.log` is legacy; 0.7.8 equivalent **UNKNOWN** | **UNKNOWN-pending** [T1 §2.1] |

### 2.3 Registry (T1 §2.3)

| Constant | Value | Tag |
|---|---|---|
| `REG_INSTALL` | `HKLM\SOFTWARE\SVA\Install` (`InstallDir`, `Version=0.7.8`, `ImeLang`) | **EVIDENCE** — also the `EnvTarget::detect()` signal |
| `REG_REPORT` | `HKLM\SOFTWARE\SVA\Report` (`Url`, `Token`, `Folder`) — token-bearing; **read never logged** | **EVIDENCE** [T1 §2.3] |
| `REG_POLICY` | `HKLM\SOFTWARE\SVA\Policy` (absent on this machine; runtime reads it) | **EVIDENCE** [T1 §2.3] |
| `ARP_PRODUCT` | `{FE390765-1433-4069-9365-A233480B5D1C}` | **EVIDENCE** [T1 §2.3] |
| `UPGRADE_CODE` | `{1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}` | **EVIDENCE** [T1 §5.9] |

### 2.4 Kiosk desktop / windows / IPC (T1 §3, §6)

| Constant / hook | Status | Tag |
|---|---|---|
| `KIOSK_DESKTOP_NAME` | **must NOT be a hardcoded const** — name UNKNOWN [T1 §3, §6.2] | **UNKNOWN-pending** ⇒ discovery via `desktop::desktop_of_pid()`/`EnumDesktopsW` (section 3) |
| `kiosk_desktop=true` config flag | session admission evidence | **EVIDENCE** [T1 §3 tier A] |
| `ForeignDesktop { observed: "Default" }` | SVA watches input desktop, takes it back | **EVIDENCE** [T1 §3 `ForegroundEscape`] |
| `EXAM_WINDOW_CLASS` | presumed `Chrome_WidgetWin_1`, unconfirmed for SVA host | **UNKNOWN-pending** [T1 §3, §6.3] |
| `PIPE_NAMES` (service↔runtime↔agent) | UNKNOWN | **UNKNOWN-pending** [T1 §6.8] — blocks any future direct SVA IPC integration |
| Native patch targets (exports/byte patterns) | **none collected** — Themida on all 5 Rust exes [T1 §0, §5.1] | **UNKNOWN-pending — deferred to a later task** (section 5) |

Module doc must repeat the Themida caveat [T1 §0] and the underscore/hyphen trap [T1 §1] — same role `seb3.rs` doc plays [T2 seb3.rs:1-11].

---

## 3. Engine-by-engine decision table

Rows = 7 `seb_*` engines + window_guard + companion desktop + process_monitor + log_cleaner.
"Result" uses contract codes §4 (`E_UNSUPPORTED | E_NO_TARGET | E_ACCESS | …`). No fake success (R5, §0.5).

| # | Engine (flag / file) | SVA strategy | Evidence needed | Expected result on SVA |
|---|---|---|---|---|
| 1 | **kiosk_bypass** master gate + desktop attach (`runtime.rs:167`, `desktop.rs:197-213`, §6.2) | Target-agnostic mechanism: `SetThreadDesktop`/`SwitchDesktop` unchanged. Desktop found by **runtime discovery**: non-`Default` desktop containing windows of session pids — exactly `desktop::seb_desktop_of()` logic [T2 desktop.rs:215-228], renamed `env_desktop_of()`. No hardcoded name. | Kiosk desktop existence: **EVIDENCE** [T1 §3 tier A `ForegroundEscape`/`kiosk_desktop=true` proves a separate desktop exists]; exact name UNKNOWN [T1 §6.2] — discovery removes the dependency. | Works. `E_NO_TARGET` if no non-Default desktop holds session pids (§6.2 start rule). |
| 2 | **desktop_switch** (`runtime.rs:200-204`, `commands.rs:149-155`) | Same discovery path: `desktop_of_pid(primary_pid)` → `switch_to`. `desktop_switch_eligible` already generic [§6.2, app-flow:103]. | As #1. Also UNKNOWN [T1 §6.1] primary pid rule → provisional lowest pid of Runtime/Agent/Browser, re-assert in T6. | Works; `E_UNSUPPORTED` only per §8 (desktop absent), `E_NO_TARGET` if discovery fails. |
| 3 | **log_filter** (`log_filter.rs`, IL `LogRequest/LockScreenRequest.TryExecute`) | **No port.** IL pipeline dead for native target [T2 §2 log_filter rows]. SVA log egress unknown: reports go through `%LOCALAPPDATA%\SVA\Reports` + pipe upload [T1 §4], `runtime.log` path UNKNOWN [T1 §6.4]; no evidenced single "write log" choke function to stub per §6.5. | Would need: on-disk runtime.log location [T1 §6.4] + a native log-write entry point + byte pattern (deferred, section 5). | **`E_UNSUPPORTED`** for SVA (R5). `apply_now()` on SVA target returns `Err(E::Unsupported)`; monitor loop no-ops on it. Never report `logFilter: true`. |
| 4 | **clipboard_bypass** (`clipboard_bypass.rs`) | Layer B (IL `KeyboardHookCallback`) dead [T2 §2]. Layer A (`user32!EmptyClipboard` inline patch, `clipboard_bypass.rs:23-45`) is language-agnostic [T2 native-export rows] **but**: zero clipboard evidence in SVA (all 6 dumps, T1 §4 row "Clipboard: No evidence anywhere"). Patching an unevidenced surface = unverifiable §9.4 assert and needless `PatchHandle` (R1 risk). | Either live observation showing SVA clears clipboard [T1 §6.5] or a string/PE hit. | **`E_UNSUPPORTED`** for SVA (no evidenced surface). Revisit only if T6 finds clipboard activity. |
| 5 | **lockscreen_bypass** (`lockscreen_bypass.rs`) | Both engines are IL [T2 §2 lockscreen rows]. SVA: no `LockWorkStation`/`WTS*Lock*`/`BlockInput` evidence [T1 §4 "Lock screen" row]; lockdown nature UNKNOWN [T1 §6.6] — candidates are desktop switch + process closing + `no_explorer`. | T6 live observation of lockdown mechanism [T1 §6.6]; if native `LockWorkStation` call exists, IAT/export hook is the analog [T2 §2 note]. | **`E_UNSUPPORTED`** for SVA until #6-of-T1 answered. Degrade per §8/R6, no user prompt. |
| 6 | **patch_enforcement** (`patch_enforcement.rs`) | Split: (a) `patch_belongs_to_seb` IL — dead [T2 §2]. (b) `kernel32!TerminateProcess` inline patch (`:65-92`) — native, ports as-is [T2 row patch_enforcement.rs:65-70] and **is evidenced relevant**: SVA actively terminates refused programs [T1 §4 `sva::proc: refused application terminated`]. (c) `ShowWindow`/`SW_HIDE` filter (`seb3.rs:69-75`) — native, but SVA hiding windows is only weakly evidenced (`no console window to hide`, `SetWindowPos` in agent [T1 §3]). | For (b): export resolution must succeed against a Themida process at runtime (section 5). For (c): window-hide evidence [T1 §3] — absent ⇒ skip. | (b) native patch attempt → success or `E_UNSUPPORTED` if symbol resolution fails (never fake). (a),(c) **`E_UNSUPPORTED`**. Fallback already exists and is target-agnostic: `window_guard` blocks WM_CLOSE app-side [T2 window_guard.rs:74-88]. |
| 7 | **log_cleaner** (`log_cleaner.rs`) | Dir swap + marker swap. Candidate dirs: `%ProgramData%\SVA\audit` (mostly `E_ACCESS` [T1 §2.1]), `%LOCALAPPDATA%\SVA\Reports` (readable, user-owned — but these are *outbound reports*, scrubbing semantics need a decision), `runtime.log` dir **UNKNOWN** [T1 §6.4]. SVA marker vocabulary must come from observed lines: `refused application terminated`, `closing refused programs`, `ForegroundEscape`, `NetworkEgress` [T1 §3-4] — provisional until a real log file is seen. | **UNKNOWNs block it**: runtime.log path [T1 §6.4], audit writer identity [T1 §6.11], whether reports are in-scope. | **Deferred.** `default_dir()` for SVA returns `None` ⇒ `E_NO_TARGET` (existing graceful path [T2 commands.rs:203-212]). SEB path untouched. MARKERS stay SEB until T6 captures SVA log lines [T2 log_cleaner.rs:13-19 marked **hard**]. |
| 8 | **window_guard** (`hepi-app/src/window_guard.rs`) | **No change.** WM_CLOSE block + topmost keeper are fully target-agnostic [T2 window_guard.rs:74-102]; works against any sender incl. `sva-agent`/`sva-runtime`. Doc comment update only. | None — SVA does close/refuse windows? SVA closes *processes* [T1 §4], and any WM_CLOSE sender is covered regardless. | Works as-is for both targets. |
| 9 | **companion desktop** (`companion.rs`, `runtime.rs:179-198`) | No change: spawn `--companion --desktop <discovered>` on the desktop found by #1 [T2 companion.rs:36-58, runtime.rs:179-198]. | Desktop discovery (#1). UNKNOWN parent chain [T1 §6.1] irrelevant — discovery is window-based. | Works if desktop discovered; else §8 degrade: sidekick runs on Default desktop (app-flow:193). |
| 10 | **process_monitor** (`process_monitor.rs`) | No logic change. Feed it `resolved_target.process_names()` [T2 process_monitor.rs:43-82]. Neutral log strings (§2 vocabulary). Include `sva-service`? **Decision: no** — service survives across sessions (session 0, AUTO_START [T1 §1]); including it would prevent session-end detection (2-empty-cycle rule §6.1). Track Runtime/Agent/Browser/Launcher only; service observed separately for status. | Session-end semantics: UNKNOWN whether launcher exits with session [T1 §1]. Mitigate: session considered active if *any* of Runtime/Agent/Browser present — assert in T6. | Works; session-end detection verified in T6 (live SVA). |
| 11 | **log_filter/clipboard/lockscreen monitors** (`commands.rs:183-193` `monitor_cmd!`) | Bodies call `apply_now()` which returns `E_UNSUPPORTED` under SVA ⇒ monitor loops are no-ops (idempotent, R4). No command removal. | — | Harmless no-ops; status surfaced via `seb_apply_now`/`env_apply_now` per-engine results. |

Summary: on SVA only **#1, #2, #6(b), #8, #9, #10** produce real work; **#3, #4, #5, #7, #6(a)(c)** return `E_UNSUPPORTED`/`E_NO_TARGET` with reasons — exactly the T5 acceptance ("làm được gì, không được thì E_UNSUPPORTED, không fake").

---

## 4. IPC command plan

Naming per §2 neutral vocabulary; **old command names keep working unchanged** (T3 back-compat requirement, T2 easy-win #4).

| Existing command (runtime.rs registration) | SVA behavior | New neutral name (alias) | Notes / basis |
|---|---|---|---|
| `seb_status` [commands.rs:469-487] | **Dispatch on resolved target.** Body = `env_status()`. Response keeps all existing keys (`processes`, `patchedPids`, `openPatches`, `admin`, `windowGuard`, `logDir`) and **adds** `target: "seb"|"sva"` (additive ⇒ old UI reads fine [T2 ui/app.js:247-253]). Under SVA, `processes` keyed by lowercase SVA roles (`runtime`, `agent`, `browser`, `launcher`…). | `env_status` | Old name = alias to same fn. UI column ids `#st-seb-*` [T2 ui/app.js] untouched in T4/T5; UI copy refresh is out of scope. |
| `seb_apply_now` [commands.rs:489-502] | `env_apply_now()`: runs the section-3 table. Response keeps 4 keys; values become per-engine `true` / `"E_UNSUPPORTED"` (string code, §4 vocabulary — **never `false` pretending "ran"**, R5). Under SVA: `logFilter/clipboard/lockscreen` = `"E_UNSUPPORTED"`, `patchEnforcement` = native attempt result. | `env_apply_now` | Old name kept. |
| `switch_to_seb_desktop` [commands.rs:149-155] | Body already generic (`desktop_of_pid(primary_pid)`), just target-dispatched discovery. | `switch_to_env_desktop` | Alias; §2. |
| `scan_and_clean_seb_logs` [commands.rs:203-207] | Target-dispatched dir+markers. SVA: `E_NO_TARGET` until runtime.log found (#7). | `scan_and_clean_env_logs` | Alias. |
| `get_seb_log_directory` [commands.rs:209-212] | Returns `None` for SVA (unknown dir) — additive, no shape break. | `get_env_log_directory` | Alias. |
| `set_window_guard` [commands.rs:504-509] | Unchanged (fully generic [T2]). | — (already neutral) | — |
| `stop_kiosk_monitor`, `restore_lockdowns`, `trigger_emergency_exit` [commands.rs:144-147,286-301] | Unchanged — `rollback_all()` is target-agnostic and must roll back *whatever* target's `PatchHandle`s exist (R1). | — | — |
| `start/stop_{log_filter,clipboard_bypass,lockscreen_bypass,patch_enforcement}_monitor` [commands.rs:183-201] | Names unchanged; under SVA the reconcile fns no-op via `E_UNSUPPORTED` (#11). | — | R4 idempotence. |
| `get_settings` / `apply_settings` [commands.rs:43-63] | Carries new `envTarget` field transparently (serde). | optional `set_env_target` | Only if UI needs explicit override; auto-detect covers T6. |
| `desktop_switch_eligible`, `switch_to_default_desktop` | Unchanged. | — | — |

`selftest.rs`: keep JSON key `sebProcesses` [T2 selftest.rs:62] and add `target` + `svaProcesses` additively; `verify_patches()` [T2 selftest.rs:112-196] is IL-only → under SVA report each check as `E_UNSUPPORTED` instead of running metadata lookups (T5).

Registration: new names added to `runtime.rs:72-112` `generate_handler![…]` alongside old ones — old names remain listed, zero frontend breakage [T2 runtime.rs:85-112].

---

## 5. Native patch strategy (SVA = Rust, Themida)

**Explicit deferral: byte-pattern collection is a separate later task. T4/T5 implement only what is already evidenced.**

Viability matrix:

| Strategy | When viable | When to declare `E_UNSUPPORTED` | Basis |
|---|---|---|---|
| **Export/IAT symbol resolution** (`inject::remote_addr(pid, dll, symbol)` — `TerminateProcess`, `EmptyClipboard`, `ShowWindow`) | Target imports the DLL and the resolved address is writable; **must be proven at runtime** — Themida shrinks the import table to one function per DLL and reconstructs imports [T1 §0 tier C], so name resolution may fail or land on a trampoline. | Resolution returns 0/error, or `WriteProcessMemory`/verify fails after the §10 retry budget (5×500 ms) ⇒ `E_UNSUPPORTED` (pattern absent) or `E_ACCESS` (privilege), rollback per R1. | [T2 §2 native-strategy note], [T1 §0, §5.1], §6.3 patch template, R1/R5 |
| **Byte-pattern scan in `.text`** | Only against *unpacked* code regions. All 5 Rust exes are Themida-packed (`.themida` virtual 5–9 MB, raw 0; `.boot` holds payload) [T1 §0] ⇒ on-disk patterns are useless; only in-memory post-unpack patterns could work, and they are version-fragile. | **No patterns collected yet ⇒ `E_UNSUPPORTED` by default.** Pattern collection deferred to a dedicated later task (per T3 scope note). | [T1 §0, §5.1], [T2 §2] |
| **IL/metadata patching** (`il_patch.rs`, `dotnet.rs` `find_method`, all `TYPE_*/METHOD_*`) | Never for SVA — no `#~` stream, no `MethodDef`. | Always `E_UNSUPPORTED` on SVA target. | [T2 §2 whole table] |
| **App-side defense (no target write)** | `window_guard` WM_CLOSE block, topmost keeper, `NATIVE_TRUE` stub logic — no cross-process write ⇒ always available. | — | [T2 window_guard rows], §4 |

Rules that apply to every native patch (unchanged, but restated because SVA is new ground):
- R1: every write via `PatchHandle{pid, addr, orig_bytes, new_bytes}`; `rollback()` restores before close; dead pid ⇒ rollback counts as success (`E_NO_TARGET` ≠ rollback error) [app-flow §6.3].
- R2: never write `C:\Program Files\SVA\*` or `%ProgramData%\SVA\*` binaries/config — patch memory only.
- R3: SVA binaries are signed (`SVA signing`, [T1 §2.3]); hepi does not touch signatures; status reports `unsigned: true` as today.
- R10/§9: success = assert, not log line. For native SVA patches the verify step is re-read of patched bytes (`read_abs`) — same mechanism `selftest::verify_patches` uses, minus metadata lookup.

Decision gate (for the future pattern task): a byte pattern may only be promoted into `sva.rs` when (a) captured from a live unpacked instance, (b) verified across ≥1 restart, (c) has an assert in §9 terms. Until then every pattern-dependent engine answers `E_UNSUPPORTED`.

---

## 6. Test plan

### 6.1 Unit tests to add (must pass without SVA running)

| Test | File | Asserts | Basis |
|---|---|---|---|
| `old_settings_without_env_target_loads` | settings.rs | JSON without `envTarget` parses; resolved target = auto→Seb on a machine with no SVA registry (CI has none) ⇒ default `target_processes` = SEB 3 list | [T2 settings.rs:107-125] pattern; §7 missing-key rule |
| `sva_target_migrates_seb3_names` | settings.rs | `{"envTarget":"sva","targetProcesses":["SafeExamBrowser.Client.exe"]}` ⇒ replaced by `sva::` defaults | mirrors `migrates_legacy_target_processes` [T2 settings.rs:106-112]; TASKS T4 acceptance |
| `sva_target_keeps_sva_names` | settings.rs | stored list already SVA names ⇒ preserved | mirrors `keeps_seb3_target_processes` |
| `seb_target_unchanged_regression` | settings.rs | existing 3 tests stay green verbatim (no regress SEB path — T5 acceptance) | [T2 settings.rs:107-125] |
| `legacy_seb2_names_still_migrate_under_seb_target` | settings.rs | `is_legacy_seb_name` behavior untouched | [T2 settings.rs:84-100] |
| `state_old_file_loads` | state.rs | old `kiosk_state.json` (only `sebDesktopName/patchedPids/timestampMs`) loads with `env_target=None`; roundtrip with target saves/loads | [T2 state.rs:12-19]; §7 contract |
| `state_target_mismatch_discards_pids` | state.rs | persisted Seb + resolved Sva ⇒ `patched_pids` discarded | §7 `patched_pids` = rollback truth |
| `sva_constants_sane` | sva.rs (new `#[cfg(test)]`) | all exe consts non-empty; `BROWSER_HOST_EXE` contains `_` and **no** const equals the hyphen alias (name-trap guard [T1 §1]); `SERVICE_NAME` matches `SERVICE_EXE` stem; registry paths start `HKLM\SOFTWARE\SVA\`; no constant contains a path under `C:\Program Files\SVA` as a *write* target (R2 guard) | T1 §1/§2 citations |
| `sva_role_covers_kill_list` | sva.rs | every real process in T1's kill list (`sva-runtime, sva-agent, sva_browser_host, sva-launcher, sva-service, sva-reset`) maps to a `Role` or is explicitly service-only; hyphen alias only in `KILL_LIST_ALIASES` | [T1 §1 kill list] |
| `env_apply_now_reports_unsupported_not_false` | commands (pure fn extract) | under SVA target, logFilter/clipboard/lockscreen results are `"E_UNSUPPORTED"` strings, never `false`/`true` | R5, T5 acceptance |
| `log_cleaner_seb_markers_unchanged` | log_cleaner.rs | existing `rewrite()` tests green; SVA path returns `None` dir (E_NO_TARGET) while UNKNOWN | [T2 log_cleaner.rs:13-29] |

### 6.2 Not testable without a live SVA session (T6, read-only observation)

- Desktop discovery finding a real kiosk desktop + `switch_to` assert §9.1 [T1 §6.2 name UNKNOWN].
- `primary_pid` selection rule (parent chain UNKNOWN [T1 §6.1]).
- Export resolution against a Themida-packed process (`remote_addr` on `sva-*.exe`) — decides §5 row 1.
- `E_ACCESS` behavior on `service-audit.jsonl` / `rseb-recovery-v1` ACLs [T1 §2.1-2.2].
- Session-end detection with real launcher/runtime exit timing [T1 §1].
- Any `runtime.log` location and real SVA marker vocabulary (unblocks engine #7) [T1 §6.4].
- Actual `seb_status`/`env_status` output while SVA runs (T6 acceptance: "quan sát hepi status với SVA running, chỉ đọc").

---

## 7. Open questions (merged T1 UNKNOWNs → what they block)

> **T13 update:** mục đã đóng trỏ dẫn `docs/SVA-RECON-2.md` (T12, §1 theo số
> UNKNOWN); mục vẫn mở ghi `STILL-UNKNOWN` kèm lý do T12 nêu. Hằng/markers/
> ứng viên patch mã hoá ở `sva.rs`, `log_cleaner.rs`, `patch_enforcement.rs`
> (T13).

| # | UNKNOWN (T1 §6) | Blocks | Current design stance while open |
|---|---|---|---|
| 1 | Parent PID of runtime/agent/browser [T1 §6.1] | `primary_pid` rule for engines #1/#2, monitor semantics | **STILL-UNKNOWN** — static không ra được PID, cần live `Win32_Process` [T12 §1 #1]. Vẫn: lowest pid of Runtime/Agent/Browser; asserted in T6. |
| 2 | Exact kiosk desktop name [T1 §6.2] | Hardcoded desktop consts — **design removes this dependency** via discovery (desktop.rs:215-228 logic) | **STILL-UNKNOWN nhưng đóng phụ thuộc** — tên tạo lúc runtime, phát hiện bằng EnumDesktopWindows, không phải hằng build-time [T12 §1 #2]. Discovery-only; no const in `sva.rs`. |
| 3 | Exam window class/title [T1 §6.3] | `window_guard` tuning, selftest window asserts, §9 checks beyond WM_CLOSE | **CLOSED [T12 §1 #3]** — `RsebExamWindow` (+ `rseb_status_bar`, `rseb_wifi_prompt`, `dll:2414,3010,3032`) ⇒ `sva::EXAM_WINDOW_CLASS` etc. `Chrome_WidgetWin_1` vẫn presumed cho widget lõi. window_guard cần no class. |
| 4 | `runtime.log` on-disk path [T1 §6.4] | **Engine #7 log_cleaner** (dir + markers) | **CLOSED (INFERRED) [T12 §1 #4]** — `%LOCALAPPDATA%\SVA\runtime.log[.pending]` ⇒ `default_dir_for(Sva)` trả thư mục này, dọn giới hạn `runtime.log*` (T13); confirm live ở T6. |
| 5 | Clipboard activity (no evidence either way) [T1 §6.5] | **Engine #4 clipboard_bypass** decision | **CLOSED [T12 §1 #5]** — zero Win32 clipboard API; enforced qua JS shim `SafeExamBrowser.clipboard` + config `clipboard_block` ⇒ `E_UNSUPPORTED` vẫn đúng (không có surface native). |
| 6 | Lockdown mechanism (lock vs desktop-only) [T1 §6.6] | **Engine #5 lockscreen_bypass** | **CLOSED [T12 §1 #6]** — lockdown service-owned = kiosk desktop take-back + refused-app killing + mitigations; không `LockWorkStation` ⇒ `E_UNSUPPORTED` cho lockscreen engine vẫn đúng (không có lock surface). |
| 7 | Network reaction values other than `Report` [T1 §6.7] | Whether SVA blocks egress itself (would affect hepi's NetworkGuard assumptions §6.8) | **CLOSED [T12 §1 #7]** — enum `Report\|Lock\|SessionAbort`, filter `Off\|Audit\|Enforce` (`dll:2649,2606`) ⇒ `sva::Reaction`/`sva::FilterMode`; pairing với `NetworkEgress` vẫn INFERRED. |
| 8 | Pipe names / IPC protocol [T1 §6.8] | Any deep status/apply integration *into* SVA (out of current scope) | **STILL-UNKNOWN [T12 §1 #8]** — không thấy `\\.\pipe\...` literal (rseb-obf), vai trò "agent link"/"service link" đã biết. hepi stays process/file-observer only. |
| 9 | `sva-launcher` elevation path [T1 §6.9] | Understanding who spawns whom (affects #1) | **STILL-UNKNOWN [T12 §1 #9]** — không có scheduled task live; hop còn thiếu chưa phân giải được tĩnh. Not blocking detection (window-based discovery). |
| 10 | `install-log\reporter\sva-service.exe`, `ImeLang` purpose [T1 §6.10] | Nothing in scope | **CLOSED [T12 §1 #10]** — reporter = copy byte-identical upload cùng install report (INFERRED); `ImeLang` = IME dict jp/zh/off, env `SVA_IME_LANG` ⇒ `sva::IME_LANG_*`. |
| 11 | Who writes `session-*.jsonl` [T1 §6.11] | log_cleaner scope decision (engine #7) | **STILL-UNKNOWN (writer) [T12 §1 #11]** — nhưng phạm vi dọn đã chốt độc lập: jsonl hash-chained + ACL ⇒ không nằm trong phạm vi dọn bất kể writer là ai (T13). |
| 12 | **(new) Native byte patterns / export viability on Themida** | **Engine #6(b) patch_enforcement native half; any pattern-based engine** | **Refined [T12 §3]** — `sva_browser_host.dll` unpacked; ứng viên trong `patch_enforcement::SVA_CANDIDATES` (T13): row 6 STATIC attempt, row 7 `TerminateProcess` INFERRED giữ `E_UNSUPPORTED`; 5 exe Themida vẫn UNKNOWN. |
| 13 | **(new) SVA log vocabulary for MARKERS** | engine #7 marker set [T2 log_cleaner.rs:13-19 marked hard] | **CLOSED [T12 §2]** — vocabulary T12 §2 ⇒ `log_cleaner::SVA_MARKERS` (8 marker: cưỡng chế + privacy Google-flow), dọn giới hạn `runtime.log*` (T13). |

Ordering for later tasks: #4+#13 → engine #7; #5 → engine #4; #6 → engine #5; #12 → engine #6; #1+#11 → monitor hardening. None block T4 (module + settings + monitor), which is why T4 can start immediately after T3.
