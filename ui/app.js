/* Hepi frontend — clone LEGACY-UI.md §1–§5 (T10). Gọi IPC Tauri 2, không bundler.
 *
 * CỐ Ý KHÁC — GIỮ NGUYÊN (LEGACY-UI §6.4 + T10 §3; chi tiết docs/T10-REPORT.md):
 *  1. Panel "ChatGPT web" + quiz_ask / quiz_ask_image / capture_preview /
 *     btn-send-chatgpt / btn-ask-gpt-web (T16 quiz_ask_chatgpt) / chatgpt_* /
 *     check_update / install_update — đặc sản rebuild, VẮNG trong 85 lệnh
 *     legacy (user-mandated, T15/T16).
 *  2. Copy tiếng Việt toàn bộ (lang="vi") — legacy base strings tiếng Anh + i18n.
 *  3. 3 nhóm Quiz/Private/Status giữ nguyên (đóng thành tab theo G-02 — grouping
 *     khác legacy 1 cột nhưng đánh số 1/2/3 giữ).
 *  4. Palette base GitHub dark + brand "Hepi"/v0.0.1 (§6.4) — chỉ THÊM token
 *     --status-* theo §2.6 cho trạng thái.
 *  5. Polling 4s giữ (legacy event-driven; rebuild chỉ emit 2 event thật).
 *
 * QUY TẮC INVOLVE: mọi invoke("...") phải nằm trong generate_handler! của
 * runtime.rs (grep-verify trong T10-REPORT). Lệnh E_UNSUPPORTED chỉ xuất hiện
 * dưới dạng nút DISABLED + tag "không hỗ trợ" — không bấm được, không giả thành
 * công. Lệnh CHƯA đăng ký → nút disabled + tag "chưa có lệnh" (không invoke).
 */
const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;
const win = window.__TAURI__?.window?.getCurrentWindow?.();

function $(id) {
  return document.getElementById(id);
}

function text(id, value) {
  const el = $(id);
  if (el) el.textContent = value;
}

function show(id, value) {
  const el = $(id);
  if (el)
    el.textContent =
      typeof value === "string" ? value : JSON.stringify(value, null, 2);
}

function badge(id, ok, okText, badText) {
  const el = $(id);
  if (!el) return;
  el.textContent = ok ? okText : badText;
  el.classList.toggle("ok", !!ok);
  el.classList.toggle("warn", !ok);
}

/* ---------- Toast kiểu sonner (LEGACY-UI §4.2) — plain JS, không thêm lib ---------- */

function toast(kind, msg, ms = 3200) {
  const box = $("toasts");
  if (!box) return;
  const el = document.createElement("div");
  el.className = "toast " + kind;
  el.textContent = msg;
  box.append(el);
  setTimeout(() => {
    el.classList.add("out");
    setTimeout(() => el.remove(), 320);
  }, ms);
}

/** Lỗi invoke → toast trung thực; E_UNSUPPORTED nói đúng tên (không nuốt). */
function toastErr(err, context) {
  const s = String(err);
  const msg =
    s.includes("E_UNSUPPORTED")
      ? `${context}: không hỗ trợ trong bản rebuild`
      : `${context}: ${s}`;
  toast("error", msg, 4500);
}

/* ---------- Panel 2: toggles (mỗi toggle 1 khoá Settings, camelCase) ---------- */

const TOGGLES = [
  ["sebKioskBypass", "Chặn SEB (kiosk bypass)"],
  ["sebPatchEnforcement", "Né giám sát (patch enforcement)"],
  ["sebLogFilter", "Chặn gửi log SEB"],
  ["sebLogCleaner", "Tự dọn log"],
  ["sebClipboardBypass", "Bypass clipboard"],
  ["sebLockscreenBypass", "Bypass khoá màn hình"],
  ["sebDesktopSwitch", "Tự đổi desktop của SEB"],
  ["contentProtection", "Chặn quay/chụp màn hình"],
  ["wdaBypass", "Bypass WDA tiến trình khác"],
  ["launchAtStartup", "Chạy cùng Windows"],
  ["keepRunningInTray", "Giữ trong tray"],
];

/* T10 §3: khoá nào đi bằng lệnh legacy TÊN ĐÚNG thay vì apply_settings chung
 * (apply_settings/get_settings là đường rebuild — legacy không thấy, GAP-SET-01). */
const TOGGLE_SETTERS = {
  contentProtection: "set_content_protection", // tsv r43
  sebDesktopSwitch: "set_kiosk_allow_switch_desktop", // tsv r45
};

let settings = null;

function renderToggles() {
  const box = $("toggles");
  if (!box) return;
  box.innerHTML = "";
  for (const [key, label] of TOGGLES) {
    const row = document.createElement("label");
    row.className = "toggle";
    const name = document.createElement("span");
    name.textContent = label;
    const input = document.createElement("input");
    input.type = "checkbox";
    input.checked = !!settings?.[key];
    input.addEventListener("change", async () => {
      settings[key] = input.checked;
      try {
        await saveToggle(key);
      } catch (err) {
        settings[key] = !input.checked;
        input.checked = !input.checked;
        toastErr(err, label);
      }
    });
    row.append(name, input);
    box.append(row);
  }
}

/** Lưu 1 toggle bằng đúng lệnh legacy tương ứng (xem TOGGLE_SETTERS / lifecycle). */
async function saveToggle(key) {
  if (!invoke || !settings) return;
  if (key === "launchAtStartup" || key === "keepRunningInTray") {
    // tsv r2: apply_lifecycle_settings {settings:{launchAtStartup,keepRunningInTray}}
    await invoke("apply_lifecycle_settings", {
      settings: {
        launchAtStartup: !!settings.launchAtStartup,
        keepRunningInTray: !!settings.keepRunningInTray,
      },
    });
    toast("success", "Đã áp cấu hình khởi động");
    return;
  }
  const setter = TOGGLE_SETTERS[key];
  if (setter) {
    const r = await invoke(setter, { enabled: !!settings[key] });
    const applied = r && typeof r === "object" ? r.applied : true;
    if (applied === false) {
      toast("error", `${setter}: lệnh chạy nhưng chưa áp lên cửa sổ (applied=false)`);
    } else {
      toast("success", "Đã lưu: " + key);
    }
    return;
  }
  await invoke("apply_settings", { patch: settings });
  toast("success", "Đã lưu cấu hình");
}

/* ---------- T14: monitor dọn log định kỳ (dùng TÊN LEGACY seb_*, §6.2) ---------- */

async function syncLogCleanerMonitor(on) {
  if (!invoke) return;
  try {
    await invoke(
      on ? "start_seb_log_cleaner_monitor" : "stop_seb_log_cleaner_monitor"
    );
  } catch (err) {
    text("st-logcleaner", String(err));
    toastErr(err, "Monitor dọn log");
    return;
  }
  refreshLogCleanerStatus();
}

async function refreshLogCleanerStatus() {
  if (!invoke) return;
  try {
    const s = await invoke("get_seb_log_cleaner_status");
    const target = s.target || "?";
    text(
      "st-logcleaner",
      s.running
        ? `đang chạy · ${Math.round((s.intervalMs || 0) / 1000)}s · target ${target}`
        : `dừng · target ${target}`
    );
  } catch {
    text("st-logcleaner", "lỗi");
  }
}

/* ---------- §3.8: monitor theo cơ chế (start/stop/get_*_monitor_status, T9) ---------- */

const MONITORS = [
  ["wda", "WDA tiến trình khác", "get_wda_monitor_status", "start_wda_monitor", "stop_wda_monitor"],
  ["kiosk", "Kiosk / tự đổi desktop", "get_kiosk_monitor_status", "start_kiosk_monitor", "stop_kiosk_monitor"],
  ["logFilter", "Chặn gửi log", "get_log_filter_monitor_status", "start_log_filter_monitor", "stop_log_filter_monitor"],
  ["clipboard", "Bypass clipboard", "get_clipboard_bypass_monitor_status", "start_clipboard_bypass_monitor", "stop_clipboard_bypass_monitor"],
  ["lockscreen", "Bypass khoá màn hình", "get_lockscreen_bypass_monitor_status", "start_lockscreen_bypass_monitor", "stop_lockscreen_bypass_monitor"],
  ["patch", "Né giám sát (patch)", "get_patch_enforcement_monitor_status", "start_patch_enforcement_monitor", "stop_patch_enforcement_monitor"],
];
const monState = {};

function renderMonitors() {
  const box = $("monitors");
  if (!box) return;
  box.innerHTML = "";
  for (const [key, label] of MONITORS) {
    const row = document.createElement("div");
    row.className = "mon-row";
    const name = document.createElement("span");
    name.textContent = label;
    const state = document.createElement("span");
    state.className = "mon-state";
    state.id = "mon-state-" + key;
    state.textContent = "—";
    const btn = document.createElement("button");
    btn.className = "ghost tiny";
    btn.dataset.mon = key;
    btn.textContent = "Bắt đầu";
    btn.addEventListener("click", async () => {
      const m = MONITORS.find((x) => x[0] === key);
      btn.disabled = true;
      try {
        await invoke(monState[key] ? m[4] : m[3]);
        toast("success", `${monState[key] ? "Dừng" : "Bắt"} monitor: ${label}`);
      } catch (err) {
        toastErr(err, label);
      }
      btn.disabled = false;
      refreshMonitors();
    });
    row.append(name, state, btn);
    box.append(row);
  }
}

async function refreshMonitors() {
  if (!invoke) return;
  await Promise.all(
    MONITORS.map(async ([key, label, getCmd]) => {
      const st = $("mon-state-" + key);
      const btn = document.querySelector(`button[data-mon="${key}"]`);
      try {
        const s = await invoke(getCmd);
        monState[key] = !!s.running;
        if (st) {
          st.textContent = s.running
            ? `chạy · ${Math.round((s.intervalMs || 0) / 1000)}s · cờ ${
                s.enabled ? "bật" : "tắt"
              }`
            : "dừng";
          st.classList.toggle("on", !!s.running);
        }
        if (btn) btn.textContent = s.running ? "Dừng" : "Bắt đầu";
      } catch {
        if (st) st.textContent = "lỗi";
      }
    })
  );
}

/* ---------- Panel 1: Quiz ---------- */

function chatAdd(role, content, label) {
  const box = $("quiz-chat");
  if (!box) return;
  const empty = box.querySelector(".empty");
  if (empty) empty.remove();
  const row = document.createElement("div");
  row.className = "msg " + role;
  const who = document.createElement("span");
  who.className = "who";
  // label: ai trả lời (Gemini mặc định, "ChatGPT" khi quiz_ask_chatgpt).
  who.textContent = label || (role === "user" ? "Bạn" : "Gemini");
  const body = document.createElement("div");
  body.className = "body";
  body.textContent = content;
  row.append(who, body);
  box.append(row);
  box.scrollTop = box.scrollHeight;
}

async function ask() {
  const prompt = ($("quiz-prompt")?.value || "").trim();
  if (!prompt) {
    toast("info", "Cần nhập câu hỏi.");
    return;
  }
  const system = ($("quiz-system")?.value || "").trim();
  const btn = $("btn-ask");
  if (btn) btn.disabled = true;
  chatAdd("user", prompt);
  try {
    let answer;
    if (shotB64) {
      // Có ảnh chụp ⇒ Gemini vision (đọc được đề/đáp án trên màn hình).
      answer = await invoke("quiz_ask_image", {
        prompt,
        imageB64: shotB64,
        system: system || null,
      });
    } else {
      answer = await invoke("quiz_ask", { prompt, system: system || null });
    }
    chatAdd("ai", answer);
  } catch (err) {
    chatAdd("ai", "Lỗi: " + String(err));
    toastErr(err, "Hỏi Gemini");
  } finally {
    if (btn) btn.disabled = false;
    if ($("quiz-prompt")) $("quiz-prompt").value = "";
    refreshStatus();
  }
}

/* ---------- Panel 1: chụp màn hình ---------- */

let shotB64 = null;

/** Bật overlay chọn vùng. Chụp xong trả về chuỗi base64 PNG. */
function pickRegion() {
  return new Promise((resolve) => {
    const picker = $("picker");
    const rect = $("picker-rect");
    if (!picker || !rect) return resolve(null);
    picker.hidden = false;
    let start = null;

    const onMove = (e) => {
      if (!start) return;
      const x = Math.min(start.x, e.clientX);
      const y = Math.min(start.y, e.clientY);
      const w = Math.abs(e.clientX - start.x);
      const h = Math.abs(e.clientY - start.y);
      rect.style.left = x + "px";
      rect.style.top = y + "px";
      rect.style.width = w + "px";
      rect.style.height = h + "px";
    };
    const onUp = async (e) => {
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
      document.removeEventListener("keydown", onKey);
      picker.hidden = true;
      rect.style.width = "0px";
      rect.style.height = "0px";
      const x = Math.min(start.x, e.clientX);
      const y = Math.min(start.y, e.clientY);
      const w = Math.abs(e.clientX - start.x);
      const h = Math.abs(e.clientY - start.y);
      if (w < 8 || h < 8) return resolve(null); // "Region too small" (§3.2)
      try {
        const b64 = await invoke("capture_preview", { x, y, w, h });
        resolve({ b64, x, y, w, h });
      } catch (err) {
        toastErr(err, "Chụp vùng");
        resolve(null);
      }
    };
    const onKey = (e) => {
      if (e.key === "Escape") {
        document.removeEventListener("mousemove", onMove);
        document.removeEventListener("mouseup", onUp);
        document.removeEventListener("keydown", onKey);
        picker.hidden = true;
        rect.style.width = "0px";
        rect.style.height = "0px";
        resolve(null);
      }
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
    document.addEventListener("keydown", onKey);
    document.addEventListener(
      "mousedown",
      (e) => {
        start = { x: e.clientX, y: e.clientY };
      },
      { once: true }
    );
  });
}

async function captureScreen() {
  if (!invoke) return;
  const picked = await pickRegion();
  if (!picked) return;
  shotB64 = picked.b64;
  const img = $("shot-img");
  if (img) img.src = "data:image/png;base64," + picked.b64;
  const box = $("shot-box");
  if (box) box.hidden = false;
  const meta = $("shot-meta");
  if (meta) {
    meta.textContent = `Đã chụp ${picked.w}×${picked.h} tại (${picked.x}, ${picked.y}) — dùng ảnh này khi hỏi Gemini`;
  }
  chatAdd("user", "[đã đính kèm ảnh chụp màn hình]");
  toast("success", "Đã chụp vùng");
}

/* ---------- Panel 1: gửi ảnh lên ChatGPT web (T15 — CỐ Ý KHÁC) ---------- */

const SEND_REASON = {
  no_capture: "chưa có ảnh chụp — bấm Chụp màn hình trước",
  focus_failed: "không focus được cửa sổ ChatGPT",
  E_NO_TARGET: "chưa mở được cửa sổ ChatGPT",
  E_STATE: "ảnh không hợp lệ",
  E_ACCESS: "không ghi được clipboard hoặc không gửi được phím",
  E_TIMEOUT: "hết thời gian chờ cửa sổ ChatGPT",
};

async function sendToChatGPT() {
  if (!invoke) return;
  const btn = $("btn-send-chatgpt");
  if (btn) btn.disabled = true;
  text("send-status", "Đang gửi ảnh lên ChatGPT…");
  try {
    const r = await invoke("chatgpt_send_screenshot", {
      dataUrl: shotB64 ? "data:image/png;base64," + shotB64 : null,
    });
    if (r && r.ok) {
      text(
        "send-status",
        "Đã gửi ảnh lên ChatGPT — đã dán (Ctrl+V) vào cửa sổ ChatGPT."
      );
      toast("success", "Đã gửi ảnh lên ChatGPT");
    } else {
      const reason = (r && r.reason) || "không rõ";
      const msg = "Không gửi được: " + (SEND_REASON[reason] || reason);
      text("send-status", msg);
      toast("error", msg, 4500);
    }
  } catch (err) {
    text("send-status", "Lỗi: " + String(err));
    toastErr(err, "Gửi ChatGPT");
  } finally {
    if (btn) btn.disabled = false;
  }
}

/* ---------- T16: hỏi ChatGPT web 2 click (quiz_ask_chatgpt — CỐ Ý KHÁC) ----------
 * Backend tự mở/focus cửa sổ "chatgpt", inject JS (findComposer → dán prompt →
 * Send enable → click → đợi stream xong), poll rendezvous ≤ ~135 s. Prompt rỗng
 * + useLastCapture=true ⇒ đường ảnh LAST_CAPTURE (T15 clipboard + Ctrl+V).
 * Lỗi backend trả thẳng chuỗi trung thực (not_logged_in / no_composer /
 * timeout / send_failed / paste_failed / busy / no_capture /
 * "eval_unavailable — dùng clipboard path" …) — hiện nguyên, không nuốt,
 * không tự fallback (người dùng tự chọn đường gửi ảnh T15 nếu eval bị chặn). */
async function askGPTWeb() {
  if (!invoke) return;
  const btn = $("btn-ask-gpt-web");
  const prompt = ($("quiz-prompt")?.value || "").trim();
  if (btn) btn.disabled = true;
  text("ask-gpt-status", "Đang hỏi chatgpt.com… (tối đa ~135 giây — đừng đóng cửa sổ)");
  toast("info", "Đang hỏi chatgpt.com…");
  chatAdd("user", prompt || "[hỏi bằng ảnh chụp gần nhất]");
  try {
    const answer = await invoke("quiz_ask_chatgpt", {
      prompt,
      useLastCapture: true,
    });
    chatAdd("ai", answer, "ChatGPT");
    text("ask-gpt-status", "Đã nhận đáp án từ chatgpt.com.");
    toast("success", "GPT đã trả lời");
    refreshStatus(); // badge "đã đăng nhập" (quiz_chatgpt_login) sau ask thành công
  } catch (err) {
    const msg = String(err);
    text("ask-gpt-status", "Lỗi: " + msg);
    chatAdd("ai", "Lỗi: " + msg, "ChatGPT");
    toastErr(err, "Hỏi GPT (web)");
  } finally {
    if (btn) btn.disabled = false;
  }
}

/* ---------- Bảo vệ cửa sổ (§3.8/§3.9) ---------- */

// Trạng thái local + kết quả predicate trả về (R10 — đọc lại style cửa sổ).
// Mặc định theo backend: topmost keeper bật (T9 #48), 2 cái kia tắt.
let topmostOn = true;
let taskHidden = false;
let virtHidden = false;
let virtTimer = null;

function setBtnState(id, label, on) {
  const b = $(id);
  if (b) b.innerHTML = `${label}: <b>${on ? "bật" : "tắt"}</b>`;
}

function renderWinButtons() {
  setBtnState("btn-topmost", "Topmost keeper", topmostOn);
  setBtnState("btn-taskswitch", "Ẩn Alt+Tab", taskHidden);
  setBtnState("btn-virthidden", "Ẩn ảo cửa sổ", virtHidden);
}

async function toggleTopmost() {
  try {
    topmostOn = await invoke("set_topmost_keeper_enabled", {
      enabled: !topmostOn,
    });
    renderWinButtons();
    toast("success", "Topmost keeper: " + (topmostOn ? "bật" : "tắt"));
  } catch (err) {
    toastErr(err, "Topmost keeper");
  }
}

async function toggleTaskSwitch() {
  try {
    const s = await invoke("hide_from_task_switcher", { hide: !taskHidden });
    taskHidden = !!s.hide;
    renderWinButtons();
    if (s.applied === false)
      toast("error", "hide_from_task_switcher: applied=false (style chưa đổi)");
    else toast("success", "Ẩn Alt+Tab: " + (taskHidden ? "bật" : "tắt"));
  } catch (err) {
    toastErr(err, "Ẩn Alt+Tab");
  }
}

/** Ẩn ảo cửa sổ (tsv r50). Bản rebuild KHÔNG có phím tắt khôi phục như legacy
 *  (ghost-nav) ⇒ tự hiện lại sau 20 giây để không kẹt cửa sổ vô hình. */
async function toggleVirtHidden() {
  try {
    const s = await invoke("set_window_virtually_hidden", { hidden: !virtHidden });
    virtHidden = !!s.hidden;
    renderWinButtons();
    if (s.applied === false) {
      toast("error", "set_window_virtually_hidden: applied=false");
      return;
    }
    clearTimeout(virtTimer);
    if (virtHidden) {
      toast("info", "Cửa sổ ẩn 20 giây rồi tự hiện lại (chưa có phím tắt khôi phục)", 5000);
      virtTimer = setTimeout(async () => {
        try {
          await invoke("set_window_virtually_hidden", { hidden: false });
          virtHidden = false;
          renderWinButtons();
        } catch {
          /* trung thực: lần restore lỗi thì để người dùng tự bấm lại */
        }
      }, 20000);
    }
  } catch (err) {
    toastErr(err, "Ẩn ảo cửa sổ");
  }
}

function renderClickThrough(s) {
  if (!s) return;
  setBtnState("btn-click-through", "Bấm xuyên qua", !!s.enabled);
  const note = $("ct-note");
  if (note && s.applied === false && s.enabled) {
    note.textContent = "Yêu cầu bật nhưng cửa sổ chưa áp (applied=false).";
  }
}

async function toggleClickThrough() {
  try {
    const s = await invoke("toggle_click_through");
    renderClickThrough(s);
    if (s.applied === false)
      toast("error", "toggle_click_through: applied=false");
    else
      toast(
        s.enabled ? "info" : "success",
        s.enabled
          ? "Bật bấm xuyên qua — chuột không trúng cửa sổ; Ctrl+Alt+Q để thoát"
          : "Tắt bấm xuyên qua"
      );
  } catch (err) {
    toastErr(err, "Bấm xuyên qua");
  }
}

/* ---------- G-10/G-25: launcher + sidekick ---------- */

async function launcherRebuild() {
  if (!invoke) return;
  try {
    const entries = await invoke("launcher_rebuild");
    show("private-out", entries);
    toast("success", `Đã dựng lại launcher (${(entries || []).length} mục)`);
    const scopes = await invoke("launcher_get_scopes");
    text("launcher-scopes", (scopes || []).join(", ") || "—");
  } catch (err) {
    toastErr(err, "Launcher");
  }
}

async function setSidekick(on) {
  const chk = $("chk-sidekick");
  try {
    await invoke("set_sidekick_active", { active: on });
    toast("success", on ? "Sidekick active — hotkey host đã tạm dừng" : "Sidekick dừng — hotkey đã khôi phục");
  } catch (err) {
    if (chk) chk.checked = !on;
    toastErr(err, "Sidekick");
  }
}

/* ---------- Panel 3: Status ---------- */

async function refreshStatus() {
  if (!invoke) {
    badge("gemini-badge", false, "", "IPC chưa sẵn sàng");
    return;
  }

  // AI
  try {
    const ai = await invoke("quiz_ai_status");
    badge("gemini-badge", ai.geminiKey, "đã có khoá", "thiếu GEMINI_API_KEY");
    text("st-gemini", ai.geminiKey ? "sẵn sàng" : "thiếu khoá");
    text("st-model", ai.geminiModel || "—");
  } catch {
    badge("gemini-badge", false, "", "lỗi");
  }

  // ChatGPT login (cookie phiên trong webview)
  try {
    const cg = await invoke("quiz_chatgpt_login");
    badge("chatgpt-badge", cg.loggedIn, "đã đăng nhập", "chưa đăng nhập");
    text("st-chatgpt", cg.loggedIn ? "đã đăng nhập" : "chưa đăng nhập");
  } catch {
    badge("chatgpt-badge", false, "", "lỗi");
    text("st-chatgpt", "lỗi");
  }

  // SEB
  try {
    const s = await invoke("seb_status");
    const p = s.processes || {};
    const one = (k) =>
      p[k] ? `${p[k].name} (pid ${p[k].pid})` : "không chạy";
    text("st-target", s.target || "—");
    text("st-seb-client", one("client"));
    text("st-seb-runtime", one("runtime"));
    text("st-seb-browser", one("browser"));
    text("st-patched", (s.patchedPids || []).join(", ") || "—");
    text("st-open", String(s.openPatches ?? 0));
    text("st-guard", s.windowGuard ? "bật" : "tắt");
    text("st-logdir", s.logDir || "—");
    text("st-admin", s.admin ? "có" : "không");
    const pill = $("admin-pill");
    if (pill) {
      pill.textContent = s.admin ? "Administrator" : "Chưa nâng quyền";
      pill.classList.toggle("ok", !!s.admin);
      pill.classList.toggle("warn", !s.admin);
    }
    show("status-out", s);
  } catch (err) {
    show("status-out", String(err));
  }

  // Engine
  try {
    const e = await invoke("get_engine_status");
    text("st-live", (e.livePids || []).join(", ") || "—");
    text("st-routes", String(e.routes ?? 0));
    if (!settings) settings = e.settings;
    renderToggles();
  } catch (err) {
    show("status-out", String(err));
  }

  // G-20: nhận diện chương trình (tsv r24/r46)
  try {
    const pd = await invoke("get_program_detection_state");
    text("pd-active", pd.active ? "có" : "không");
    text("pd-program", pd.program || "—");
    text(
      "context-hint",
      "Chương trình đang chạy: " + (pd.active ? pd.program || "có" : "không có")
    );
    text(
      "st-ctx",
      pd.active ? "Phiên: " + (pd.program || "đang chạy") : "Không có phiên"
    );
  } catch {
    /* im lặng — đã có giá trị cũ */
  }
  try {
    const dp = await invoke("get_detected_programs");
    text("pd-programs", (dp || []).join(", ") || "—");
  } catch {
    /* ignore */
  }

  // G-14: snapshot click-through (§3.9)
  try {
    renderClickThrough(await invoke("get_click_through_snapshot"));
  } catch {
    /* ignore */
  }

  // G-15: hotkey editor
  refreshHotkeys();

  // Monitor theo cơ chế + dọn log (§3.8)
  refreshMonitors();
  refreshLogCleanerStatus();
}

/* ---------- G-15: hotkey editor (get_rust_shortcuts / update_global_shortcuts) ---------- */

async function refreshHotkeys() {
  if (!invoke) return;
  try {
    const m = await invoke("get_rust_shortcuts");
    renderHotkeys(m);
  } catch (err) {
    const box = $("hotkey-list");
    if (box) box.innerHTML = "";
    toastErr(err, "Đọc phím tắt");
  }
}

function renderHotkeys(m) {
  const box = $("hotkey-list");
  if (!box) return;
  // Legacy shape [{accelerator, name, status}] (tsv r27); rebuild trả {} (T9 #27).
  let entries = [];
  if (Array.isArray(m)) {
    entries = m;
  } else if (m && typeof m === "object") {
    entries = Object.entries(m).map(([name, accelerator]) => ({
      name,
      accelerator,
    }));
  }
  if (!entries.length) {
    box.innerHTML =
      '<p class="muted empty">get_rust_shortcuts = {} — bản rebuild không đăng ký ' +
      "accelerator legacy nào (T9 #27), không bịa giá trị phím. " +
      "Lưu (update_global_shortcuts) = E_UNSUPPORTED.</p>";
    return;
  }
  box.innerHTML = "";
  for (const it of entries) {
    const row = document.createElement("div");
    row.className = "hotkey-row";
    const name = document.createElement("span");
    name.textContent = it.name || "?";
    const acc = document.createElement("span");
    acc.textContent = it.accelerator || "—";
    const st = document.createElement("span");
    const status = String(it.status || "");
    st.textContent = status || "—";
    st.className = status.includes("disabled") || status.includes("unbound")
      ? "status-unbound"
      : "status-registered";
    row.append(name, acc, st);
    box.append(row);
  }
}

/* ---------- G-27: App identity / AboutMetadata (tsv r1) ---------- */

async function refreshIdentity() {
  if (!invoke) return;
  try {
    const st = await invoke("get_app_identity_state");
    text(
      "id-state",
      st ? `${st.source || "—"} · v${st.version || "?"}` : "chưa áp dụng"
    );
  } catch {
    text("id-state", "lỗi");
  }
}

async function applyIdentity() {
  if (!invoke) return;
  const name = ($("id-name")?.value || "").trim();
  const source = ($("id-source")?.value || "").trim();
  try {
    await invoke("apply_app_identity", {
      request: { source, name, version: "" },
    });
    toast("success", "Đã áp dụng nhận diện app");
    refreshIdentity();
  } catch (err) {
    toastErr(err, "App identity");
  }
}

async function resetIdentity() {
  if (!invoke) return;
  try {
    await invoke("reset_app_identity");
    toast("success", "Đã đặt lại nhận diện app");
    refreshIdentity();
  } catch (err) {
    toastErr(err, "Đặt lại identity");
  }
}

/* ---------- Generic action runner ---------- */

async function run(cmd, outId = "private-out", args = {}) {
  if (!invoke) return;
  try {
    const out = await invoke(cmd, args);
    show(outId, out ?? "ok");
    toast("success", cmd + ": ok");
    refreshStatus();
  } catch (err) {
    show(outId, String(err));
    toastErr(err, cmd);
  }
}

/* ---------- Tabs (G-02 — set_active_tab/get_active_tab CHƯA đăng ký ⇒ local) ---------- */

function switchTab(id) {
  document.querySelectorAll(".tab-content").forEach((sec) => {
    const on = sec.id === id;
    sec.classList.toggle("active", on);
    sec.hidden = !on;
  });
  document.querySelectorAll(".tab").forEach((t) => {
    const on = t.dataset.tab === id;
    t.classList.toggle("active", on);
    t.setAttribute("aria-selected", on ? "true" : "false");
  });
  moveIndicator();
}

function moveIndicator() {
  const ind = $("tab-indicator");
  const active = document.querySelector(".tab.active");
  if (!ind || !active) return;
  ind.style.width = active.offsetWidth + "px";
  ind.style.transform = `translateX(${active.offsetLeft}px)`;
}

function cycleTab(dir) {
  const tabs = [...document.querySelectorAll(".tab")];
  const i = tabs.findIndex((t) => t.classList.contains("active"));
  const next = tabs[(i + dir + tabs.length) % tabs.length];
  if (next) switchTab(next.dataset.tab);
}

/* ---------- Help panel (G-01 — toggle_help_panel CHƯA đăng ký ⇒ local + F1) ---------- */

function toggleHelp() {
  const p = $("help-panel");
  if (!p) return;
  p.hidden = !p.hidden;
}

/* ---------- Theme (G-23 — data-theme light/dark) ---------- */

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme;
  try {
    localStorage.setItem("hepi-theme", theme);
  } catch {
    /* ignore */
  }
  const mi = $("mi-theme");
  if (mi) mi.textContent = "Giao diện: " + (theme === "dark" ? "Tối" : "Sáng");
}

function currentTheme() {
  try {
    return localStorage.getItem("hepi-theme") === "light" ? "light" : "dark";
  } catch {
    return "dark";
  }
}

/* ---------- Wire up ---------- */

$("btn-ask")?.addEventListener("click", ask);
$("btn-capture")?.addEventListener("click", captureScreen);
$("btn-send-chatgpt")?.addEventListener("click", sendToChatGPT);
$("btn-ask-gpt-web")?.addEventListener("click", askGPTWeb);
$("btn-clear-quiz")?.addEventListener("click", () => {
  const box = $("quiz-chat");
  if (!box) return;
  box.innerHTML = '<p class="muted empty">Chưa có câu hỏi nào.</p>';
  shotB64 = null;
  const sb = $("shot-box");
  if (sb) sb.hidden = true;
});
$("btn-open-chatgpt")?.addEventListener("click", () =>
  run("quiz_open_chatgpt").then(refreshStatus)
);
$("btn-close-chatgpt")?.addEventListener("click", () =>
  run("quiz_close_chatgpt").then(refreshStatus)
);
$("btn-refresh-chatgpt")?.addEventListener("click", refreshStatus);

$("btn-apply-now")?.addEventListener("click", () => run("seb_apply_now"));
$("btn-clean-logs")?.addEventListener("click", () => run("scan_and_clean_seb_logs"));
$("btn-seb-desktop")?.addEventListener("click", () =>
  run("switch_to_seb_desktop")
);
$("btn-default-desktop")?.addEventListener("click", () =>
  run("switch_to_default_desktop")
);
$("btn-emergency")?.addEventListener("click", () =>
  run("trigger_emergency_exit")
);

$("btn-refresh-status")?.addEventListener("click", refreshStatus);

async function checkWebLogins() {
  const badge = $("web-login-badge");
  const status = $("web-login-status");
  if (!invoke) return;
  try {
    const [cg, gm] = await Promise.all([
      invoke("quiz_chatgpt_login").catch(() => ({ loggedIn: false })),
      invoke("quiz_gemini_login").catch(() => ({ loggedIn: false })),
    ]);
    const cgOk = !!(cg && cg.loggedIn);
    const gmOk = !!(gm && gm.loggedIn);
    if (badge) {
      badge.textContent = (cgOk && gmOk) ? "sẵn sàng" : (cgOk || gmOk) ? "1/2 ok" : "chưa đăng nhập";
    }
    if (status) {
      status.textContent = `ChatGPT: ${cgOk ? "đã đăng nhập" : "chưa"} · Gemini: ${gmOk ? "đã đăng nhập" : "chưa"}`;
    }
  } catch (e) {
    if (status) status.textContent = String(e);
  }
}

$("btn-login-chatgpt")?.addEventListener("click", () =>
  run("quiz_open_chatgpt").then(checkWebLogins)
);
$("btn-login-gemini")?.addEventListener("click", () =>
  run("quiz_open_gemini").then(checkWebLogins)
);
$("btn-check-web-login")?.addEventListener("click", checkWebLogins);
checkWebLogins();
$("btn-min")?.addEventListener("click", () => win?.minimize());
$("btn-close")?.addEventListener("click", () => win?.close());

$("btn-topmost")?.addEventListener("click", toggleTopmost);
$("btn-taskswitch")?.addEventListener("click", toggleTaskSwitch);
$("btn-virthidden")?.addEventListener("click", toggleVirtHidden);
$("btn-click-through")?.addEventListener("click", toggleClickThrough);

$("btn-launcher-rebuild")?.addEventListener("click", launcherRebuild);
$("chk-sidekick")?.addEventListener("change", (e) =>
  setSidekick(e.target.checked)
);

$("btn-id-apply")?.addEventListener("click", applyIdentity);
$("btn-id-reset")?.addEventListener("click", resetIdentity);
$("btn-restart-admin")?.addEventListener("click", () => run("restart_as_admin"));

/* ---------- Panel 3: updater ---------- */

async function checkUpdate() {
  if (!invoke) return;
  try {
    const u = await invoke("check_update");
    text("st-update", u.available ? `có — v${u.version}` : "không");
    show("status-out", u);
    toast("info", u.available ? `Có bản mới v${u.version}` : "Không có bản mới");
  } catch (err) {
    text("st-update", "lỗi: " + String(err));
    toastErr(err, "Kiểm tra cập nhật");
  }
}

$("btn-check-update")?.addEventListener("click", checkUpdate);
$("btn-install-update")?.addEventListener("click", async () => {
  if (!invoke) return;
  try {
    await invoke("install_update");
    show("status-out", "Đang cài bản cập nhật…");
    toast("info", "Đang cài bản cập nhật…");
  } catch (err) {
    show("status-out", String(err));
    toastErr(err, "Cài bản mới");
  }
});

/* ---------- Tabs / dropdown / theme / help wiring ---------- */

document.querySelectorAll(".tab").forEach((t) =>
  t.addEventListener("click", () => switchTab(t.dataset.tab))
);

const dd = $("btn-dropdown");
const ddMenu = $("dropdown-menu");
dd?.addEventListener("click", (e) => {
  e.stopPropagation();
  if (!ddMenu) return;
  ddMenu.hidden = !ddMenu.hidden;
  dd.setAttribute("aria-expanded", ddMenu.hidden ? "false" : "true");
});
document.addEventListener("click", (e) => {
  if (ddMenu && !ddMenu.hidden && !dd?.contains(e.target)) {
    ddMenu.hidden = true;
    dd?.setAttribute("aria-expanded", "false");
  }
});
$("mi-theme")?.addEventListener("click", () =>
  applyTheme(currentTheme() === "dark" ? "light" : "dark")
);
$("mi-help")?.addEventListener("click", () => {
  if (ddMenu) ddMenu.hidden = true;
  toggleHelp();
});
$("btn-help-toggle")?.addEventListener("click", toggleHelp);

/* ---------- Hotkeys frontend (§5 — chỉ phần có hạ tầng backing) ---------- */

document.addEventListener("keydown", (e) => {
  // F1 — toggleHelp (legacy action `toggleHelp`, log F1)
  if (e.key === "F1") {
    e.preventDefault();
    toggleHelp();
    return;
  }
  // Ctrl+Tab / Ctrl+Shift+Tab — switchTab (legacy action, log Ctrl+Tab)
  if (e.ctrlKey && e.key === "Tab") {
    e.preventDefault();
    cycleTab(e.shiftKey ? -1 : 1);
    return;
  }
  // Ctrl+Enter — submit (legacy action `submit`, log Ctrl+Enter)
  if (e.ctrlKey && e.key === "Enter") {
    if ($("panel-quiz")?.classList.contains("active")) {
      e.preventDefault();
      ask();
    }
    return;
  }
  // Ctrl+Alt+Q — emergencyExit (legacy default; lệnh có thật trong rebuild)
  if (e.ctrlKey && e.altKey && (e.key === "Q" || e.key === "q")) {
    e.preventDefault();
    run("trigger_emergency_exit");
  }
});

/* ---------- Events backend → frontend (§4.1 — chỉ event runtime.rs thật sự emit) ---------- */

listen?.("click-through-state-changed", (e) => renderClickThrough(e?.payload));
listen?.("session-ended", () =>
  toast("info", "Phiên kết thúc — backend đã dọn trạng thái")
);

/* ---------- Boot ---------- */

async function boot() {
  applyTheme(currentTheme());
  if (!invoke) {
    badge("gemini-badge", false, "", "chạy trong Tauri");
    return;
  }
  try {
    settings = await invoke("get_settings");
  } catch {
    settings = {};
  }
  renderToggles();
  renderMonitors();
  renderWinButtons();
  // T14: cờ "Tự dọn log" bật ⇒ monitor định kỳ chạy ngay từ đầu (idempotent).
  if (settings?.sebLogCleaner) syncLogCleanerMonitor(true);
  refreshStatus();
  // §6.2: legacy event-driven; rebuild chỉ emit 2 event ⇒ giữ polling nhẹ.
  setInterval(refreshStatus, 4000);
  refreshIdentity();
  text("st-ver", await appVersion());
  requestAnimationFrame(moveIndicator);
  window.addEventListener("resize", moveIndicator);
}

/** Phiên bản app hiện tại (tauri app API nếu có, fallback theo build). */
async function appVersion() {
  try {
    const v = await window.__TAURI__?.app?.getVersion?.();
    if (v) return "v" + v;
  } catch {
    /* ignore */
  }
  return "v0.0.1";
}

/* ---------- Newly wired UI/UX feature controls ---------- */

let persistentOverlayOn = false;
let ghostModeOn = false;
let currentQuestionNumber = 1;

$("mi-tray")?.addEventListener("click", async () => {
  try {
    await invoke("hide_to_tray");
    const menu = $("dropdown-menu");
    if (menu) menu.hidden = true;
  } catch (e) {
    text("send-status", "Lỗi ẩn tray: " + e);
  }
});

$("btn-region-native")?.addEventListener("click", async () => {
  try {
    const st = await invoke("show_region_selector");
    text("send-status", `Bộ chọn vùng: ${st.selectorOpen ? "đang mở" : "đóng"}`);
  } catch (e) {
    text("send-status", "Lỗi chọn vùng: " + e);
  }
});

$("btn-persistent-overlay")?.addEventListener("click", async () => {
  try {
    const st = persistentOverlayOn
      ? await invoke("hide_persistent_overlay")
      : await invoke("show_persistent_overlay", { x: 100, y: 100, w: 400, h: 240 });
    persistentOverlayOn = !!st.persistentVisible;
    const b = $("btn-persistent-overlay")?.querySelector("b");
    if (b) b.textContent = persistentOverlayOn ? "bật" : "tắt";
  } catch (e) {
    text("send-status", "Lỗi persistent overlay: " + e);
  }
});

$("btn-quiz-overlay-show")?.addEventListener("click", async () => {
  try {
    const lastMsg = [...document.querySelectorAll("#quiz-chat .msg.ai")].pop()?.textContent || "Chưa có đáp án.";
    const st = await invoke("show_quiz_answer_overlay", {
      answer: lastMsg,
      customPosition: false,
      opacity: 0.9,
      fontSize: 14,
    });
    text("quiz-overlay-status", `Overlay đáp án: đang hiện (Câu #${st.questionNumber}).`);
  } catch (e) {
    text("quiz-overlay-status", "Lỗi hiện overlay: " + e);
  }
});

$("btn-quiz-overlay-hide")?.addEventListener("click", async () => {
  try {
    await invoke("hide_quiz_answer_overlay", { clearAnswer: false });
    text("quiz-overlay-status", "Overlay đáp án: đang ẩn.");
  } catch (e) {
    text("quiz-overlay-status", "Lỗi ẩn overlay: " + e);
  }
});

$("btn-question-select")?.addEventListener("click", async () => {
  try {
    currentQuestionNumber = (currentQuestionNumber % 50) + 1;
    const st = await invoke("select_question_number", { number: currentQuestionNumber });
    const b = $("btn-question-select")?.querySelector("b");
    if (b) b.textContent = `#${st.questionNumber}`;
    text("quiz-overlay-status", `Đã chọn câu #${st.questionNumber}.`);
  } catch (e) {
    text("quiz-overlay-status", "Lỗi chọn số câu: " + e);
  }
});

$("btn-ghost")?.addEventListener("click", async () => {
  try {
    ghostModeOn = await invoke("toggle_ghost_mode_with_shortcuts");
    const b = $("btn-ghost")?.querySelector("b");
    if (b) b.textContent = ghostModeOn ? "bật" : "tắt";
  } catch (e) {
    text("ct-note", "Lỗi Ghost mode: " + e);
  }
});

$("btn-hotkey-save")?.addEventListener("click", async () => {
  try {
    const shortcuts = { toggleOverlay: "Ctrl+Shift+2", panic: "Ctrl+Shift+0" };
    await invoke("update_global_shortcuts", { shortcuts });
    text("send-status", "Đã lưu cấu hình phím tắt.");
  } catch (e) {
    text("send-status", "Lỗi lưu phím tắt: " + e);
  }
});

boot();
