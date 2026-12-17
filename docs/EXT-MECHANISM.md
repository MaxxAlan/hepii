# EXT-MECHANISM — Reverse-engineering: "LMS FPT Quiz Auto (ChatGPT)" v1.10.0

Source: `D:\software\do-not-touch\lms` (READ-ONLY reference; MV3 Chrome extension).
Target: replicate behavior in hepii (Rust/Tauri desktop app).

File map:

| File | Role |
|---|---|
| `manifest.json` | MV3; perms `storage,tabs,scripting,nativeMessaging` (`manifest.json:6-11`); host perms LMS + chatgpt + `text.pollinations.ai` (`manifest.json:15-20`); content scripts at `document_idle`: `quiz-cache-shared.js`+`content-lms.js` on LMS (`manifest.json:21-31`), `content-chatgpt.js` on ChatGPT (`manifest.json:32-41`); SW `background.js` (`manifest.json:12-14`) |
| `content-lms.js` | 2018 lines. Panel UI, scrape, solve, apply, OCR client, resume. Runs only on `attempt.php`/`summary.php` (`content-lms.js:2000-2017`) |
| `content-chatgpt.js` | 324 lines. Pastes prompt into ChatGPT composer, waits for answer, returns text |
| `background.js` | 297 lines. Tab picker/bridge for ChatGPT + native-messaging OCR queue |
| `quiz-cache-shared.js` | 226 lines. `AQCache` (answer cache), `AQParse` (AI answer parser), `AQKey` (pollinations key) |
| `native-host/*` | Windows OCR host (`Windows.Media.Ocr`) over Chrome native messaging |

Global guards: content-lms self-removes via `window.__LMS_QUIZ_AUTO__` (`content-lms.js:9-10`), chatgpt via `window.__AQ_GPT_TAB__` (`content-chatgpt.js:10-11`), shared via `window.__AQ_SHARED__` (`quiz-cache-shared.js:10-11`).

---

## 1. End-to-end flow

### 1.0 Page load bootstrap

On `attempt.php`/`summary.php` (`content-lms.js:2000`):

1. `createPanel()` — injects `#lms-style` + `#lms-panel` into `document.body` (`content-lms.js:1920-1964`); re-injected every 2 s if removed by Moodle DOM updates (`content-lms.js:2003-2005`).
2. `keydown` listener: **W** = `startFullSolve`, **1–9** = tick option N on current choice question (`content-lms.js:1966-1984`, bound at `:2002`).
3. `resumeFullSolveIfNeeded()` immediately + after 2.5 s (`content-lms.js:2007-2008`) — resumes interrupted apply (§1.4).
4. `refreshState()` after 1.8 s — status "da tra loi / chua tra loi" (`content-lms.js:2009, 1986-1995`).
5. `applyBankToCurrentQuestion()` after 1.2 s — auto-ticks current question from answer bank even with no active run (`content-lms.js:2011-2016`).

Panel controls (`content-lms.js:1930-1941`): `Giai full` → `startFullSolve`, `Export` → `startExportAll`, JSON/TXT drop zone + file input, paste textarea + `Luu + Dien` → `applyFromPasteBox`, `Xoa bank`, `ChatGPT: ON/OFF` toggle, bank hint `#lms-bank-info`, status `#lms-status`.

### 1.1 Backend choice (ChatGPT vs Free AI)

- Stored in `chrome.storage.local.lms_backend` = `'chatgpt' | 'free'` (`content-lms.js:264-271`); toggle button (`:284-293`); turning ON sends `openChatGPT` to open/reuse a chatgpt.com tab (`:295-298`).
- `askAI(prompt, timeoutMs)` (`content-lms.js:366-380`) is the single AI entry:
  - backend=chatgpt → `pingChatGPT()` (12 s cap, `:303-320`); not ready → status + **fall back to Free AI** (`:368-371`).
  - `callChatGPT` = `sendMessage({action:'chatgptSolve', prompt})` with local timeout 150 s (`:322-345`); on error → fall back to Free AI (`:374-377`).
  - Free AI = plain `GET https://text.pollinations.ai/<urlencoded prompt>?model=openai`, `AbortController` 90 s default (`:13, :347-364`). Pollinations key (402 fix) from `AQKey.pollSuffix` (`quiz-cache-shared.js:201-215`) — note content-lms `callFreeText` currently hardcodes `?model=openai` and does not append the key (`content-lms.js:352-353`); friendly 402/401/403 messages live in `pollErrFriendly` (`quiz-cache-shared.js:217-221`).

### 1.2 Scrape all questions (shared by Export + Giai full)

`scrapeAllQuestions(progressLabel)` (`content-lms.js:927-991`):

1. `collectNavPages()` (`:779-796`) — page list from `#mod_quiz_navblock a.qnbutton` / `.qn_buttons a` / `nav a.qnbutton`, via `data-quiz-page` attr or `?page=` href, plus current `pageNum()` (URL `?page=` param, 0-based; `:460-465`).
2. **≥2 pages**: worker pool of 6 (`EXPORT_CONCURRENCY`, `:15, :934-960`) each calling `fetchAttemptDoc(pg)` (`:798-818`): `fetch(current URL with ?page=N, credentials:'same-origin', Accept:text/html)`, 20 s abort, 2 retries (`:802-816`), parse via `DOMParser` (`:812`); **login detection**: HTML has `input[name="username"]` and no `div.que` → `{login:true}` → abort whole run "Session het han" (`:813, :946, :961`).
3. **<2 pages (no nav)**: probe `page=0,1,2…` until 3 consecutive blank pages or 650 pages (`EXPORT_MAX_STEPS`, `:14, :963-986`), 120 ms delay (`:985`).
4. Per fetched doc: for each `div.que` → **OCR its `.qtext`/`.formulation` first** (`:950, :976` — §4), then `exportItemOfDoc(rq)` (`:820-921`), dedupe by `qid` (`dedupeKey`, `:923-925`), tag `_pg` (`:954`).
5. Sort by `_pg` then `slot` numeric (`:989`).

Note: scraping uses **fetched HTML**, not the live DOM — but OCR runs on the parsed nodes, and OCR appends `<span class="lms-ocr-text">` into `.qtext` so `questionText` includes image text (`:743-751`).

### 1.3 Export đề

`startExportAll()` (`content-lms.js:1038-1110`) — gated to attempt/summary (`:1041`), mutually exclusive with solve (`:1040, :603-606`):

1. Scrape (§1.2), stop if flag cleared mid-run (`:1048`).
2. `mergeLiveAnswers(items)` (`:1026-1036`, `:1005-1024`) — overlay the **currently displayed** question's live checked answer onto the matching item (fetched pages may be stale).
3. Annotate `cachedAnswer`/`cachedAnswerText` from `AQCache` (`:1051-1064`).
4. Build export items (`:1065-1080`): `{n, qno, qid, slot, type, question, options?, matching?, open?, userAnswer?+userLetter?, userMatch?, userAnswerText?, cachedAnswer?, cachedAnswerText?, junk?}`.
5. Build `aiPrompt` — instructions for an external AI to answer in `n:index` format, junk rule "answer with index 3", "cover 1..count with no gaps" (`:1083-1097`).
6. `downloadJson('lms-quiz-<attempt>-<N>cau.json', {url, exportedAt, count, aiPrompt, howToUse, items})` (`:1098-1105`) via Blob `<a download>` (`:994-1003`).

**Only one export format exists: JSON** (with embedded `aiPrompt` + `howToUse`: "Copy aiPrompt + items … Paste AI reply (1:2, 2:0, …) into LMS tool 'Luu + Dien' box", `:1103`). The manifest tagline "Giai full/JSON/text" (`manifest.json:5`) refers to the **three apply modes**, not export formats:

- **Giai full** — scrape + AI solve + auto-apply (§1.4a).
- **JSON** — drop/select a JSON file of answers (§1.5).
- **text** — paste `1:1, 2:3, 3:0` map into `#lms-ans-paste` → `Luu + Dien` (§1.5).

### 1.4 Giai full (solve + apply)

`startFullSolve()` (`content-lms.js:1114-1286`), attempt page only (`:1117`):

**Phase 1 — solve (in memory):**
1. Scrape all (§1.2) (`:1124`); filter `solvable` = non-junk choice/text/match (`:1129-1135`); split into single-choice / multi-choice / text / match (`:1143-1146`).
2. **Batch single-choice**, `SOLVE_BATCH_SIZE=20` (`:16`): cache-first per item via `AQCache.find` (`:1156-1169`); misses → one `askAI` call with prompt "Reply with ONLY one line … 1:2, 2:0, 3:1" (`:1171-1177`, 160 s cap `:1177`), parsed by `parseBatchMap` (`:1181`, §6), each hit written to `answersByQid` + `answersByKey` + saved to `AQCache` (`:1183-1193`); **batch failures retried individually** via `callAIChoice` (`:1194-1206`); 400 ms sleep between batches (`:1211`).
3. Multi-choice one-by-one (`:1215-1224`), text one-by-one (`:1227-1235`), match one-by-one with its own parse (`:1238-1259`).
4. Persist apply state to `chrome.storage.local.lms_fullsolve` (`:1267-1279`): `{active, phase:'apply', answersByQid, answersByKey, total, solved, applied:0, lastPage:-1, lastQid:'', at}` — then `processApplyStep()` (`:1282`).

**Phase 2 — apply loop** `processApplyStep()` (`content-lms.js:1316-1504`), re-entered per page:

1. State guard: inactive → stop (`:1317-1319`). `summary.php` → stop "Xong! … Submit tay" (`:1323-1326`, **never auto-submits** — `:5`). Not attempt → stop error (`:1327-1330`).
2. `pg = pageNum()` (0-based) (`:1332`); duplicate-page guard `lastPage===pg && lastQid` → skip write, still Next (`:1334, :1340, :1451-1453`).
3. `waitForQuestionReady(12000)` (`:1289-1303`) — polls `getQuestionDataOcr()` (OCR first, `:1295`) until live question parsed.
4. Answer lookup priority (`:1344-1351`): `answersByQid[q.qid]` → `answersByKey[cacheKey(q)]` → `answersByKey['q:'+text]` → `answersByNum[qno]` → `answersByNum[pg+1]`.
5. If `fromJson` (JSON/text/bank mode): **clear old answer first** (`:1355-1359`), write new; if not in bank → clear + skip (`:1434-1442`).
6. Write (§3) + `markQue` badge + status + `touchFullSolve({applied++, lastPage, lastQid, lastQno})` (`:1360-1393`).
7. **Inline gap-fill** (Giai full mode, answer missing on this page): solve now via `callAIChoice`/`callAIText`/`callAIMatch` and store back (`:1394-1433`).
8. Junk → badge "rac: bo qua" (`:1454-1456`); no question → still attempt Next (`:1457-1461`).
9. `sleep(500)` (`:1463`), re-check active (`:1466-1467`), `findNextBtn()` (`:467-471`); **no Next → stop** "Xong apply (het Next)" (`:1471-1474`).
10. **Save state BEFORE clicking Next** (`:1476-1482` — page may unload), `btn.click()` (`:1484`), `waitForUrlChange(20000)` (`:487-500`):
    - URL changed → return; new page re-runs script → resume (§1.4c).
    - URL unchanged after 1.5 s and still attempt → **recursively** `processApplyStep()` (`:1491-1502`) — handles JS-only navigation.
    - else stop error (`:1503`).

**Heartbeat**: `touchFullSolve` refreshes `at` on every step (`:1306-1314`); state stale after `STALE_MS = 3 h` (`:18, :575-577`) — chosen for 600-question runs taking >30 min (`:17`).

**c) Resume** `resumeFullSolveIfNeeded()` (`content-lms.js:1506-1608`), `resumeLock` prevents double-run (`:23, :1507, :1606`):
- state active + fresh → merge bank into missing maps (`:1564-1571`), status "Resume apply", `phase==='apply'` → `processApplyStep()` (`:1599-1601`); phase ≠ apply (reloaded during solve phase) → error "bam Giai full lai. Bank dap an van con" (`:1603`).
- state missing/stale **but answer bank exists** (`:1513-1555`): tick current question from bank (`applyBankToCurrentQuestion`, `:1524`), and if state *was* active-but-stale, restart full apply from bank with `fromJson:true` (`:1528-1548`).

### 1.5 Answer bank + JSON/text apply

- **Answer bank** = `chrome.storage.local.lms_answer_bank` (`content-lms.js:554-563`), schema (`:1745-1758`): `{answersByQid:{}, answersByKey:{}, answersByNum:{}, solved, total, label, at}`. Written **before** apply starts (`:1766-1767`) so it survives Stop, page reloads, and session end (until `Xoa bank`, `:1954-1958`). On every page load the current question is auto-ticked from bank (`:2011-2016`, `:1803-1837`) — lookup priority mirrors apply (`:1811-1817`).
- **Input paths** (`wireJsonDropZone`, `:1880-1908`): drag-drop file/text, file picker, or paste box → `handleAnswerPayload` (`:1852-1864`) → `parseAnyAnswers` (`:1733-1743`): object/array → `parseAnswerJson`; string starting `{`/`[` → JSON.parse fallback; else text map → `parseAnswerTextMap`.
- `parseAnswerJson` (`:1655-1730`) accepts: export `items[]` arrays, `{"1":2}` maps, `{qid: {...}}` objects; answer field priority `aiAnswer → cachedAnswer → userAnswer → answer → idx → aiLetter → letter` (`:1687-1693`), text `aiAnswerText → cachedAnswerText → userAnswerText → answerText → text` (`:1694`), match `aiMatch → userMatch → pairs → matchingAnswer` (`:1695`); normalizes match pairs (`:1700-1713`); also writes choice/text results into `AQCache` (`:1720-1727`).
- `parseAnswerTextMap` (`:1638-1653`) — regex `Q?n[:=-)]X` where X = letter A–G or 0–15 → `answersByNum`.
- `startApplyFromJson` (`:1760-1800`): save bank → clear current question's old answer (`:1769-1776`) → write state `{active, phase:'apply', fromJson:true, clearOld:true, ...bank maps}` (`:1781-1796`) → `processApplyStep()`.

### 1.6 Storage schema summary (`chrome.storage.local`)

| Key | Shape | Where |
|---|---|---|
| `aq_quiz_cache_v1` | `{[qkey]: {idx:[int], at} , 'free:'+qtext: {text, at}}` — max 2000 entries, evict oldest by `at` | `quiz-cache-shared.js:13-14, 46-59, 62-77` |
| `lms_fullsolve` | apply-state (§1.4) or `null` | `content-lms.js:541-551` |
| `lms_answer_bank` | bank (§1.5) or `null` | `:554-563` |
| `lms_export` | `{active, at}` export run flag (stale >3 h) | `:564-573` |
| `lms_backend` | `'chatgpt'\|'free'` | `:264-271` |
| `aq_poll_key` | pollinations API key | `quiz-cache-shared.js:201-215` |
| `lmsocr:<djb2(url)>` | `{t: text, at}` — OCR cache, TTL 30 d + in-memory Map | `content-lms.js:612-643` |

Cache key (`qkey`/`cacheKey`): `norm(questionText)+'||'+answers.join('|')` truncated to 500; text questions `free:`+qtext (`quiz-cache-shared.js:18-20`; `content-lms.js:233-237`).

---

## 2. DOM contract with the LMS page (Moodle `mod/quiz`)

### Question container
- Live: **first** `$('.que')` only — one question per page (`content-lms.js:31-33`); scraped: all `div.que` (`:947, :972`).
- Question id: `que.id` matches `question-<qubaid>-<slot>` (`:66-70`, export `:831-832`).
- Question number: `.info .qno` (`:63-64`, `:824-825`).
- Question text: `.qtext` (live `:60-61`; export falls back `.formulation` `:823`; OCR target same `:766, :950`).
- Quiz type from `que.className` regex (`:73-77`, export `:833-837`): `truefalse` → `truefalse`, `multichoice` → `multichoice`, `shortanswer|numerical|calculated` → `shortanswer`, `essay` → `essay`, `match` → `match`, else `other`. **Actual input shapes decide `kind`**, not the class: `kind ∈ {choice, match, text, unsupported}` (`:79-107`).

### Answer options
- Scope: `$('.answer', que) || que` (`:79`); export `rq.querySelector('.answer') || rq` (`:838`).
- **Single choice**: `input[type=radio][value]` in scope, filtered `value !== '-1'` AND `name` matches `/_answer$/` (`:80-81`, `:856-857`) — Moodle uses `value="-1"` for "choose carefully" placeholders.
- **Multi choice**: `input[type=checkbox]` (`:82`, `:858`).
- **Match**: `select` elements with ≥2 options, only when type==='match' (`:94-101`); export accepts any select with ≥2 options (`:881-882`). Per-blank stem = row text minus select text, ≤160 chars (`:96-99`, `:884-885`).
- **Fill-in**: first non-disabled `input[type=text]` or `textarea` (`:103-105`); `multiLine = tagName==='TEXTAREA'` (`:105`); export: `input[type=text], textarea` in scope (`:895`).
- `kind:'unsupported'` fallback (`:107`); export records `unsupported:true` (`:903-908`).

### Option label text (`getAnswerLabelText`, `:35-55` / export `lab`, `:839-855`)
Priority: `#<input.id>_label` wrapper → its `.flex-fill` (or wrapper) text → `label[for=<id>]` → `input.closest('label')` → closest `.r0, .r1` (or `.answer > div`) row's `.flex-fill`/text. Export additionally strips leading `a. ` letter prefix (`:852`) and flags `junk` when any label empty (`:861, :872`) or text is `(cau rac…)` (`:907`). `isJunkOpts`: all labels are dots `...` (`:83`).

### Answered / grading detection
- `isAnswered(q)` (`:110-116`): choice → any `input.checked`; text → non-empty value; match → any `selectedIndex > 0`.
- Pages: `attempt.php` via `/mod\/quiz\/attempt\.php/` (`:483-485`), summary via `/mod\/quiz\/summary\.php/` (`:479-481`). **Result/graded detection = landing on summary page** (`:1323-1326, :1584-1589`); login wall = fetched HTML has `input[name=username]` and no `div.que` (`:813`). There is no explicit parsing of `<div class="grading">` / review page — the tool just stops at summary and tells the user to submit manually (`:5, :1472`).

### Pagination / navigation
- Next: `input.mod_quiz-next-nav[name="next"]` → `#responseform input[type=submit][name=next]` → any `input[type=submit][name=next]` (`:467-471`).
- Prev: same with `mod_quiz-prev-nav`/`previous` (`:473-477`).
- Page number from URL `?page=` (0-based) (`:460-465`).
- Page list from quiz nav block qnbuttons `data-quiz-page` or href `?page=` (`:779-796`).
- Navigation detection: poll `location.href` change every 200 ms, ≤20 s (`:487-500`).

### Side-channel DOM the tool writes
- Badge `<div class="lms-ai-badge">` appended into `.info` (or `.que`), inline-styled (`:212-225`).
- OCR text `<span class="lms-ocr-text">` appended into `.qtext`/`.formulation` (`:743-751`).
- Panel `#lms-panel` fixed top-right, z-index 99999 (`:1925, :1942`).

---

## 3. How it writes answers

| Kind | Function | Mechanism | Events |
|---|---|---|---|
| choice | `tickChoices(q, idxs)` `:155-171` | **clears all first** (`clearQuestionAnswers`, `:159`), then sets `input.checked = true` per index directly (property assignment, not `.click()` on the element) | `change` then `click`, both `bubbles:true` (`:164-165`) |
| clear choice | `clearQuestionAnswers` `:119-132` | `checked = false` | `click` + `change` (`:127-128`) |
| text | `fillText` `:173-182` | `focus()` + `field.value = text` (native setter not bypassed — no React tracker issue on Moodle) | `input` + `change` (`:178-179`) |
| clear text | `:133-141` | `focus()` + `value=''` | `input` + `change` |
| match | `setMatch` `:184-210` | reset all `select.selectedIndex=0` first (`:189-195`), then `select.selectedIndex = idx` (option matched by exact/`includes` text when only text known, `:200-202`) | `change` per select (`:192, :205`) |
| clear match | `:142-150` | `selectedIndex = 0` | `change` |

Key properties:
- **No real user click simulation on labels** — property assignment + synthetic bubbling events. Moodle's quiz form submits via plain POST, so `checked` is what matters; events satisfy any page JS listeners.
- **No post-write verification** that the radio actually got checked: success = `tickChoices` returned `ok > 0` (i.e., assignment didn't throw, `:161-169`). It does not re-read `input.checked` afterward. The only "verification" is `isAnswered()` used to decide *skip/inline-solve/clear* (`:1394, :1436, :1772, :1819`) — evaluated *before* writing, not after.
- Ordering guarantee for re-apply: JSON/bank mode always clears the old answer before writing (`:1355-1359, :1769-1776`); Giai-full mode also clears inside `tickChoices` (`:159`).
- After write: badge + status + state `applied++` + `lastPage/lastQid` recorded (`:1361-1371`), then Next click (`:1484`).
- Keyboard shortcut path also uses `tickChoices` (`:1974-1982`).

---

## 4. OCR path (question images → text → prompt)

### Trigger points
- Scrape: every fetched `div.que`'s `.qtext`/`.formulation` before parsing (`content-lms.js:950, :976`).
- Live: `getQuestionDataOcr()` = `ocrLiveQuestions()` then `getQuestionData()` (`:773-776`); called by `waitForQuestionReady` (`:1295`), `startApplyFromJson` (`:1771`), `applyBankToCurrentQuestion` (`:1808`). `ocrLiveQuestions` runs for all `.que` on the page (`:763-770`).

### Per-element pipeline `ocrQtext(qEl, baseUrl)` (`content-lms.js:706-758`)
- Memoized per element via `qEl.__lmsOcrP` (runs once, `:708-709`).
- Collect `qEl.querySelectorAll('img')`; skip `icon|flag|spacer|loading|spinner|userpicture` classes or empty src (`:711-720`).
- Resolve src against `baseUrl` (the fetched page URL — important: images on fetched docs, `:721`).
- Cache check `ocrCacheGet` (mem Map + `lmsocr:<djb2(url)>` in storage, TTL 30 d, `:614-643, :618-622`).
- **Image prep** `ocrImgToDataUrl(url)` (`:646-687`): `fetch(url, {credentials:'same-origin'})` (`:647`) → `createImageBitmap(blob)` with `<img>`+objectURL fallback (`:652-663`) → skip icons `<40×40` (`:666`) → canvas: white background fill (transparent PNGs, `:676-677`), downscale attempts `[[1600px, JPEG 0.9], [1100px, 0.75]]` until base64 ≤ 900 000 chars (`OCR_MAX_DIM/B64`, `:612-613, :668-681`) → `canvas.toDataURL('image/jpeg')`.
- **To text** `ocrDataUrlToText(dataUrl)` (`:689-703`): `chrome.runtime.sendMessage({action:'ocr', imageB64, ext:'png'|'jpg'})`; response `{ok, text}`; text whitespace-normalized (`:702`).
- Result appended as `<span class="lms-ocr-text">` into the qtext element (`:743-751`) so `questionText` (built from `innerText`) contains OCR text — this feeds prompts, cache keys, and export items identically.
- Host errors: single warning status "OCR host chua san sang… chay native-host\install.ps1" and stop OCR-ing remaining images of that run (`hostDead`, `:731-741`).

### Background bridge (`background.js`)
- `action:'ocr'` (`:261-284`): rejects empty (`:265`) or b64 > 950 000 chars (`:266`); assigns `id` (base36 timestamp+random, `:269`); `ocrRequest(payload, 30000)` (`:267-272`).
- Native port: `chrome.runtime.connectNative('lms_ocr_host')` (`:70, :87`); FIFO job queue matched by echoed `id` (fallback head-of-queue if no id, `:92-104`); per-job timeout → `OCR_TIMEOUT` (`:125-129`); disconnect → reject all + **60 s backoff** if error matches "not found/cannot be opened/native/access" (`:105-111, :85`); `ocrPing` action (`:285-295`).
- Error response carries `hint`: "Chua cai OCR host — chay native-host\install.ps1 -ExtId <ID>…" (`:277-279`).

### Native host (`native-host/`)
- **Protocol**: Chrome native messaging stdio — 4-byte little-endian length + UTF-8 JSON (`ocr-host.ps1:4-6, :93-105`).
- **Request**: `{id, action:'ocr', imageB64, ext}` or `{id, action:'ping'}` (`ocr-host.ps1:5`).
- **Response**: `{id, ok:true, text}` | `{id, ok:true, ping:true, lang}` | `{id, ok:false, error}` (`ocr-host.ps1:6, :138, :149, :162`).
- **Processing** (`ocr-host.ps1:111-164`): read frame (≤20 MB, `:115`) → write b64 to temp file `%TEMP%\lms-ocr-<guid>.<ext>` (`:145-147`, ext whitelist jpg/png/bmp, webp→jpg `:107`) → `Windows.Media.Ocr` via WinRT from **Windows PowerShell 5.1 only** (`:9, :19-30`): `BitmapDecoder → SoftwareBitmap → OcrEngine.RecognizeAsync → Text` (`:70-91`); engine language **en-US first**, fallback user profile languages (`:46-67`); optional `MaxImageDimension` check (`:78-84`); temp file deleted (`:151`). Errors → `{ok:false, error}` (`:156-163`). stderr = log; file log `%TEMP%\lms-ocr-host.log` (`:13-16`).
- **Install** (`install.ps1`): computes unpacked ext ID = SHA256(UTF-16LE(abs path)) → first 16 bytes → hex → nibbles mapped a–p (`:25-37`); copies host to `%LOCALAPPDATA%\lms-ocr-host` (`:51-60`); writes host manifest `{name:'lms_ocr_host', type:'stdio', path:<bat>, allowed_origins:[chrome-extension://<id>/]}` (`:67-76`) — **path is a .bat** because Chrome launches hosts with extra args that a PS `args` entry can't absorb (`:65-66`, `ocr-host.bat:1-4`); registers `HKCU\...\NativeMessagingHosts\lms_ocr_host` for Chrome/Edge/Chromium/Brave (`:79-91`).

**Desktop note**: the whole native-messaging layer exists only to get base64 image → text. A Tauri app can call `Windows.Media.Ocr` directly (Rust `windows` crate) and delete install.ps1/registry/bat entirely (§7).

---

## 5. ChatGPT bridge contract

Three actors: **content-lms** (LMS page) ↔ **background** (SW) ↔ **content-chatgpt** (chatgpt.com tab).

### Message table

| From → To | Action / payload | Response shape | Where |
|---|---|---|---|
| lms → bg | `{action:'openChatGPT'}` | `{success, tabId, reused}` | send `content-lms.js:295-298`; handle `background.js:143-157` (reuse first GPT tab or `tabs.create('https://chatgpt.com/')`) |
| lms → bg | `{action:'gptPing'}` (12 s local cap `content-lms.js:306`) | `{ok:true, tab:{pong,hasComposer,loginWall,url,bodyHead}, tabUrl, tabId}` or `{ok:false, error:'NO_GPT_TAB'\|'NO_READY_TAB', hint}` | send `:307`; handle `background.js:158-184` |
| lms → bg | `{action:'chatgptSolve', prompt}` (local cap 150 s `content-lms.js:326-328`) | `{success:true, responseText}` \| `{success:false, error, hint}` | send `:330`; handle `background.js:185-260` |
| bg → gpt tab | `{action:'gptPing'}` | `{pong:true, hasComposer, loginWall, url, bodyHead(≤200 chars)}` | `background.js:39`; `content-chatgpt.js:275-280` |
| bg → gpt tab | `{action:'gptAsk', prompt, requestId, timeoutMs:150000}` | `{success:true, responseText, requestId}` \| `{success:false, error:'NOT_LOGGED_IN'\|'COMPOSER_NOT_FOUND'\|'PASTE_FAILED'\|'SEND_FAILED'\|'TIMEOUT_NO_RESPONSE'\|'TIMEOUT_WAIT_GPT', hint?, requestId}` | `background.js:237-243`; `content-chatgpt.js:281-321` |

### Tab selection & readiness (`background.js`)
- `ensureInjected(tabId)` — `scripting.executeScript({files:['content-chatgpt.js']})` for tabs opened **before** ext install/reload (`:28-31`).
- `pingTab(tabId, timeoutMs)` — race `gptPing` vs timeout; on failure inject → wait 2 s → retry once (`:35-50`).
- `waitTabComplete(tabId, maxMs)` — poll `tab.status==='complete'` (500 ms), then **+2.5 s for React composer render** (`:52-65`).
- `gptPing` handler: query all GPT tabs, try **first 5**, pick first with `hasComposer && !loginWall`; else `NO_READY_TAB` with per-tab diagnostics joined into `hint` (≤500 chars) (`:161-178`).
- `chatgptSolve` (`:185-260`):
  - No tab → `tabs.create` inactive → `waitTabComplete(15000)` → inject → +1.5 s (`:192-196`).
  - Tabs exist → iterate ≤5: skip non-complete (remember as fallback), ping(4000), prefer `hasComposer && !loginWall`, else keep first pinged for error detail (`:198-212`).
  - Ping retry **3×** with 5 s timeout + 2 s gaps if no good prePing (`:214-221`); failures: `GPT_TAB_NOT_READY` (`:222-225`), `NOT_LOGGED_IN` (`:226-229`), `COMPOSER_NOT_FOUND` incl. `bodyHead` snippet (`:230-233`).
  - `requestId = base36 time + random` (`:234`); `askOnce` sends `gptAsk` with inject-retry on throw (`:235-245`); outer race **160 s** → `GPT_TIMEOUT` with F12-log hint (`:246-249`).
- Content-lms fallback chain: ping fail / solve fail → Free AI pollinations (`content-lms.js:366-380`).

### ChatGPT tab automation (`content-chatgpt.js`)
- **Composer find** `findComposer()` (`:25-55`): ordered selector list — `#prompt-textarea`, `[data-testid="prompt-textarea"]`, `div.ProseMirror#prompt-textarea`, `form[data-type="unified-composer"] …`, `div[role=textbox]`, `footer [contenteditable]`, … last-resort = last visible `[contenteditable=true], textarea` (`:26-54`). Visibility = `offsetParent` or nonzero rect (`:16-23`).
- **Paste** `setPrompt` (`:142-202`): textarea path = native value setter + **React `_valueTracker` reset** (else Send stays disabled) + `input`/`change` events (`:148-161`); contenteditable path = select-all → `beforeinput insertText` → `document.execCommand('insertText')`, fallback `innerHTML=<p>` + caret-to-end + `input` event (`:163-194`); wait ≤5 s for Send enable (`:196-201`).
- **Verify paste**: pasted length ≥ `min(50, prompt.length)` else `PASTE_FAILED` (`:296-301`).
- **Send** `submitPrompt` (`:204-231`): click `findSendBtn()` up to 6 s (selectors: `#composer-submit-button`, `[data-testid=send-button]`, aria-label Send/Gửi…, `form button[type=submit]`, `:57-68`; must be visible & not disabled `:70-75`); fallback `form.requestSubmit()`; fallback synthesized Enter keydown/keypress/keyup (`:211-228`). **Verify send**: after 2 s, composer emptied OR user-message count grew OR streaming → else `SEND_FAILED` (`:303-310`).
- **Wait** `waitForAnswer(baseCount, baseMain, baseUsers, timeoutMs=150000)` (`:233-272`): 1 s poll; baseline = assistant-node count, `main.innerText` length, user-message count (`:292-294`); streaming = stop-button/aria "Stop generating"/`/stop|dừng/i` (`:77-91`); answer node = `[data-message-author-role=assistant]` last, fallback last `main article` (`:93-117`); **login wall mid-wait → `NOT_LOGGED_IN`** (`:240`, wall regex `:128-132`); **early abort**: 25 s with zero activity → `TIMEOUT_NO_RESPONSE` (`:251-254`); completion = text stable 2 polls + grew, or stable 1 poll + new assistant node re-checked after 2.5 s (`:255-265`); timeout with partial text → return partial (`:267-270`); else `TIMEOUT_WAIT_GPT` (`:271`).
- **Login-wall handling**: purely detect-and-report (`loginWall()` `:128-132` — no composer + body head matches `log in|sign up|đăng nhập|verify you are human|confirm you are human`); surfaced as `NOT_LOGGED_IN` hints at `background.js:227` and `content-lms.js:290` ("can dang nhap san o tab chatgpt.com"). User must log in manually; tool never automates login.

---

## 6. Answer parsing (AI free-text → indices)

No confidence scoring anywhere — parsing is deterministic with ordered fallbacks.

### Single choice / multi (`parseChoice`, `content-lms.js:382-394`)
1. Try **`window.AQParse.parse(text, n, multi, answers)`** (`quiz-cache-shared.js:125-173`):
   - Strip ```` ```json ```` fences (`:127`).
   - **JSON mode**: slice from first `[` to last `]` and `JSON.parse` (`:129-131`); accept `arr[0].correctOptionsIndex|indices|array a` as ints filtered to `[0,n)` (`:133-139`); or `correctOptions|answers|options` — single letters A–G → `lettersToIdx` (`:140-147`), else **text→index mapping** `textToIdxReal`: exact match then `includes` both directions against real option texts (`:148-153, :182-195`).
   - **Letter mode**: `answer|option|choice|dap an[:\-]? X` or whole string is one letter (`:158-162`).
   - **Line mode**: `1. B` / `Q2: A, C` (`:164-168`).
   - **Number mode**: all digits filtered to `< n` — deliberately avoids "option 2 of 4" grabbing 4 (`:169-171`, comment `:5`).
   - else `null` (`:172`).
2. Fallback in `parseChoice`: every digit in text filtered to `[0,n)` → multi: unique set, single: first (`content-lms.js:389-393`); none → throw `AI-tra-ve-khong-hop-le` (`:391`).
3. `applyExclusion` (`:396-402`): drop indices present in `window.__lmsWrong[cacheKey]` (read-only hook, `:228-231` — never set by the ext; console-injectable), throw if everything excluded.
4. Only on success: `AQCache.save` (`:417`).

### Batch (`parseBatchMap`, `content-lms.js:503-538`)
- Regex over whole reply: `Q?n[:=-)]X` where n ∈ [1, batchLen], X = letter A–G or 0–15 (`:506-515`); letters → `charCodeAt-65`.
- If fewer than `min(3, batchLen)` hits: pick the single line containing most pairs and re-extract (`:517-536`).
- Unparsed batch items → individual `callAIChoice` retry (`:1194-1206`).

### Text answers (`callAIText`, `:421-433`)
- Single-line: first line, ≤300 chars; multiline: ≤2000 chars (`:430`); cached by `free:` key (`:431`, `quiz-cache-shared.js:62-77`).

### Match (`callAIMatch`, `:435-457`)
- Digits in reply order → per-blank `optIdx` if in range; else split reply by `\n,;` → token i → `AQParse.mapTextsToIdx` against that blank's options (`:445-452`); zero valid pairs → throw `match-parse-fail` (`:453-455`).

### Paste/JSON answers (`parseAnswerJson` / `parseAnswerTextMap`, §1.5)
`letterToIdx` accepts int, digit-string, or single letter (`:1612-1619`); `toIdxArr` handles arrays/space-comma lists and filters by option count (`:1621-1635`).

### Fallback behavior on parse failure
- Choice: error propagates → in batch loop logged + per-question retry; in apply loop caught → status `Cau loi: …` but state still records `lastPage/lastQid` and run continues (`:1447-1450`).
- Backend-level fallback: ChatGPT fail → Free AI (`:366-380`); cache-first before any AI (`:406-412, :1156-1169`).
- Export's `aiPrompt` instructs the *external* AI to always answer junk/unreadable items with index 3 and never skip (`:1089-1091`).

---

## 7. What a desktop (Tauri) app needs to replicate

### 7.1 What MUST run inside the LMS page DOM (page-context required)

Everything that reads/writes the live `attempt.php` form or depends on the session cookie + same-origin:

1. Question parsing (`getQuestionData`/`exportItemOfDoc` equivalents) — needs `.que/.qtext/.answer` DOM (`content-lms.js:57-108, :820-921`).
2. Answer writing (`tickChoices/fillText/setMatch/clear*`, `:119-210`) — property + event writes on real inputs.
3. Answered detection, badges, status (`:110-116, :212-225`).
4. Next/Prev click + URL-change wait + page loop (`:467-500, :1469-1503`).
5. `fetchAttemptDoc` — **same-origin** fetch with the Moodle session cookie (`:798-818`); nav-page discovery from live navblock (`:779-796`).
6. Panel UI (or equivalent external UI that can reach into the page).
7. OCR image fetch — same-origin (or at least cookie-bearing) fetch of `.qtext img` (`:646-648`).
8. Resume logic hooks — must re-run on every page load (`:2006-2016`).

### 7.2 What is portable (no LMS DOM needed)

- All AI prompting + parsing: `build*Prompt`, `parseBatchMap`, `parseChoice`, `AQParse` (pure string functions) — `content-lms.js:239-261, 503-538, 382-394`; `quiz-cache-shared.js:117-195`.
- Backend routing/fallback (ChatGPT vs pollinations HTTP) — just HTTP + a bridge.
- Caches & bank: any local store (SQLite/JSON) replacing `chrome.storage.local` (schemas §1.6).
- Export JSON generation (given scraped items) — pure (`:1065-1105`).
- JSON/text answer parsing (`:1612-1743`) — pure.
- OCR itself: Windows.Media.Ocr callable directly from Rust (`windows` crate) — the whole native-messaging plumbing (`background.js:67-140`, `native-host/*`) exists only because the *extension* can't call WinRT; a desktop app deletes it and feeds image bytes straight to OCR (`ocr-host.ps1:70-91` logic).
- ChatGPT automation logic (`content-chatgpt.js`) — portable **if** the app controls a webview/CDP context in which it can run DOM JS on chatgpt.com.

### 7.3 Option comparison

| Feature | (a) LMS in app's own webview + same JS injected | (b) Drive user's Chrome via CDP (`--remote-debugging-port`) | (c) Screen OCR + manual fill |
|---|---|---|---|
| Session/login | App webview must log in to Moodle itself (own cookie jar); SSO/2FA must work in webview | **Full** — uses user's existing logged-in Chrome | Needs exported cookies for HTTP fetch, or screenshot-only |
| Scrape all pages (`fetchAttemptDoc`) | ✅ same-origin in webview | ✅ `Runtime.evaluate` in page, fetch with page cookies | ❌ or fragile (cookie replay / screenshot OCR of each page) |
| Write answers (radio/checkbox/text/match + events) | ✅ run `content-lms.js` write funcs verbatim | ✅ same JS via `Page.addScriptToEvaluateOnNewDocument`/`Runtime.evaluate` | ⚠️ coordinate clicks / accessibility automation — brittle, no `qid`, no events guarantee |
| Next-click page loop + resume | ✅ same URL hooks | ✅ same JS + `Page.frameNavigated` events | ⚠️ image-based page detection |
| Answer bank / auto-tick on load | ✅ swap `chrome.storage.local` for app store | ✅ same | ⚠️ only if page context re-created each load |
| OCR images in questions | ✅ Rust OCR, inject text back into DOM | ✅ same | 🔶 OCR is the *only* input channel; no DOM injection → prompt must concatenate OCR text itself |
| ChatGPT bridge | ✅ second app webview on chatgpt.com + `postMessage`/IPC replacing `chrome.runtime.sendMessage`; **must be logged in in app webview** | ✅ **best fit** — automate the user's *existing* logged-in ChatGPT tab with `content-chatgpt.js` as-is; same tab-picker/ping logic via CDP | ❌ no ChatGPT DOM → must switch to ChatGPT API / pollinations only |
| Free AI (pollinations) | ✅ plain HTTPS | ✅ plain HTTPS | ✅ plain HTTPS |
| Export download | ✅ tauri dialog | ✅ `Page.setDownloadBehavior` | ✅ |
| Effort / risk | Rewrite bridge + storage; Moodle may UA-check embedded webview; user logs in twice | One-time Chrome flag/profile; CDP surface large but all extension JS reusable nearly unchanged; must keep Chrome running with debugging port | Lowest code, lowest reliability; loses qid-level apply, resume, batch cache-key integrity, badges |

Concrete feature-per-option notes:
- **Option (a)** gives ~95 % parity: everything except the *bridge transport* (rewrite `chrome.runtime.sendMessage` → Tauri `invoke`/`postMessage`) and *storage* (`chrome.storage.local` → app store) changes; `content-lms.js` logic ports with a thin shim. The ChatGPT leg needs a second webview window (app-owned chatgpt.com session) — user must log in there once; the ping/composer/loginWall detection (`content-chatgpt.js:25-132`) works unchanged inside that webview.
- **Option (b)** is the highest-parity, lowest-invasion path: run *both* content scripts as-is in the user's real tabs (LMS tab already open with SSO), background.js logic moves into the Rust process (tab list via CDP `Target.getTargets`, `gptPing/gptAsk` via `Runtime.evaluate` returning promises). All selectors, resume, bank, OCR fetch, export work identically; only `chrome.*` APIs need a shim. Risks: requires Chrome started with debugging port (or `--remote-debugging-pipe`), and attaching to a profile already in use.
- **Option (c)** can at best do: fetch/export (with cookie hand-off), paste-apply of a precomputed answer map (bank) via simulated clicks, and pollinations solving. It cannot do ChatGPT DOM automation, precise qid mapping, event-correct writes, or reliable multi-page resume — i.e., it loses most of §1.4's guarantees.

### 7.4 Minimal porting checklist (from option a/b)

1. Shim: `chrome.storage.local` → store with identical key schemas (§1.6). `chrome.runtime.sendMessage` → IPC router implementing the 5 actions of §5 (`openChatGPT`, `gptPing`, `chatgptSolve`, `ocr`, `ocrPing`) with the same response shapes/timeouts (12 s ping, 150/160 s solve, 30 s OCR, 60 s OCR backoff).
2. OCR: replace native messaging with direct WinRT call preserving request `{imageB64, ext}` → `{ok, text}` semantics and the image prep pipeline (`content-lms.js:646-703`, incl. 1600px/0.9 → 1100px/0.75 fallback and 900 k b64 cap).
3. Keep the apply state machine verbatim (`processApplyStep`/`resumeFullSolveIfNeeded`, `content-lms.js:1316-1608`) — it encodes all Moodle timing traps (save-before-Next, duplicate-page guard, URL-change vs no-change branches, 3 h stale).
4. Keep "never auto-submit" (`content-lms.js:5`).
5. Drop: `ensureInjected`/tab reload workarounds (ext-install artifacts), `install.ps1` registry machinery, manifest permissions.

---

*Generated from source reads of all 8 files; every claim cites file:line. Extension source was not modified.*
