//! §5.1 — thứ tự khởi động cố định, không đảo.

use std::sync::{Arc, Mutex};

use hepi_core::env::EnvTarget;
use hepi_core::{desktop, log, process_monitor, settings, state, util, E, Res};
use tauri::Emitter;

use crate::pipe;
use crate::commands;
use crate::AppState;

fn cli_flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

pub fn boot() -> Res<()> {
    // 1. CLI
    if cli_flag("--identity-uninstall") {
        let _ = hepi_core::app_identity::reset();
        return Ok(());
    }
    log::line("ArchiveGuard", "pre-tauri archive check");

    // 1b. Companion: gắn luồng chính vào desktop đích TRƯỚC khi Tauri dựng cửa sổ.
    //     (SetThreadDesktop chỉ hợp lệ khi luồng chưa tạo cửa sổ nào.)
    let companion = crate::companion::is_companion();
    if companion {
        match crate::companion::desktop_arg() {
            Some(d) => {
                if let Err(e) = desktop::attach_thread_to(&d) {
                    log::err("Companion", e, "cannot attach to desktop");
                }
            }
            None => {
                log::line("Companion", "no --desktop given, staying on current desktop");
            }
        }
    }

    // 2. single instance (companion được miễn: nó là tiến trình phụ của host)
    if !companion && pipe::already_running() {
        log::line("SingleInstance", "duplicate launch routed to existing instance");
        return Ok(());
    }

    // 3. settings
    let cfg = settings::Settings::load_or_default(
        std::fs::read_to_string(settings_path()).ok().as_deref(),
    );

    // 4. diagnostics
    let session = hepi_core::diagnostics::start_session(env!("CARGO_PKG_VERSION")).ok();

    // 5..8 qua Tauri
    let app_state = AppState {
        settings: Arc::new(Mutex::new(cfg.clone())),  // Wrap in Arc for shared mutable access
        receipt: Mutex::new(None),
        monitor: Mutex::new(false),
        ui_features: Mutex::new(crate::UiFeatureState::default()),
    };

    let settings_for_monitor = Arc::clone(&app_state.settings);
    // T9 (#2) — autostart theo settings đã lưu: áp mỗi boot (§5.1 #3), settings
    // là nguồn sự thật — không phán đoán trạng thái registry.
    let autostart_at_boot = cfg.launch_at_startup;

    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::check_admin_status,
            commands::restart_as_admin,
            commands::get_settings,
            commands::apply_settings,
            commands::get_engine_status,
            commands::bypass_wda_now,
            commands::start_wda_monitor,
            commands::stop_wda_monitor,
            commands::get_detected_programs,
            commands::set_selected_programs,
            commands::start_kiosk_monitor,
            commands::stop_kiosk_monitor,
            commands::env_status,
            commands::seb_status,
            commands::env_apply_now,
            commands::seb_apply_now,
            commands::switch_to_env_desktop,
            commands::switch_to_seb_desktop,
            commands::switch_to_default_desktop,
            commands::desktop_switch_eligible,
            commands::start_log_filter_monitor,
            commands::stop_log_filter_monitor,
            commands::start_clipboard_bypass_monitor,
            commands::stop_clipboard_bypass_monitor,
            commands::start_lockscreen_bypass_monitor,
            commands::stop_lockscreen_bypass_monitor,
            commands::start_patch_enforcement_monitor,
            commands::stop_patch_enforcement_monitor,
            commands::scan_and_clean_env_logs,
            commands::scan_and_clean_seb_logs,
            commands::get_env_log_directory,
            commands::get_seb_log_directory,
            commands::start_env_log_cleaner_monitor,
            commands::stop_env_log_cleaner_monitor,
            commands::get_env_log_cleaner_status,
            commands::start_seb_log_cleaner_monitor,
            commands::stop_seb_log_cleaner_monitor,
            commands::get_seb_log_cleaner_status,
            commands::enable_network_guard,
            commands::disable_network_guard,
            commands::apply_app_identity,
            commands::reset_app_identity,
            commands::get_app_identity_state,
            commands::launcher_get_scopes,
            commands::launcher_rebuild,
            commands::launch_app,
            commands::capture_region,
            commands::trigger_emergency_exit,
            commands::restore_lockdowns,
            commands::run_self_check,
            commands::set_window_guard,
            // ---- T9: lifecycle + settings-backed setters (#2/#43/#45/#48) ----
            commands::apply_lifecycle_settings,
            commands::set_kiosk_allow_switch_desktop,
            commands::set_content_protection,
            commands::set_topmost_keeper_enabled,
            // ---- T9: trạng thái monitor (#16/#20/#21/#22/#23/#31) ------------
            commands::get_log_filter_monitor_status,
            commands::get_clipboard_bypass_monitor_status,
            commands::get_lockscreen_bypass_monitor_status,
            commands::get_wda_monitor_status,
            commands::get_kiosk_monitor_status,
            commands::get_patch_enforcement_monitor_status,
            // ---- T9: cửa sổ (#15/#32/#49/#50/#80) ----------------------------
            commands::get_click_through_snapshot,
            commands::set_user_click_through,
            commands::toggle_click_through,
            commands::set_window_virtually_hidden,
            commands::hide_from_task_switcher,
            // ---- T9: nhận diện tiến trình + shortcut + audio (#24/#27/#46/#47/#64)
            commands::get_program_detection_state,
            commands::set_program_detection_state,
            commands::get_rust_shortcuts,
            commands::set_sidekick_active,
            commands::start_system_audio_capture,
            // ---- T9: E_UNSUPPORTED trung thực (#3/#7/#25/#26/#33/#34/#35/#39/
            // #41/#44/#51/#52/#53/#54/#57/#62/#66/#81/#83) ---------------------
            commands::capture_persistent_region,
            commands::close_region_selector,
            commands::get_quiz_answer_overlay_state,
            commands::get_quiz_answer_overlay_window_position,
            commands::hide_persistent_overlay,
            commands::hide_quiz_answer_overlay,
            commands::hide_to_tray,
            commands::reset_quiz_answer_overlay_position,
            commands::select_question_number,
            commands::set_ghost_input_mode,
            commands::show_from_tray,
            commands::show_persistent_overlay,
            commands::show_quiz_answer_overlay,
            commands::show_region_selector,
            commands::start_key_hold_capture,
            commands::start_quiz_answer_overlay_reposition,
            commands::start_typing_text,
            commands::toggle_ghost_mode_with_shortcuts,
            commands::update_global_shortcuts,
            commands::quiz_ask,
            commands::quiz_ai_status,
            commands::quiz_open_chatgpt,
            commands::quiz_close_chatgpt,
            commands::quiz_chatgpt_login,
            commands::quiz_open_gemini,
            commands::quiz_close_gemini,
            commands::quiz_gemini_login,
            commands::check_update,
            commands::install_update,
            commands::capture_screen,
            commands::capture_rect,
            commands::capture_preview,
            commands::chatgpt_send_screenshot,
            commands::quiz_ask_chatgpt,
            commands::quiz_ask_image,
            commands::screen_size,
            commands::open_ai_response_window,
            commands::sync_help_overlay,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            // 6. hotkeys
            desktop::install_hook().ok();
            // 6b. tự vệ cửa sổ: môi trường đích (SEB/SVA) gửi WM_CLOSE đóng
            //     cửa sổ của tiến trình lạ — guard dùng chung cả hai target.
            let guard_handle = app.handle().clone();
            crate::window_guard::install(&guard_handle);
            // 6c. T9 (#2) — đồng bộ autostart với settings đã lưu (§5.1 #3):
            //     settings là nguồn sự thật; fail ⇒ một dòng log trung thực,
            //     không báo thành công.
            {
                use tauri_plugin_autostart::ManagerExt;
                let synced = if autostart_at_boot {
                    handle.autolaunch().enable()
                } else {
                    handle.autolaunch().disable()
                };
                if synced.is_err() {
                    log::line("Autostart", "boot sync with settings failed");
                }
            }
            // 7. monitor — pass Arc for live config updates
            std::thread::spawn(move || monitor_loop(handle, settings_for_monitor, session));
            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|_| E::Unsupported)?;
    Ok(())
}

pub fn settings_path() -> std::path::PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(base)
        .join("com.easyapp.hepi")
        .join("settings.json")
}

fn monitor_loop(app: tauri::AppHandle, cfg: Arc<Mutex<settings::Settings>>, _session: Option<hepi_core::diagnostics::SessionMarker>) {
    let mut ended = false;
    // Desktop đích đang dùng + pid companion đã spawn (0 = chưa spawn).
    let mut companion_desktop = String::new();
    let mut companion_pid = 0u32;
    // Target đã phân giải (design §1.2): resolve CHỈ khi `settings.env_target`
    // đổi — `resolve()` in một dòng log (R9), gọi mỗi chu kỳ (1 giây) là spam.
    let init = match cfg.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    };
    let mut resolved_stored = init.env_target;
    let mut resolved = EnvTarget::resolve(resolved_stored);
    // T14 — dọn log định kỳ khi phiên đang chạy: timer đặt lại mỗi phiên mới,
    // `skip_logged` đảm bảo dir None (SVA) chỉ in MỘT dòng trung tính.
    let mut clean_at: Option<std::time::Instant> = None;
    let mut clean_skip_logged = false;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(
            process_monitor::cycle_ms() as u64,
        ));
        // Re-read settings on every iteration to respect real-time UI changes
        let cfg_current = match cfg.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => {
                log::err("Monitor", E::State, "settings lock poisoned, using last known");
                poisoned.into_inner().clone()
            }
        };
        if cfg_current.env_target != resolved_stored {
            resolved_stored = cfg_current.env_target;
            resolved = EnvTarget::resolve(resolved_stored);
        }

        if !cfg_current.seb_kiosk_bypass {
            continue;
        }
        // Tập nạp vào tick (design §1.4, T4 §6): danh sách mặc định của target
        // ⇒ `session_names` (SVA thêm alias match, loại service); danh sách riêng
        // của người dùng ⇒ giữ nguyên. SEB mặc định ⇒ trùng tập cũ (zero regression).
        let default_names: Vec<String> = resolved
            .exe_set()
            .iter()
            .map(|n| (*n).to_string())
            .collect();
        let names = if cfg_current.target_processes.is_empty()
            || cfg_current.target_processes == default_names
        {
            process_monitor::session_names(resolved)
        } else {
            cfg_current.target_processes.clone()
        };
        let session_end = process_monitor::tick(&names);
        // T9 (#24/#46): đồng bộ state nhận diện tiến trình mỗi chu kỳ — nguồn
        // sự thật là phát hiện thật của process monitor, không phải phán đoán
        // của frontend (R8); `get_program_detection_state` đọc đúng state này.
        let active = !session_end && process_monitor::current().is_some();
        let program = if active {
            process_monitor::find_by_names(&names)
                .into_iter()
                .next()
                .map(|(_, exe)| exe)
        } else {
            None
        };
        commands::sync_program_detection(active, program);
        if session_end && !ended {
            ended = true;
            companion_pid = 0;
            companion_desktop.clear();
            clean_at = None;
            clean_skip_logged = false;
            on_session_end(&app, &cfg_current, resolved);
        } else if !session_end {
            ended = false;
            if let Some(s) = process_monitor::current() {
                // --- Companion UI trên desktop đích ---
                // Môi trường đích tạo desktop riêng rồi switch sang ⇒ cửa sổ
                // trên 'Default' không hiển thị. Spawn UI phụ lên desktop đã
                // discovery (tên không hardcode — design §3 #1).
                // Companion KHÔNG spawn tiếp (tránh vòng lặp).
                // T9 (#58/#69): chỉ khi kiosk monitor đang chạy; stop ⇒ dọn
                // companion đang spawn (dừng thật, không để tiến trình mồ côi).
                if !crate::companion::is_companion() {
                    if !commands::kiosk_monitor_running() {
                        if companion_pid != 0 {
                            let _ = std::process::Command::new("taskkill")
                                .args(["/F", "/PID", &companion_pid.to_string()])
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null())
                                .spawn();
                            companion_pid = 0;
                            companion_desktop.clear();
                        }
                    } else if let Some(d) = desktop::env_desktop_of(&s.pids) {
                        if d != companion_desktop {
                            if companion_pid != 0 {
                                let _ = std::process::Command::new("taskkill")
                                    .args(["/F", "/PID", &companion_pid.to_string()])
                                    .stdout(std::process::Stdio::null())
                                    .stderr(std::process::Stdio::null())
                                    .spawn();
                            }
                            companion_desktop = d.clone();
                            companion_pid = crate::companion::spawn_companion(&d).unwrap_or(0);
                        }
                    }
                }

                // T9 (#58/#69): tự chuyển desktop cũng nằm trong kiosk monitor —
                // stop ⇒ không còn switch (trước đây stop chỉ rollback, vòng
                // lặp vẫn chạy — PARITY #69).
                if cfg_current.seb_desktop_switch && commands::kiosk_monitor_running() {
                    // Discovery đã generic: `desktop_of_pid(primary_pid)` —
                    // đúng cả với SVA, tên desktop không hardcode (design §3 #2).
                    if let Ok(d) = desktop::desktop_of_pid(s.primary_pid) {
                        let _ = desktop::switch_to(&d);
                    }
                }
                // Companion chỉ mang UI: KHÔNG patch, KHÔNG đổi desktop
                // (host đã làm) — tránh hai tiến trình tranh engine.
                if !crate::companion::is_companion() {
                    // --- T14: dọn log định kỳ khi phiên đang chạy ---
                    // Chu kỳ theo `TUNING.log_cleaner_cycle_ms`, gated
                    // `cfg.seb_log_cleaner`; dir + phạm vi theo target — SVA
                    // dọn `%LOCALAPPDATA%\SVA` nhưng chỉ file `runtime.log*`
                    // (T13, T12 §1 #4 — data SVA nguyên vẹn); không có dir ⇒
                    // bỏ qua với MỘT dòng log trung tính, không dọn nhầm log
                    // SEB (design §3 #7). R4: mỗi lượt chạy lại vô hại; dọn
                    // 1 lần khi session hết giữ nguyên trong `on_session_end`.
                    if clean_at.is_none() {
                        clean_at = Some(std::time::Instant::now());
                    }
                    if cfg_current.seb_log_cleaner
                        && clean_at.is_some_and(|t| {
                            t.elapsed()
                                >= std::time::Duration::from_millis(
                                    settings::TUNING.log_cleaner_cycle_ms,
                                )
                        })
                    {
                        clean_at = Some(std::time::Instant::now());
                        match hepi_core::log_cleaner::default_dir_for(resolved) {
                            Some(d) => {
                                let _ = hepi_core::log_cleaner::clean_dir_for(resolved, &d);
                                clean_skip_logged = false;
                            }
                            None => {
                                if !clean_skip_logged {
                                    log::line(
                                        "LogCleaner",
                                        "periodic clean skipped: no log dir for target",
                                    );
                                    clean_skip_logged = true;
                                }
                            }
                        }
                    }
                    // Dispatch theo target (design §3 bảng): SVA không có
                    // engine IL (#3/#4/#5) — guard, không gọi; nửa native của
                    // #6 chạy thật (§5 — export/IAT, không pattern).
                    match resolved {
                        EnvTarget::Seb => {
                            if cfg_current.seb_log_filter {
                                let _ = hepi_core::log_filter::apply_now();
                            }
                            if cfg_current.seb_clipboard_bypass {
                                let _ = hepi_core::clipboard_bypass::apply_now();
                            }
                            if cfg_current.seb_lockscreen_bypass {
                                let _ = hepi_core::lockscreen_bypass::apply_now();
                            }
                            // T9 (#61/#72): enforcement nằm trong patch
                            // monitor — stop ⇒ ngưng áp ở chu kỳ kế tiếp.
                            if cfg_current.seb_patch_enforcement
                                && commands::patch_enforcement_monitor_running()
                            {
                                let _ = hepi_core::patch_enforcement::apply_now();
                            }
                        }
                        EnvTarget::Sva => {
                            if cfg_current.seb_patch_enforcement
                                && commands::patch_enforcement_monitor_running()
                            {
                                let _ = hepi_core::patch_enforcement::apply_now_sva();
                            }
                        }
                    }
                }
            }
        }
    }
}

fn on_session_end(app: &tauri::AppHandle, cfg: &settings::Settings, resolved: EnvTarget) {
    log::line("Kiosk", "session ended; resetting verifier state");
    hepi_core::patch::rollback_all();
    hepi_core::network_guard::teardown();
    desktop::remove_hook();
    let _ = desktop::switch_to_default();
    state::clear();
    if cfg.seb_log_cleaner {
        // SVA: `%LOCALAPPDATA%\SVA` (INFERRED T12 §1 #4) — `runtime.log` thường
        // đã bị SVA xoá sau khi nhúng vào report ⇒ dọn remnant chủ yếu no-op;
        // không có dir ⇒ bỏ qua. Phạm vi vẫn `runtime.log*` — không dọn nhầm
        // data SVA hay log SEB (T13, design §3 #7).
        if let Some(d) = hepi_core::log_cleaner::default_dir_for(resolved) {
            let _ = hepi_core::log_cleaner::clean_dir_for(resolved, &d);
        }
    }
    let _ = app.emit("session-ended", ());
    let _ = util::is_admin();
    let _: Arc<()> = Arc::new(());
}
