//! T16 — JS payload tự động hoá ChatGPT web (chatgpt.com thuần, không API).
//!
//! Port từ ext LMS `content-chatgpt.js` (READ-ONLY — không sửa ext):
//! - `findComposer`: 16 selector + quét `[contenteditable]/textarea` cuối, lọc
//!   theo độ nhìn thấy (tránh ô search).
//! - Nut Send: `#composer-submit-button` + testid/aria-label fallback, chỉ nhận
//!   khi **enabled** (không `disabled`/`aria-disabled`).
//! - Nhập prompt: React value tracker reset + `execCommand('insertText')` /
//!   `InputEvent` (ProseMirror cần event đúng — nếu không ChatGPT hiện text
//!   nhưng nut Send không enable).
//! - Chờ Send enable → click (fallback `requestSubmit`/Enter) → verify đã gửi
//!   thật → poll stream xong → scrape `responseText` của assistant cuối.
//! - Login wall → lỗi `not_logged_in` trung thực.
//!
//! Rendezvous (eval có kênh trả về — `WebviewWindow::eval_with_callback`):
//! payload kickoff set `window.__hepiiAsk = {state:"pending"}` rồi chạy async;
//! Rust poll `JSON.stringify(window.__hepiiAsk||null)` mỗi [`POLL_INTERVAL_MS`]
//! tới khi `ok`/`error` hoặc hết [`ASK_TIMEOUT_MS`] + [`POLL_SLACK_MS`].
//! Mọi lỗi nói thật — không fake `ok`.

/// Timeout chờ GPT trả lời (bằng ext: 150 s → rút còn 120 s theo task).
pub const ASK_TIMEOUT_MS: u64 = 120_000;
/// Ext: sau 25 s im lặng hoàn toàn (không stream, không node mới) → abort sớm.
pub const EARLY_ABORT_MS: u64 = 25_000;
/// Chu kỳ poll rendezvous từ Rust.
pub const POLL_INTERVAL_MS: u64 = 500;
/// Khoảng thở thêm cho poll (JS còn cả sleep nội bộ trước khi xong).
pub const POLL_SLACK_MS: u64 = 15_000;
/// Timeout đọc kết quả của một lần `eval_with_callback` (webview bận/chết).
pub const EVAL_TIMEOUT_MS: u64 = 10_000;
/// Giá trị kickoff trả về khi payload chạy được.
pub const KICKOFF_MARKER: &str = "__HEPIII_KICKOFF__";
/// Giá trị kickoff khi đã có một ask khác còn đang chạy (chống 2 ask song song).
pub const BUSY_MARKER: &str = "__HEPIII_BUSY__";
/// Lỗi.eval bị chặn / không đọc được kết quả — caller (UI) tự chọn đường
/// clipboard+SendInput; command này KHÔNG tự fallback âm thầm.
pub const EVAL_UNAVAILABLE: &str = "eval_unavailable — dùng clipboard path";
/// Lỗi: một ask khác đang chạy trong cửa sổ ChatGPT.
pub const BUSY_ERR: &str = "busy — câu hỏi ChatGPT khác đang chạy";

/// 16 selector composer của ext (thứ tự ưu tiên giữ nguyên) + 1 quét fallback
/// trong [`ask_payload`] — sinh mảng JS một chỗ, test assert được từng cái.
pub const COMPOSER_SELECTORS: &[&str] = &[
    "#prompt-textarea",
    "[data-testid=\"prompt-textarea\"]",
    "textarea[name=\"prompt-textarea\"]",
    "div#prompt-textarea[contenteditable=\"true\"]",
    "div.ProseMirror#prompt-textarea",
    "form[data-type=\"unified-composer\"] [contenteditable=\"true\"]",
    "form[data-type=\"unified-composer\"] div.ProseMirror",
    "div[role=\"textbox\"]",
    "div.ProseMirror[contenteditable=\"true\"]",
    "div[contenteditable=\"true\"].ProseMirror",
    "textarea[data-testid=\"chat-input\"]",
    "footer [contenteditable=\"true\"]",
    "main ~ * [contenteditable=\"true\"]",
    "form [contenteditable=\"true\"]",
    "form textarea",
    "div[contenteditable=\"true\"]",
];

/// Chế độ ask: text (dán prompt) hoặc ảnh (ảnh đã đặt clipboard + `Ctrl+V`
/// trước khi payload chạy).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AskMode {
    Text,
    Image,
}

/// Input cho [`ask_body`].
pub struct AskInput<'a> {
    pub mode: AskMode,
    /// Prompt cho chế độ text (chế độ ảnh bỏ qua).
    pub prompt: &'a str,
    /// Data URL ảnh capture (chế độ ảnh — [`AskMode::Text`] bỏ qua).
    pub capture: Option<&'a str>,
}

// ---- Payload builders --------------------------------------------------------

/// Khối helper dùng chung cho cả 2 payload (một chỗ — không nhân bản):
/// `visible` / `findComposer` (16 selector + quét fallback) / `loginWall`.
const HELPERS_JS: &str = r##"  function visible(el) {
    try {
      if (!el) return false;
      if (el.offsetParent !== null) return true;
      var r = el.getBoundingClientRect && el.getBoundingClientRect();
      return !!(r && r.width > 0 && r.height > 0);
    } catch (e) { return false; }
  }
  function findComposer() {
    var SEL = __SEL__;
    for (var i = 0; i < SEL.length; i++) {
      try {
        var els = document.querySelectorAll(SEL[i]);
        for (var j = 0; j < els.length; j++) { if (visible(els[j])) return els[j]; }
      } catch (e) { /* bỏ qua */ }
    }
    var edits = Array.prototype.slice.call(
      document.querySelectorAll('[contenteditable="true"], textarea')
    ).filter(visible);
    return edits[edits.length - 1] || null;
  }
  function loginWall() {
    if (findComposer()) return false;
    var head = ((document.body && document.body.innerText) || '').slice(0, 3000);
    return /log\s?in|sign\s?up|đăng nhập|verify you are human|confirm you are human/i.test(head);
  }
"##;

/// Payload chính: set rendezvous → (đợi trang load) → tìm composer → nhập
/// prompt (text) hoặc chờ Send enable (ảnh) → gửi → đợi stream xong → setState.
/// Trả `KICKOFF_MARKER` (chạy được) hoặc `BUSY_MARKER` (đang có ask khác).
const ASK_TEMPLATE: &str = r##"(function () {
  var MODE = __MODE__;
  var PROMPT = __PROMPT_JSON__;
  var TIMEOUT_MS = __TIMEOUT_MS__;
  var EARLY_MS = __EARLY_MS__;
  var started = Date.now();
  if (window.__hepiiAskRunning && window.__hepiiAskStarted &&
      (started - window.__hepiiAskStarted) < TIMEOUT_MS + 30000) {
    return "__HEPIII_BUSY__";
  }
  window.__hepiiAskRunning = true;
  window.__hepiiAskStarted = started;
  window.__hepiiAsk = { state: "pending" };
  function sleep(ms) { return new Promise(function (r) { setTimeout(r, ms); }); }
__HELPERS__
  function sendBtnCandidate() {
    return document.querySelector('#composer-submit-button')
      || document.querySelector('[data-testid="composer-submit-button"]')
      || document.querySelector('[data-testid="send-button"]')
      || document.querySelector('button[data-testid*="send" i]')
      || document.querySelector('button[aria-label*="Send prompt" i]')
      || document.querySelector('button[aria-label*="Send message" i]')
      || document.querySelector('button[aria-label*="Send" i]')
      || document.querySelector('button[aria-label*="Gửi" i]')
      || document.querySelector('form button[type="submit"]');
  }
  function findSendBtn() {
    var btn = sendBtnCandidate();
    if (!btn || !visible(btn)) return null;
    if (btn.disabled || btn.getAttribute('aria-disabled') === 'true' ||
        btn.getAttribute('data-disabled') === 'true') return null;
    return btn;
  }
  function isStreaming() {
    try {
      var exact = document.querySelector('[data-testid="stop-button"]');
      if (exact && visible(exact)) return true;
      var stopGen = document.querySelector('button[aria-label="Stop generating"]');
      if (stopGen && visible(stopGen)) return true;
      var btns = document.querySelectorAll('button[aria-label]');
      for (var b = 0; b < btns.length; b++) {
        if (!visible(btns[b])) continue;
        var a = btns[b].getAttribute('aria-label') || '';
        if (/\bstop\b/i.test(a) || /dừng/i.test(a)) return true;
      }
    } catch (e) { /* bỏ qua */ }
    return false;
  }
  function assistantNodes() {
    var direct = Array.prototype.slice.call(
      document.querySelectorAll('[data-message-author-role="assistant"]'));
    if (direct.length) return direct;
    return Array.prototype.slice.call(document.querySelectorAll(
      'article [data-message-author-role="assistant"], div.agent-turn, main article'));
  }
  function getLastAssistantText() {
    var nodes = assistantNodes();
    if (nodes.length) {
      var last = nodes[nodes.length - 1];
      var t = ((last.innerText || last.textContent) || '').trim();
      if (t) return t;
    }
    try {
      var arts = Array.prototype.slice.call(document.querySelectorAll('main article'));
      if (arts.length) {
        var t2 = ((arts[arts.length - 1].innerText || '') || '').trim();
        if (t2.length > 5) return t2;
      }
    } catch (e) { /* bỏ qua */ }
    return '';
  }
  function userCount() {
    try { return document.querySelectorAll('[data-message-author-role="user"]').length; }
    catch (e) { return 0; }
  }
  function mainLen() {
    try { return ((document.querySelector('main') || {}).innerText || '').length; }
    catch (e) { return 0; }
  }
  function composerText(el) {
    try {
      var tag = (el.tagName || '').toLowerCase();
      if (tag === 'textarea' || tag === 'input') return el.value || '';
      return el.innerText || el.textContent || '';
    } catch (e) { return ''; }
  }
  function hasAttachment(el) {
    try {
      return !!el.querySelector('img, figure, [data-testid*="attachment" i], [aria-label*="Remove" i]');
    } catch (e) { return false; }
  }
  function setState(o) { window.__hepiiAsk = o; window.__hepiiAskRunning = false; }
  async function setPrompt(el, text) {
    el.scrollIntoView({ block: 'center' });
    el.focus();
    await sleep(200);
    try { document.execCommand && document.execCommand('selectAll', false, null); }
    catch (e) { /* bỏ qua */ }
    var tag = (el.tagName || '').toLowerCase();
    if (tag === 'textarea' || tag === 'input') {
      try {
        var proto = tag === 'textarea' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        try {
          if (el._valueTracker) el._valueTracker.setValue('');
        } catch (e) { /* bỏ qua */ }
        var desc = Object.getOwnPropertyDescriptor(proto, 'value');
        if (desc && desc.set) desc.set.call(el, text);
        else el.value = text;
      } catch (e) { el.value = text; }
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
    } else {
      el.focus();
      try {
        var range = document.createRange();
        range.selectNodeContents(el);
        var sel = window.getSelection();
        sel.removeAllRanges();
        sel.addRange(range);
      } catch (e) { /* bỏ qua */ }
      var ok = false;
      try {
        el.dispatchEvent(new InputEvent('beforeinput', {
          bubbles: true, cancelable: true, inputType: 'insertText', data: text }));
      } catch (e) { /* bỏ qua */ }
      try { ok = document.execCommand('insertText', false, text); } catch (e) { ok = false; }
      var cur = (composerText(el) || '').length;
      if (!ok || cur < Math.min(50, text.length)) {
        try {
          el.innerHTML = '';
          var p = document.createElement('p');
          p.textContent = text;
          el.appendChild(p);
          try {
            var range2 = document.createRange();
            range2.selectNodeContents(el);
            range2.collapse(false);
            var sel2 = window.getSelection();
            sel2.removeAllRanges();
            sel2.addRange(range2);
          } catch (e2) { /* bỏ qua */ }
          el.dispatchEvent(new InputEvent('input', { bubbles: true }));
        } catch (e) { /* bỏ qua */ }
      }
    }
    await sleep(600);
    for (var i = 0; i < 10; i++) { if (findSendBtn()) break; await sleep(500); }
  }
  async function submitPrompt(composer) {
    for (var i = 0; i < 20; i++) {
      var btn = findSendBtn();
      if (btn) { btn.click(); return 'button'; }
      await sleep(300);
    }
    try {
      var form = composer.closest && composer.closest('form');
      if (form && form.requestSubmit) {
        var tmp = sendBtnCandidate();
        if (tmp) form.requestSubmit(tmp); else form.requestSubmit();
        await sleep(1500);
        if (!composerText(composer).trim() || isStreaming() || userCount() > 0) return 'form-submit';
      }
    } catch (e) { /* bỏ qua */ }
    try {
      composer.focus();
      var opts = { key: 'Enter', code: 'Enter', keyCode: 13, which: 13,
                   bubbles: true, cancelable: true };
      composer.dispatchEvent(new KeyboardEvent('keydown', opts));
      composer.dispatchEvent(new KeyboardEvent('keypress', opts));
      composer.dispatchEvent(new KeyboardEvent('keyup', opts));
    } catch (e) { /* bỏ qua */ }
    await sleep(1500);
    return 'enter';
  }
  async function waitForAnswer(baseCount, baseMain, baseUsers, timeoutMs) {
    var t0 = Date.now();
    var lastText = '', stable = 0;
    var everSawActivity = false;
    var lim = timeoutMs || 150000;
    while (Date.now() - t0 < lim) {
      await sleep(1000);
      if (loginWall()) throw new Error('NOT_LOGGED_IN');
      var c = assistantNodes().length;
      var txt = getLastAssistantText();
      var streaming = isStreaming();
      var usersNow = userCount();
      if (streaming || c > baseCount || usersNow > baseUsers ||
          mainLen() > baseMain + 50) everSawActivity = true;
      if (!everSawActivity && Date.now() - t0 > EARLY_MS) {
        throw new Error('TIMEOUT_NO_RESPONSE');
      }
      if (txt === lastText && txt.length > 5 && !streaming) stable++;
      else if (txt !== lastText) stable = 0;
      lastText = txt;
      var grew = c > baseCount || mainLen() > baseMain + 50;
      if (txt.length > 5 && stable >= 2 && !streaming && grew) return txt;
      if (txt.length > 5 && stable >= 1 && !streaming && c > baseCount) {
        await sleep(2500);
        var t2 = getLastAssistantText();
        if (t2 === txt) return txt;
        lastText = t2; stable = 0;
      }
    }
    if (lastText && lastText.length > 5) return lastText;
    throw new Error('TIMEOUT_WAIT_GPT');
  }
  (async function () {
    try {
      for (var w = 0; w < 40; w++) {
        if (document.readyState === 'complete' && document.body &&
            document.body.innerText.length > 0) break;
        await sleep(500);
      }
      var composer = findComposer();
      if (!composer) {
        if (loginWall()) { setState({ state: 'error', error: 'not_logged_in' }); return; }
        setState({ state: 'error', error: 'no_composer',
                   detail: ((document.body && document.body.innerText) || '').slice(0, 150) });
        return;
      }
      var baseCount = assistantNodes().length;
      var baseMain = mainLen();
      var usersBase = userCount();
      if (MODE === 'text') {
        await setPrompt(composer, PROMPT);
        var pasted = (composerText(composer) || '').length;
        if (pasted < Math.min(50, PROMPT.length)) {
          setState({ state: 'error', error: 'paste_failed',
                     detail: 'only ' + pasted + '/' + PROMPT.length + ' chars' });
          return;
        }
      } else {
        var ready = false;
        for (var k = 0; k < 20; k++) {
          if (findSendBtn()) { ready = true; break; }
          await sleep(500);
        }
        if (!ready) {
          setState({ state: 'error', error: 'paste_failed',
                     detail: 'send never enabled after image paste' });
          return;
        }
      }
      var how = await submitPrompt(composer);
      await sleep(2000);
      if (MODE === 'text') {
        var still = (composerText(composer) || '').length;
        if (still > PROMPT.length * 0.8 && userCount() <= usersBase && !isStreaming()) {
          setState({ state: 'error', error: 'send_failed',
                     detail: 'method ' + how + ', composer still ' + still + ' chars' });
          return;
        }
      } else {
        if (userCount() <= usersBase && !isStreaming() && hasAttachment(composer)) {
          setState({ state: 'error', error: 'send_failed',
                     detail: 'method ' + how + ', attachment still present' });
          return;
        }
      }
      var answer = await waitForAnswer(baseCount, baseMain, usersBase, TIMEOUT_MS);
      setState({ state: 'ok', text: answer });
    } catch (e) {
      var m = (e && e.message) || String(e);
      var code = m === 'NOT_LOGGED_IN' ? 'not_logged_in'
        : (m === 'TIMEOUT_WAIT_GPT' || m === 'TIMEOUT_NO_RESPONSE') ? 'timeout'
        : 'gpt_fail';
      setState({ state: 'error', error: code, detail: m });
    }
  })();
  return "__HEPIII_KICKOFF__";
})();
"##;

/// Payload nhẹ cho đường ảnh: chỉ tìm + focus composer (để `Ctrl+V` của T15
/// rơi đúng vào ô nhập) rồi trả `{composer, loginWall, url}`.
const FOCUS_TEMPLATE: &str = r##"(function () {
__HELPERS__
  var el = findComposer();
  var wall = loginWall();
  if (el) { try { el.focus(); el.scrollIntoView({ block: 'center' }); } catch (e) {} }
  return JSON.stringify({ composer: !!el, loginWall: wall, url: location.href });
})();
"##;

/// Mảng JS từ danh sách selector — chuỗi đơn (selector kép `"` giữ nguyên ⇒
/// test assert substring được).
fn js_str_array(list: &[&str]) -> String {
    let items: Vec<String> = list
        .iter()
        .map(|s| format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")))
        .collect();
    format!("[{}]", items.join(", "))
}

fn fill_template(tpl: &str, mode: Option<AskMode>, prompt: &str) -> String {
    tpl.replace("__HELPERS__", HELPERS_JS)
        .replace("__SEL__", &js_str_array(COMPOSER_SELECTORS))
        .replace("__TIMEOUT_MS__", &ASK_TIMEOUT_MS.to_string())
        .replace("__EARLY_MS__", &EARLY_ABORT_MS.to_string())
        .replace(
            "__MODE__",
            match mode {
                Some(AskMode::Image) => "'image'",
                _ => "'text'",
            },
        )
        // Prompt JSON lắp CUỐI — tránh replacements sau đó đụng dữ liệu người dùng.
        .replace(
            "__PROMPT_JSON__",
            &serde_json::to_string(prompt).unwrap_or_else(|_| "null".to_string()),
        )
}

/// Payload kickoff (rendezvous): set `window.__hepiiAsk` rồi chạy automation
/// async. Kết quả đồng bộ của script là marker (kickoff/busy).
pub fn ask_payload(mode: AskMode, prompt: &str) -> String {
    fill_template(ASK_TEMPLATE, Some(mode), prompt)
}

/// Payload focus composer cho đường ảnh (T15 paste).
pub fn focus_payload() -> String {
    fill_template(FOCUS_TEMPLATE, None, "")
}

/// Biểu thức poll rendezvous — eval đọc kết quả này định kỳ.
pub fn poll_payload() -> &'static str {
    "JSON.stringify(window.__hepiiAsk||null)"
}

// ---- Parse kết quả eval ------------------------------------------------------

/// Giải mã kết quả eval: WebView2 `ResultAsJson` bọc thêm 1 lớp chuỗi JSON
/// (`JSON.stringify(...)` → `"\"{...}\""`). Thử 2 lớp — lớp trong không phải
/// JSON (marker/busy là chuỗi thường) ⇒ giữ nguyên lớp ngoài; rác ⇒ `None`.
pub fn decode_result(raw: &str) -> Option<serde_json::Value> {
    let v: serde_json::Value = serde_json::from_str(raw).ok()?;
    match v {
        serde_json::Value::String(s) => Some(serde_json::from_str(&s)
            .unwrap_or(serde_json::Value::String(s))),
        other => Some(other),
    }
}

/// Trạng thái rendezvous đọc từ `window.__hepiiAsk`.
#[derive(Debug, PartialEq, Eq)]
pub enum AskState {
    /// Chưa xong — tiếp tục poll.
    Pending,
    /// Xong — text câu trả lời.
    Done(String),
    /// Lỗi trang trả về: mã + chi tiết (nếu có).
    Failed { code: String, detail: Option<String> },
    /// Đọc không được trạng thái — coi như eval hỏng.
    Unknown,
}

/// Parse một kết quả poll thành [`AskState`].
pub fn parse_state(raw: &str) -> AskState {
    let Some(v) = decode_result(raw) else {
        return AskState::Unknown;
    };
    if v.is_null() {
        // Chưa set / vừa bị reset (đổi trang) — giữ chờ tới hạn.
        return AskState::Pending;
    }
    let state = v.get("state").and_then(|s| s.as_str()).unwrap_or("");
    match state {
        "pending" => AskState::Pending,
        "ok" => {
            let text = v.get("text").and_then(|t| t.as_str()).unwrap_or("").to_string();
            if text.trim().is_empty() {
                AskState::Failed {
                    code: "empty_response".to_string(),
                    detail: None,
                }
            } else {
                AskState::Done(text)
            }
        }
        "error" => AskState::Failed {
            code: v
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("gpt_fail")
                .to_string(),
            detail: v.get("detail").and_then(|d| d.as_str()).map(str::to_string),
        },
        _ => AskState::Unknown,
    }
}

/// Đọc kết quả kickoff: `Ok` marker, `Err(BUSY_ERR)` khi bị busy,
/// `Err(EVAL_UNAVAILABLE)` khi script ném/đọc không được (origin/IPC chặn).
pub fn parse_kickoff(raw: &str) -> Result<(), String> {
    match decode_result(raw) {
        Some(serde_json::Value::String(s)) if s == KICKOFF_MARKER => Ok(()),
        Some(serde_json::Value::String(s)) if s == BUSY_MARKER => Err(BUSY_ERR.to_string()),
        _ => Err(EVAL_UNAVAILABLE.to_string()),
    }
}

// ---- Body (mọi side effect qua closure — test không cần cửa sổ thật) --------

/// Thân lệnh `quiz_ask_chatgpt`: mở/focus cửa sổ → (ảnh: convert + clipboard +
/// focus composer + `Ctrl+V`) → eval kickoff → poll rendezvous tới khi xong.
/// Lỗi luôn là lý do thật (R: không fake `ok`).
pub fn ask_body<O, C, S, P, E, W>(
    input: &AskInput<'_>,
    open_focus: O,
    convert: C,
    set_clip: S,
    paste: P,
    eval: E,
    sleep: W,
) -> Result<String, String>
where
    O: FnOnce() -> Result<isize, String>,
    C: FnOnce(&str) -> Result<Vec<u8>, String>,
    S: FnOnce(&[u8]) -> Result<(), String>,
    P: FnOnce(isize) -> Result<(), String>,
    E: Fn(&str) -> Result<String, String>,
    W: Fn(u64),
{
    match input.mode {
        AskMode::Text => {
            if input.prompt.trim().is_empty() {
                return Err("no_prompt".to_string());
            }
            open_focus()?;
            let kickoff = eval(&ask_payload(AskMode::Text, input.prompt))?;
            parse_kickoff(&kickoff)?;
            poll_loop(&eval, &sleep)
        }
        AskMode::Image => {
            let url = input.capture.ok_or_else(|| "no_capture".to_string())?;
            // Thứ tự như T15: convert (thuần) → cửa sổ → clipboard — không đụng
            // clipboard khi chưa chắc sẽ gửi.
            let dib = convert(url)?;
            let hwnd = open_focus()?;
            set_clip(&dib)?;
            let focus_raw = eval(&focus_payload())?;
            let focus = decode_result(&focus_raw)
                .ok_or_else(|| EVAL_UNAVAILABLE.to_string())?;
            let has = focus.get("composer").and_then(|v| v.as_bool()).unwrap_or(false);
            if !has {
                let wall = focus.get("loginWall").and_then(|v| v.as_bool()).unwrap_or(false);
                return Err(if wall { "not_logged_in" } else { "no_composer" }.to_string());
            }
            paste(hwnd)?;
            let kickoff = eval(&ask_payload(AskMode::Image, ""))?;
            parse_kickoff(&kickoff)?;
            poll_loop(&eval, &sleep)
        }
    }
}

/// Poll rendezvous: mỗi [`POLL_INTERVAL_MS`] đọc `window.__hepiiAsk` tới khi
/// `ok`/`error` hoặc hết [`ASK_TIMEOUT_MS`] + [`POLL_SLACK_MS`] (đếm theo số
/// poll — cùng `sleep`inject ⇒ test chạy tức thì, không chờ 135 s thật).
fn poll_loop<E, W>(eval: &E, sleep: &W) -> Result<String, String>
where
    E: Fn(&str) -> Result<String, String>,
    W: Fn(u64),
{
    let max_polls = ((ASK_TIMEOUT_MS + POLL_SLACK_MS) / POLL_INTERVAL_MS) as usize;
    for _ in 0..max_polls {
        sleep(POLL_INTERVAL_MS);
        let raw = eval(poll_payload())?;
        match parse_state(&raw) {
            AskState::Pending => {}
            AskState::Done(text) => return Ok(text),
            AskState::Failed { code, detail } => {
                return Err(match detail {
                    Some(d) if !d.is_empty() => format!("{code}: {d}"),
                    _ => code,
                });
            }
            AskState::Unknown => return Err(EVAL_UNAVAILABLE.to_string()),
        }
    }
    Err("timeout".to_string())
}

// ---- Tests -------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;

    /// Kết quả eval như WebView2 `ResultAsJson`: JSON của giá trị JS.
    fn enc(v: &serde_json::Value) -> String {
        serde_json::to_string(v).expect("json")
    }

    /// Một giá trị chuỗi JS (đúng hình `JSON.stringify` trả về qua eval).
    fn enc_str(s: &str) -> String {
        enc(&serde_json::Value::String(s.to_string()))
    }

    /// Kết quả poll cho `{"state":"pending"}` (2 lớp chuỗi như thật).
    fn raw_pending() -> String {
        enc_str(&enc(&json!({ "state": "pending" })))
    }

    fn raw_ok(text: &str) -> String {
        enc_str(&enc(&json!({ "state": "ok", "text": text })))
    }

    fn raw_kickoff() -> String {
        enc_str(KICKOFF_MARKER)
    }

    fn text_input(prompt: &str) -> AskInput<'_> {
        AskInput {
            mode: AskMode::Text,
            prompt,
            capture: None,
        }
    }

    fn image_input<'a>(capture: Option<&'a str>) -> AskInput<'a> {
        AskInput {
            mode: AskMode::Image,
            prompt: "",
            capture,
        }
    }

    // ---- payload builder ----

    #[test]
    fn ask_payload_contains_all_16_composer_selectors() {
        let p = ask_payload(AskMode::Text, "hello");
        for sel in COMPOSER_SELECTORS {
            assert!(p.contains(sel), "thiếu selector {sel}");
        }
        // Quét fallback cuối của ext (kỹ thuật thứ 17).
        assert!(p.contains("'[contenteditable=\"true\"], textarea'"));
    }

    #[test]
    fn ask_payload_contains_send_button_and_stream_indicators() {
        let p = ask_payload(AskMode::Text, "hello");
        for needle in [
            "#composer-submit-button",
            "[data-testid=\"composer-submit-button\"]",
            "[data-testid=\"send-button\"]",
            "[data-testid=\"stop-button\"]",
            "Stop generating",
            "[data-message-author-role=\"assistant\"]",
            "[data-message-author-role=\"user\"]",
        ] {
            assert!(p.contains(needle), "thiếu {needle}");
        }
    }

    #[test]
    fn ask_payload_contains_timeouts_and_error_codes() {
        let p = ask_payload(AskMode::Text, "hello");
        // Timeout theo hằng số — không hard-code lệch.
        assert!(p.contains(&ASK_TIMEOUT_MS.to_string()));
        assert!(p.contains(&EARLY_ABORT_MS.to_string()));
        for code in [
            "not_logged_in",
            "no_composer",
            "send_failed",
            "paste_failed",
            "timeout",
            "TIMEOUT_WAIT_GPT",
            "TIMEOUT_NO_RESPONSE",
            "NOT_LOGGED_IN",
        ] {
            assert!(p.contains(code), "thiếu mã lỗi {code}");
        }
        assert!(p.contains(KICKOFF_MARKER));
        assert!(p.contains(BUSY_MARKER));
        // Login-wall regex của ext.
        assert!(p.contains("verify you are human"));
        assert!(p.contains("đăng nhập"));
    }

    #[test]
    fn ask_payload_contains_react_paste_pattern() {
        let p = ask_payload(AskMode::Text, "hello");
        for needle in [
            "_valueTracker",
            "insertText",
            "execCommand",
            "beforeinput",
            "inputType",
            "requestSubmit",
        ] {
            assert!(p.contains(needle), "thiếu {needle}");
        }
    }

    #[test]
    fn ask_payload_embeds_prompt_and_mode() {
        let p = ask_payload(AskMode::Text, "câu hỏi 42");
        assert!(p.contains("câu hỏi 42"));
        assert!(p.contains("'text'"));
        let img = ask_payload(AskMode::Image, "");
        assert!(p != img);
        assert!(img.contains("'image'"));
        // Prompt rỗng ở payload ảnh (ảnh đi clipboard, không nhúng text).
        assert!(img.contains("var PROMPT = \"\""));
    }

    #[test]
    fn ask_payload_escapes_hostile_prompt() {
        let hostile = "nói \"xin\" \n\\結束</script>";
        let p = ask_payload(AskMode::Text, hostile);
        // JSON escape đúng — không lộ newline/quote trần phá JS.
        let embedded = serde_json::to_string(hostile).expect("json");
        assert!(p.contains(&embedded), "prompt không được nhúng escaped");
        assert!(!p.contains("nói \"xin\" \n"), "newline trần làm vỡ JS");
    }

    #[test]
    fn focus_payload_has_selectors_and_login_wall() {
        let p = focus_payload();
        for sel in COMPOSER_SELECTORS {
            assert!(p.contains(sel), "thiếu selector {sel}");
        }
        assert!(p.contains("JSON.stringify"));
        assert!(p.contains("loginWall"));
        assert!(p.contains("verify you are human"));
        assert!(p.contains("composer"));
    }

    #[test]
    fn poll_payload_is_exact_expression() {
        assert_eq!(poll_payload(), "JSON.stringify(window.__hepiiAsk||null)");
    }

    #[test]
    fn placeholders_fully_replaced() {
        for p in [
            ask_payload(AskMode::Text, "x"),
            ask_payload(AskMode::Image, ""),
            focus_payload(),
        ] {
            for ph in ["__HELPERS__", "__SEL__", "__MODE__", "__PROMPT_JSON__",
                       "__TIMEOUT_MS__", "__EARLY_MS__"] {
                assert!(!p.contains(ph), "placeholder {ph} chưa thay");
            }
        }
    }

    // ---- response parser ----

    #[test]
    fn parse_state_handles_sample_shapes() {
        // 2 lớp chuỗi (ResultAsJson của JSON.stringify) — hình dạng thật.
        assert_eq!(parse_state(&raw_pending()), AskState::Pending);
        assert_eq!(parse_state(&raw_ok("đáp án")), AskState::Done("đáp án".into()));
        // 1 lớp (trang trả object thẳng).
        assert_eq!(
            parse_state(&enc(&json!({ "state": "pending" }))),
            AskState::Pending
        );
        assert_eq!(
            parse_state(&enc(&json!({ "state": "ok", "text": "A" }))),
            AskState::Done("A".into())
        );
        assert_eq!(
            parse_state(&enc(&json!({ "state": "error", "error": "timeout",
                                      "detail": "TIMEOUT_WAIT_GPT" }))),
            AskState::Failed {
                code: "timeout".into(),
                detail: Some("TIMEOUT_WAIT_GPT".into())
            }
        );
        assert_eq!(
            parse_state(&enc(&json!({ "state": "error", "error": "not_logged_in" }))),
            AskState::Failed { code: "not_logged_in".into(), detail: None }
        );
        // null (chưa set/reset) → chờ tiếp; rác → Unknown.
        assert_eq!(parse_state(&enc(&serde_json::Value::Null)), AskState::Pending);
        assert_eq!(parse_state("null"), AskState::Pending);
        assert_eq!(parse_state("not json at all"), AskState::Unknown);
        assert_eq!(parse_state(&enc(&json!({ "state": "weird" }))), AskState::Unknown);
        assert_eq!(parse_state(&enc(&json!({ "state": "ok", "text": "" }))),
                   AskState::Failed { code: "empty_response".into(), detail: None });
    }

    #[test]
    fn parse_kickoff_markers_and_failures() {
        assert_eq!(parse_kickoff(&raw_kickoff()), Ok(()));
        assert_eq!(parse_kickoff(&enc_str(BUSY_MARKER)), Err(BUSY_ERR.to_string()));
        assert_eq!(parse_kickoff(&enc_str("something else")),
                   Err(EVAL_UNAVAILABLE.to_string()));
        assert_eq!(parse_kickoff(""), Err(EVAL_UNAVAILABLE.to_string()));
        assert_eq!(parse_kickoff("null"), Err(EVAL_UNAVAILABLE.to_string()));
    }

    // ---- ask_body với fake eval ----

    /// Script eval: trả theo thứ tự, ghi lại payload; hết script mà còn gọi
    /// ⇒ panic (bắt poll thừa/vòng lặp sai).
    struct FakeEval {
        script: RefCell<Vec<Result<String, String>>>,
        calls: RefCell<Vec<String>>,
    }

    impl FakeEval {
        fn new(script: Vec<Result<String, String>>) -> Self {
            Self {
                script: RefCell::new(script),
                calls: RefCell::new(Vec::new()),
            }
        }
        fn run(&self, js: &str) -> Result<String, String> {
            self.calls.borrow_mut().push(js.to_string());
            let mut s = self.script.borrow_mut();
            assert!(!s.is_empty(), "eval bị gọi thừa: {js}");
            s.remove(0)
        }
        fn payloads(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    fn no_sleep(_: u64) {}

    #[test]
    fn text_happy_path_returns_answer() {
        let eval = FakeEval::new(vec![
            Ok(raw_kickoff()),
            Ok(raw_pending()),
            Ok(raw_pending()),
            Ok(raw_ok("đáp án 42")),
        ]);
        let r = ask_body(
            &text_input("câu hỏi"),
            || Ok(7),
            |_| unreachable!("convert không chạy ở text"),
            |_| unreachable!("clipboard không chạy ở text"),
            |_| unreachable!("paste không chạy ở text"),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Ok("đáp án 42".to_string()));
        let calls = eval.payloads();
        assert_eq!(calls.len(), 4, "1 kickoff + 3 poll");
        // Payload kickoff nhúng prompt + đúng chế độ; các lần sau là poll expression.
        assert!(calls[0].contains("câu hỏi"));
        assert!(calls[0].contains("'text'"));
        assert_eq!(calls[1], poll_payload());
        assert_eq!(calls[2], poll_payload());
    }

    #[test]
    fn text_empty_prompt_fails_before_any_eval() {
        let r = ask_body(
            &text_input("   "),
            || panic!("window không mở khi prompt rỗng"),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| panic!("eval không chạy khi prompt rỗng"),
            no_sleep,
        );
        assert_eq!(r, Err("no_prompt".to_string()));
    }

    #[test]
    fn open_focus_failure_propagates() {
        let r = ask_body(
            &text_input("x"),
            || Err("focus_failed".to_string()),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| panic!("eval không chạy khi focus lỗi"),
            no_sleep,
        );
        assert_eq!(r, Err("focus_failed".to_string()));
    }

    #[test]
    fn eval_error_on_kickoff_is_eval_unavailable() {
        let eval = FakeEval::new(vec![Err(format!("{EVAL_UNAVAILABLE} (origin)"))]);
        let r = ask_body(
            &text_input("x"),
            || Ok(1),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err(format!("{EVAL_UNAVAILABLE} (origin)")));
    }

    #[test]
    fn kickoff_garbage_is_eval_unavailable() {
        let eval = FakeEval::new(vec![Ok("".to_string())]);
        let r = ask_body(
            &text_input("x"),
            || Ok(1),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err(EVAL_UNAVAILABLE.to_string()));
    }

    #[test]
    fn kickoff_busy_is_reported() {
        let eval = FakeEval::new(vec![Ok(enc_str(BUSY_MARKER))]);
        let r = ask_body(
            &text_input("x"),
            || Ok(1),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err(BUSY_ERR.to_string()));
    }

    #[test]
    fn poll_error_states_propagate_with_detail() {
        // Không chi tiết → đúng mã.
        let eval = FakeEval::new(vec![
            Ok(raw_kickoff()),
            Ok(enc(&json!({ "state": "error", "error": "not_logged_in" }))),
        ]);
        let r = ask_body(
            &text_input("x"),
            || Ok(1),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err("not_logged_in".to_string()));

        // Có chi tiết → mã + chi tiết (không nuốt).
        let eval2 = FakeEval::new(vec![
            Ok(raw_kickoff()),
            Ok(enc(&json!({ "state": "error", "error": "send_failed",
                            "detail": "method button" }))),
        ]);
        let r2 = ask_body(
            &text_input("x"),
            || Ok(1),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |js| eval2.run(js),
            no_sleep,
        );
        assert_eq!(r2, Err("send_failed: method button".to_string()));
    }

    #[test]
    fn poll_eval_failure_is_eval_unavailable() {
        let eval = FakeEval::new(vec![
            Ok(raw_kickoff()),
            Err(EVAL_UNAVAILABLE.to_string()),
        ]);
        let r = ask_body(
            &text_input("x"),
            || Ok(1),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err(EVAL_UNAVAILABLE.to_string()));
    }

    #[test]
    fn poll_unknown_state_is_eval_unavailable() {
        let eval = FakeEval::new(vec![Ok(raw_kickoff()), Ok("gibberish".to_string())]);
        let r = ask_body(
            &text_input("x"),
            || Ok(1),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err(EVAL_UNAVAILABLE.to_string()));
    }

    #[test]
    fn poll_bounds_at_timeout_without_fake_ok() {
        // Pending mãi → hết hạn → "timeout" thật (đúng số poll, không lặp vô hạn).
        let eval = FakeEval::new(vec![Ok(raw_kickoff())]);
        eval.script.borrow_mut().resize(
            1 + ((ASK_TIMEOUT_MS + POLL_SLACK_MS) / POLL_INTERVAL_MS) as usize,
            Ok(raw_pending()),
        );
        let r = ask_body(
            &text_input("x"),
            || Ok(1),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| unreachable!(),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err("timeout".to_string()));
        assert_eq!(
            eval.payloads().len(),
            1 + ((ASK_TIMEOUT_MS + POLL_SLACK_MS) / POLL_INTERVAL_MS) as usize
        );
    }

    #[test]
    fn image_requires_capture_before_touching_window() {
        let r = ask_body(
            &image_input(None),
            || panic!("window không mở khi thiếu ảnh"),
            |_| unreachable!("convert không chạy khi thiếu ảnh"),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| panic!("eval không chạy khi thiếu ảnh"),
            no_sleep,
        );
        assert_eq!(r, Err("no_capture".to_string()));
    }

    #[test]
    fn image_convert_failure_stops_before_window() {
        let r = ask_body(
            &image_input(Some("data:image/png;base64,not-png")),
            || panic!("window không mở khi convert lỗi"),
            |_| Err("E_STATE".to_string()),
            |_| unreachable!(),
            |_| unreachable!(),
            |_| panic!("eval không chạy khi convert lỗi"),
            no_sleep,
        );
        assert_eq!(r, Err("E_STATE".to_string()));
    }

    #[test]
    fn image_window_failure_stops_before_clipboard() {
        let r = ask_body(
            &image_input(Some("data:image/png;base64,AA")),
            || Err("E_NO_TARGET".to_string()),
            |_| Ok(vec![1, 2, 3]),
            |_| panic!("clipboard không đụng khi chưa mở được cửa sổ"),
            |_| unreachable!(),
            |_| panic!("eval không chạy khi chưa mở được cửa sổ"),
            no_sleep,
        );
        assert_eq!(r, Err("E_NO_TARGET".to_string()));
    }

    #[test]
    fn image_clipboard_failure_stops_before_paste() {
        let r = ask_body(
            &image_input(Some("data:image/png;base64,AA")),
            || Ok(9),
            |_| Ok(vec![1, 2, 3]),
            |_| Err("clipboard_failed".to_string()),
            |_| panic!("paste không chạy khi clipboard lỗi"),
            |_| panic!("eval không chạy khi clipboard lỗi"),
            no_sleep,
        );
        assert_eq!(r, Err("clipboard_failed".to_string()));
    }

    #[test]
    fn image_focus_reports_login_wall_and_missing_composer() {
        // Login wall → not_logged_in (eval focus chạy, paste/submit không chạy).
        let eval = FakeEval::new(vec![Ok(enc_str(&enc(&json!({
            "composer": false, "loginWall": true, "url": "https://chatgpt.com/"
        }))))]);
        let r = ask_body(
            &image_input(Some("data:image/png;base64,AA")),
            || Ok(9),
            |_| Ok(vec![1]),
            |_| Ok(()),
            |_| panic!("paste không chạy khi login wall"),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err("not_logged_in".to_string()));

        // Composer mất mà không phải login wall → no_composer.
        let eval2 = FakeEval::new(vec![Ok(enc_str(&enc(&json!({
            "composer": false, "loginWall": false, "url": "https://chatgpt.com/"
        }))))]);
        let r2 = ask_body(
            &image_input(Some("data:image/png;base64,AA")),
            || Ok(9),
            |_| Ok(vec![1]),
            |_| Ok(()),
            |_| panic!("paste không chạy khi thiếu composer"),
            |js| eval2.run(js),
            no_sleep,
        );
        assert_eq!(r2, Err("no_composer".to_string()));
    }

    #[test]
    fn image_paste_failure_stops_before_submit() {
        let eval = FakeEval::new(vec![Ok(enc_str(&enc(&json!({
            "composer": true, "loginWall": false, "url": "https://chatgpt.com/"
        }))))]);
        let r = ask_body(
            &image_input(Some("data:image/png;base64,AA")),
            || Ok(9),
            |_| Ok(vec![1]),
            |_| Ok(()),
            |_| Err("paste_failed".to_string()),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err("paste_failed".to_string()));
        // Chỉ eval focus — chưa kickoff.
        assert_eq!(eval.payloads().len(), 1);
        assert!(eval.payloads()[0].contains("JSON.stringify"));
    }

    #[test]
    fn image_happy_path_pastes_then_polls() {
        let eval = FakeEval::new(vec![
            Ok(enc_str(&enc(&json!({
                "composer": true, "loginWall": false, "url": "https://chatgpt.com/"
            })))),
            Ok(raw_kickoff()),
            Ok(raw_ok("đáp án ảnh")),
        ]);
        let pasted = RefCell::new(None);
        let r = ask_body(
            &image_input(Some("data:image/png;base64,AA")),
            || Ok(9),
            |_| Ok(vec![1, 2, 3]),
            |_| Ok(()),
            |hwnd| {
                pasted.borrow_mut().replace(hwnd);
                Ok(())
            },
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Ok("đáp án ảnh".to_string()));
        assert_eq!(*pasted.borrow(), Some(9), "paste phải nhận hwnd từ open_focus");
        let calls = eval.payloads();
        assert_eq!(calls.len(), 3);
        // Payload kickoff ảnh là automation (không nhúng prompt).
        assert!(calls[1].contains("'image'"));
        assert!(calls[1].contains(KICKOFF_MARKER));
        assert_eq!(calls[2], poll_payload());
    }

    #[test]
    fn image_kickoff_busy_is_reported() {
        let eval = FakeEval::new(vec![
            Ok(enc_str(&enc(&json!({
                "composer": true, "loginWall": false, "url": "https://chatgpt.com/"
            })))),
            Ok(enc_str(BUSY_MARKER)),
        ]);
        let r = ask_body(
            &image_input(Some("data:image/png;base64,AA")),
            || Ok(9),
            |_| Ok(vec![1]),
            |_| Ok(()),
            |_| Ok(()),
            |js| eval.run(js),
            no_sleep,
        );
        assert_eq!(r, Err(BUSY_ERR.to_string()));
    }
}
