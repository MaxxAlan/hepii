# SVA T5 — Notes: engine/IPC adaptation vs design

Scope: implementation of `docs/SVA-DESIGN.md` §3 (engine table) + §4 (IPC plan)
+ §5 (native patch stance). Each entry records an interpretation where design
wording needed a concrete decision. Citations: `[T3 §x]` = SVA-DESIGN section,
`[T1 §x]` = SVA-RECON section, `[T4 §x]` = SVA-T4-NOTES, `[Rn]` / `[§n]` =
app-flow.

## 1. IPC target resolution reads settings from disk, commands keep no State

Design §4 says `seb_status`/`seb_apply_now` bodies "dispatch on resolved
target" but the existing commands take **no** `State<AppState>` argument, and
the back-compat requirement is *"same signatures"*. Decision: add a private
`ipc_target()` that reads `settings.json` via `runtime::settings_path()` +
`Settings::load_or_default` + `EnvTarget::resolve` — disk is the source of
truth because `apply_settings` writes synchronously (T2 `commands.rs:43-63`).

Consequences:
- Old command signatures are literally unchanged; all five new/old command
  pairs are plain fns ⇒ unit-testable **without a window** (acceptance item 3
  covered by `settings_env_target_roundtrips_through_ipc`: temp `APPDATA` +
  written `envTarget` → `env_status()["target"]`).
- `resolve()` prints one `[Env]` line per call in auto mode (stdout only —
  `log.rs` is `println!`, no file). Deliberately **no cache** in the IPC path:
  simpler code, and detection stays fresh per call. The 4 s UI poll cost is
  one line of stdout (R9 format intact; no frequency rule exists).

## 2. `monitor_loop` re-resolves target only when `settings.env_target` changes

The runtime loop runs every 1 s; calling `EnvTarget::resolve(None)` there would
print `[Env] …` once per second and redo registry+snapshot evidence each cycle
(design §1.4 does not require per-cycle re-detection). Decision: cache
`(stored, resolved)` in the loop and re-resolve only when the stored
`env_target` changes (i.e. live `apply_settings`). Trade-off: auto-detection
change *while hepi runs* (SVA installed mid-run) is picked up on restart or
next settings change — registry evidence is install-state, not session-state,
so this matches `EnvTarget::detect()` semantics [T1 §2.3].

## 3. `patch_enforcement` SVA process group = session roles only (design §3 #6
does not name roles)

`apply_now_sva()` iterates `sva::running()` skipping `Role::Service` and
`Role::Reset`. Basis: the termination evidence `sva::proc: refused application
terminated` comes from **runtime.log** (session module) [T1 §4, §151]; Service
is session 0/AUTO_START (survives sessions — same reasoning as §3 #10) and
Reset is a one-shot SYSTEM CLI. Mirrors SEB `apply_now` skipping `Browser`
(module not loaded there). If T6 observes the service doing terminations too,
add it back — recorded here as the open point.

Result contract (R5, never fake): `Ok(true)` = patched ≥1; `Err(E::Unsupported)`
= processes present but every `inject::remote_addr` resolution failed (Themida
shrunken import table [T1 §0, design §5 row 1]); `Err(E::NoTarget)` = no
session processes; `Err(E::Access)` = OpenProcess privilege failure (§8).
Only export/IAT resolution is attempted — **no byte-pattern collection** in
this task (design §5 explicit deferral). IL half (`patch_belongs_to_seb`) and
the `ShowWindow` filter (#6c) are never called under SVA.

## 4. `apply_body` takes engine fns as parameters (`Engines` struct)

Design §6.1 row `env_apply_now_reports_unsupported_not_false` wants the SVA
dispatch tested without touching live processes. Decision: `apply_body(target,
Engines)` where `Engines::real(target)` is what the commands pass; tests pass
stubs — the 3 IL fns are **panic stubs**, proving the SVA branch never calls
them (guard at dispatch), and `patch_enforcement` is stubbed across
`Ok(true)/Ok(false)/Err(*)` to assert `true | "E_*"` and never `false`.

SEB branch keeps legacy booleans **including `false`** — the T5 scope sentence
scopes "never fake success/false" to SVA (`For SVA: … never fake`), and old
names must keep "same behavior" (zero-regression SEB path). Design §4's
"never false" wording is therefore applied to the SVA branch only.

## 5. `monitor_cmd!` loops guard on target every cycle, always spawn

Under SVA the log/clipboard/lockscreen reconcile loops must be no-ops
(design §3 #11, R4). Decision: the loop body checks `ipc_target()` each cycle
(cheap file read) and skips `$reconcile()` under SVA, instead of refusing to
start — so a live target switch flips engines on/off without restarting the
monitor. One neutral line (`monitor start=… target=sva result=E_UNSUPPORTED`)
is logged at start under SVA (§2 vocabulary, R9). `start_*` still returns
`Ok(())` — status codes are surfaced via `env_apply_now` per design.

## 6. Desktop discovery: `env_desktop_of` added, `seb_desktop_of` delegates

Design §3 #1 renames `seb_desktop_of()` → `env_desktop_of()`. Kept the old
name as a one-line delegate (back-compat, nothing else calls it now);
`runtime.rs` uses the new name. `switch_to_env_desktop` needed no target
dispatch: its body (`desktop_of_pid(primary_pid)` → `switch_to`) is already
generic and the session it reads was tracked under the resolved target's names.

## 7. `log_cleaner`: `default_dir_for(target)` guards at dispatch

`default_dir()` stays byte-identical (SEB path, existing tests untouched);
new `default_dir_for(EnvTarget)` returns `default_dir()` for `Seb` and `None`
for `Sva` (runtime.log dir UNKNOWN [T1 §6.4] — no invented constant, R10) ⇒
existing graceful `E_NO_TARGET` path. Callers dispatched: `scan_and_clean_*`,
`get_*_log_directory`, `env_status.logDir`, `on_session_end` (would otherwise
scrub SEB logs while on the SVA target), `selftest`. MARKERS untouched.
Design §6.1 row `log_cleaner_seb_markers_unchanged` implemented as **new**
tests — the file had no pre-existing tests despite the design wording
("existing rewrite() tests green"); assertions cover marker set, rewrite
idempotence + line-ending preservation, and dir dispatch.

## 8. `state::load_with` (T4 §4 note): no caller exists yet

`state::load/save` have **no production caller** (crash-recovery persistence
is not wired anywhere in `crates/`) — there is nothing for T5 to switch from
`load()` to `load_with(settings.env_target)`. Noted so the wiring task (when
it happens) uses `load_with(resolved)` per T4 §4.

## 9. selftest + UI (design §4, task item 4)

- `selftest::run()` resolves the target: adds `target` + `svaProcesses`
  (keeping `sebProcesses`), engines under SVA report the three
  `E_UNSUPPORTED` strings + native enforcement result, `logClean` dir is
  target-dispatched, and `verify_patches(target)` returns
  `{"…": "E_UNSUPPORTED"}` per check under SVA instead of IL metadata
  lookups (IL pipeline untouched/dead [T2 §2]).
- UI copy refresh stays out of scope per design §4. Minimal honesty addition
  only: a `Target` row (`#st-target`) in the status panel fed from the new
  additive `target` key — under SVA the existing `runtime`/`browser` rows then
  show SVA processes and `logDir` shows `—` (null), which is now truthful.

## 10. Neutral log / vocabulary touched

- `runtime.rs:227` `SEB session ended; resetting verifier state` →
  `session ended; resetting verifier state` (identical wording T4 gave
  `process_monitor`, §2/R9).
- New logs are neutral one-liners: `[Env] engine=… target=sva
  result=E_UNSUPPORTED`, `[Env] monitor start=… target=sva result=E_UNSUPPORTED`.
- Existing `seb_*` identifiers (commands, settings keys, module names like
  `SebLogCleaner`) stay as back-compat aliases per design §1/§4; no renames.

## 11. Untouched per scope

`hepi-uninstall` / `hepi-sidekick` (no compile need), `il_patch.rs`,
`dotnet.rs` metadata half, `wda_bypass`, `network_guard`, `app_identity`,
window-guard logic (doc-only change, design §3 #8), companion spawn logic
(design §3 #9 — only the desktop-discovery call it consumes was renamed).
