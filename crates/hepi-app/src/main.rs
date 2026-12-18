#![cfg(windows)]
#![windows_subsystem = "windows"]

mod commands;
mod companion;
mod gpt_web;
#[allow(dead_code)]
mod pipe;
mod runtime;
mod selftest;
mod window_guard;

use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizOverlayState {
    pub visible: bool,
    pub answer: String,
    pub question_number: u32,
    pub opacity: f64,
    pub font_size: f64,
    pub custom_position: bool,
    pub x: i32,
    pub y: i32,
}

impl Default for QuizOverlayState {
    fn default() -> Self {
        Self {
            visible: false,
            answer: String::new(),
            question_number: 1,
            opacity: 0.9,
            font_size: 14.0,
            custom_position: false,
            x: 80,
            y: 80,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionOverlayState {
    pub selector_open: bool,
    pub persistent_visible: bool,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UiFeatureState {
    pub in_tray: bool,
    pub ghost_mode: bool,
    pub ghost_input_mode: bool,
    pub quiz_overlay: QuizOverlayState,
    pub region_overlay: RegionOverlayState,
    pub shortcuts: std::collections::BTreeMap<String, String>,
}

pub struct AppState {
    pub settings: Arc<Mutex<hepi_core::settings::Settings>>,  // Arc for shared mutable access across threads
    pub receipt: Mutex<Option<hepi_core::entitlement::Receipt>>,
    pub monitor: Mutex<bool>,
    pub ui_features: Mutex<UiFeatureState>,
}

fn main() {
    // `--selftest`: chạy headless, in JSON, thoát (không mở cửa sổ).
    if selftest::maybe_run_cli() {
        return;
    }
    if let Err(e) = runtime::boot() {
        eprintln!("[Boot] {} fatal", e.code());
        std::process::exit(1);
    }
}
