//! T15 — ảnh capture → clipboard (`CF_DIB`) → dán `Ctrl+V` vào cửa sổ ChatGPT.
//!
//! Đường chuyển đổi (`png_data_url_to_dib`) là hàm thuần: không đụng Win32,
//! không mạng ⇒ unit test được với PNG do chính mình encode (roundtrip).
//! Phần Win32 (clipboard, foreground, `SendInput`) chỉ chạy khi command thật
//! gọi — test không mở clipboard, không gửi phím.
//!
//! **Giới hạn trung thực (ghi rõ, không che):**
//! - `set_dib_on_clipboard` gọi `EmptyClipboard` — ảnh **thay toàn bộ** nội
//!   dung clipboard đang có. Text `CF_UNICODETEXT` trước đó được đọc và giữ
//!   trong `SAVED_UNICODE_TEXT`, khôi phục được qua
//!   [`restore_saved_unicode_text`]; hepi KHÔNG tự động khôi phục vì làm vậy
//!   sẽ xoá ảnh vừa đặt (muốn có cả hai thì tự lưu file). Các dạng clipboard
//!   khác (file copy, ảnh khác) không lưu được ⇒ mất sau khi đặt ảnh — đây là
//!   hành vi chuẩn của mọi ứng dụng đặt ảnh clipboard.
//! - Byte alpha của DIB đặt cứng `255`: capture GDI 32bpp không mang alpha có
//!   nghĩa (thường là 0) — giữ 0 thì app đọc `CF_DIB` mà tôn trọng alpha sẽ
//!   thấy ảnh trong suốt.
//! - `paste_when_focused` chỉ gửi phím khi cửa sổ đích **thật sự** là
//!   foreground (`GetForegroundWindow` assert, R10) — fail ⇒ mã lỗi, không
//!   gửi mù vào cửa sổ khác.

use std::io::Cursor;
use std::sync::Mutex;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY, VK_CONTROL, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

use crate::{log, E, Res};

/// Text `CF_UNICODETEXT` bị ảnh thay thế — giữ ở đây để khôi phục được
/// (doc module: giới hạn trung thực, R1 tinh thần — không phá không khôi phục).
static SAVED_UNICODE_TEXT: Mutex<Option<Vec<u16>>> = Mutex::new(None);

/// Base64 → bytes, thuần (không thêm dependency — `hepi-core` không có base64
/// trong cây dependency). Nhận padding `=` và whitespace; ký tự sai ⇒ `None`.
fn b64_decode(s: &str) -> Option<Vec<u8>> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut rev = [0xFFu8; 256];
    for (i, c) in T.iter().enumerate() {
        rev[*c as usize] = i as u8;
    }
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for c in s.bytes() {
        match c {
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => {}
        }
        let v = rev[c as usize];
        if v == 0xFF {
            return None;
        }
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// PNG data URL (`data:image/png;base64,…`) **hoặc** base64 thuần → blob
/// `CF_DIB`: `BITMAPINFOHEADER` 40 byte (32bpp, `BI_RGB`, bottom-up) + pixel
/// BGRA. Hàm thuần — không đụng clipboard, không Win32.
///
/// Lỗi input (base64 rác, PNG hỏng) ⇒ `E_STATE` — không bao giờ panic.
pub fn png_data_url_to_dib(data_url: &str) -> Res<Vec<u8>> {
    let b64 = data_url
        .split_once("base64,")
        .map(|(_, rest)| rest)
        .unwrap_or(data_url);
    let bytes = b64_decode(b64).ok_or(E::State)?;
    decode_png_to_dib(&bytes)
}

/// Decode PNG (đã normalize về 8-bit grayscale/color) → blob DIB.
fn decode_png_to_dib(png_bytes: &[u8]) -> Res<Vec<u8>> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    // EXPAND + STRIP_16: palette/tRNS/16-bit đều về 8-bit ⇒ chỉ còn
    // Gray / GrayAlpha / Rgb / Rgba (xử lý hết bên dưới).
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|_| E::State)?;
    let mut frame = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut frame).map_err(|_| E::State)?;
    let (w, h) = (info.width as usize, info.height as usize);
    if w == 0 || h == 0 {
        return Err(E::State);
    }
    let src_px = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        // EXPAND đã xử lý palette — không tới đây; phòng thủ thay vì panic.
        png::ColorType::Indexed => return Err(E::State),
    };
    let src_stride = w * src_px;
    if frame.len() < src_stride * h {
        return Err(E::State);
    }

    // DIB: 32bpp BI_RGB, stride = w*4 (luôn chia hết cho 4 ⇒ không padding).
    let dst_stride = w * 4;
    let mut dib = vec![0u8; 40 + dst_stride * h];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes()); // biSize
    dib[4..8].copy_from_slice(&(w as i32).to_le_bytes()); // biWidth
    dib[8..12].copy_from_slice(&(h as i32).to_le_bytes()); // biHeight > 0 ⇒ bottom-up
    dib[12..14].copy_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib[14..16].copy_from_slice(&32u16.to_le_bytes()); // biBitCount
    // biCompression = 0 (BI_RGB) và mọi trường còn lại = 0 — đã zero-init.

    for y in 0..h {
        let src = &frame[y * src_stride..(y + 1) * src_stride];
        // Ghi bottom-up: hàng PNG đầu tiên (trên cùng) nằm CUỐI DIB.
        let dst_row = 40 + (h - 1 - y) * dst_stride;
        for x in 0..w {
            let s = &src[x * src_px..];
            let (b, g, r) = if src_px >= 3 {
                // PNG xuất RGB — DIB cần BGR (thứ tự byte đổi chỗ).
                (s[2], s[1], s[0])
            } else {
                (s[0], s[0], s[0]) // Gray / GrayAlpha
            };
            let d = dst_row + x * 4;
            dib[d] = b;
            dib[d + 1] = g;
            dib[d + 2] = r;
            dib[d + 3] = 255; // alpha cứng — xem doc module
        }
    }
    Ok(dib)
}

/// Mở clipboard, thử tối đa 10×20 ms (app khác có thể đang giữ).
unsafe fn open_clipboard_with_retry() -> Res<()> {
    for _ in 0..10 {
        if OpenClipboard(HWND::default()).is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Err(E::Access)
}

/// Đặt một khối bytes lên clipboard — clipboard ĐÃ mở, format đã Empty.
///
/// Trách nhiệm với handle: `SetClipboardData` thành công ⇒ hệ thống sở hữu
/// handle (KHÔNG `GlobalFree` — double-free); thất bại ⇒ mình vẫn sở hữu ⇒
/// free trước khi thoát (R1 tinh thần: mỗi resource có đúng một chủ sở hữu).
unsafe fn place_block(format: u32, bytes: &[u8]) -> Res<()> {
    EmptyClipboard().map_err(|_| E::Access)?;
    let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|_| E::Access)?;
    let p = GlobalLock(h);
    if p.is_null() {
        let _ = GlobalFree(h);
        return Err(E::Access);
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
    let _ = GlobalUnlock(h);
    if SetClipboardData(format, HANDLE(h.0)).is_err() {
        let _ = GlobalFree(h);
        return Err(E::Access);
    }
    Ok(())
}

/// Text `CF_UNICODETEXT` hiện có — chỉ gọi khi ĐÃ `OpenClipboard`. Cắt theo
/// kích thước khối (NUL-terminated) để không đọc tràn ra ngoài.
unsafe fn read_unicode_text() -> Option<Vec<u16>> {
    let h = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
    let raw = HGLOBAL(h.0);
    let p = GlobalLock(raw);
    if p.is_null() {
        return None;
    }
    let max = GlobalSize(raw) / 2;
    let base = p as *const u16;
    let mut len = 0usize;
    while len < max && *base.add(len) != 0 {
        len += 1;
    }
    let out = std::slice::from_raw_parts(base, len).to_vec();
    let _ = GlobalUnlock(raw);
    Some(out)
}

/// Đặt blob `CF_DIB` lên clipboard. Text cũ (nếu có) được lưu vào
/// [`restore_saved_unicode_text`] — xem giới hạn ở doc module.
pub fn set_dib_on_clipboard(dib: &[u8]) -> Res<()> {
    if dib.len() < 40 {
        return Err(E::State);
    }
    let saved = unsafe {
        open_clipboard_with_retry()?;
        // Đọc text cũ SAU khi mở, TRƯỚC khi EmptyClipboard.
        let prev = read_unicode_text();
        let r = place_block(CF_DIB.0 as u32, dib);
        let _ = CloseClipboard();
        if r.is_ok() {
            *SAVED_UNICODE_TEXT.lock().unwrap_or_else(|p| p.into_inner()) = prev;
            log::line("ClipboardImage", "dib set; prior CF_UNICODETEXT saved");
        }
        r
    };
    saved
}

/// Đặt lại text đã lưu trước khi ảnh ghi đè. `false` = không có gì để khôi
/// phục (chưa từng bị thay, hoặc text rỗng). Không tự gọi sau mỗi lần đặt ảnh
/// — làm vậy sẽ xoá ảnh (doc module).
pub fn restore_saved_unicode_text() -> Res<bool> {
    let text = SAVED_UNICODE_TEXT
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let Some(text) = text.filter(|t| !t.is_empty()) else {
        return Ok(false);
    };
    // NUL terminator bắt buộc cho CF_UNICODETEXT.
    let mut bytes = Vec::with_capacity((text.len() + 1) * 2);
    for u in text.iter().chain(std::iter::once(&0u16)) {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    unsafe {
        open_clipboard_with_retry()?;
        let r = place_block(CF_UNICODETEXT.0 as u32, &bytes);
        let _ = CloseClipboard();
        r?;
    }
    log::line("ClipboardImage", "prior CF_UNICODETEXT restored");
    Ok(true)
}

/// `hwnd` có đang là cửa sổ foreground không (assert trước khi gửi input).
pub fn foreground_is(hwnd: HWND) -> bool {
    unsafe { GetForegroundWindow() == hwnd }
}

/// Thử đưa `hwnd` lên foreground. Bên thứ ba có thể chặn (`SetForegroundWindow`
/// có luật foreground-lock của Windows) — caller MUST verify bằng
/// [`foreground_is`] thay vì tin dòng trả về.
pub fn set_foreground(hwnd: HWND) {
    unsafe {
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Gửi `Ctrl+V` bằng `SendInput` — CHỈ khi `hwnd` đang foreground (R10: assert
/// trạng thái OS trước khi ghi input; không bao giờ gửi phím vào cửa sổ khác).
pub fn paste_when_focused(hwnd: HWND) -> Res<()> {
    if !foreground_is(hwnd) {
        return Err(E::State);
    }
    let mk = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let seq = [
        mk(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        mk(VK_V, KEYBD_EVENT_FLAGS(0)),
        mk(VK_V, KEYEVENTF_KEYUP),
        mk(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    let sent = unsafe { SendInput(&seq, std::mem::size_of::<INPUT>() as i32) };
    if sent != seq.len() as u32 {
        return Err(E::Access);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Base64 encode (test-only) — cùng thuật toán với `commands.rs::base64`.
    fn b64encode(data: &[u8]) -> String {
        const T: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
        for c in data.chunks(3) {
            let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
            let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
            out.push(T[(n >> 18) as usize & 63] as char);
            out.push(T[(n >> 12) as usize & 63] as char);
            out.push(if c.len() > 1 {
                T[(n >> 6) as usize & 63] as char
            } else {
                '='
            });
            out.push(if c.len() > 2 {
                T[n as usize & 63] as char
            } else {
                '='
            });
        }
        out
    }

    /// Roundtrip PNG → DIB trên ảnh 2×2 có màu biết trước: header đúng,
    /// thứ tự bottom-up đúng, BGRA đúng, alpha cứng 255; base64 thuần cũng
    /// chạy; input rác ⇒ `E_STATE` (không panic).
    #[test]
    fn dib_conversion_roundtrip_tiny_png() {
        // Hàng trên: đỏ, xanh lá — hàng dưới: xanh dương, vàng (RGBA).
        let rgba: [u8; 16] = [
            255, 0, 0, 255, 0, 255, 0, 255, // row 0
            0, 0, 255, 255, 255, 255, 0, 255, // row 1
        ];
        let png = crate::capture::encode_png(&rgba, 2, 2).expect("encode tiny png");
        let url = format!("data:image/png;base64,{}", b64encode(&png));
        let dib = png_data_url_to_dib(&url).expect("convert");

        // BITMAPINFOHEADER little-endian (40 byte, 2×2, 32bpp, BI_RGB).
        assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 2);
        assert_eq!(
            i32::from_le_bytes(dib[8..12].try_into().unwrap()),
            2,
            "biHeight > 0 = bottom-up"
        );
        assert_eq!(u16::from_le_bytes(dib[12..14].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 32);
        assert_eq!(u32::from_le_bytes(dib[16..20].try_into().unwrap()), 0); // BI_RGB
        assert_eq!(dib.len(), 40 + 2 * 2 * 4);

        // DIB row 0 = PNG row 1 (bottom-up), BGRA + alpha 255.
        assert_eq!(&dib[40..44], &[255, 0, 0, 255]); // xanh dương → B=255
        assert_eq!(&dib[44..48], &[0, 255, 255, 255]); // vàng
        // DIB row 1 = PNG row 0.
        assert_eq!(&dib[48..52], &[0, 0, 255, 255]); // đỏ → R=255
        assert_eq!(&dib[52..56], &[0, 255, 0, 255]); // xanh lá → G=255

        // Base64 thuần (không prefix data URL) ⇒ cùng kết quả.
        let plain = png_data_url_to_dib(&b64encode(&png)).expect("plain base64");
        assert_eq!(plain, dib);

        // Input rác ⇒ E_STATE, không panic, không đoán.
        assert_eq!(png_data_url_to_dib("data:image/png;base64,!!"), Err(E::State));
        assert_eq!(png_data_url_to_dib(""), Err(E::State));
        assert_eq!(
            png_data_url_to_dib("data:image/png;base64,"),
            Err(E::State),
            "empty bytes is not a PNG"
        );
        assert_eq!(
            png_data_url_to_dib("data:image/png;base64,AAAA"),
            Err(E::State),
            "valid base64 of non-PNG data"
        );
    }
}
