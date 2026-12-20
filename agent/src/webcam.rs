//! Thu hình trực tiếp từ Camera / Webcam trên máy trạm bằng Windows Media Foundation.
//! Tự động hỗ trợ mọi chuẩn UVC Webcam phổ biến (RGB32, YUY2, NV12, MJPEG) mà không cần cài thêm DLL rời.

use crate::state::{send, send_img, st};
use qlpm_common::proto::ToTeacher;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
mod mf {
    use qlpm_common::capture::encode_jpeg;
    use std::slice;
    use windows::core::GUID;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_MULTITHREADED};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum PixelFmt {
        Rgb32,
        Yuy2,
        Nv12,
        Mjpg,
    }

    pub struct WebcamCapture {
        source: IMFMediaSource,
        reader: IMFSourceReader,
        stream_idx: u32,
        width: u32,
        height: u32,
        stride: i32,
        fmt: PixelFmt,
    }

    impl Drop for WebcamCapture {
        fn drop(&mut self) {
            unsafe {
                // Tắt hoàn toàn phần cứng Camera để đèn báo Webcam tắt ngay lập tức khi dừng xem
                let _ = self.source.Shutdown();
            }
        }
    }

    fn init_com_and_mf() -> Result<(), String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).map_err(|e| format!("Lỗi khởi tạo Media Foundation: {e}"))
        }
    }

    pub fn list_cameras() -> Vec<String> {
        if init_com_and_mf().is_err() {
            return Vec::new();
        }
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            if MFCreateAttributes(&mut attrs, 1).is_err() {
                return Vec::new();
            }
            let Some(attrs) = attrs else {
                return Vec::new();
            };
            if attrs
                .SetGUID(
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
                )
                .is_err()
            {
                return Vec::new();
            }

            let mut ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count: u32 = 0;
            if MFEnumDeviceSources(&attrs, &mut ptr, &mut count).is_err() || ptr.is_null() || count == 0 {
                if !ptr.is_null() {
                    CoTaskMemFree(Some(ptr as *const _));
                }
                return Vec::new();
            }

            let items = slice::from_raw_parts_mut(ptr, count as usize);
            let mut names = Vec::with_capacity(count as usize);
            for (idx, slot) in items.iter_mut().enumerate() {
                if let Some(act) = slot.take() {
                    let mut pwstr = windows::core::PWSTR::null();
                    let mut cch = 0u32;
                    let name = if act
                        .GetAllocatedString(&MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, &mut pwstr, &mut cch)
                        .is_ok()
                        && !pwstr.is_null()
                    {
                        let s = String::from_utf16_lossy(slice::from_raw_parts(pwstr.0, cch as usize));
                        CoTaskMemFree(Some(pwstr.0 as *const _));
                        s.trim().to_string()
                    } else {
                        format!("Camera #{}", idx + 1)
                    };
                    names.push(if name.is_empty() {
                        format!("Camera #{}", idx + 1)
                    } else {
                        name
                    });
                }
            }
            CoTaskMemFree(Some(ptr as *const _));
            names
        }
    }

    impl WebcamCapture {
        pub fn open(cam_idx: usize) -> Result<Self, String> {
            init_com_and_mf()?;
            unsafe {
                let mut attrs: Option<IMFAttributes> = None;
                MFCreateAttributes(&mut attrs, 1).map_err(|e| format!("MFCreateAttributes: {e}"))?;
                let attrs = attrs.ok_or_else(|| "Không tạo được thuộc tính tìm Camera".to_string())?;
                attrs
                    .SetGUID(
                        &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                        &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
                    )
                    .map_err(|e| format!("SetGUID VIDCAP: {e}"))?;

                let mut ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
                let mut count: u32 = 0;
                MFEnumDeviceSources(&attrs, &mut ptr, &mut count)
                    .map_err(|e| format!("Không quét được thiết bị Camera: {e}"))?;
                if ptr.is_null() || count == 0 {
                    if !ptr.is_null() {
                        CoTaskMemFree(Some(ptr as *const _));
                    }
                    return Err("Máy trạm không có Webcam / Camera được kết nối.".into());
                }

                let chosen_idx = cam_idx.min((count - 1) as usize);
                let items = slice::from_raw_parts_mut(ptr, count as usize);
                let mut chosen_act: Option<IMFActivate> = None;
                for (i, slot) in items.iter_mut().enumerate() {
                    let act = slot.take();
                    if i == chosen_idx {
                        chosen_act = act;
                    }
                }
                CoTaskMemFree(Some(ptr as *const _));

                let act = chosen_act.ok_or_else(|| "Không truy cập được thiết bị Camera đã chọn.".to_string())?;
                let source: IMFMediaSource = act.ActivateObject().map_err(|e| {
                    format!("Không mở được Camera (có thể đang bận hoặc bị tắt quyền riêng tư Camera trên Windows): {e}")
                })?;

                let mut rd_attrs: Option<IMFAttributes> = None;
                MFCreateAttributes(&mut rd_attrs, 1).map_err(|e| format!("MFCreateAttributes reader: {e}"))?;
                let rd_attrs = rd_attrs.ok_or_else(|| "Lỗi tạo thuộc tính SourceReader".to_string())?;
                // Cho phép Media Foundation tự chuyển đổi màu phần cứng/phần mềm sang RGB32
                let _ = rd_attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);

                let reader = MFCreateSourceReaderFromMediaSource(&source, &rd_attrs).map_err(|e| {
                    let _ = source.Shutdown();
                    format!("Không khởi tạo được luồng đọc Camera: {e}")
                })?;

                let stream_idx = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
                let candidates: &[(GUID, PixelFmt)] = &[
                    (MFVideoFormat_RGB32, PixelFmt::Rgb32),
                    (MFVideoFormat_YUY2, PixelFmt::Yuy2),
                    (MFVideoFormat_NV12, PixelFmt::Nv12),
                    (MFVideoFormat_MJPG, PixelFmt::Mjpg),
                ];

                let mut negotiated_fmt: Option<PixelFmt> = None;
                for (guid, pfmt) in candidates {
                    if let Ok(mt) = MFCreateMediaType() {
                        let _ = mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
                        let _ = mt.SetGUID(&MF_MT_SUBTYPE, guid);
                        if reader.SetCurrentMediaType(stream_idx, None, &mt).is_ok() {
                            negotiated_fmt = Some(*pfmt);
                            break;
                        }
                    }
                }

                let cur_mt = reader.GetCurrentMediaType(stream_idx).map_err(|e| {
                    let _ = source.Shutdown();
                    format!("Không đọc được định dạng khung hình Camera: {e}")
                })?;

                let fmt = if let Some(f) = negotiated_fmt {
                    f
                } else {
                    let sub = cur_mt.GetGUID(&MF_MT_SUBTYPE).unwrap_or(MFVideoFormat_RGB32);
                    if sub == MFVideoFormat_RGB32 {
                        PixelFmt::Rgb32
                    } else if sub == MFVideoFormat_YUY2 {
                        PixelFmt::Yuy2
                    } else if sub == MFVideoFormat_NV12 {
                        PixelFmt::Nv12
                    } else if sub == MFVideoFormat_MJPG {
                        PixelFmt::Mjpg
                    } else {
                        let _ = source.Shutdown();
                        return Err("Định dạng màu của Camera không tương thích.".into());
                    }
                };

                let size_packed = cur_mt.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| {
                    let _ = source.Shutdown();
                    format!("Không xác định được kích thước ảnh Camera: {e}")
                })?;
                let width = ((size_packed >> 32) as u32).max(1);
                let height = ((size_packed & 0xFFFF_FFFF) as u32).max(1);
                let default_stride = match fmt {
                    PixelFmt::Rgb32 => (width * 4) as i32,
                    PixelFmt::Yuy2 => (width * 2) as i32,
                    PixelFmt::Nv12 => width as i32,
                    PixelFmt::Mjpg => width as i32,
                };
                let stride = cur_mt
                    .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                    .map(|u| u as i32)
                    .unwrap_or(default_stride);

                Ok(Self {
                    source,
                    reader,
                    stream_idx,
                    width,
                    height,
                    stride: if stride == 0 { default_stride } else { stride },
                    fmt,
                })
            }
        }

        pub fn grab_jpeg(&self, max_w: u32, quality: u8) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
            unsafe {
                // Thử tối đa 4 lần đọc mẫu ngắn để vượt qua nhịp khởi động ban đầu của cảm biến Webcam
                for _ in 0..4 {
                    let mut flags: u32 = 0;
                    let mut sample: Option<IMFSample> = None;
                    self.reader
                        .ReadSample(
                            self.stream_idx,
                            0,
                            None,
                            Some(&mut flags),
                            None,
                            Some(&mut sample),
                        )
                        .map_err(|e| format!("Lỗi đọc khung hình Camera: {e}"))?;

                    if (flags & (MF_SOURCE_READERF_ERROR.0 as u32)) != 0 {
                        return Err("Thiết bị Camera đã bị rút ra hoặc ngừng phản hồi.".into());
                    }

                    let Some(sample) = sample else {
                        std::thread::sleep(std::time::Duration::from_millis(25));
                        continue;
                    };

                    let buf = sample
                        .ConvertToContiguousBuffer()
                        .map_err(|e| format!("ConvertToContiguousBuffer: {e}"))?;
                    let mut raw_ptr: *mut u8 = std::ptr::null_mut();
                    let mut cur_len: u32 = 0;
                    buf.Lock(&mut raw_ptr, None, Some(&mut cur_len))
                        .map_err(|e| format!("Buffer Lock: {e}"))?;

                    if raw_ptr.is_null() || cur_len == 0 {
                        let _ = buf.Unlock();
                        continue;
                    }
                    let data = slice::from_raw_parts(raw_ptr, cur_len as usize);
                    let encoded = self.convert_and_encode(data, max_w.max(160), quality);
                    let _ = buf.Unlock();
                    return Ok(encoded);
                }
                Ok(None)
            }
        }

        fn convert_and_encode(&self, data: &[u8], max_w: u32, quality: u8) -> Option<(u32, u32, Vec<u8>)> {
            let sw = self.width as usize;
            let sh = self.height as usize;
            if sw == 0 || sh == 0 {
                return None;
            }

            if self.fmt == PixelFmt::Mjpg {
                let img = image::load_from_memory(data).ok()?;
                let resized = if self.width > max_w {
                    let nh = ((self.height as u64 * max_w as u64) / self.width as u64).max(1) as u32;
                    img.resize_exact(max_w, nh, image::imageops::FilterType::Triangle)
                } else {
                    img
                };
                let rgb = resized.to_rgb8();
                let (dw, dh) = rgb.dimensions();
                let jpg = encode_jpeg(rgb.as_raw(), dw, dh, quality)?;
                return Some((dw, dh, jpg));
            }

            let (dw, dh) = if self.width > max_w {
                let w = (max_w & !1).max(2) as usize;
                let h = (((sh * w) / sw) & !1).max(2);
                (w, h)
            } else {
                (sw, sh)
            };

            let mut rgb = vec![0u8; dw * dh * 3];
            match self.fmt {
                PixelFmt::Rgb32 => {
                    let abs_stride = self.stride.unsigned_abs() as usize;
                    if data.len() < abs_stride.saturating_mul(sh.saturating_sub(1)) + sw * 4 {
                        return None;
                    }
                    let bottom_up = self.stride < 0;
                    for dy in 0..dh {
                        let sy_logical = (dy * sh) / dh;
                        let sy = if bottom_up { sh - 1 - sy_logical } else { sy_logical };
                        let row = &data[sy * abs_stride..];
                        let out_row = &mut rgb[dy * dw * 3..(dy + 1) * dw * 3];
                        for dx in 0..dw {
                            let sx = (dx * sw) / dw;
                            let p = sx * 4;
                            if p + 2 < row.len() {
                                out_row[dx * 3] = row[p + 2];
                                out_row[dx * 3 + 1] = row[p + 1];
                                out_row[dx * 3 + 2] = row[p];
                            }
                        }
                    }
                }
                PixelFmt::Yuy2 => {
                    let abs_stride = (self.stride.unsigned_abs() as usize).max(sw * 2);
                    if data.len() < abs_stride.saturating_mul(sh.saturating_sub(1)) + sw * 2 {
                        return None;
                    }
                    for dy in 0..dh {
                        let sy = (dy * sh) / dh;
                        let row = &data[sy * abs_stride..];
                        let out_row = &mut rgb[dy * dw * 3..(dy + 1) * dw * 3];
                        for dx in 0..dw {
                            let sx = (dx * sw) / dw;
                            let pair = (sx & !1) * 2;
                            if pair + 3 < row.len() {
                                let y = if (sx & 1) == 0 { row[pair] } else { row[pair + 2] };
                                let u = row[pair + 1];
                                let v = row[pair + 3];
                                let (r, g, b) = yuv_to_rgb(y, u, v);
                                out_row[dx * 3] = r;
                                out_row[dx * 3 + 1] = g;
                                out_row[dx * 3 + 2] = b;
                            }
                        }
                    }
                }
                PixelFmt::Nv12 => {
                    let abs_stride = (self.stride.unsigned_abs() as usize).max(sw);
                    let uv_offset = abs_stride * sh;
                    if data.len() < uv_offset + abs_stride * (sh / 2) {
                        return None;
                    }
                    for dy in 0..dh {
                        let sy = (dy * sh) / dh;
                        let y_row = &data[sy * abs_stride..];
                        let uv_row = &data[uv_offset + (sy / 2) * abs_stride..];
                        let out_row = &mut rgb[dy * dw * 3..(dy + 1) * dw * 3];
                        for dx in 0..dw {
                            let sx = (dx * sw) / dw;
                            let uv_idx = sx & !1;
                            if sx < y_row.len() && uv_idx + 1 < uv_row.len() {
                                let (r, g, b) = yuv_to_rgb(y_row[sx], uv_row[uv_idx], uv_row[uv_idx + 1]);
                                out_row[dx * 3] = r;
                                out_row[dx * 3 + 1] = g;
                                out_row[dx * 3 + 2] = b;
                            }
                        }
                    }
                }
                PixelFmt::Mjpg => unreachable!(),
            }

            let jpg = encode_jpeg(&rgb, dw as u32, dh as u32, quality)?;
            Some((dw as u32, dh as u32, jpg))
        }
    }

    #[inline]
    fn yuv_to_rgb(y: u8, u: u8, v: u8) -> (u8, u8, u8) {
        let c = (y as i32 - 16).max(0);
        let d = u as i32 - 128;
        let e = v as i32 - 128;
        let r = ((298 * c + 409 * e + 128) >> 8).clamp(0, 255) as u8;
        let g = ((298 * c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u8;
        let b = ((298 * c + 516 * d + 128) >> 8).clamp(0, 255) as u8;
        (r, g, b)
    }
}

#[cfg(windows)]
pub fn list_cameras() -> Vec<String> {
    mf::list_cameras()
}

#[cfg(not(windows))]
pub fn list_cameras() -> Vec<String> {
    Vec::new()
}

/// Luồng nền quản lý phiên thu hình Camera theo yêu cầu từ máy giáo viên.
/// Khi giáo viên đóng tab/cửa sổ Camera (`cam_stream == None`), phần cứng Camera được giải phóng ngay.
pub fn start_webcam_worker() {
    #[cfg(windows)]
    thread::spawn(|| {
        let mut active: Option<(u8, mf::WebcamCapture)> = None;
        let mut last_err_sent: Option<(u8, Instant)> = None;

        loop {
            let desired = {
                let s = st();
                if s.connected {
                    s.cam_stream
                } else {
                    None
                }
            };

            let Some((cam_idx, max_w, quality, fps)) = desired else {
                if active.is_some() {
                    active = None;
                }
                last_err_sent = None;
                thread::sleep(Duration::from_millis(180));
                continue;
            };

            let need_reopen = active.as_ref().map(|(idx, _)| *idx != cam_idx).unwrap_or(true);
            if need_reopen {
                active = None;
                if let Some((err_idx, when)) = last_err_sent {
                    if err_idx == cam_idx && when.elapsed() < Duration::from_secs(12) {
                        thread::sleep(Duration::from_millis(300));
                        continue;
                    }
                }
                match mf::WebcamCapture::open(cam_idx as usize) {
                    Ok(cap) => {
                        last_err_sent = None;
                        active = Some((cam_idx, cap));
                    }
                    Err(err) => {
                        if last_err_sent.map(|(i, _)| i != cam_idx).unwrap_or(true) {
                            send(ToTeacher::CameraError { error: err }, Vec::new());
                        }
                        last_err_sent = Some((cam_idx, Instant::now()));
                        thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                }
            }

            let t0 = Instant::now();
            if let Some((_, ref cap)) = active {
                match cap.grab_jpeg(max_w, quality) {
                    Ok(Some((w, h, jpg))) => {
                        send_img(ToTeacher::CamFrame { w, h }, jpg);
                    }
                    Ok(None) => {}
                    Err(err) => {
                        send(ToTeacher::CameraError { error: err }, Vec::new());
                        active = None;
                        last_err_sent = Some((cam_idx, Instant::now()));
                    }
                }
            }

            let period = Duration::from_millis(1000 / (fps.max(1) as u64));
            if let Some(rest) = period.checked_sub(t0.elapsed()) {
                thread::sleep(rest);
            }
        }
    });
}
