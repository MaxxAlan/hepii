# SVA 0.7.8 — Recon (T1)

Read-only analysis. No SVA binary was executed, nothing outside this file was modified.

## 0. Evidence base and method

| Source | Path |
|---|---|
| Unpacked MSI tree | `C:\Users\HoangManh\AppData\Local\Temp\opencode\SVA-0.7.8\SVA\` |
| Strings dumps (ASCII+UTF-16, deduped, sorted) | `C:\Users\HoangManh\AppData\Local\Temp\opencode\sva-strings\*.txt` (line numbers cited below) |
| Install scripts | `SVA\legacy-cleanup.ps1`, `SVA\repair-recovery-acl.ps1`, `SVA\tools\SVA-repair.ps1`, `SVA\tools\SVA-remove.ps1` |
| Live machine (read-only) | `sc qc`, registry queries, `Get-Process`, `icacls`, `.lnk` targets, `%ProgramData%`/`%LOCALAPPDATA%` trees |
| PE import-directory parse (read-only) | import table of each exe, cited as "PE import" |
| Runtime reports written by SVA itself | `%LOCALAPPDATA%\SVA\Reports\*.json` (contain `runtime.log` tail + session audit tail) |

**Critical caveat — Themida.** All five Rust exes contain a `.themida` section (virtual size ~5–9 MB, raw size 0) plus a `.boot` section holding the packed payload; only `cef\sva_browser_host.exe` is a normal unpacked PE. (Section table read from PE headers of `SVA-0.7.8\SVA\sva-{service,runtime,agent,launcher,reset}.exe`.) Consequences:

1. The strings dumps of the Rust exes contain almost only import-table names, version resources and packed garbage. E.g. `sva-service.exe.txt` has only ~18 real strings (`advapi32.dll`:268700 … `ws2_32.dll`:340539) and zero Rust log/format strings — grep for `failed|error|cannot` returns only `GetErrorInfo`:287553 and the DOS stub:302189.
2. Absence of a string in a dump is **not** proof of absence in the binary (the payload is encrypted). Example: grep `rseb` = 0 matches in all dumps, yet the runtime's own log targets are `rseb_runtime` (report JSON, §1).
3. Evidence quality tiers used below:
   - **A** — runtime JSON written by SVA itself / live machine state / script line (highest).
   - **B** — plaintext API-name string in a packed exe (consistent with Themida import reconstruction; strong but circumstantial).
   - **C** — PE import directory (Themida shrinks it to **one function per DLL**, so it proves a DLL is used, rarely which API).

## 1. Process roles, parent–child, integrity

| Process | File | Role (evidence) | Integrity / who runs it |
|---|---|---|---|
| `sva-service` | `C:\Program Files\SVA\sva-service.exe` | Windows service, owns "lockdown" and machine state | **LocalSystem, AUTO_START, WIN32_OWN_PROCESS**, display name `SVA service` (`sc qc sva-service`, 2026-12-14; display name also in `sva-service.exe.txt`:327768, product strings at :327766–327767). Runs in session 0 (`Get-Process` → pid 7316, SessionId 0). |
| `sva-launcher.exe` | install dir | User-facing entry: started by shortcuts | Runs as invoking user (shortcut target, tier A). Starts session UI/bootstrap — exact child UNKNOWN (see below). |
| `sva-runtime.exe` | install dir | Session orchestrator: talks to service, fetches config, verifies files/site, starts agent, closes refused programs | **Non-elevated** (report `1797223211-23641202.json` → `machine.hardware.elevated=false`, `process.exe="sva-runtime.exe"`) |
| `sva-agent.exe` | install dir | Runs the kiosk-desktop session, window/foreground control, egress snapshot | Started **by runtime** (tier A, log line `starting the agent session agent=C:\Program Files\SVA\sva-agent.exe kiosk_desktop=true`). Manifest `requestedExecutionLevel level="asInvoker"` (`sva-agent.exe.txt`:243213, `assemblyIdentity name="SVA.agent" version="0.7.8.0"`) |
| `sva_browser_host` (underscore) | `cef\sva_browser_host.exe` | CEF 154 browser host, the exam window | Image name in audit events `image=sva_browser_host.exe pid=12148` (report JSON). `asInvoker` manifest (`cef_sva_browser_host.exe.txt`:36356). Parent (runtime or agent) **UNKNOWN** |
| `sva-reset.exe` | install dir | Recovery/repair CLI: `--recover-service`, `--apply` | Requires SYSTEM: *"recovery identity: SYSTEM required"* (`SVA-remove.ps1`:277–279); run via one-off scheduled task `SVA-recover-once` as SYSTEM (`SVA-remove.ps1`:308–318) |

**Chain with evidence (tier A, `runtime.log` tail inside `%LOCALAPPDATA%\SVA\Reports\1797223211-23641202.json`):**

```
user double-clicks SVA.lnk (Public Desktop) → sva-launcher.exe
  → [UNKNOWN hop] → sva-runtime.exe (user, non-elevated)
       ├─ "waiting for the SVA service attempt=1 …"      → connects to sva-service (SYSTEM)
       ├─ "fetching the configuration from sva-server base=https://tool.ptudev.net"
       ├─ "starting the agent session agent=…\sva-agent.exe kiosk_desktop=true"
       │     └─ sva-agent.exe ──pipe──▶ runtime ("the agent link ended … The pipe is being closing (os error 232)")
       └─ sva_browser_host.exe (pid seen in NetworkEgress events; spawn parent UNKNOWN)
service side: "the service owns the lockdown" … "the service restored the original state and acknowledged"
```

- Shortcuts (read via WScript.Shell): `%PUBLIC%\Desktop\SVA.lnk` → `C:\Program Files\SVA\sva-launcher.exe` (no args, WorkDir `C:\Program Files\SVA\`); Start Menu folder `SVA\SVA.lnk` same; `SVA reset.lnk` → `powershell.exe -NoProfile -ExecutionPolicy Bypass -File "C:\Program Files\SVA\tools\SVA-repair.ps1"`; `Remove SVA.lnk` → same for `tools\SVA-remove.ps1`; Desktop `Sua loi SVA.lnk` → `SVA-repair.ps1`.
- **Name trap for hepi:** the real CEF process name is `sva_browser_host` (underscore); `sva-browser-host` (hyphen) is a defensive kill-list alias, not a process (`SVA-repair.ps1`:84–85 comment W310; kill lists at `SVA-repair.ps1`:86 and `SVA-remove.ps1`:381). Full kill list = `sva-runtime, sva-agent, sva-browser-host, sva_browser_host, sva-launcher, sva-service, sva-reset` plus legacy `rseb-*` (`SVA-remove.ps1`:381).
- Legacy names still handled: service `rseb-service`, task `rseb-recovery`, tool `rseb-reset` (`legacy-cleanup.ps1`:99–101, :181; `SVA-remove.ps1`:345 comment, :381).
- UNKNOWN: exact parent PID of `sva-runtime`, `sva-agent`'s launcher hop, `sva_browser_host`'s parent, and whether `sva-service` spawns anything directly (service import table shows only `GetModuleHandleA` for kernel32 — but that is Themida's shrunken table, tier C). Needs live observation in T6 (`Win32_Process.ParentProcessId` while a session runs).

## 2. Data paths, logs, registry

### 2.1 `%ProgramData%\SVA\` (live tree, 2026-12-14)

```
C:\ProgramData\SVA\
  audit\
    service-audit.jsonl            (6,448 B — ACL: SYSTEM+Administrators F only; read as admin → ACCESS DENIED, icacls live)
    session-18640-1797223071.jsonl.head      ("1" + hex chain hash — hash-chained audit)
    session-…​.jsonl.head.tmp / .jsonl.writer  (0 B lock/offset file; same pattern as
                                     "state\service-audit.jsonl.writer … used by another process (os error 32)"
                                     in SVA-remove.ps1:345–348)
  ime\ime.sha256, jp.dic (18,020,479 B), zh.dic (3,145,566 B)   (sha256 manifest: jp.dic 12987196…, zh.dic 2295a2a9…)
  install-log\
    legacy-cleanup.log            (written by legacy-cleanup.ps1:31)
    repair-recovery-acl.log       (written by repair-recovery-acl.ps1:23)
    install-0.7.8-installed-<unix>-<id>.json (+ .json.sent marker)   (full install report; references
                                     msi_log=C:\ProgramData\SVA\install-log\msi-install.log — file not present now)
    defender-exclusion.txt        ("defender-exclusion: added C:\Program Files\SVA")
    reporter\sva-service.exe      (byte-identical-size copy of service binary; purpose UNKNOWN)
  recovery-complete.txt           ("<user SID> <unix seconds>" — written when a recovery finished)
```

Other script-defined paths:

- `%ProgramData%\SVA\repair-log.txt` — every line the repair script prints is appended here (`SVA-repair.ps1`:28–37, :169).
- `%ProgramData%\SVA\install-log\legacy-cleanup.log` (`legacy-cleanup.ps1`:31); old log location `%ProgramData%\rseb\install-log\legacy-cleanup.log` (`repair-recovery-acl.ps1`:12–14 comment).
- `%ProgramData%\rseb\recover-service.log` — log the remove script tails for `recover_service=completed` (`SVA-remove.ps1`:305, :327–330). Not present on this machine; the **0.7.8 equivalent path is UNKNOWN**.
- `C:\Users\Public\SVA-remove-report-<stamp>.txt` and `%ProgramData%\SVA-remove\backup-<stamp>` (logs-only backup, ACL SYSTEM+Administrators) (`SVA-remove.ps1`:39–40, :193–231); MSI logs `msi-<label>.log` inside the backup (:260).
- `%LOCALAPPDATA%\SVA\Reports\<unix>-<id>.json` — queued outbound reports (2 present: `…3073-9fb2d96a.json` session-started, `…3211-23641202.json` session-ended), plus `files-version` (`"1"`).
- `runtime.log` — appears only as `logs[].name` with a `tail` inside report JSONs; **on-disk path UNKNOWN** (not under `%ProgramData%\SVA` or `%LOCALAPPDATA%\SVA` at recon time).

### 2.2 `%ProgramData%\rseb-recovery-v1` — snapshot/recovery store (legacy name, still active)

- ACL: owner SYSTEM, protected DACL, only `NT AUTHORITY\SYSTEM` + `BUILTIN\Administrators` FullControl (`repair-recovery-acl.ps1`:4–9, :34–59; `SVA-remove.ps1`:234–257). Live: directory exists, normal admin read → **Access denied**.
- Per-user snapshot: `state\S-1-5-*` folders — *"no S-1-5-* snapshot folder under the state directory, which is what a real failed session leaves"* (`SVA-remove.ps1`:287–291).
- Sealed secrets: `config-key\c1.bin`/`c2.bin` = machine-scoped DPAPI blob, never backed up (`SVA-remove.ps1`:36–37, :213–224).
- Held open by the running service during a session: `state\service-audit.jsonl.writer` (`SVA-remove.ps1`:345–348).
- Repair script recovery flow (`SVA-repair.ps1`:8–15, :102–145): kill user processes → stop `sva-service` → `sva-reset.exe --recover-service` (restore from held snapshot) → on failure `sva-reset.exe --apply` (force from feature table) → if service unregistered `msiexec /fa <ProductCode> /qn` → start service. `--recover-service` exit 0 is not trusted unless the service is registered afterwards (`SVA-repair.ps1`:103–118, comment W310).

### 2.3 Registry (live values unless noted)

| Key | Values / evidence |
|---|---|
| `HKLM\SOFTWARE\SVA\Install` | `InstallDir=C:\Program Files\SVA\`, `launcherShortcut=1`, `shortcuts=1`, `Version=0.7.8`, `ImeLang=` (empty) — live query |
| `HKLM\SOFTWARE\SVA\Report` | `Url=https://script.google.com/macros/s/AKfycbzE-…/exec`, `Token=…`, `Folder=…` — report endpoint; deliberately **not** exported by the remove script because it carries the token (`SVA-remove.ps1`:199–200) |
| `HKLM\SOFTWARE\SVA\Policy` | read by runtime: `no machine policy (HKLM\SOFTWARE\SVA\Policy): the configuration alone decides` (report JSON). Key **absent** on this machine |
| Uninstall (ARP) | `{FE390765-1433-4069-9365-A233480B5D1C}` — `DisplayName=SVA - Secure Virtual App`, `DisplayVersion=0.7.8`, `Publisher=SVA project`, `UninstallString=MsiExec.exe /X{FE390765-…}`, `InstallSource=C:\Users\HoangManh\Downloads\SVA-0.7.8-u.msi\` (live). Enumerated by scripts via DisplayName `^SVA` / `SVA\|rseb` (`SVA-repair.ps1`:131–138; `SVA-remove.ps1`:119–132) |
| UpgradeCode | `{1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}` default of `legacy-cleanup.ps1`:16; packed form `E4D3C2B106F58174A9B2C3D4E5F60718` present live under both `HKLM\SOFTWARE\Classes\Installer\UpgradeCodes` and `…\CurrentVersion\Installer\UpgradeCodes`, value `567093EF3341960439562A3384B0D5C1` = packed product code of `{FE390765-…}` (verified: packing algorithm `legacy-cleanup.ps1`:44–65 reproduces it exactly). `SVA-remove.ps1`:470–471 also treats `{E4D3C2B1-06F5-8174-A9B2-C3D4E5F60718}` (the packed bytes written as a GUID) as an upgrade-code candidate |
| `HKLM\SOFTWARE\rseb`, `HKLM\SOFTWARE\WOW6432Node\rseb` | legacy keys removed by `SVA-remove.ps1`:491 |
| MSI records | `HKLM\SOFTWARE\Classes\Installer\Products\567093EF3341960439562A3384B0D5C1` (live) |
| Windows Defender exclusions | Installer wrote `defender-exclusion.txt` = `added C:\Program Files\SVA` (live). Repair script adds it: `Add-MpPreference -ExclusionPath 'C:\Program Files\SVA'`, fallback writes `HKLM:\SOFTWARE\Microsoft\Windows Defender\Exclusions\Paths` value `0` String (`SVA-repair.ps1`:62–81, comment **W311**); remove script deletes it (`SVA-remove.ps1`:158–171). **Live registry: no exclusion entries present at recon time** |
| Certificates | subject `SVA signing` (in `sva-service.exe.txt`:327769–327770), lab thumbprint `9B7B81E50AE1A1AA95B5874CEE9C2C8ED8FEDE62` (`legacy-cleanup.ps1`:17), stores `LocalMachine\Root` + `TrustedPublisher` (`SVA-remove.ps1`:442–451), file `sva-lab-signing.cer` in MSI tree |

## 3. Isolated desktop / window mechanics

**Static (strings dumps):**

- `CreateNewDesktop`, `SwitchDesktop`, `SetThreadDesktop`, `OpenDesktop`, `CloseDesktop`, `CreateDesktop`, `GetThreadDesktop` — **zero matches in all five Rust dumps**. Only: `cef_sva_browser_host.exe.txt`:42025 `CloseDesktop`, :42184 `CreateDesktopW`, :46897 `GetThreadDesktop` (Chromium internals, tier C), and `sva-reset.exe.txt`:288416 `EnumDesktopWindows` (confirmed as `sva-reset`'s user32 import, PE import parse — purpose UNKNOWN, plausibly enumerating windows during restore).
- `SetWindowDisplayAffinity` / `WDA_*` — zero matches everywhere. **No screen-capture-blocking evidence.**
- `SetWindowsHookEx` / `UnhookWindowsHookEx` / `CallNextHookEx` — zero matches everywhere. **No low-level hook evidence.**
- Clipboard (`OpenClipboard`, `GetClipboardData`, `AddClipboardFormatListener`, `SetClipboardViewer`) — zero matches everywhere (case-insensitive grep `clipboard` also 0). **No clipboard evidence.**
- Window-management API-name strings that do exist: `SetWindowPos` (`sva-agent.exe.txt`:332715), `SetWindowLongPtrW` (`sva-runtime.exe.txt`:466574), `GetWindowSubclass` (`sva-agent.exe.txt`:291272), `GetClipCursor` (`sva-launcher.exe.txt`:339831), `DwmEnableBlurBehindWindow` (`sva-launcher.exe.txt`:329367), `SetWindowTheme` (`sva-launcher.exe.txt`:387915), `D3DCompile` (`sva-launcher.exe.txt`:328486).
- No window class/title strings in the Rust dumps (packed). `libcef.dll` contains `Chrome_WidgetWin_1` (findstr hit; `Chrome_WidgetWin_2` absent) — Chromium's default widget class, presumably the exam window class; SVA-specific classes **UNKNOWN**.

**Behavioral (tier A — SVA's own runtime log, report JSON):**

- Config flag `kiosk_desktop=true` in every admission line: `admitting the session agent=… kiosk_desktop=true no_explorer=false`, `the agent reports a running session kiosk_desktop=true`.
- Audit event kind `ForegroundEscape`, detail: **`the input desktop left the kiosk desktop and was taken back: ForeignDesktop { observed: "Default", wins: 1, violation: None }`** — SVA runs the session on a separate *kiosk desktop*, watches the input desktop, and takes it back when focus lands on `Default`. Reaction recorded as `Report`.
- **Exact kiosk desktop name UNKNOWN** (log says only "the kiosk desktop"; `"Default"` is the foreign desktop observed).
- Foreground juggling: `could not grant the foreground right … err=AllowSetForegroundWindow(ASFW_ANY): Access is denied. (0x80070005)`; `no console window to hide`.
- Violation identities record `window_title` / `window_class` / `process` / `pid` (all `?` in this session) → SVA captures window class+title on events; actual values UNKNOWN.

## 4. Enforcement surfaces per capability

| Capability | What SVA does | Evidence |
|---|---|---|
| Process allow-list / closing foreign programs | Server config drives it; refused processes are enumerated then terminated in rounds | `refused programs are running programs=[("chrome.exe",40),("chatgpt.exe",12),("msedge.exe",7),("taskmgr.exe",1)] close_refused=true`; `sva::proc: refused application terminated pid=20840 image=taskmgr.exe renamed=false browser=false`; `closing refused programs round=1 before=60 after=0` (runtime.log tail). Note `renamed=false browser=false` → it checks renamed binaries and browser images |
| Lockdown ownership / restore | Privileged part done by the service; state restored at session end | `the service owns the lockdown`; `the service restored the original state and acknowledged`; SessionSummary `recovery_complete=true` (report JSON) |
| Kiosk desktop | Separate desktop + input-desktop monitoring + take-back | §3 |
| Window-level closing / whitelist | **UNKNOWN** — only process-level closing observed; `window=(None,None)` config key exists (`configuration intake complete … window=(None, None)`) | report JSON |
| Clipboard | **No evidence anywhere** (zero string matches in all 6 dumps) | grep `clipboard|GetClipboardData|OpenClipboard` = 0 |
| Lock screen / LockWorkStation | **No evidence** (`LockWorkStation`, `WTS*Lock*`, `BlockInput`, `GetAsyncKeyState` = 0 matches). "lockdown" nature UNKNOWN — candidates are desktop switch + process closing + `no_explorer` flag | grep; report JSON |
| Network guard | **Observe + report, not block**: audit events `kind:"NetworkEgress"` list `added/removed <ip>:<port> image=<exe> pid=<n>` with `reaction:"Report"` (only reaction value seen) | session `…jsonl` tail in report JSON |
| Network API evidence | `GetExtendedTcpTable` (agent:291268) → TCP connection table polling for egress attribution; `GetAdaptersAddresses` in service:287552, runtime:409241, launcher:339830, reset:293959; `wlanapi` `Wlan*` in **all six** binaries: service `WlanOpenHandle`:340279, runtime `WlanEnumInterfaces`:484602, agent `WlanFreeMemory`:345391, launcher `WlanQueryInterface`:402964, reset `WlanCloseHandle`:347967 → WiFi interface state monitoring | strings + PE import |
| Firewall / route / packet blocking | **No evidence**: `Firewall|WinDivert|netsh|GetIpForwardTable|AddMpPreference`-style APIs = 0 matches in dumps | grep |
| Logs written where | Service: `%ProgramData%\SVA\audit\service-audit.jsonl` (hash-chained, SYSTEM-only ACL) and `session-<pid>-<unix>.jsonl` (+`.head/.tmp/.writer`); runtime: `runtime.log` (path UNKNOWN) + reports in `%LOCALAPPDATA%\SVA\Reports`; install: `%ProgramData%\SVA\install-log\`; repair: `%ProgramData%\SVA\repair-log.txt`; outbound: `HKLM\SOFTWARE\SVA\Report` endpoint (Google Apps Script URL + token), `.sent` marker file | §2.1, §2.3, `SVA-repair.ps1`:31 |
| Report payload | `code: SVA-999`, `kind: installed/session-started/session-ended`, `stage`, `report_id`, machine fingerprint (MACs, hashes, OS build, AV state, ARP, file sha256 list), `logs[].tail` | live install + session JSONs |
| Integrity / anti-tamper | Signed file list check (`the files of SVA match the signed list`), CEF hash check (`the server descriptor carries the expected CEF hashes`), `WinVerifyTrust` import in all 6 exes (service:340188, agent:345303, runtime:484479, launcher:402842, reset:347865), `image-header-wipe=skipped-not-original-header`, SessionSummary `anti_debug_rounds=24 mitigations=applied:4 failed:0` | report JSON + strings |
| Config source | `sva-server` (base `https://tool.ptudev.net`), exam site `https://exam.fpt.edu.vn/`, keys: `start_url, window, key_delivery, filter_active, allow_quit, proxy_enable, proxy_server`; machine policy overlay `HKLM\SOFTWARE\SVA\Policy` | report JSON |

## 5. Technical notes

1. **Themida on everything Rust.** Section tables of `sva-service.exe`, `sva-runtime.exe`, `sva-agent.exe`, `sva-launcher.exe`, `sva-reset.exe`: `.themida` (e.g. service 6,348,800 B virtual / 0 raw) + `.boot` (service 3,721,728 B raw). This matches the repair script's W311 note: Windows Security quarantines `sva-agent.exe` (a Themida file) while the MSI is copying, breaking install and repair → the script pre-adds the Defender exclusion for `C:\Program Files\SVA` (`SVA-repair.ps1`:62–81). hepi must not assume plain strings/PE patches work on these binaries.
2. **Service = LocalSystem auto-start** (`sc qc sva-service`: `START_TYPE: 2 AUTO_START`, `SERVICE_START_NAME: LocalSystem`, `BINARY_PATH_NAME: "C:\Program Files\SVA\sva-service.exe"`, display `SVA service`).
3. **IME feature.** MSI ships `ime\jp.dic` (17.6 MB), `ime\zh.dic` (3.0 MB), `ime\ime.sha256`; runtime provisioned them to `%ProgramData%\SVA\ime\` (live, with hashes). `HKLM\SOFTWARE\SVA\Install\ImeLang` (empty on this machine) selects language — behavior UNKNOWN. `sva-launcher.exe` imports imm32 `ImmSetCandidateWindow` (string :348717) → launcher positions/hides the IME candidate window. Installed tree `C:\Program Files\SVA` contains **no** `ime\` folder (live listing) — dictionaries live only under ProgramData.
4. **CEF 154.** `cef\archive.json`: `cef_binary_154.0.34+g14c5a08+chromium-154.0.8037.98_windows64_minimal.tar.bz2`; same string in `cef_sva_browser_host.exe.txt`:38696. Host exe imports (PE import): `CreateProcessW`, `CreateProcessAsUserW`, `CreateWindowExW`, `ShowWindow`, `SetWindowPos`, `CreateJobObjectW`, `RegOpenKeyExW` — normal Chromium bootstrap.
5. **Rust crate names leak in logs**: log targets `rseb_runtime`, `rseb_runtime::host`, `rseb_runtime::service_session`, `rseb_runtime::verify`, `rseb_runtime::admission`, `rseb_runtime::sva`, and `sva::proc` (report JSON) — 0.7.x internals still use `rseb_*` module paths; process/service names are `sva-*`.
6. **IPC is named pipes** (no pipe-name strings recoverable — packed): `ntdll NtCreateNamedPipeFile` string in `sva-launcher.exe.txt`:369521; runtime↔agent link described as a pipe (`The pipe is being closing. (os error 232)`); service↔runtime link called "the service link". Pipe names UNKNOWN.
7. **sva-reset requires SYSTEM** — remove script runs it through scheduled task `SVA-recover-once` (`SVA-remove.ps1`:293–340), then reads `%ProgramData%\rseb\recover-service.log` for `recover_service=completed`.
8. **Report channel**: per-user `%LOCALAPPDATA%\SVA\Reports\*.json` → uploaded to `HKLM\SOFTWARE\SVA\Report\Url` with `Token` (Google Apps Script); install report has sibling `.sent` marker. `install-log\reporter\sva-service.exe` is a copy of the service binary — mechanism UNKNOWN.
9. **ARP/upgrade**: product `{FE390765-1433-4069-9365-A233480B5D1C}`, UpgradeCode `{1B2C3D4E-5F60-4718-9A2B-3C4D5E6F7081}` (packed `E4D3C2B106F58174A9B2C3D4E5F60718`), product packed `567093EF3341960439562A3384B0D5C1` (live, algorithm verified against `legacy-cleanup.ps1`:44–65).

## 6. Unknowns (candidates for T6 live observation, read-only)

1. Parent PID of `sva-runtime` / `sva-agent` / `sva_browser_host` (capture `Win32_Process` during a session).
2. Exact kiosk desktop name (desktop enumeration while session runs: `sva-reset`'s `EnumDesktopWindows` hint is not enough).
3. Exam window class/title (window enumeration during session; `Chrome_WidgetWin_1` presumed but unconfirmed for the SVA host).
4. On-disk path of `runtime.log`.
5. Clipboard: no evidence either way → observe live (SetClipboardViewer-style monitoring would show as a window message loop, not an import).
6. Lockdown mechanism (lock workstation vs desktop-only) — no `LockWorkStation` string, but strings are packed.
7. Network reaction values other than `Report` (is there a `Block` reaction under other configs?).
8. Pipe names / IPC protocol between service, runtime, agent (useful for hepi status/apply commands).
9. `sva-launcher`'s elevation path: it imports `WTSQueryUserToken` (requires SYSTEM) yet is started by a user shortcut — how it obtains a SYSTEM context (service-spawned helper? UAC?) is UNKNOWN.
10. Purpose of `install-log\reporter\sva-service.exe` and of `ImeLang`.
11. Whether session audit `session-<pid>-*.jsonl` is written by the service or the runtime (file is created under the service-owned `audit\` dir; the `.head` file is readable while `service-audit.jsonl` is not).

## Appendix — quick grep index (strings dumps)

| Query | Result |
|---|---|
| `CreateNewDesktop\|SwitchDesktop\|SetThreadDesktop\|OpenDesktop` | 0 in Rust exes; cef `CloseDesktop`:42025, `CreateDesktopW`:42184, `GetThreadDesktop`:46897; reset `EnumDesktopWindows`:288416 |
| `SetWindowDisplayAffinity\|SetWindowsHookEx\|GetClipboardData\|OpenClipboard\|LockWorkStation` | 0 everywhere |
| `clipboard` (case-insens.) | 0 everywhere |
| `assemblyIdentity name="SVA.agent"` | `sva-agent.exe.txt`:243213 (`0.7.8.0`, asInvoker) |
| `WTSQueryUserToken` | `sva-launcher.exe.txt`:403292 (wtsapi32:403291) |
| `GetExtendedTcpTable` | `sva-agent.exe.txt`:291268 |
| `EnumProcessModules` | `sva-agent.exe.txt`:285106 |
| `ImmSetCandidateWindow` | `sva-launcher.exe.txt`:348717 |
| `ShellExecuteW` | `sva-launcher.exe.txt`:388038 |
| `NtCreateNamedPipeFile` | `sva-launcher.exe.txt`:369521 |
| `GetClipCursor` | `sva-launcher.exe.txt`:339831 |
| `CryptUnprotectData` | `sva-runtime.exe.txt`:392536 (DPAPI — config-key handling) |
| `EnumDesktopWindows` | `sva-reset.exe.txt`:288416 |
| `154.0.34+g14c5a08+chromium-154.0.8037.98` | `cef_sva_browser_host.exe.txt`:38696 |
| `SVA service` / `SVA - Secure Virtual App` | `sva-service.exe.txt`:327768 / :327766 |
