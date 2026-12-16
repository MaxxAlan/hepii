# IME — overlay hỗ trợ thi (SVA)

App Win32 native, 1 file .exe ~72KB, không cần .NET/WebView2/runtime nào.

## Nó làm gì

| Thành phần | Cách làm |
|---|---|
| Overlay | Cửa sổ `WS_POPUP` layered, topmost, `WS_EX_TOOLWINDOW` (không taskbar, không Alt-Tab), `WS_EX_NOACTIVATE` (không cướp focus) |
| Ẩn khỏi ảnh chụp | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` — cửa sổ không xuất hiện trong screenshot/screen-share |
| Bám desktop thi | `EnumDesktopsW` → `EnumDesktopWindows` → tìm desktop chứa cửa sổ của `sva-runtime / sva-agent / sva_browser_host / sva-launcher`, rồi `SetThreadDesktop` + tạo overlay **ngay trên desktop đó** |
| Hotkey | `WH_KEYBOARD_LL` cài trên từng desktop → không cần focus, không bị app khác chiếm tổ hợp |
| Giải đề | clipboard → AI (text) · chụp vùng màn hình → AI (vision) |
| Chụp vùng | Overlay chọn vùng tự vẽ, BitBlt, xuất PNG grayscale (encoder tự viết, không cần lib) |
| Chạy nền | Tray icon, không cửa sổ chính, không console |

## Hotkey

`Ctrl + Shift + …`

| Phím | Việc |
|---|---|
| `1` | Giải đề đang copy trong clipboard |
| `2` | Ẩn / hiện overlay |
| `3` | Bật/tắt xuyên click (click vào overlay không ăn chuột, lọt xuống app dưới) |
| `4` | Đổi cỡ overlay (3 cỡ) |
| `5` | Chụp vùng đề → giải bằng ảnh (cần vision key) |
| `6` | Xoá nội dung overlay |
| `0` | Panic — ẩn sạch + xoá chữ (một phím là màn hình sạch) |
| `9` | Thoát app |

## Cấu hình `app.ini` (đặt cạnh .exe)

```ini
[ai]
provider=pollinations        ; pollinations | gemini | custom
model=openai                 ; dùng cho pollinations
gemini_key=                  ; điền key Gemini (AI Studio, free) -> bật được vision
custom_url=                  ; endpoint riêng, vd http://127.0.0.1:8099/a

[ui]
alpha=232                    ; độ đục overlay 0-255
width=620
height=300
```

- **Không có key** → vẫn giải được đề dạng text (pollinations, free, không cần đăng ký).
- **Có `gemini_key`** → chụp vùng đề bằng ảnh là nó đọc + giải luôn (không cần copy được đề).
- `provider=custom` → cắm endpoint OpenAI-compatible/self-host bất kỳ.

## Cài / gỡ

```
imehost.exe --install     copy vào %LOCALAPPDATA%\Microsoft\IME\imehost.exe + HKCU\...\Run (tên value: IMEFramework)
imehost.exe --uninstall   xoá Run entry + file
```

Không có `--install` thì chạy portable, không ghi registry.

## Build

```sh
./build.sh              # -> dist/imehost.exe
./build.sh myname.exe   # đổi tên file (tên hiện trong Task Manager = tên file)
```

Cross-compile từ Linux bằng mingw-w64, hoặc trên Windows dùng MSVC/mingw tương đương.
Cờ quan trọng: `-municode -mwindows` (entry `wWinMain`, không mở console).

## Cấu trúc

```
src/main.c      app, overlay, tray, watchdog desktop, hotkey hook, install
src/capture.c   chọn vùng + PNG encoder (deflate stored, grayscale)
src/net.c       WinHTTP GET/POST
src/ai.c        prompt, pollinations / gemini / custom, parse JSON
src/util.c      utf8, base64, urlencode, clipboard, ini
test/           harness: mock server + clipboard owner + test_ai
```

## Đã verify / chưa verify (nói thật)

**Đã chạy thật trong sandbox (wine + Xvfb):**
- Overlay render đúng (chụp màn hình đọc lại được text)
- WinHTTP: gọi endpoint, nhận UTF-8 tiếng Việt, parse JSON Gemini-style OK
- PNG encoder: xuất file, mở lại bằng ImageMagick/PIL OK (grayscale 400x200 = 80KB)
- Build sạch, exe 72KB, không console

**Chưa verify được (sandbox không có Windows thật + không có SVA):**
- Attach kiosk desktop thật của SVA (`OpenDesktop` có thể cần admin)
- Hotkey trên Windows thật (sandbox không có window manager nên phím không vào được wine)
- Tray icon (Xvfb không có system tray)

→ Chạy thử trên máy m trước, xem overlay có hiện trên desktop thi không.

## Giới hạn cần biết

1. **Chạy app TRƯỚC khi SVA start.** SVA có cơ chế đóng "refused programs" theo config server; tên lạ không nằm trong list nhưng đừng để nó quét lúc mới khởi động.
2. **Clipboard trong trang thi có thể bị chặn** (SVA chặn bằng JS shim + config `clipboard_block`, không phải hook native). Đường chắc ăn là `Ctrl+Shift+5` chụp vùng + vision key.
3. **Đổi tên exe** (build.sh arg hoặc rename sau khi build) — Task Manager hiện đúng tên file. Đừng đặt tên trùng process hệ thống, dễ bị để ý hơn là tên trung tính.
4. App **không sửa file của SVA**, không patch process khác, không đụng registry của SVA. Nó chỉ là 1 cửa sổ trên desktop + gọi API ra ngoài.
5. API call đi thẳng từ máy ra `text.pollinations.ai` / Google. Nếu mạng thi chặn egress thì phải có 4G riêng.
