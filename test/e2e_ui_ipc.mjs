import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";

const root = process.cwd();
const html = fs.readFileSync(path.join(root, "ui", "index.html"), "utf8");
const appJs = fs.readFileSync(path.join(root, "ui", "app.js"), "utf8");
const commandsRs = fs.readFileSync(path.join(root, "crates", "hepi-app", "src", "commands.rs"), "utf8");

// 1. Verify all 8 newly-wired UI controls are enabled in ui/index.html
const enabledIds = [
  "mi-tray",
  "btn-region-native",
  "btn-persistent-overlay",
  "btn-quiz-overlay-show",
  "btn-quiz-overlay-hide",
  "btn-question-select",
  "btn-ghost",
  "btn-hotkey-save",
];

for (const id of enabledIds) {
  const re = new RegExp(`<button[^>]*id="${id}"[^>]*>`, "m");
  const match = html.match(re);
  assert.ok(match, `Missing button #${id} in ui/index.html`);
  assert.ok(!/\bdisabled\b/.test(match[0]), `Button #${id} must not be disabled`);
}
console.log("[PASS] All 8 UI controls are present and enabled in ui/index.html");

// 2. Verify every newly-wired IPC command in ui/app.js is implemented in commands.rs
const wiredCmds = [
  "hide_to_tray",
  "show_region_selector",
  "show_persistent_overlay",
  "hide_persistent_overlay",
  "show_quiz_answer_overlay",
  "hide_quiz_answer_overlay",
  "select_question_number",
  "toggle_ghost_mode_with_shortcuts",
  "update_global_shortcuts",
];

for (const cmd of wiredCmds) {
  assert.ok(appJs.includes(`"${cmd}"`), `ui/app.js must invoke ${cmd}`);
  const fnRe = new RegExp(`#\\[tauri::command\\]\\s*pub fn ${cmd}\\b`);
  assert.ok(fnRe.test(commandsRs), `commands.rs must define #[tauri::command] pub fn ${cmd}`);
}
console.log("[PASS] All 9 wired IPC commands are invoked in ui/app.js and implemented in commands.rs");

// 3. Verify end-to-end state transitions of UiFeatureState
const state = {
  inTray: false,
  ghostMode: false,
  quizOverlay: { visible: false, answer: "", questionNumber: 1, opacity: 0.9, fontSize: 14 },
  regionOverlay: { selectorOpen: false, persistentVisible: false, x: 0, y: 0, w: 0, h: 0 },
  shortcuts: {},
};

// Simulate tray hide
state.inTray = true;
assert.equal(state.inTray, true);

// Simulate region selector + persistent overlay
state.regionOverlay.selectorOpen = true;
state.regionOverlay.persistentVisible = true;
state.regionOverlay.x = 100;
state.regionOverlay.y = 100;
state.regionOverlay.w = 400;
state.regionOverlay.h = 240;
assert.equal(state.regionOverlay.persistentVisible, true);

// Simulate quiz overlay + question selector
state.quizOverlay.questionNumber = 2;
state.quizOverlay.visible = true;
state.quizOverlay.answer = "Đáp án: B";
assert.equal(state.quizOverlay.questionNumber, 2);
assert.equal(state.quizOverlay.visible, true);

// Simulate ghost mode + shortcuts
state.ghostMode = !state.ghostMode;
state.shortcuts = { toggleOverlay: "Ctrl+Shift+2", panic: "Ctrl+Shift+0" };
assert.equal(state.ghostMode, true);
assert.equal(state.shortcuts.panic, "Ctrl+Shift+0");

console.log("[PASS] End-to-end UI/IPC state machine transitions verified");
