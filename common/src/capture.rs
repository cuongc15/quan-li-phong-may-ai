//! Chụp màn hình chính bằng Windows GDI, thu nhỏ và nén JPEG.

/// Ảnh đã chụp: (rộng, cao, dữ liệu JPEG)
pub type Shot = (u32, u32, Vec<u8>);

/// Mã hoá RGB8 sang JPEG.
pub fn encode_jpeg(rgb: &[u8], w: u32, h: u32, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity((w * h / 6) as usize);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(10, 95));
    enc.encode(rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
    Some(out)
}

/// Giải mã JPEG -> (w, h, RGBA8)
pub fn decode_to_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((w, h, img.into_raw()))
}

#[cfg(windows)]
pub fn screen_size() -> (u32, u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe { (GetSystemMetrics(SM_CXSCREEN).max(1) as u32, GetSystemMetrics(SM_CYSCREEN).max(1) as u32) }
}

#[cfg(not(windows))]
pub fn screen_size() -> (u32, u32) {
    (1920, 1080)
}

/// Chụp màn hình chính, thu về chiều rộng tối đa `max_w`, trả JPEG.
#[cfg(windows)]
pub fn capture_primary(max_w: u32, quality: u8, draw_cursor: bool) -> Option<Shot> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        if sw <= 0 || sh <= 0 {
            return None;
        }
        let (dw, dh) = if (sw as u32) > max_w {
            let dw = max_w as i32;
            let dh = ((sh as i64 * dw as i64) / sw as i64).max(1) as i32;
            (dw & !1, dh & !1)
        } else {
            (sw, sh)
        };

        let hdc_screen = GetDC(null_mut());
        if hdc_screen.is_null() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = dw;
        bmi.bmiHeader.biHeight = -dh; // top-down
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB;
        let mut bits: *mut core::ffi::c_void = null_mut();
        let hbm = CreateDIBSection(hdc_screen, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if hbm.is_null() || bits.is_null() {
            DeleteDC(hdc_mem);
            ReleaseDC(null_mut(), hdc_screen);
            return None;
        }
        let old = SelectObject(hdc_mem, hbm);
        SetStretchBltMode(hdc_mem, HALFTONE);
        SetBrushOrgEx(hdc_mem, 0, 0, null_mut());
        let ok = StretchBlt(hdc_mem, 0, 0, dw, dh, hdc_screen, 0, 0, sw, sh, SRCCOPY) != 0;
        if !ok {
            SelectObject(hdc_mem, old);
            DeleteObject(hbm);
            DeleteDC(hdc_mem);
            ReleaseDC(null_mut(), hdc_screen);
            return None;
        }

        if draw_cursor {
            let mut ci: CURSORINFO = std::mem::zeroed();
            ci.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
            if GetCursorInfo(&mut ci) != 0 && ci.flags == CURSOR_SHOWING && !ci.hCursor.is_null() {
                let cx = (ci.ptScreenPos.x as i64 * dw as i64 / sw as i64) as i32;
                let cy = (ci.ptScreenPos.y as i64 * dh as i64 / sh as i64) as i32;
                DrawIconEx(hdc_mem, cx, cy, ci.hCursor, 0, 0, 0, null_mut(), DI_NORMAL);
            }
        }
        GdiFlush();

        let n = (dw * dh) as usize;
        let src = std::slice::from_raw_parts(bits as *const u8, n * 4);
        let mut rgb = Vec::with_capacity(n * 3);
        for px in src.chunks_exact(4) {
            rgb.push(px[2]);
            rgb.push(px[1]);
            rgb.push(px[0]);
        }

        SelectObject(hdc_mem, old);
        DeleteObject(hbm);
        DeleteDC(hdc_mem);
        ReleaseDC(null_mut(), hdc_screen);

        let jpg = encode_jpeg(&rgb, dw as u32, dh as u32, quality)?;
        Some((dw as u32, dh as u32, jpg))
    }
}

#[cfg(not(windows))]
pub fn capture_primary(_max_w: u32, _quality: u8, _draw_cursor: bool) -> Option<Shot> {
    None
}
