# SVA T4 — Notes: design vs code reality

Scope: implementation of `docs/SVA-DESIGN.md` §1–§2 (T4). Nothing here changes
the architecture; each entry records an interpretation or a place where design
wording needed a concrete decision. Citations: `[T3 §x]` = SVA-DESIGN section,
`[T1 §x]` = SVA-RECON section, `[Rn]` / `[§n]` = app-flow.

## 1. `resolve()` added next to `detect()` (T3 §1.1 + §1.2)

T3's suggested API lists `detect()/process_names()/exe_set()`, but §1.2 defines
a resolution *order* that is not plain `detect()`:

- stored `Some` ⇒ use stored;
- stored `None` **and both targets installed** (ambiguous machine) ⇒ `Seb`
  (back-compat bias) + log `[Env] target=? source=auto`;
- else ⇒ `detect()`.

This is implemented as `EnvTarget::resolve(stored)` in `env.rs`; `detect()`
stays the pure evidence read (registry → process fallback per T3 §1.1).
`settings::load_or_default` and `state::load` resolve through `resolve()`.

**"Both installed" was not specified by the design.** Interpretation:
- SVA side = `HKLM\SOFTWARE\SVA\Install` opened [T1 §2.3];
- SEB side = default install dir `%ProgramFiles%\SafeExamBrowser` exists
  (layout `Application/Configuration/Reset/Service` observed live on the T4
  machine; SEB has no HKLM key on this machine — `HKLM\SOFTWARE\SafeExamBrowser`
  and `WOW6432Node` both absent, checked read-only).

This matters for tests: the T4 dev machine has **both** SEB and SVA installed,
so auto-resolution correctly biases to `Seb` here and the three pre-existing
settings tests stay green verbatim as T3 §6.1 requires. On a machine with *no*
SVA (CI) `detect()` returns `Seb` — same result. On an SVA-*only* machine
auto ⇒ `Sva`, and the legacy-migration tests would need an explicit
`envTarget` pin (same "CI has no SVA" assumption T3 §6.1 states).

## 2. `role_of()` lives in `sva.rs`, not `env.rs` (T3 §1.1 rationale)

T3 §1.1 mentions `env.rs` holding "target→knowledge dispatch (`exe_set`,
`role_of`)" but the suggested API omits `role_of`, and `seb3::Role` vs
`sva::Role` are distinct types — one dispatcher cannot return both. Following
T3 §2 ("modeled on `seb3.rs`: … `exe_for()` `running()` `pid_of()`"),
`sva::role_of()` lives in `sva.rs`. `env.rs` keeps `exe_set()`/`process_names()`
dispatch only.

## 3. `process_names()` vs `exe_set()` differ only for SVA (T3 §1.1, §3 #10)

- `exe_set(Sva)` = `sva::DEFAULT_TARGET_EXES` = Runtime/Agent/Browser/Launcher
  (settings default; **service excluded** — session 0, survives sessions) [T1 §1].
- `process_names(Sva)` = `sva::SESSION_MATCH_EXES` = same + hyphen alias
  `sva-browser-host` (match-only defensive alias, never spawn/role) [T1 §1 W310].
- Both equal the SEB 3 list for `Seb`.

## 4. `state::load()` default target (T3 §1.3)

`load()` = `load_with(EnvTarget::resolve(None))` (auto). A persisted file
without `envTarget` counts as `Seb` (back-compat bias) for the mismatch
comparison — old hepi was SEB-only, so discarding its pids on an auto machine
would lose rollback truth for no reason. **Note for T5:** when
`settings.env_target` is `Some(t)`, call `state::load_with(t)` instead.

## 5. Neutral log strings done in T4 (T3 §1.4 said "cosmetic, T5")

T4 task scope explicitly requires it: `process_monitor` now logs
`session ended; resetting verifier state` and `Tracking new session (primary_pid)`
(no "SEB", §2 vocabulary, R9 ASCII one-liners). `hepi-app/src/runtime.rs:227`
still prints `SEB session ended…` — runtime/IPC is T5 scope per task rules.

## 6. `process_monitor::session_names(target)` helper (T3 §1.4)

`tick(names)` stays name-agnostic. The helper converts
`EnvTarget::process_names()` into the `Vec<String>` shape `tick` takes, with the
service-exclusion documented — T5's runtime loop should call it instead of
`cfg_current.target_processes` when the list is default.

## 7. Pre-existing test race fixed in `engine.rs` (test-only)

`cargo test` initially flaked ~2/10: `engine::tests::{start_is_idempotent,
stop_twice_and_drop_are_safe, patch_error_rolls_back}` share the global
`LIVE` counter and ran in parallel (left/right counter mismatches). This race
predates T4 (verified: baseline 18 tests, mechanism identical; my added tests
only changed scheduling). Fix: a module-local mutex serializes those three
tests; production code untouched. Verified 15/15 + 2 full-workspace runs green.

## 8. UNKNOWN-pending items deliberately absent (T3 §2, R10/§0.4)

No constants invented for: `runtime.log` dir [T1 §6.4] (→ `log_cleaner`
`E_NO_TARGET` in T5), 0.7.8 `recover-service.log` equivalent [T1 §2.1],
kiosk desktop name [T1 §6.2] (discovery only), `EXAM_WINDOW_CLASS` [T1 §6.3],
pipe names [T1 §6.8], `primary_pid` rule [T1 §6.1 — provisional rule documented
in `sva.rs` module doc, asserted in T6]. `reports_dir()` is a function (reads
`%LOCALAPPDATA%`) instead of a const for the same reason.

## 9. Tests NOT added here (T3 §6.1 rows belonging to T5)

`env_apply_now_reports_unsupported_not_false` (commands.rs) and
`log_cleaner_seb_markers_unchanged` (log_cleaner.rs) are T5 work; existing
log_cleaner tests already pass unchanged in the T4 run.
