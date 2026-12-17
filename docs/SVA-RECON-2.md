# SVA-RECON-2 — deep read-only reverse engineering of SVA 0.7.8 (T12)

Companion to `SVA-RECON.md`. Same scope (read-only, no service start/stop, no execution of
`sva-*.exe`), deeper evidence: full string scan of all 7 shipped binaries, PE section/import/resource
parse, report JSON deep dump, registry/ACL/env live checks.

## 0. Evidence base and method

New artifacts produced this pass (all under `C:\Users\HoangManh\AppData\Local\Temp\opencode\`):

| Artifact | What it is |
|---|---|
| `sva-scan\*.strings.txt` | ASCII (≥4) + UTF-16 string dump of all 7 binaries, format `A/W <offset> <string>`, sorted by offset. Line numbers cited as `dll:NNNN` etc. |
| `sva_scan.py` | the scanner |
| `pe_parse.out.txt` / `pe_parse.clean.txt` | PE sections + full import tables (function names, not just DLLs) + resource tree walk of all 7 files. Cited as `pe:NN` |
| `report_dump.txt` | extracted `logs[].tails` + top-level keys of both report JSONs |
| live checks | `reg query`, `icacls`, `Get-CimInstance Win32_Process`, `schtasks`, file hash, filesystem search for `runtime.log` |

Evidence tiers (same as recon-1): **A** = live value / report JSON / script line; **B** = plaintext
string inside a binary; **C** = PE import directory. New sub-tiers used below: **STATIC** = proven
to exist in the binary (string+import co-located), **INFERRED** = strongly implied but not directly
observed, **UNKNOWN** = not resolvable statically.

Key structural facts confirmed this pass:

1. **`cef\sva_browser_host.dll` is unpacked SVA Rust** — source paths (`crates\rseb-*\src\*.rs`),
   log format strings, serde enum variant names, and a full import table are all readable. It is the
   only patchable, fully-readable SVA component.
2. The 5 Rust exes (`sva-service`, `sva-runtime`, `sva-agent`, `sva-launcher`, `sva-reset`) are
   Themida-packed: `.themida` (raw size 0) + `.boot` (payload). Their string dumps contain only
   import names, the DOS stub, and packed garbage (e.g. `sva-launcher.exe.strings.txt` = 38 254 lines,
   zero real content — grep `rseb|pipe|Desktop|elevat|session` = 0 hits).
3. `cef\sva_browser_host.exe` is **not** Themida (no `.themida` section; imports
   `chrome_elf.dll!IsBrowserProcess, IsExtensionPointDisableSet, ...`, `pe:212`) — it is the
   Chromium/CEF bootstrap exe; mostly readable strings (8 726 lines, incl. manifest, Chromium
   internals).
4. Import tables of the 5 exes are Themida-shrunken to ~1 function per DLL (tier C only).

Citation shorthand: `dll:NNNN` = `sva-scan\sva_browser_host.dll.strings.txt` line NNNN;
`pe:NN` = `pe_parse.clean.txt` line NN; `rep1`/`rep2` = the two report JSONs
(`1797223073-9fb2d96a.json` = session-started, `1797223211-23641202.json` = session-ended);
`dump:NN` = line NN of `report_dump.txt` (extracted `logs[].tails` of both reports, in
rep1-then-rep2 order).

---

## 1. The 11 UNKNOWNs — answers

### #1 Parent PID of `sva-runtime` / `sva-agent` / `sva_browser_host` — **STILL-UNKNOWN (PIDs), roles now static**

- `sva-browser-host` parent resolved logically: dll string
  `"this browser process was not started by the SVA agent; refusing to open a window"` (`dll:2387`)
  + `"the browser process was started without --settings-file; nothing to open"` (`dll:2407`)
  → **browser host is spawned by `sva-agent.exe` with `--settings-file`** (STATIC: the check exists
  and refuses otherwise).
- runtime→agent: report runtime.log `"starting the agent session agent=C:\Program Files\SVA\sva-agent.exe
  kiosk_desktop=true"` and `"the agent reports a running session"` (dump:48-49) → runtime starts
  or at least owns the agent session (INFERRED).
- Exact PIDs still need a live `Win32_Process` capture during a session (T6). Static cannot yield PIDs.

### #2 Exact kiosk desktop name — **STILL-UNKNOWN**

- No desktop-name literal anywhere in any of the 7 binaries (grep `Winlogon|Kiosk|DefaultDesktop|
  kiosk-desktop|sva-desktop` over all 7 dumps = 0 hits; the only foreign-desktop name observed at
  runtime is `"Default"`).
- SVA reads desktop names dynamically: imports `GetThreadDesktop`, `OpenInputDesktop`,
  `EnumDesktopWindows`, `CloseDesktop` (`pe:333` for the user32 block; individual names at
  `dll:5172,5173,5189,5124`) and string
  `"GetUserObjectInformationW(UOI_NAME)"` (`dll:3074`) + `"GetThreadDesktop(window enumeration)"` /
  `"EnumDesktopWindows(current thread desktop)"` (`dll:3009`).
- Runtime calls it only by logical name: `"the input desktop left the kiosk desktop and was taken
  back: ForeignDesktop { observed: \"Default\", wins: 1, violation: None }"` (rep2 audit seq 4);
  admission flag `kiosk_desktop=true` (dump:37).
- Conclusion: the kiosk desktop is created at runtime and detected by enumeration — its name is not
  a build-time constant. Live enum required (T6).

### #3 Exam window class/title — **CLOSED (class found)**

| Window | Class (UTF-16) | Evidence |
|---|---|---|
| Exam window | **`RsebExamWindow`** | `dll:2414` (W string, offset 1873690), adjacent `"exam window created"` `dll:2415` |
| Session status bar | **`rseb_status_bar`**, title **`SVA session bar`** | `dll:3010`, `dll:3015`, `"RegisterClassW(rseb_status_bar)"` `dll:3082`, `"SetTimer(rseb_status_bar)"` `dll:3016` |
| Wi-Fi prompt | **`rseb_wifi_prompt`** | `dll:3032`, with dialog strings `"Wi-Fi:"`, `"Passphrase (8-63 characters):"`, `BUTTON`, `Connect` (`dll:3033-3036`) |

`Chrome_WidgetWin_1` (libcef.dll) remains presumed only for the inner Chromium widget.
Also relevant: `"the UIA gate was removed from the exam window"` / `uia-gate-broken` / `"the exam
window lost the foreground"` (`dll:2352`).

### #4 On-disk path of `runtime.log` — **CLOSED (INFERRED): `%LOCALAPPDATA%\SVA\runtime.log`**

- `"runtime.log"` appears in the dll grouped with machine-identity file names
  (`machine-id`, `enrolled-force`, `c2.bin`, `attest-secret.dpapi`, Defender keys — `dll:3050`) and
  with `".pending"` rotation suffix (`dll:3027`) → runtime creates/rotates it as its own log file.
- The runtime runs as the logged-in user (rep1), so `%LOCALAPPDATA%\SVA\` is the only user-writable
  SVA dir besides `Reports\` (live listing: `%LOCALAPPDATA%\SVA\` contains only `Reports\` and
  `files-version` **after** the session).
- Filesystem search for `runtime.log` under `%LOCALAPPDATA%`, `%TEMP%`, `%USERPROFILE%` (recursive,
  live 2026-12-14): **0 hits** → the file is deleted/rotated away once its tail is embedded in the
  report (report `logs[0].name = "runtime.log"`).
- Confidence: INFERRED (strong adjacency + dir logic), not observed on disk. `%LOCALAPPDATA%\SVA\
  runtime.log[.pending]` is the path to watch live in T6.

### #5 Clipboard — **CLOSED: JS-level shim + config keys, no SVA Win32 clipboard code**

- Import table of `sva_browser_host.dll` (full, `pe:331-367`): **zero clipboard APIs**
  (`GetClipboardData`/`SetClipboardData`/`OpenClipboard` absent). Same for the 5 exes' shrunken
  tables (tier C, but they would import via user32 if used — `user32` entries present: `pe:23,56,98,135,181`).
- Enforcement surface is inside the page: JS shim
  `if (typeof SafeExamBrowser.clipboard === 'undefined') { SafeExamBrowser.clipboard = { id: 'rseb-clipboard', ... } }`
  (`dll:2500-2502`, object root `.SafeExamBrowser = {` `dll:2439`) + config keys
  `clipboard_block`, `isolated_clipboard` (`dll:2312`, `dll:2286`).
- OS-level clipboard remains handled by Chromium/libcef.dll internals (libcef's own imports not
  parsed) — SVA adds no native clipboard hook of its own.
- For hepi: the SVA clipboard surface to test is `SafeExamBrowser.clipboard` in page context and the
  `clipboard_block` config flag, not a Win32 message loop.

### #6 Lockdown mechanism — **CLOSED: desktop switch + process termination + process mitigations; no LockWorkStation**

- `"the service owns the lockdown"` (dump:45) — the **service** is the lockdown
  owner; runtime explicitly notes it.
- Components observed:
  - kiosk desktop switch + take-back on escape (`ForegroundEscape` events, rep2 seq 4/6);
  - refused-application killing: `"refused programs are running ... close_refused=true"` →
    `"sva::proc: refused application terminated pid=20840 image=taskmgr.exe"` →
    `"closing refused programs round=1 before=60 after=0 left=[]"` (dump:42-44);
  - process hardening in the host: string `"the browser process is locked against memory, thread,
    suspend and terminate access by the candidate's other programs"` (`dll:2387`), imports
    `SetSecurityInfo` (`pe:334`, string `"SetSecurityInfo(process DACL)"` `dll:3029`),
    `SetProcessMitigationPolicy` (`dll:5127`) with strings `ProcessExtensionPointDisablePolicy`,
    `ProcessImageLoadPolicy` (`dll:3029`);
  - session summary proves it ran: `"mitigations=applied:4 failed:0"`, `"anti_debug_rounds=24"`
    (rep2 audit seq 10).
- `LockWorkStation` / `BlockInput` / `GetAsyncKeyState`: **0 matches in all 7 dumps including the
  unpacked dll** → no lock screen; lockdown = desktop + kill + mitigations (STATIC for absence in
  the dll; the 5 exes remain packed so their content is not provably empty, but the service-side
  behavior is described by the runtime's own log).

### #7 Network reaction values other than `Report` — **CLOSED: reactions = `Report | Lock | SessionAbort`; filter = `Off | Audit | Enforce`**

- Serde variant strings in the dll:
  - `"OffAuditEnforce"` (`dll:2606`) — filter modes;
  - `"DenyNarratorOnlyAllow"` (`dll:2606`) + config values `deny`/`narrator-only`/`allow`
    (`dll:2312`) — filter actions;
  - `"ReportLockSessionAbort"` (`dll:2649`) — reaction enum: **Report, Lock, SessionAbort**.
- Live session used `reaction:"Report"` for every audit event (rep2 seq 1-10) with
  `filter_active=false` in config intake (dump:33) — so no stronger reaction fired here.
- Answer: there is no `Block` reaction name; the escalation ladder is Report → Lock → SessionAbort.
  Which reaction pairs with `NetworkEgress` under `filter=Enforce` is INFERRED (not observed).

### #8 Pipe names / IPC protocol — **STILL-UNKNOWN (names), roles now known**

- Two distinct IPC links named in the runtime log:
  - **agent link**: `"the agent link ended reason=link: io error: The pipe is being closing.
    (os error 232)"` (dump:50) → runtime↔agent = named pipe (tier A);
  - **service link**: `"the service restored the original state and acknowledged"`,
    `"re-attestation failed ... reason=the service link did not answer the attestation request"`
    (dump:51-52) → runtime↔service, also a pipe per recon-1.
- Pipe error vocabulary in the dll: `"os error 231"`, `"all pipe instances are busy"`, `"pipe busy"`
  (`dll:3707`), plus `"pipe has been ended"` / `os error 232` (adjacent, `dll:3707` region).
- `sva-launcher.exe` imports `ntdll!NtCreateNamedPipeFile` (`pe:138`) — launcher participates in the
  pipe mesh.
- **No `\\.\pipe\...` literal exists in any unpacked binary** (the only pipe-name strings anywhere
  belong to Chromium crashpad). Names are likely built at runtime or via the `rseb-obf` crate
  (`dll:2973`). Live `NtQueryObject(ObjectNameInformation)` on open handles is required (T6).

### #9 `sva-launcher` elevation path — **STILL-UNKNOWN**

- Imports: `shell32!ShellExecuteW`, `advapi32!OpenProcessToken`, `wtsapi32!WTSQueryUserToken`
  (`pe:131,134,143`). `WTSQueryUserToken` requires **LocalSystem** — yet the shortcut runs as the
  user (tier A, recon-1).
- Live `schtasks /query` filtered `SVA|rseb`: **no scheduled tasks present** (2026-12-14; the
  `SVA-recover-once` task from `SVA-remove.ps1` does not exist on this machine now) → launcher is not
  task-elevated.
- No `requireAdministrator` manifest finding beyond recon-1's `asInvoker` (host exe). The missing
  hop (service-spawned helper vs. UAC consent vs. ShellExecute `runas`) is not statically
  resolvable. Still needs live observation of a session start (T6).

### #10 Purpose of `install-log\reporter\sva-service.exe` and `ImeLang` — **ImeLang CLOSED; reporter copy INFERRED**

**ImeLang** — selects the built-in exam IME language:
- read alongside env `SVA_IME_LANG`, `SVA_IME_DICT_DIR` (`dll:2422`);
- log strings: `"ime: switched lang="`, `"ime: lab override from SVA_IME_LANG"`,
  `"ime: no integrity file"`, `"ime.sha256"`, `jp.dic`/`zh.dic`, and the state line
  `"ime: switched lang=off dict=none jp=missing zh=missing"` (`dll:2421-2422`);
- HKLM `ImeLang` value is empty on this machine → default `off` (tier A value, tier B semantics).
- Purpose: choose jp/zh/off for the SVA-provided IME dictionaries provisioned to
  `%ProgramData%\SVA\ime\`. (Recon-1 §5.3 "behavior UNKNOWN" now answered.)

**reporter copy** — INFERRED: it is an upload artifact of the install report:
- live hash check: `install-log\reporter\sva-service.exe` SHA256 =
  `DB4374644C0A360BB7BEE23BDE9709C7201F2DF282115C36492F50F61ADC6C92` — **byte-identical** to
  `C:\Program Files\SVA\sva-service.exe` (tier A);
- report pipeline uploads files+hashes: report kinds include `installed` / `install-failed`
  (`dll:3070`), env knobs `REPORT_URL`, `REPORT_TOKEN`, `REPORT_FOLDER` (`dll:3073`), and the
  machine report embeds file sha256s (rep1 `machine` block);
- mechanism (who copies it, when) not statically provable → remains INFERRED, not UNKNOWN-blocking.

### #11 Who writes `session-<pid>-<unix>.jsonl` — **STILL-UNKNOWN (service vs runtime)**

Evidence both ways:
- **Service side**: file lives in `%ProgramData%\SVA\audit\` (SYSTEM+Admins F, Users RX/WD —
  `icacls` tier A); the service owns `service-audit.jsonl` there; `"the service owns the lockdown"`.
- **Runtime side**: the runtime *reads and embeds* it — rep2 `logs[1].name =
  "session-18640-1797223071.jsonl"` with full hash-chained tail (tier A);
- **Host side**: dll contains the rotation fragment `"i..head"` (`dll:3043`) next to `.tmp`-style
  fragments, the report kind `logs.writer` (`dll:3069`), and the obfuscated audit names
  `service-audit.jsonl` / `rseb-audit-session` inside `crates\rseb-obf\src\lib.rs` (`dll:2971,2973`)
  — the shared obf crate knows all audit filenames, so filename knowledge proves nothing about the
  writer.
- The pid embedded in the filename (`18640`) cannot be mapped to a role post-mortem.
- Verdict: STILL-UNKNOWN; resolve in T6 by watching file creation (`audit\` dir Users-WD also means
  a user-context writer is *possible*).

---

## 2. Event / log vocabulary (for log_cleaner MARKERS)

### 2.1 Report JSON (`%LOCALAPPDATA%\SVA\Reports\*.json`)

Top-level keys (tier A): `code`, `component`, `detail`, `kind`, `logs[]` (`{name, tail}`),
`machine`, `report_id`, `stage`, `unix_seconds`, `version`.

Full `kind` vocabulary (tier B, `dll:3069-3070`):

| kind | observed |
|---|---|
| `session-started` | yes (rep1, `stage=session`, `code=SVA-999`, `component=runtime`, `detail=session=abf4e632`) |
| `session-ended` | yes (rep2, `detail=outcome=clean duration_s=137 violations=ForegroundEscape=2`) |
| `startup-refusal` | no |
| `launch-refused` | no |
| `update-failed` | no |
| `window-open` | no |
| `installed` | no (this machine) |
| `install-failed` | no |
| `analysis-detected` | no |

Error/refusal codes (tier B, `dll:3707`):
`SVA-101, 103, 111, 112, 113, 114, 115, 116, 118, 119, 122, 125, 126, 127, 128, 129, 130, 201, 202,
301-304, 401, 402, 501, 601, 999` and refusal reasons
`ca-added-during-session, KnownCheatTool, session activation, cef-file-missing,
refused-proxy-interception, file-integrity, restore-failed, refused-applications, network-lost,
refused-display-monitor, elevated, installer-failed, update-install, security-blocked,
refusal of this build's signature` (same line). Observed in the wild: `SVA-999` (rep1/rep2),
`SVA-125` (certificate refusal, Vietnamese user-facing message `dll:2624`).

### 2.2 `runtime.log` (path: `%LOCALAPPDATA%\SVA\runtime.log`, INFERRED — see #4)

Format (tier A, rep tails): `2026-12-14T04:36:56.717280Z  INFO rseb_runtime: <message>` —
RFC3339 UTC, level (`INFO`/`WARN`), tracing target, colon, message.

Log targets observed live (tier A): `rseb_runtime`, `rseb_runtime::host`,
`rseb_runtime::service_session`, `rseb_runtime::verify`, `rseb_runtime::admission`,
`rseb_runtime::sva`, `sva::proc`.

Log targets compiled into the host dll (tier B): `rseb_browser_host::{cef_window, ime, lib}`,
`sva::ime`, `sva::{lang, prot, wifi, audio, capture, focus, uia, sig}`,
`sva::win::{input_lang, protection, wifi, audio, capture, focus, uia::win, signature}`
(`dll:2568-2594`, `dll:3084-3106`), plus source-file events
`crates\rseb-browser-host\src\{cef_window,ime,lib}.rs` and
`crates\rseb-win\src\{statusbar,uia,input_lang,protection,wifi,audio,capture,focus,signature,processes}.rs`.

Marker strings worth grepping (tier B, dll unless noted):

| Marker | Meaning | Line |
|---|---|---|
| `no machine policy (HKLM\SOFTWARE\SVA\Policy)` | policy absent, config-only run | rep2 |
| `configuration intake complete` + `start_url= window=(...) key_delivery= filter_active= allow_quit=` | config applied | rep2 |
| `admitting the session` / `starting the agent session` / `the agent reports a running session` | session phases | rep2 |
| `refused programs are running` / `refused application terminated` / `closing refused programs` | process killer | rep2 |
| `the service owns the lockdown` | lockdown owner | rep2 |
| `the agent link ended reason=link: io error` / `the service link` | IPC death | rep2 |
| `the files of SVA match the signed list` | integrity check | rep2 |
| `image-header-wipe=skipped-not-original-header` | anti-tamper | rep2 |
| `exam window created` / `exam window closing; ending the message loop` / `exam browser created (browser id=` | window lifecycle | 2415, 2610, 2612 |
| `capture protection applied` / `capture protection was cleared; re-asserting` / `capture protection could not be re-asserted` | WDA hook | 2416, 2354-2355 |
| `UI Automation denial installed` / `the UIA gate was removed from the exam window` / `uia-gate-broken` / `the UI Automation gate could not be re-asserted` | UIA gate | 2416, 2352 |
| `the exam window lost the foreground` / `foreground could not be observed` | focus guard | 2352, 2354 |
| `SetWindowDisplayAffinity(hwnd=0x` / `SetWindowSubclass(hwnd=0x` | hook tracers | 3003, 3018 |
| `RtlGetVersion failed; assuming WDA_EXCLUDEFROMCAPTURE is unsupported` | affinity fallback | 3004 |
| `first foreground/capture event observed` | baseline | 3045 |
| `shortcut swallowed (modifiers= key=` | keyboard hook | 2655 |
| `pop-up refused: ` / `permission prompt denied for ` / `media access denied for ` | CEF gates | 2611, 2608, 2609 |
| `sub-resource blocked by the URL filter: ` | URL filter | 2643 |
| `spki-refused host=` / `spki-mismatch host=` / `certificate error` | TLS pinning | 2620-2633 |
| `google-req url= params=` / `google-resp status= set-cookie=` / `google-cookies origin=` / `oauth-abort url=` | Google-flow logging (privacy-sensitive) | 2627, 2637-2640, 2651 |
| `download refused (allowDownloads = false)` / `rseb-cef-downloads-` | download gate | 2657-2658 |
| `ime: switched lang=` / `ime: not injected on a foreign origin` / `ime: the page refused the insertion` | IME | 2421, 2624, 2632 |
| `WlanSetProfile (reason ` / `joining a Wi-Fi network from the session bar` | Wi-Fi prompt | 3042, 3038 |
| `refused-proxy-interception` / `HTTP_PROXY HTTPS_PROXY ALL_PROXY NO_PROXY ...` | proxy guard | 3707, 3047 |
| `RSEB_HOST_LOG`, `C:\Windows\Temp\rseb-cef-engine.log`, `rseb-cef-host.txt` | CEF log override/paths | 2366, 2337 |

### 2.3 Session audit JSONL (`%ProgramData%\SVA\audit\session-<pid>-<unix>.jsonl`)

Hash-chained JSON lines (tier A, rep2 `logs[1]`):

```
{"seq":N,"prev":"<hex>","hash":"<hex>","payload":"{\"at\":<unix>,\"kind\":\"...\",\"detail\":\"...\",\"reaction\":\"Report\"}"}
```

`kind` vocabulary observed: `NetworkEgress` (`added|removed <ip>:<port> image=<img> pid=<pid>`),
`ForegroundEscape` (`the input desktop left the kiosk desktop and was taken back:
ForeignDesktop { observed: \"Default\", wins: N, violation: None }`),
`SessionSummary` (`controls=22 violations=[ForegroundEscape=2] ended_cleanly=true
recovery_complete=true duration_s=... start_url=... configuration_key_hash=<hex>
anti_debug_rounds=24 mitigations=applied:4 failed:0 identities=[class=ForegroundEscape
window_title=\"?\" window_class=? process=? pid=? count=2]`).
`reaction` observed: `Report` only. Companion files: `service-audit.jsonl` (SYSTEM-only),
`.head` fragments.

### 2.4 Other log surfaces

| Surface | Path / name | Evidence |
|---|---|---|
| CEF engine log | `C:\Windows\Temp\rseb-cef-engine.log`, `rseb-cef-host.txt`, env override `RSEB_HOST_LOG` | `dll:2337,2366` (tier B); file absent while idle (tier A) |
| install logs | `%ProgramData%\SVA\install-log\` (incl. `reporter\`), `legacy-cleanup.log`, `repair-recovery-acl.log`, `defender-exclusion.txt` | live tree (tier A) |
| recovery marker | `%ProgramData%\SVA\recovery-complete.txt` = `<SID> <unix>` | tier A |
| remove-script recovery log | `%ProgramData%\rseb\recover-service.log` (legacy path, 0.7.8 equivalent unverified) | `SVA-remove.ps1`:305 (tier A) |
| report upload marker | sibling `.sent` file next to report JSON | recon-1 |

---

## 3. Patch candidate table

Only `cef\sva_browser_host.dll` is realistically patchable (unpacked Rust, readable strings, full
import table with IAT). The 5 Themida exes = byte-pattern-only, confidence UNKNOWN (payload
encrypted, `.themida` raw size 0).

| # | Target | What to patch | Effect (hepi goal) | Confidence |
|---|---|---|---|---|
| 1 | `sva_browser_host.dll` | call site of `SetWindowDisplayAffinity` (tracer string `SetWindowDisplayAffinity(hwnd=0x` `dll:3003`; import-name string `dll:5169`; log `"capture protection applied"` `dll:2416`) | disable `WDA_EXCLUDEFROMCAPTURE` → exam window capturable (screenshots/screen-share work) | **STATIC** — function imported, called, result logged in same module |
| 2 | `sva_browser_host.dll` | UIA gate: `SetWindowSubclass` call (`"SetWindowSubclass(hwnd=0x"` `dll:3018`, import `dll:5112`) + `"UI Automation denial installed"` `dll:2416` + `crates\rseb-win\src\uia.rs` events `dll:3093-3097` | remove UI Automation denial → accessibility/UIA tooling (and anything reading the window via UIA) works | **STATIC** (gate exists); exact patch byte-offset = needs IDA/disasm pass |
| 3 | `sva_browser_host.dll` | foreground re-assert (`"the exam window lost the foreground"` `dll:2352`, `sva::win::focus` events `dll:3092`) | stop forced foreground steal / allow hepi window focus | **INFERRED** — logic exists, call topology not traced |
| 4 | `sva_browser_host.dll` | desktop checks: `OpenInputDesktop`/`GetThreadDesktop`/`EnumDesktopWindows`/`CloseDesktop` (`dll:5172,5173,5189,5124`; tracers `dll:3009,3004`) | weaken kiosk-desktop detection (ForegroundEscape take-back) | **STATIC** (imports exist); guard is service-owned per `"the service owns the lockdown"` → patching host may only reduce host-side reporting, service still enforces (**INFERRED** limit) |
| 5 | `sva_browser_host.dll` | Wi-Fi join: `WlanSetProfile`/`WlanConnect` (tracer `"WlanSetProfile (reason "` `dll:3042`, import `dll:5150`, prompt `rseb_wifi_prompt` `dll:3032`) | prevent/disable exam Wi-Fi auto-join from session bar | **STATIC** |
| 6 | `sva_browser_host.dll` | process lockdown strings/imports: `SetSecurityInfo(process DACL)` `dll:3029`, `SetProcessMitigationPolicy` `dll:5127`, `ProcessImageLoadPolicy`/`ProcessExtensionPointDisablePolicy` `dll:3029` | loosen host process protections (so hepi can open/inject into it) | **STATIC** existence; runtime effect on the *service-applied* mitigations **INFERRED** |
| 7 | `sva_browser_host.dll` | `TerminateProcess` import (`dll:5121`) | host-side kill path (likely used by `sva::proc` when host does the closing) | **INFERRED** — `sva::proc` kill log appears in runtime.log, module split unproven |
| 8 | `sva-browser-host.exe` (Chromium bootstrap) | not Themida; `chrome_elf.dll` imports (`pe:212`), `CreateProcessAsUserW` present (`exe strings:8126`) | possible spawn-path patch (agent→host) | **UNKNOWN** — needs disasm |
| 9 | 5 Themida exes (service/runtime/agent/launcher/reset) | byte-pattern only; payload in `.boot`, `.themida` raw=0 | any service/runtime-side behavior (lockdown owner, egress watcher, pipe server) | **UNKNOWN** — Themida; not viable without unpacking |

Non-patch alternative (cheaper, config-driven): the whole enforcement set is server-delivered
config (`source=sva-server`, rep2) whose key schema is fully readable in the dll (`dll:2312`, §4) —
`filter`, `clipboard_block`, `allow_downloads`, `allow_devtools`, `prohibited_images`,
`allowed_displays`, `deny_remote_session` etc. can be flipped **server-side** without touching
binaries. This is the low-risk integration path for hepi.

Note on integrity: SVA verifies its own files (`"the files of SVA match the signed list"` rep2,
`WinVerifyTrust` imported by every binary `pe:21,54,96,137,179,335`) — binary patches will trip
`file-integrity` refusal (`dll:3707`) unless the check itself is patched/disabled. Plan patches as a
set, not singly.

---

## 4. Policy registry dump + interpretation

### 4.1 Live registry (tier A, 2026-12-14)

| Key | Value | Note |
|---|---|---|
| `HKLM\SOFTWARE\SVA\Install\InstallDir` | `C:\Program Files\SVA` | |
| `HKLM\SOFTWARE\SVA\Install\Version` | `0.7.8` | |
| `HKLM\SOFTWARE\SVA\Install\ImeLang` | *(empty)* | default IME `off` (§1 #10) |
| `HKLM\SOFTWARE\SVA\Report\Url` | Google Apps Script endpoint | token-bearing; pattern documented in recon-1, values not re-published here |
| `HKLM\SOFTWARE\SVA\Report\Token` | *(live secret)* | treat as sensitive |
| `HKLM\SOFTWARE\SVA\Report\Folder` | Drive folder id | |
| `HKLM\SOFTWARE\SVA\Policy` | **ABSENT** | runtime: `"no machine policy (HKLM\SOFTWARE\SVA\Policy): the configuration alone decides"` (rep2) |
| `HKCU\SOFTWARE\SVA` | **ABSENT** | `reg query` error, tier A |
| env `REPORT_URL` / `REPORT_TOKEN` / `REPORT_FOLDER` | present in host dll as env names (`dll:3073`) | alternate channel for the same endpoint |

### 4.2 De-facto policy schema (config keys, tier B `dll:2312` — server-delivered, not registry)

Full key list extracted from the dll (serde field-name block):

```
browser_exam_key, domain, verify_cookies, pki_mode, pki_pins, start_url,
window_title, window_width, window_height, allow_termination, isolated_clipboard,
allow_downloads, allow_devtools, filter, accessibility, quit_url, quit_confirm,
quit_password_hash, ignore_quit_password, configuration_key_hash,
browser_exam_key_hash, key_delivery, status_bar, clipboard_block,
prohibited_images, deny_remote_session, allowed_displays, allow_sticky_keys,
show_clock, show_network, show_power, show_audio, show_keyboard_layout,
show_quit, show_navigation, battery_low, battery_critical
```

Value enums: `filter` ∈ {`Off`,`Audit`,`Enforce`} (`dll:2606`), filter action ∈
{`deny`,`narrator-only`,`allow`} (`dll:2312`), reaction ∈ {`Report`,`Lock`,`SessionAbort`}
(`dll:2649`). Runtime intake line proves which are live per session:
`configuration intake complete ... window=(None, None) key_delivery=true filter_active=false
allow_quit=true` (rep2).

### 4.3 Other registry reads compiled into the host (tier B, `dll:3050,3047,3049`)

- `SOFTWARE\Microsoft\Cryptography\MachineGuid` (`dll:3057-3058`) — machine identity;
- `SOFTWARE\Microsoft\Windows Defender\Real-Time Protection\DisableRealtimeMonitoring` and
  `SOFTWARE\Policies\Microsoft\Windows Defender\Real-Time Protection` — SVA *checks whether Defender
  real-time protection was disabled* (attestation input; INFERRED — strings sit with `c1.bin`,
  `attest-secret.dpapi`, attestation files);
- `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` (+ WOW64432) — ARP enumeration
  (`DisplayName/DisplayVersion/InstallLocation` `dll:3051`);
- `...\Component Based Servicing\RebootPending`, `...\WindowsUpdate\Auto Update\RebootRequired`,
  `Session Manager\PendingFileRenameOperations` — reboot-state checks (`dll:3049`);
- Security Center AV provider `SOFTWARE\Microsoft\Security Center\Provider\Av` + `ProductName`
  (`dll:3047-3048`) — AV presence check;
- proxy env/keys `HTTP_PROXY/HTTPS_PROXY/ALL_PROXY/NO_PROXY` (+lowercase) (`dll:3047`) — matches
  runtime log `"proxy state observed; the client connects directly regardless"` (rep2).

Interpretation: `HKLM\SOFTWARE\SVA\Policy` is an *optional machine override layer* the runtime looks
for and gracefully skips when absent; the real policy source in 0.7.8 is the **sva-server
configuration** (`base=https://tool.ptudev.net`, `source=sva-server`, rep2). hepi policy integration
should target the server config schema (§4.2), not the registry.

---

## 5. Delta vs `SVA-RECON.md`

| Recon-1 statement | Now | Evidence |
|---|---|---|
| §4 "Lock screen / LockWorkStation — no evidence … lockdown nature UNKNOWN" | **ANSWERED**: service-owned lockdown = kiosk desktop take-back + refused-app killing + process mitigations (`applied:4 failed:0`); no LockWorkStation even in unpacked dll | rep2 `the service owns the lockdown`, `dll:2387,3029,5127` |
| §4 "Window-level closing / whitelist UNKNOWN" | partial: host closes **its own** window (`exam window closing; ending the message loop` `dll:2610`); other apps are terminated at **process** level (`sva::proc`), not window level | `dll:2610`, rep2 |
| §3 "SVA-specific classes UNKNOWN" | **ANSWERED**: `RsebExamWindow`, `rseb_status_bar`, `rseb_wifi_prompt` | `dll:2414,3010,3032` |
| §3 "Exact kiosk desktop name UNKNOWN" | STILL-UNKNOWN, but now proven to be runtime-created & detected by enumeration (not a constant) | `dll:3074,3009` |
| §2.2 "`runtime.log` on-disk path UNKNOWN" | **ANSWERED (INFERRED)**: `%LOCALAPPDATA%\SVA\runtime.log` (+`.pending`), deleted after report embed; live search = 0 hits | `dll:3027,3050`, report `logs[0].name` |
| §4 clipboard "no evidence either way" | **ANSWERED**: JS shim `SafeExamBrowser.clipboard` + config keys; zero Win32 clipboard APIs in host | `dll:2500,2312`, `pe:331-367` |
| §5.6 "Pipe names UNKNOWN" | STILL-UNKNOWN; roles now named: **agent link** (pipe, os error 232) and **service link** (attestation/restore ack) | dump:50-52 |
| §5.3 `ImeLang` "behavior UNKNOWN" | **ANSWERED**: built-in IME language select (jp/zh/off), env override `SVA_IME_LANG` | `dll:2421-2422` |
| §6 #7 "reaction values other than Report?" | **ANSWERED**: enum `Report\|Lock\|SessionAbort`; filter `Off\|Audit\|Enforce` | `dll:2649,2606` |
| §6 #9 launcher elevation | STILL-UNKNOWN; new: `ShellExecuteW`+`WTSQueryUserToken` imports, **no** scheduled task exists live | `pe:131,143`, `schtasks` |
| §6 #11 session jsonl writer | STILL-UNKNOWN; new: runtime embeds it (`logs[1]`), `.head` fragment + obf names in host dll | rep2, `dll:3043,2973` |
| §4 "capture protection" not mentioned | **NEW**: capture protection EXISTS — `SetWindowDisplayAffinity`/`WDA_EXCLUDEFROMCAPTURE` with apply/clear/re-assert logs | `dll:3003,3004,2416,2354` |
| §5.1 "Themida on everything Rust" | refined: 5 exes Themida; **`sva_browser_host.exe` is NOT** (Chromium, `chrome_elf.dll` imports); `sva_browser_host.dll` fully unpacked | `pe` sections/imports |
| §5.5 crate names leak | expanded: full module map of `rseb-browser-host` + `rseb-win` sources (cef_window, ime, statusbar, uia, input_lang, protection, wifi, audio, capture, focus, signature, processes) | `dll:2568-2594,3084-3106` |
| §2.3 `reporter\sva-service.exe` purpose UNKNOWN | INFERRED: byte-identical copy uploaded with install report | live SHA256 match, `dll:3070,3073` |

New surfaces not in recon-1 at all: CEF logs `C:\Windows\Temp\rseb-cef-engine.log` / `rseb-cef-host.txt`
(+`RSEB_HOST_LOG`), UIA gate, Wi-Fi join prompt (`WlanSetProfile`), Google-flow request logging
(`google-req/resp`, privacy-sensitive for log_cleaner), URL filter + SPKI pinning messages,
`shortcut swallowed` keyboard hook, report env vars `REPORT_*`, Defender/reboot/AV registry checks.

Remaining live-observation list for T6 (all read-only): parent PIDs, kiosk desktop name, pipe
object names, launcher elevation hop, `runtime.log` real path, session-jsonl writer identity.
