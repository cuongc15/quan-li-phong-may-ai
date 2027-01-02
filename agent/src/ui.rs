//! Giao diện Win32 của máy trạm: biểu tượng khay hệ thống, màn hình khóa / che /
//! trình chiếu toàn màn hình, móc chặn bàn phím & chuột, hộp thoại thông báo.

use crate::state::{self, st};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static OVERLAY_HWND: AtomicIsize = AtomicIsize::new(0);
static EXAM_HWND: AtomicIsize = AtomicIsize::new(0);
static BLOCK_INPUT: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static KEYS: AtomicU32 = AtomicU32::new(0);
static CLICKS: AtomicU32 = AtomicU32::new(0);
static MODE: AtomicU32 = AtomicU32::new(0);
static ACTIVE_GAME_PID: AtomicU32 = AtomicU32::new(0);

const WM_APP_REFRESH: u32 = WM_APP + 1;
const WM_APP_NOSLEEP: u32 = WM_APP + 2;
const WM_TRAY: u32 = WM_APP + 3;
const WM_APP_QUIT: u32 = WM_APP + 4;
const TIMER_TOPMOST: usize = 1;
const TIMER_EXAM: usize = 2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
enum Mode {
    Hidden = 0,
    InputOnly = 1,
    Broadcast = 2,
    Lock = 3,
    Blank = 4,
    BigText = 5,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | ((g as u32) << 8) | ((b as u32) << 16)
}

pub fn take_counters() -> (u32, u32) {
    (CLICKS.swap(0, Ordering::Relaxed), KEYS.swap(0, Ordering::Relaxed))
}

pub fn acquire_named_mutex(name: &str) -> bool {
    use windows_sys::Win32::System::Threading::CreateMutexW;
    unsafe {
        let w = wide(name);
        let h = CreateMutexW(null(), 1, w.as_ptr());
        !(h.is_null() || GetLastError() == ERROR_ALREADY_EXISTS)
    }
}

pub fn mutex_exists(name: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::OpenMutexW;
    const SYNCHRONIZE_ACCESS: u32 = 0x0010_0000;
    const ERROR_ACCESS_DENIED: u32 = 5;
    unsafe {
        let w = wide(name);
        let h = OpenMutexW(SYNCHRONIZE_ACCESS, 0, w.as_ptr());
        if h.is_null() {
            // Nếu tiến trình quyền Admin đang giữ mutex thì tiến trình quyền thường nhận ERROR_ACCESS_DENIED
            GetLastError() == ERROR_ACCESS_DENIED
        } else {
            CloseHandle(h);
            true
        }
    }
}

pub fn single_instance() -> bool {
    acquire_named_mutex("Local\\QLPM_MayTram_SingleInstance")
}

pub fn quit_app() {
    let h = MAIN_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_APP_QUIT, 0, 0);
        }
    }
}

pub fn set_dpi_aware() {
    use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Yêu cầu luồng giao diện cập nhật màn hình phủ (gọi từ bất kỳ luồng nào).
pub fn refresh() {
    let h = MAIN_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_APP_REFRESH, 0, 0);
        }
    }
}

pub fn set_no_sleep(on: bool) {
    let h = MAIN_HWND.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_APP_NOSLEEP, on as usize, 0);
        }
    }
}

/// Hộp thoại thông báo nổi trên cùng (chạy ở luồng riêng, không chặn).
pub fn message_box(title: String, text: String) {
    std::thread::spawn(move || unsafe {
        let t = wide(&title);
        let m = wide(&text);
        MessageBoxW(null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND | MB_SYSTEMMODAL);
    });
}

fn compute_mode() -> (Mode, bool) {
    let mut s = st();
    if let Some(t) = s.broadcast_last {
        if t.elapsed() > Duration::from_secs(6) {
            s.broadcast = None;
            s.broadcast_last = None;
        }
    }
    if let Some((_, until)) = &s.big_text {
        if Instant::now() > *until {
            s.big_text = None;
        }
    }
    if s.broadcast.is_some() {
        (Mode::Broadcast, s.broadcast_lock_input || s.input_locked || s.locked)
    } else if s.locked {
        (Mode::Lock, true)
    } else if s.blanked {
        (Mode::Blank, true)
    } else if s.big_text.is_some() {
        (Mode::BigText, s.input_locked)
    } else if s.input_locked {
        (Mode::InputOnly, true)
    } else {
        (Mode::Hidden, false)
    }
}

unsafe fn update_overlay() {
    let ov = OVERLAY_HWND.load(Ordering::Relaxed) as HWND;
    if ov.is_null() {
        return;
    }
    let (mode, block) = compute_mode();
    BLOCK_INPUT.store(block, Ordering::Relaxed);
    let prev = MODE.swap(mode as u32, Ordering::Relaxed);
    if mode == Mode::Hidden {
        ShowWindow(ov, SW_HIDE);
    } else {
        let alpha = if mode == Mode::InputOnly { 1 } else { 255 };
        SetLayeredWindowAttributes(ov, 0, alpha, LWA_ALPHA);
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        SetWindowPos(ov, HWND_TOPMOST, vx, vy, vw, vh, SWP_SHOWWINDOW);
        if prev != mode as u32 && block {
            SetForegroundWindow(ov);
        }
        InvalidateRect(ov, null(), 0);
    }
    update_exam_banner();
    update_tray(false);
}

unsafe fn update_exam_banner() {
    let eh = EXAM_HWND.load(Ordering::Relaxed) as HWND;
    if eh.is_null() {
        return;
    }
    let active = {
        let mut s = st();
        if let Some((_, end_t)) = &s.exam {
            if Instant::now() >= *end_t {
                s.exam = None;
                false
            } else {
                true
            }
        } else {
            false
        }
    };
    if active {
        let pw = GetSystemMetrics(SM_CXSCREEN);
        let w = 296;
        let h = 54;
        SetLayeredWindowAttributes(eh, 0, 238, LWA_ALPHA);
        SetWindowPos(eh, HWND_TOPMOST, (pw - w - 16).max(8), 14, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE);
        InvalidateRect(eh, null(), 0);
    } else {
        ShowWindow(eh, SW_HIDE);
    }
}

unsafe fn update_tray(add: bool) {
    let hwnd = MAIN_HWND.load(Ordering::Relaxed) as HWND;
    if hwnd.is_null() {
        return;
    }
    let tip = {
        let s = st();
        if s.connected {
            let nm = if s.station_name.is_empty() { String::new() } else { format!(" · {}", s.station_name) };
            format!("Máy trạm phòng máy — Đã kết nối{nm}\nGiáo viên: {}", s.teacher_addr)
        } else {
            "Máy trạm phòng máy — Đang tìm máy giáo viên...".to_string()
        }
    };
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    let app_icon = LoadIconW(GetModuleHandleW(null()), 1usize as *const u16);
    nid.hIcon = if !app_icon.is_null() {
        app_icon
    } else {
        LoadIconW(null_mut(), if st().connected { IDI_SHIELD } else { IDI_APPLICATION })
    };
    let w: Vec<u16> = tip.encode_utf16().take(127).collect();
    nid.szTip[..w.len()].copy_from_slice(&w);
    if add || Shell_NotifyIconW(NIM_MODIFY, &nid) == 0 {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

unsafe fn remove_tray() {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = MAIN_HWND.load(Ordering::Relaxed) as HWND;
    nid.uID = 1;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let (connected, hand) = {
        let s = st();
        (s.connected, s.raised_hand)
    };
    let menu = CreatePopupMenu();
    let g = if connected { MF_STRING } else { MF_STRING | MF_GRAYED };
    let items: [(u32, usize, &str); 6] = [
        (g, 1, if hand { "Hạ tay" } else { "Giơ tay xin trợ giúp" }),
        (g, 2, "Gửi tin nhắn cho giáo viên..."),
        (g, 3, "Nộp bài cho giáo viên"),
        (MF_STRING, 4, "Mở thư mục bài tập nhận được"),
        (MF_STRING, 6, "Đặt IP Máy chủ / Mã phòng..."),
        (MF_STRING, 5, "Thông tin kết nối"),
    ];
    for (i, (flags, id, text)) in items.iter().enumerate() {
        if i == 3 {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        }
        let w = wide(text);
        AppendMenuW(menu, *flags, *id, w.as_ptr());
    }
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, 0, hwnd, null());
    DestroyMenu(menu);
    match cmd {
        1 => {
            let on = {
                let mut s = st();
                s.raised_hand = !s.raised_hand;
                s.raised_hand
            };
            state::send(qlpm_common::proto::ToTeacher::RaiseHand { on }, Vec::new());
        }
        2 => {
            std::thread::spawn(|| {
                if let Some(text) = input_box("Gửi tin nhắn cho giáo viên", "Nhập nội dung tin nhắn:") {
                    if state::send(qlpm_common::proto::ToTeacher::Chat { text }, Vec::new()) {
                        message_box("Đã gửi".into(), "Tin nhắn đã được gửi tới giáo viên.".into());
                    }
                }
            });
        }
        3 => {
            std::thread::spawn(|| {
                let sub = st().collect_subfolder.clone();
                let (n, bytes) = crate::actions::submit_folder(&sub, "student");
                let (dir, _) = crate::actions::resolve_student_path(&sub, true);
                if n == 0 {
                    message_box("Nộp bài".into(), format!("Chưa có tệp nào trong thư mục:\n{}\n\nHãy chép bài làm vào thư mục này rồi nộp lại.", dir.display()));
                } else {
                    message_box("Nộp bài".into(), format!("Đã nộp {n} tệp ({} KB) từ {} cho giáo viên.", (bytes / 1024).max(1), dir.display()));
                }
            });
        }
        4 => {
            let last_dir = st().last_received_dir.clone();
            let (dir, _) = crate::actions::resolve_student_path(&last_dir, true);
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::process::Command::new("explorer").arg(&dir).spawn();
        }
        5 => {
            let cfg_cur = state::AgentConfig::load();
            let s = st();
            let err_line = if s.connected || s.last_error.is_empty() {
                String::new()
            } else {
                format!("\nChẩn đoán gần nhất: {}", s.last_error)
            };
            let txt = format!(
                "Phần mềm Máy trạm Quản lí phòng máy (v{})\n\n{}\n\nTrạng thái: {}\nMáy giáo viên: {}\nMã phòng cấu hình: {}\nIP máy chủ ưu tiên: {}\nPhòng: {}\nTên máy: {}\nHọc sinh: {}{}\nTệp cấu hình: {}",
                qlpm_common::VERSION,
                qlpm_common::AUTHOR_FULL,
                if s.connected { "Đã kết nối" } else { "Chưa kết nối (đang tự động quét LAN)" },
                if s.teacher_addr.is_empty() { "-" } else { &s.teacher_addr },
                cfg_cur.room_key,
                if cfg_cur.server.is_empty() { "Tự động tìm" } else { &cfg_cur.server },
                if s.room_name.is_empty() { "-" } else { &s.room_name },
                if s.station_name.is_empty() { "-" } else { &s.station_name },
                if s.student_name.is_empty() { "-" } else { &s.student_name },
                err_line,
                state::AgentConfig::path().display()
            );
            drop(s);
            message_box("Thông tin máy trạm & Bản quyền".into(), txt);
        }
        6 => {
            std::thread::spawn(|| {
                let mut cfg = state::AgentConfig::load();
                let prompt = format!(
                    "Nhập IP Máy chủ giáo viên (VD: 192.168.1.23) hoặc gõ AUTO để tự dò tìm.\nCó thể nhập kèm mã phòng dạng IP|MaPhong (VD: 192.168.1.23|phongmay).\n\nHiện tại: Máy chủ = '{}', Mã phòng = '{}'",
                    if cfg.server.is_empty() { "AUTO" } else { &cfg.server },
                    cfg.room_key
                );
                if let Some(ans) = input_box("Cấu hình kết nối Máy chủ Giáo viên", &prompt) {
                    let mut parts = ans.splitn(2, '|');
                    let ip_part = parts.next().unwrap_or("").trim();
                    if ip_part.eq_ignore_ascii_case("auto") {
                        cfg.server.clear();
                    } else if !ip_part.is_empty() {
                        cfg.server = ip_part.to_string();
                        cfg.last_teacher_ip = ip_part.split(':').next().unwrap_or(ip_part).to_string();
                    }
                    if let Some(rk) = parts.next() {
                        let rk_clean = rk.trim();
                        if !rk_clean.is_empty() {
                            cfg.room_key = rk_clean.to_string();
                        }
                    }
                    match cfg.save() {
                        Ok(_) => message_box(
                            "Đã lưu cấu hình".into(),
                            format!(
                                "Đã cập nhật kết nối:\n- Máy chủ: {}\n- Mã phòng: {}\n\nMáy trạm sẽ tự động kết nối ngay trong 2 giây!",
                                if cfg.server.is_empty() { "Tự động dò tìm LAN" } else { &cfg.server },
                                cfg.room_key
                            ),
                        ),
                        Err(e) => message_box("Lỗi lưu cấu hình".into(), format!("Không ghi được agent.json: {e}")),
                    }
                }
            });
        }
        _ => {}
    }
}

/// Hộp nhập liệu đơn giản (dùng hộp thoại có sẵn của Windows qua PowerShell).
fn input_box(title: &str, prompt: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let esc = |s: &str| s.replace('\'', "''");
    let ps = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.Interaction]::InputBox('{}','{}')",
        esc(prompt),
        esc(title)
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// Đóng ngay lập tức mọi cửa sổ Trò chơi / Trắc nghiệm đang mở trên màn hình máy học sinh.
pub fn close_active_game_ui() {
    let old_pid = ACTIVE_GAME_PID.swap(0, Ordering::Relaxed);
    if old_pid != 0 {
        unsafe {
            use windows_sys::Win32::Foundation::CloseHandle;
            use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
            let h = OpenProcess(PROCESS_TERMINATE, 0, old_pid);
            if !h.is_null() {
                let _ = TerminateProcess(h, 0);
                CloseHandle(h);
            }
        }
    }
}

/// Hộp thoại Trắc nghiệm / Rung chuông vàng / Lật mảnh ghép 3D nổi trên màn hình học sinh (60 FPS Double-Buffered 3D).
pub fn show_quiz_dialog(question_idx: usize, text: String, options: [String; 4], time_limit_s: u32) {
    close_active_game_ui();
    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;
        let t0 = Instant::now();
        let q_payload = serde_json::json!({
            "idx": question_idx,
            "tl": time_limit_s.max(5),
            "text": text,
            "options": options,
        });
        let q_path = std::env::temp_dir().join("qlpm_quiz_cur.json");
        let _ = std::fs::write(&q_path, q_payload.to_string());
        let q_file = q_path.to_string_lossy().replace('\'', "''");

        let ps = format!(
            r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$cs = @'
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

public class Qlpm3DQuizForm : Form
{{
    public int SelectedAnswer = -1;
    private string qTitle;
    private string qText;
    private string[] opts;
    private double timeLeft;
    private double totalTime;
    private double animT = 0.0;
    private int hoverIdx = -1;
    private int pressIdx = -1;
    private Rectangle[] btnRects = new Rectangle[4];
    private Timer timer;

    public Qlpm3DQuizForm(int idx, int tl, string text, string[] options)
    {{
        this.totalTime = Math.Max(5, tl);
        this.timeLeft = this.totalTime;
        this.qText = text ?? "";
        this.opts = options ?? new string[] {{ "", "", "", "" }};
        if (idx >= 30000) this.qTitle = "LẬT MẢNH GHÉP 3D — Mảnh #" + (idx - 30000 + 1);
        else if (idx >= 20000) this.qTitle = "RUNG CHUÔNG VÀNG 3D — Câu #" + (idx - 20000 + 1);
        else this.qTitle = "ĐẤU TRƯỜNG TRẮC NGHIỆM 3D — Câu #" + (idx + 1);

        this.Text = this.qTitle;
        this.ClientSize = new Size(820, 520);
        this.StartPosition = FormStartPosition.CenterScreen;
        this.TopMost = true;
        this.FormBorderStyle = FormBorderStyle.FixedSingle;
        this.MaximizeBox = false;
        this.DoubleBuffered = true;
        this.KeyPreview = true;

        for (int i = 0; i < 4; i++)
        {{
            int col = i % 2;
            int row = i / 2;
            btnRects[i] = new Rectangle(28 + col * 388, 304 + row * 98, 376, 82);
        }}

        this.MouseMove += new MouseEventHandler(OnMove3D);
        this.MouseDown += new MouseEventHandler(OnDown3D);
        this.MouseUp += new MouseEventHandler(OnUp3D);
        this.KeyDown += new KeyEventHandler(OnKey3D);

        this.timer = new Timer();
        this.timer.Interval = 25;
        this.timer.Tick += new EventHandler(OnTick3D);
        this.timer.Start();
    }}

    private void OnTick3D(object sender, EventArgs e)
    {{
        animT += 0.04;
        timeLeft -= 0.025;
        if (timeLeft <= 0.0)
        {{
            timer.Stop();
            this.Close();
            return;
        }}
        this.Invalidate();
    }}

    private void OnMove3D(object sender, MouseEventArgs e)
    {{
        int h = -1;
        for (int i = 0; i < 4; i++)
        {{
            if (btnRects[i].Contains(e.Location)) h = i;
        }}
        if (h != hoverIdx)
        {{
            hoverIdx = h;
            this.Cursor = (h >= 0) ? Cursors.Hand : Cursors.Default;
        }}
    }}

    private void OnDown3D(object sender, MouseEventArgs e)
    {{
        for (int i = 0; i < 4; i++)
        {{
            if (btnRects[i].Contains(e.Location)) pressIdx = i;
        }}
    }}

    private void OnUp3D(object sender, MouseEventArgs e)
    {{
        for (int i = 0; i < 4; i++)
        {{
            if (i == pressIdx && btnRects[i].Contains(e.Location))
            {{
                Choose(i);
                return;
            }}
        }}
        pressIdx = -1;
    }}

    private void OnKey3D(object sender, KeyEventArgs e)
    {{
        if (e.KeyCode == Keys.A || e.KeyCode == Keys.D1 || e.KeyCode == Keys.NumPad1) Choose(0);
        else if (e.KeyCode == Keys.B || e.KeyCode == Keys.D2 || e.KeyCode == Keys.NumPad2) Choose(1);
        else if (e.KeyCode == Keys.C || e.KeyCode == Keys.D3 || e.KeyCode == Keys.NumPad3) Choose(2);
        else if (e.KeyCode == Keys.D || e.KeyCode == Keys.D4 || e.KeyCode == Keys.NumPad4) Choose(3);
    }}

    private void Choose(int idx)
    {{
        SelectedAnswer = idx;
        timer.Stop();
        this.Close();
    }}

    protected override void OnPaint(PaintEventArgs e)
    {{
        Graphics g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        int w = this.ClientSize.Width;
        int h = this.ClientSize.Height;

        using (LinearGradientBrush bg = new LinearGradientBrush(new Point(0, 0), new Point(0, h), Color.FromArgb(10, 15, 38), Color.FromArgb(24, 18, 58)))
        {{
            g.FillRectangle(bg, 0, 0, w, h);
        }}

        // Lưới sàn sân khấu 3D phối cảnh
        int horizonY = 168;
        using (Pen gridPen = new Pen(Color.FromArgb(55, 56, 189, 248), 1.4f))
        {{
            for (int i = -8; i <= 8; i++)
            {{
                float xTop = w * 0.5f + i * 32.0f;
                float xBot = w * 0.5f + i * 135.0f;
                g.DrawLine(gridPen, xTop, horizonY, xBot, h);
            }}
            for (int r = 1; r <= 7; r++)
            {{
                float t = (float)Math.Pow(r / 7.0, 1.8);
                float yy = horizonY + (h - horizonY) * t;
                g.DrawLine(gridPen, 0, yy, w, yy);
            }}
        }}

        // Ánh đèn sân khấu 3D chiếu xuống
        PointF[] beamL = new PointF[] {{ new PointF(140, 0), new PointF(210, 0), new PointF(430, 220), new PointF(260, 220) }};
        PointF[] beamR = new PointF[] {{ new PointF(w - 210, 0), new PointF(w - 140, 0), new PointF(w - 260, 220), new PointF(w - 430, 220) }};
        using (SolidBrush bBeam = new SolidBrush(Color.FromArgb(26, 250, 204, 21)))
        {{
            g.FillPolygon(bBeam, beamL);
            g.FillPolygon(bBeam, beamR);
        }}

        // Khối tinh thể / Chuông vàng 3D xoay góc trên phải
        float cx = w - 82.0f;
        float cy = 62.0f;
        PointF[] cubePts = new PointF[8];
        double ca = Math.Cos(animT);
        double sa = Math.Sin(animT);
        double[,] verts = new double[,] {{
            {{-1,-1,-1}}, {{1,-1,-1}}, {{1,1,-1}}, {{-1,1,-1}},
            {{-1,-1, 1}}, {{1,-1, 1}}, {{1,1, 1}}, {{-1,1, 1}}
        }};
        for (int v = 0; v < 8; v++)
        {{
            double vx = verts[v,0] * ca - verts[v,2] * sa;
            double vz = verts[v,0] * sa + verts[v,2] * ca;
            double vy = verts[v,1] * 0.85 - vz * 0.25;
            double sc = 26.0 / (3.2 + vz * 0.45);
            cubePts[v] = new PointF((float)(cx + vx * sc * 2.3), (float)(cy + vy * sc * 2.3));
        }}
        int[,] edges = new int[,] {{ {{0,1}},{{1,2}},{{2,3}},{{3,0}}, {{4,5}},{{5,6}},{{6,7}},{{7,4}}, {{0,4}},{{1,5}},{{2,6}},{{3,7}} }};
        using (Pen pCube = new Pen(Color.FromArgb(220, 250, 204, 21), 2.2f))
        {{
            for (int ed = 0; ed < 12; ed++)
            {{
                g.DrawLine(pCube, cubePts[edges[ed,0]], cubePts[edges[ed,1]]);
            }}
        }}

        // Tiêu đề & Vòng đồng hồ 3D
        using (Font fTitle = new Font("Segoe UI", 13.5f, FontStyle.Bold))
        using (SolidBrush brGold = new SolidBrush(Color.FromArgb(253, 224, 71)))
        {{
            g.DrawString(qTitle, fTitle, brGold, 28, 18);
        }}
        using (Font fSub = new Font("Segoe UI", 10.5f, FontStyle.Bold))
        using (SolidBrush brCyan = new SolidBrush(Color.FromArgb(125, 211, 252)))
        {{
            g.DrawString(string.Format("⏱ Thời gian còn lại: {{0:0}} giây  |  Bấm chuột hoặc nhấn phím A, B, C, D", Math.Ceiling(timeLeft)), fSub, brCyan, 28, 46);
        }}

        // Thanh tiến độ thời gian nổi 3D
        float ratio = (float)Math.Max(0.0, Math.Min(1.0, timeLeft / totalTime));
        g.FillRectangle(new SolidBrush(Color.FromArgb(30, 41, 59)), 28, 72, w - 150, 10);
        Color barCol = (ratio > 0.35f) ? Color.FromArgb(34, 197, 94) : Color.FromArgb(239, 68, 68);
        using (SolidBrush brBar = new SolidBrush(barCol))
        {{
            g.FillRectangle(brBar, 28, 72, (int)((w - 150) * ratio), 10);
        }}

        // Bảng câu hỏi Hologram 3D nổi
        Rectangle qBoxShadow = new Rectangle(32, 102, w - 56, 178);
        Rectangle qBox = new Rectangle(28, 96, w - 56, 178);
        using (SolidBrush sh = new SolidBrush(Color.FromArgb(110, 0, 0, 0))) g.FillRectangle(sh, qBoxShadow);
        using (LinearGradientBrush qBg = new LinearGradientBrush(qBox, Color.FromArgb(30, 41, 79), Color.FromArgb(17, 24, 52), 90f))
        {{
            g.FillRectangle(qBg, qBox);
        }}
        using (Pen qBorder = new Pen(Color.FromArgb(96, 165, 250), 2.0f)) g.DrawRectangle(qBorder, qBox);
        using (Font fQ = new Font("Segoe UI", 14.5f, FontStyle.Bold))
        {{
            StringFormat sf = new StringFormat();
            sf.Alignment = StringAlignment.Near;
            sf.LineAlignment = StringAlignment.Center;
            Rectangle textRc = new Rectangle(qBox.X + 20, qBox.Y + 12, qBox.Width - 40, qBox.Height - 24);
            g.DrawString(qText, fQ, Brushes.White, textRc, sf);
        }}

        // 4 Khối đáp án 3D nổi vát cạnh (A, B, C, D)
        Color[] topCols = new Color[] {{
            Color.FromArgb(220, 38, 38),
            Color.FromArgb(37, 99, 235),
            Color.FromArgb(217, 119, 6),
            Color.FromArgb(22, 163, 74)
        }};
        Color[] sideCols = new Color[] {{
            Color.FromArgb(135, 18, 18),
            Color.FromArgb(20, 52, 145),
            Color.FromArgb(138, 70, 4),
            Color.FromArgb(12, 98, 42)
        }};
        string[] lets = new string[] {{ "A", "B", "C", "D" }};

        for (int i = 0; i < 4; i++)
        {{
            Rectangle rc = btnRects[i];
            int lift = (i == pressIdx) ? 4 : ((i == hoverIdx) ? -3 : 0);
            int depth = (i == pressIdx) ? 3 : 8;
            Rectangle face = new Rectangle(rc.X, rc.Y + lift, rc.Width, rc.Height - 8);
            Rectangle lip = new Rectangle(rc.X, face.Bottom, rc.Width, depth);

            using (SolidBrush shBr = new SolidBrush(Color.FromArgb(95, 0, 0, 0)))
                g.FillRectangle(shBr, rc.X + 4, rc.Y + 6, rc.Width, rc.Height);
            using (SolidBrush lipBr = new SolidBrush(sideCols[i]))
                g.FillRectangle(lipBr, lip);
            using (SolidBrush faceBr = new SolidBrush(topCols[i]))
                g.FillRectangle(faceBr, face);
            using (SolidBrush gloss = new SolidBrush(Color.FromArgb(42, 255, 255, 255)))
                g.FillRectangle(gloss, face.X + 2, face.Y + 2, face.Width - 4, face.Height / 3);
            using (Pen bPen = new Pen((i == hoverIdx) ? Color.Yellow : Color.FromArgb(160, 255, 255, 255), (i == hoverIdx) ? 2.4f : 1.2f))
                g.DrawRectangle(bPen, face);

            // Huy hiệu chữ cái 3D
            Rectangle badge = new Rectangle(face.X + 12, face.Y + 15, 42, 42);
            using (SolidBrush bdgBr = new SolidBrush(Color.FromArgb(65, 0, 0, 0))) g.FillRectangle(bdgBr, badge);
            using (Font fLet = new Font("Segoe UI", 15f, FontStyle.Bold))
            {{
                StringFormat sfc = new StringFormat();
                sfc.Alignment = StringAlignment.Center;
                sfc.LineAlignment = StringAlignment.Center;
                g.DrawString(lets[i], fLet, Brushes.White, badge, sfc);
            }}

            using (Font fOpt = new Font("Segoe UI", 11.8f, FontStyle.Bold))
            {{
                StringFormat sfo = new StringFormat();
                sfo.Alignment = StringAlignment.Near;
                sfo.LineAlignment = StringAlignment.Center;
                Rectangle optRc = new Rectangle(face.X + 64, face.Y + 6, face.Width - 74, face.Height - 12);
                string optStr = (i < opts.Length) ? opts[i] : "";
                g.DrawString(optStr, fOpt, Brushes.White, optRc, sfo);
            }}
        }}
    }}
}}
'@ -ReferencedAssemblies System.Windows.Forms,System.Drawing

$data = Get-Content -LiteralPath '{q_file}' -Raw -Encoding UTF8 | ConvertFrom-Json
$optsArr = [string[]]@([string]$data.options[0], [string]$data.options[1], [string]$data.options[2], [string]$data.options[3])
$form = New-Object Qlpm3DQuizForm([int]$data.idx, [int]$data.tl, [string]$data.text, $optsArr)
[void]$form.ShowDialog()
[Console]::Out.WriteLine($form.SelectedAnswer)
[Console]::Out.Flush()
"#
        );

        let Ok(mut child) = spawn_ps_script(&ps, "qlpm_quiz.ps1") else {
            return;
        };
        let my_pid = child.id();
        ACTIVE_GAME_PID.store(my_pid, Ordering::Relaxed);

        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(idx) = line.trim().parse::<i32>() {
                    if (0..4).contains(&idx) {
                        let elapsed_s = t0.elapsed().as_secs_f32();
                        state::send(
                            qlpm_common::proto::ToTeacher::QuizAnswer {
                                question_idx,
                                option_idx: idx as usize,
                                elapsed_s,
                            },
                            Vec::new(),
                        );
                    }
                }
            }
        }
        let _ = child.wait();
        let _ = ACTIVE_GAME_PID.compare_exchange(my_pid, 0, Ordering::Relaxed, Ordering::Relaxed);
    });
}

/// Trò chơi 3D TOÀN MÀN HÌNH (60 FPS) trực tiếp trên máy học sinh (6 thế giới 3D):
/// - `race`: Đua Siêu Xe Cao Tốc 3D
/// - `space`: Phi Thuyền Không Gian 3D — Du Hành Ngân Hà
/// - `ocean`: Hải Trình Đại Dương 3D — Vượt Biển Đảo
/// - `jungle`: Thám Hiểm Rừng Xanh 3D — Cổng Đá Cổ Đại
/// - `dragon`: Hiệp Sĩ Cưỡi Rồng 3D — Tháp Phép Thuật
/// - `fansipan`: Chinh Phục Đỉnh Fansipan 3.143m 3D
/// Giữa các chặng: mở 100% Toàn màn hình 3D để học sinh điều khiển (◀ ▶ thu thập Sao Vàng).
/// Cứ chạm tới mỗi Trạm/Cổng chặng: TỰ ĐỘNG BẬT HỘP CÂU HỎI TRẮC NGHIỆM NỔI — trả lời ĐÚNG hộp câu hỏi tự đóng để đi tiếp sang chặng sau!
pub fn show_interactive_game(
    mode: String,
    title: String,
    player_label: String,
    questions: Vec<qlpm_common::proto::GameQuestionItem>,
) {
    close_active_game_ui();
    if questions.is_empty() {
        return;
    }

    std::thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;

        let payload = serde_json::json!({
            "mode": mode,
            "title": title,
            "player": player_label,
            "questions": questions,
        });
        let game_path = std::env::temp_dir().join("qlpm_active_game.json");
        if std::fs::write(&game_path, payload.to_string()).is_err() {
            return;
        }
        let gfile = game_path.to_string_lossy().replace('\'', "''");

        let ps = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$cs = @'
using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.Windows.Forms;

public class Qlpm3DGameForm : Form
{
    private string mode;
    private string gameTitle;
    private string playerLabel;
    private string[] qTexts;
    private string[] qOpts;
    private int[] qCorrects;
    private int totalGates;

    private int gatePassed = 0;
    private int wrongCount = 0;
    private int bonusStars = 0;
    private bool atCheckpoint = false;
    private bool finished = false;
    private bool isFullscreen = true;
    private bool[] disabledOpts = new bool[4];

    // Điều khiển & vật lý 3D toàn màn hình (60 FPS)
    private bool keyLeft = false;
    private bool keyRight = false;
    private double playerX = 0.0; // -0.82 .. +0.82
    private double bankAngle = 0.0;
    private double camZ = 0.0;
    private double speed = 54.0;
    private double nitroTimer = 0.0;
    private double penaltyTimer = 0.0;
    private double shakeTimer = 0.0;
    private double bumpSlowTimer = 0.0;
    private double bannerFlashTimer = 3.2;
    private double animTime = 0.0;
    private string flashMsg = "";

    // Sao vàng năng lượng & Chướng ngại vật 3D trên đường đi giữa các vòng
    private double[] starZ;
    private double[] starLane;
    private bool[] starTaken;
    private double[] obsZ;
    private double[] obsLane;
    private bool[] obsHit;

    // Hạt môi trường 3D (sao vũ trụ / tuyết / đom đóm / mây)
    private float[] partX = new float[95];
    private float[] partY = new float[95];
    private float[] partZ = new float[95];
    private Random rng = new Random(2026);

    // Vùng tương tác giao diện (tự động căn giữa theo độ phân giải toàn màn hình)
    private int hoverBtn = -1;
    private int pressBtn = -1;
    private Rectangle modalRect;
    private Rectangle[] btnRects = new Rectangle[4];
    private Rectangle closeBtnRect;
    private Rectangle toggleFullRect;

    private Stopwatch sw = Stopwatch.StartNew();
    private Timer timer;
    private const double GATE_SPACING = 128.0;

    public Qlpm3DGameForm(string mode, string title, string player, string[] qTexts, string[] qOpts, int[] qCorrects)
    {
        this.mode = (mode ?? "race").ToLowerInvariant();
        this.gameTitle = title ?? "";
        this.playerLabel = player ?? "";
        this.qTexts = qTexts;
        this.qOpts = qOpts;
        this.qCorrects = qCorrects;
        this.totalGates = qTexts.Length;

        this.Text = ModeDisplayName() + " — " + this.gameTitle;
        this.StartPosition = FormStartPosition.Manual;
        this.FormBorderStyle = FormBorderStyle.None;
        this.Bounds = Screen.PrimaryScreen.Bounds;
        this.WindowState = FormWindowState.Maximized;
        this.TopMost = true;
        this.DoubleBuffered = true;
        this.KeyPreview = true;
        this.Shown += delegate {
            this.Bounds = Screen.PrimaryScreen.Bounds;
            this.TopMost = true;
            this.Activate();
            this.BringToFront();
            this.Focus();
        };

        this.flashMsg = "🎮 DÙNG PHÍM ◀ ▶ NÉ CHƯỚNG NGẠI VẬT & ĂN SAO — GẶP CHƯỚNG NGẠI VẬT VÒNG PHẢI TRẢ LỜI ĐÚNG ĐỂ QUA VÒNG!";

        int totalStars = Math.Max(4, totalGates * 3);
        starZ = new double[totalStars];
        starLane = new double[totalStars];
        starTaken = new bool[totalStars];
        for (int i = 0; i < totalStars; i++)
        {
            int gIdx = i / 3;
            int sub = i % 3;
            starZ[i] = gIdx * GATE_SPACING + 28.0 + sub * 28.0;
            starLane[i] = ((i * 7) % 3 - 1) * 0.48;
            starTaken[i] = false;
        }

        int totalObs = Math.Max(2, totalGates * 2);
        obsZ = new double[totalObs];
        obsLane = new double[totalObs];
        obsHit = new bool[totalObs];
        for (int i = 0; i < totalObs; i++)
        {
            int gIdx = i / 2;
            int sub = i % 2;
            obsZ[i] = gIdx * GATE_SPACING + 44.0 + sub * 38.0;
            obsLane[i] = (((i * 5 + 1) % 3) - 1) * 0.50;
            obsHit[i] = false;
        }

        for (int s = 0; s < partX.Length; s++)
        {
            partX[s] = (float)(rng.NextDouble() * 2.0 - 1.0);
            partY[s] = (float)(rng.NextDouble() * 2.0 - 1.0);
            partZ[s] = 2.0f + (float)rng.NextDouble() * 98.0f;
        }

        this.MouseMove += new MouseEventHandler(OnMove);
        this.MouseDown += new MouseEventHandler(OnDown);
        this.MouseUp += new MouseEventHandler(OnUp);
        this.KeyDown += new KeyEventHandler(OnKeyDown3D);
        this.KeyUp += new KeyEventHandler(OnKeyUp3D);

        this.timer = new Timer();
        this.timer.Interval = 18;
        this.timer.Tick += new EventHandler(OnTick);
        this.timer.Start();
    }

    private string ModeDisplayName()
    {
        if (mode == "space") return "🚀 PHI THUYỀN KHÔNG GIAN 3D";
        if (mode == "ocean") return "⛵ HẢI TRÌNH ĐẠI DƯƠNG 3D";
        if (mode == "jungle") return "🏛 THÁM HIỂM RỪNG XANH 3D";
        if (mode == "dragon") return "🐉 HIỆP SĨ CƯỠI RỒNG 3D";
        if (mode == "fansipan") return "⛰ CHINH PHỤC FANSIPAN 3D";
        return "🏎 ĐUA SIÊU XE CAO TỐC 3D";
    }

    private string GateNoun()
    {
        if (mode == "space") return "Chướng ngại vật Thiên Thạch";
        if (mode == "ocean") return "Chướng ngại vật Đá Ngầm";
        if (mode == "jungle") return "Chướng ngại vật Cổng Đá";
        if (mode == "dragon") return "Chướng ngại vật Tường Lửa";
        if (mode == "fansipan") return "Chướng ngại vật Vách Băng";
        return "Chướng ngại vật Rào Chắn";
    }

    private void ToggleFullscreenMode()
    {
        isFullscreen = !isFullscreen;
        if (isFullscreen)
        {
            this.FormBorderStyle = FormBorderStyle.None;
            this.Bounds = Screen.PrimaryScreen.Bounds;
            this.WindowState = FormWindowState.Maximized;
            this.TopMost = true;
        }
        else
        {
            this.WindowState = FormWindowState.Normal;
            this.FormBorderStyle = FormBorderStyle.FixedSingle;
            this.ClientSize = new Size(1120, 700);
            this.CenterToScreen();
        }
    }

    private void ComputeLayout(int w, int h)
    {
        toggleFullRect = new Rectangle(w - 178, 12, 162, 34);
        int mw = Math.Min(880, w - 60);
        int mh = Math.Min(440, h - 90);
        int mx = (w - mw) / 2;
        int my = (h - mh) / 2 + 16;
        modalRect = new Rectangle(mx, my, mw, mh);

        int pad = 26;
        int bw = (mw - pad * 2 - 18) / 2;
        int bh = 84;
        int by0 = my + mh - 2 * bh - 26;
        for (int i = 0; i < 4; i++)
        {
            int col = i % 2;
            int row = i / 2;
            btnRects[i] = new Rectangle(mx + pad + col * (bw + 18), by0 + row * (bh + 12), bw, bh);
        }
        closeBtnRect = new Rectangle(w / 2 - 165, my + mh - 86, 330, 58);
    }

    private void SendProgress(bool doneFlag)
    {
        double el = Math.Round(sw.Elapsed.TotalSeconds, 2);
        int dInt = doneFlag ? 1 : 0;
        string line = string.Format(
            CultureInfo.InvariantCulture,
            "PROG|{0}|{1}|{2}|{3}|{4:0.00}|{5}",
            this.mode,
            this.gatePassed,
            this.totalGates,
            this.wrongCount,
            el,
            dInt
        );
        Console.Out.WriteLine(line);
        Console.Out.Flush();
    }

    private void OnTick(object sender, EventArgs e)
    {
        double dt = 0.018;
        animTime += dt;

        if (nitroTimer > 0.0) nitroTimer = Math.Max(0.0, nitroTimer - dt);
        if (shakeTimer > 0.0) shakeTimer = Math.Max(0.0, shakeTimer - dt);
        if (bumpSlowTimer > 0.0) bumpSlowTimer = Math.Max(0.0, bumpSlowTimer - dt);
        if (bannerFlashTimer > 0.0) bannerFlashTimer = Math.Max(0.0, bannerFlashTimer - dt);

        if (!finished && penaltyTimer > 0.0)
        {
            penaltyTimer = Math.Max(0.0, penaltyTimer - dt);
        }

        // Điều khiển lách trái/phải khi đang di chuyển toàn màn hình giữa các chặng
        if (!atCheckpoint && !finished)
        {
            double moveDir = 0.0;
            if (keyLeft) moveDir -= 1.0;
            if (keyRight) moveDir += 1.0;
            playerX = Math.Max(-0.78, Math.Min(0.78, playerX + moveDir * 1.45 * dt));
            bankAngle = bankAngle * 0.82 + moveDir * 0.18;
        }
        else
        {
            bankAngle *= 0.85;
        }

        // Tiến về chặng tiếp theo — ĐẾN ĐÚNG CHẶNG THÌ DỪNG & BẬT HỘP TRẮC NGHIỆM!
        double stopZ = finished
            ? ((totalGates + 1) * GATE_SPACING + 45.0)
            : ((gatePassed + 1) * GATE_SPACING - 14.0);

        if (camZ < stopZ - 0.35)
        {
            atCheckpoint = false;
            double maxSpd = (nitroTimer > 0.0) ? 112.0 : ((bumpSlowTimer > 0.0) ? 24.0 : 56.0);
            double dist = stopZ - camZ;
            speed = Math.Min(maxSpd, Math.Max(18.0, dist * 2.4));
            camZ += speed * dt;
            if (camZ >= stopZ)
            {
                camZ = stopZ;
                speed = 0.0;
                if (!finished)
                {
                    atCheckpoint = true;
                    shakeTimer = 0.32;
                }
            }
        }
        else
        {
            camZ = stopZ;
            speed = 0.0;
            if (!finished) atCheckpoint = true;
        }

        // Kiểm tra ăn Sao Vàng & va chạm Chướng ngại vật 3D trên đường đi
        if (!atCheckpoint && !finished)
        {
            for (int i = 0; i < starZ.Length; i++)
            {
                if (!starTaken[i] && Math.Abs((starZ[i] - 4.0) - camZ) < 6.0 && Math.Abs(starLane[i] - playerX) < 0.30)
                {
                    starTaken[i] = true;
                    bonusStars++;
                    flashMsg = string.Format("⭐ +10 XP SAO NĂNG LƯỢNG! (Đã thu thập {0} sao vàng)", bonusStars);
                    bannerFlashTimer = 1.4;
                }
            }
            for (int i = 0; i < obsZ.Length; i++)
            {
                if (!obsHit[i] && Math.Abs((obsZ[i] - 4.0) - camZ) < 5.5 && Math.Abs(obsLane[i] - playerX) < 0.28)
                {
                    obsHit[i] = true;
                    bumpSlowTimer = 1.1;
                    shakeTimer = 0.45;
                    flashMsg = "💥 VA PHẢI CHƯỚNG NGẠI VẬT! Dùng phím ◀ ▶ để lách né!";
                    bannerFlashTimer = 1.5;
                }
            }
        }

        // Cập nhật hạt 3D (Sao vũ trụ / Tuyết / Đom đóm)
        float zStep = (float)(0.6 + speed * 0.032);
        for (int s = 0; s < partX.Length; s++)
        {
            if (mode == "space")
            {
                partZ[s] -= zStep * 1.8f;
                if (partZ[s] <= 1.5f)
                {
                    partZ[s] = 98.0f;
                    partX[s] = (float)(rng.NextDouble() * 2.0 - 1.0);
                    partY[s] = (float)(rng.NextDouble() * 2.0 - 1.0);
                }
            }
            else
            {
                partY[s] += 0.014f;
                partX[s] += (float)Math.Sin(animTime * 1.6 + s) * 0.003f;
                if (partY[s] > 1.05f)
                {
                    partY[s] = -1.0f;
                    partX[s] = (float)(rng.NextDouble() * 2.0 - 1.0);
                }
            }
        }

        this.Invalidate();
    }

    private void OnMove(object sender, MouseEventArgs e)
    {
        ComputeLayout(this.ClientSize.Width, this.ClientSize.Height);
        int h = -1;
        if (toggleFullRect.Contains(e.Location)) h = 88;
        else if (finished)
        {
            if (closeBtnRect.Contains(e.Location)) h = 99;
        }
        else if (atCheckpoint)
        {
            for (int i = 0; i < 4; i++)
            {
                if (!disabledOpts[i] && penaltyTimer <= 0.0 && btnRects[i].Contains(e.Location)) h = i;
            }
        }
        if (h != hoverBtn)
        {
            hoverBtn = h;
            this.Cursor = (h >= 0) ? Cursors.Hand : Cursors.Default;
        }
    }

    private void OnDown(object sender, MouseEventArgs e)
    {
        ComputeLayout(this.ClientSize.Width, this.ClientSize.Height);
        if (toggleFullRect.Contains(e.Location)) { pressBtn = 88; return; }
        if (finished)
        {
            if (closeBtnRect.Contains(e.Location)) pressBtn = 99;
            return;
        }
        if (!atCheckpoint || penaltyTimer > 0.0) return;
        for (int i = 0; i < 4; i++)
        {
            if (!disabledOpts[i] && btnRects[i].Contains(e.Location)) pressBtn = i;
        }
    }

    private void OnUp(object sender, MouseEventArgs e)
    {
        ComputeLayout(this.ClientSize.Width, this.ClientSize.Height);
        if (pressBtn == 88 && toggleFullRect.Contains(e.Location))
        {
            ToggleFullscreenMode();
            pressBtn = -1;
            return;
        }
        if (finished)
        {
            if (pressBtn == 99 && closeBtnRect.Contains(e.Location)) this.Close();
            pressBtn = -1;
            return;
        }
        if (atCheckpoint)
        {
            for (int i = 0; i < 4; i++)
            {
                if (i == pressBtn && !disabledOpts[i] && btnRects[i].Contains(e.Location))
                {
                    SubmitAnswer(i);
                    pressBtn = -1;
                    return;
                }
            }
        }
        pressBtn = -1;
    }

    private void OnKeyDown3D(object sender, KeyEventArgs e)
    {
        if (e.KeyCode == Keys.F11) { ToggleFullscreenMode(); return; }
        if (finished)
        {
            if (e.KeyCode == Keys.Enter || e.KeyCode == Keys.Escape) this.Close();
            return;
        }
        if (atCheckpoint)
        {
            if (e.KeyCode == Keys.A || e.KeyCode == Keys.D1 || e.KeyCode == Keys.NumPad1) SubmitAnswer(0);
            else if (e.KeyCode == Keys.B || e.KeyCode == Keys.D2 || e.KeyCode == Keys.NumPad2) SubmitAnswer(1);
            else if (e.KeyCode == Keys.C || e.KeyCode == Keys.D3 || e.KeyCode == Keys.NumPad3) SubmitAnswer(2);
            else if (e.KeyCode == Keys.D || e.KeyCode == Keys.D4 || e.KeyCode == Keys.NumPad4) SubmitAnswer(3);
        }
        else
        {
            if (e.KeyCode == Keys.Left || e.KeyCode == Keys.A) keyLeft = true;
            if (e.KeyCode == Keys.Right || e.KeyCode == Keys.D) keyRight = true;
        }
    }

    private void OnKeyUp3D(object sender, KeyEventArgs e)
    {
        if (e.KeyCode == Keys.Left || e.KeyCode == Keys.A) keyLeft = false;
        if (e.KeyCode == Keys.Right || e.KeyCode == Keys.D) keyRight = false;
    }

    private void SubmitAnswer(int chosen)
    {
        if (!atCheckpoint || finished || penaltyTimer > 0.0 || chosen < 0 || chosen > 3 || disabledOpts[chosen]) return;
        int correct = qCorrects[gatePassed];
        if (chosen == correct)
        {
            gatePassed++;
            for (int k = 0; k < 4; k++) disabledOpts[k] = false;
            atCheckpoint = false; // Đóng ngay hộp trắc nghiệm để trả lại Toàn màn hình 3D!
            keyLeft = false;
            keyRight = false;
            nitroTimer = 1.7;
            if (gatePassed >= totalGates)
            {
                finished = true;
                sw.Stop();
                flashMsg = "🏆 XUẤT SẮC! EM ĐÃ VƯỢT QUA TẤT CẢ CÁC CHẶNG VÀ VỀ ĐÍCH!";
                bannerFlashTimer = 10.0;
                SendProgress(true);
            }
            else
            {
                flashMsg = string.Format("🔥 CHÍNH XÁC! Đã vượt {0} Vòng #{1} — Bứt tốc sang Vòng #{2}!", GateNoun(), gatePassed, gatePassed + 1);
                bannerFlashTimer = 2.4;
                SendProgress(false);
            }
        }
        else
        {
            wrongCount++;
            disabledOpts[chosen] = true;
            penaltyTimer = 3.0;
            shakeTimer = 0.5;
            SendProgress(false);
        }
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        Graphics g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        int w = Math.Max(640, this.ClientSize.Width);
        int h = Math.Max(480, this.ClientSize.Height);
        ComputeLayout(w, h);

        // 1. Vẽ Thế giới 3D phủ kín 100% TOÀN MÀN HÌNH
        if (mode == "fansipan") PaintFansipanFull3D(g, w, h);
        else if (mode == "space") PaintSpaceFull3D(g, w, h);
        else PaintCorridorWorld3D(g, w, h);

        // 2. Thanh HUD 3D trên đỉnh màn hình + thanh khoảng cách tới chặng kế tiếp
        PaintTopHudFull3D(g, w, h);

        // 3. Nếu đang di chuyển giữa các chặng: hiện hướng dẫn nhẹ & tiến trình chặng (KHÔNG che màn hình!)
        if (!atCheckpoint && !finished && bannerFlashTimer > 0.0 && !string.IsNullOrEmpty(flashMsg))
        {
            Rectangle toastRc = new Rectangle(w / 2 - 390, 68, 780, 38);
            using (SolidBrush tBg = new SolidBrush(Color.FromArgb(190, 16, 88, 48))) g.FillRectangle(tBg, toastRc);
            using (Pen tPen = new Pen(Color.FromArgb(134, 239, 172), 1.6f)) g.DrawRectangle(tPen, toastRc);
            using (Font fT = new Font("Segoe UI", 11.5f, FontStyle.Bold))
            {
                StringFormat sft = new StringFormat();
                sft.Alignment = StringAlignment.Center;
                sft.LineAlignment = StringAlignment.Center;
                g.DrawString(flashMsg, fT, Brushes.White, toastRc, sft);
            }
        }

        // 4. KHI CHẠM CHẶNG (atCheckpoint == true) hoặc ĐÃ VỀ ĐÍCH: BẬT HỘP THOẠI TRẮC NGHIỆM 3D NỔI GIỮA MÀN HÌNH!
        if (atCheckpoint || finished)
        {
            PaintCheckpointQuizModal(g, w, h);
        }
    }

    private void PaintTopHudFull3D(Graphics g, int w, int h)
    {
        using (SolidBrush hudBg = new SolidBrush(Color.FromArgb(185, 8, 14, 32)))
            g.FillRectangle(hudBg, 14, 10, w - 28, 46);
        using (Pen hudPen = new Pen(Color.FromArgb(130, 56, 189, 248), 1.5f))
            g.DrawRectangle(hudPen, 14, 10, w - 28, 46);

        using (Font fH = new Font("Segoe UI", 11.5f, FontStyle.Bold))
        {
            string leftTxt = ModeDisplayName() + ": " + gameTitle + "   |   👤 " + playerLabel;
            g.DrawString(leftTxt, fH, Brushes.White, 28, 22);

            int sec = (int)sw.Elapsed.TotalSeconds;
            string tStr = string.Format("{0:00}:{1:00}", sec / 60, sec % 60);
            string midTxt = string.Format("Vòng: {0}/{1}   |   ⭐ Sao: {2}   |   Sai: {3}   |   ⏱ {4}", gatePassed, totalGates, bonusStars, wrongCount, tStr);
            StringFormat sfm = new StringFormat();
            sfm.Alignment = StringAlignment.Far;
            g.DrawString(midTxt, fH, Brushes.Gold, new RectangleF(w - 640, 22, 445, 26), sfm);
        }

        // Nút Thu nhỏ / Toàn màn hình (F11)
        using (SolidBrush bFull = new SolidBrush(hoverBtn == 88 ? Color.FromArgb(37, 99, 235) : Color.FromArgb(30, 41, 59)))
            g.FillRectangle(bFull, toggleFullRect);
        using (Pen pFull = new Pen(Color.FromArgb(147, 197, 253), 1.2f))
            g.DrawRectangle(pFull, toggleFullRect);
        using (Font fBtn = new Font("Segoe UI", 9.0f, FontStyle.Bold))
        {
            StringFormat sfb = new StringFormat();
            sfb.Alignment = StringAlignment.Center;
            sfb.LineAlignment = StringAlignment.Center;
            g.DrawString(isFullscreen ? "🗗 Cửa sổ [F11]" : "⛶ Toàn màn hình [F11]", fBtn, Brushes.White, toggleFullRect, sfb);
        }

        // Thanh đo quãng đường tới Trạm chặng tiếp theo khi đang di chuyển
        if (!atCheckpoint && !finished)
        {
            double prevZ = gatePassed * GATE_SPACING;
            double nextZ = (gatePassed + 1) * GATE_SPACING - 14.0;
            float segT = (float)Math.Max(0.0, Math.Min(1.0, (camZ - prevZ) / Math.Max(1.0, nextZ - prevZ)));
            int barW = 380;
            int bx = (w - barW) / 2;
            int by = h - 34;
            using (SolidBrush b0 = new SolidBrush(Color.FromArgb(170, 15, 23, 42)))
                g.FillRectangle(b0, bx - 8, by - 6, barW + 16, 24);
            using (SolidBrush b1 = new SolidBrush(Color.FromArgb(34, 197, 94)))
                g.FillRectangle(b1, bx, by, (int)(barW * segT), 12);
            using (Pen bp = new Pen(Color.White, 1.0f))
                g.DrawRectangle(bp, bx, by, barW, 12);
        }
    }

    private void PaintCheckpointQuizModal(Graphics g, int w, int h)
    {
        // Lớp phủ kính mờ làm nổi bật Hộp câu hỏi trắc nghiệm trên nền 3D đang sống động
        using (SolidBrush dim = new SolidBrush(Color.FromArgb(142, 6, 11, 28)))
            g.FillRectangle(dim, 0, 58, w, h - 58);

        float sx = (shakeTimer > 0.0) ? (float)(Math.Sin(animTime * 58.0) * 8.0) : 0.0f;
        Rectangle mRc = new Rectangle((int)(modalRect.X + sx), modalRect.Y, modalRect.Width, modalRect.Height);

        using (SolidBrush sh = new SolidBrush(Color.FromArgb(140, 0, 0, 0)))
            g.FillRectangle(sh, mRc.X + 8, mRc.Y + 10, mRc.Width, mRc.Height);
        using (LinearGradientBrush mBg = new LinearGradientBrush(mRc, Color.FromArgb(17, 26, 56), Color.FromArgb(11, 17, 38), 90f))
            g.FillRectangle(mBg, mRc);

        Color frameCol = finished ? Color.FromArgb(34, 197, 94) : ((penaltyTimer > 0.0) ? Color.FromArgb(239, 68, 68) : Color.FromArgb(56, 189, 248));
        using (Pen mPen = new Pen(frameCol, 3.0f))
            g.DrawRectangle(mPen, mRc);

        // Thanh tiêu đề hộp câu hỏi chặng
        Rectangle hdrRc = new Rectangle(mRc.X, mRc.Y, mRc.Width, 52);
        using (SolidBrush hBr = new SolidBrush(finished ? Color.FromArgb(20, 83, 45) : (penaltyTimer > 0.0 ? Color.FromArgb(153, 27, 27) : Color.FromArgb(30, 58, 138))))
            g.FillRectangle(hBr, hdrRc);
        using (Font fHdr = new Font("Segoe UI", 13.0f, FontStyle.Bold))
        {
            StringFormat sfh = new StringFormat();
            sfh.Alignment = StringAlignment.Center;
            sfh.LineAlignment = StringAlignment.Center;
            string hdrTxt;
            if (finished)
                hdrTxt = "🏆 CHÚC MỪNG EM ĐÃ VƯỢT QUA TOÀN BỘ CHƯỚNG NGẠI VẬT & VỀ ĐÍCH!";
            else if (penaltyTimer > 0.0)
                hdrTxt = string.Format("⛔ ĐÁP ÁN CHƯA ĐÚNG! Chướng ngại vật vẫn chặn đường — chờ {0:0.0} giây để chọn lại!", penaltyTimer);
            else
                hdrTxt = string.Format("🚧 GẶP {0} (VÒNG #{1}/{2}) — TRẢ LỜI ĐÚNG ĐỂ QUA VÒNG!", GateNoun().ToUpperInvariant(), gatePassed + 1, totalGates);
            g.DrawString(hdrTxt, fHdr, Brushes.White, hdrRc, sfh);
        }

        if (finished)
        {
            double el = Math.Round(sw.Elapsed.TotalSeconds, 1);
            Rectangle sumRc = new Rectangle(mRc.X + 36, mRc.Y + 80, mRc.Width - 72, 210);
            string sumTxt = string.Format(
                "🎉 HOÀN THÀNH XUẤT SẮC HÀNH TRÌNH 3D!\r\n\r\n• Số chặng vượt qua: {0} / {0} câu trả lời đúng\r\n• Sao vàng thu thập trên đường đi: {1} sao (+{2} XP)\r\n• Số lần chọn sai: {3}   |   Tổng thời gian: {4:0.0} giây",
                totalGates, bonusStars, bonusStars * 10, wrongCount, el
            );
            using (Font fSum = new Font("Segoe UI", 15.0f, FontStyle.Bold))
            {
                StringFormat sfs = new StringFormat();
                sfs.Alignment = StringAlignment.Center;
                sfs.LineAlignment = StringAlignment.Center;
                g.DrawString(sumTxt, fSum, Brushes.LightGoldenrodYellow, sumRc, sfs);
            }

            Rectangle cFace = new Rectangle(closeBtnRect.X, closeBtnRect.Y, closeBtnRect.Width, closeBtnRect.Height - 7);
            Rectangle cLip = new Rectangle(closeBtnRect.X, cFace.Bottom, closeBtnRect.Width, 7);
            using (SolidBrush brLip = new SolidBrush(Color.FromArgb(12, 98, 42))) g.FillRectangle(brLip, cLip);
            using (SolidBrush brFace = new SolidBrush(Color.FromArgb(22, 163, 74))) g.FillRectangle(brFace, cFace);
            using (Pen pC = new Pen(Color.White, 1.8f)) g.DrawRectangle(pC, cFace);
            using (Font fC = new Font("Segoe UI", 13.0f, FontStyle.Bold))
            {
                StringFormat sfc = new StringFormat();
                sfc.Alignment = StringAlignment.Center;
                sfc.LineAlignment = StringAlignment.Center;
                g.DrawString("✔ Hoàn thành & Đóng trò chơi [Enter]", fC, Brushes.White, cFace, sfc);
            }
            return;
        }

        // Nội dung câu hỏi trắc nghiệm của chặng hiện tại
        Rectangle qCard = new Rectangle(mRc.X + 26, mRc.Y + 66, mRc.Width - 52, mRc.Height - 282);
        using (LinearGradientBrush qBg = new LinearGradientBrush(qCard, Color.FromArgb(248, 250, 252), Color.FromArgb(226, 236, 252), 90f))
            g.FillRectangle(qBg, qCard);
        using (Pen qp = new Pen(Color.FromArgb(59, 130, 246), 2.0f))
            g.DrawRectangle(qp, qCard);

        string qBody = string.Format("Câu hỏi vượt Chướng ngại vật Vòng #{0}/{1}:   {2}", gatePassed + 1, totalGates, qTexts[gatePassed]);
        using (Font fQ = new Font("Segoe UI", 14.5f, FontStyle.Bold))
        using (SolidBrush brInk = new SolidBrush(Color.FromArgb(15, 23, 42)))
        {
            StringFormat sfq = new StringFormat();
            sfq.Alignment = StringAlignment.Near;
            sfq.LineAlignment = StringAlignment.Center;
            Rectangle qIn = new Rectangle(qCard.X + 18, qCard.Y + 8, qCard.Width - 36, qCard.Height - 16);
            g.DrawString(qBody, fQ, brInk, qIn, sfq);
        }

        Color[] topCols = new Color[] {
            Color.FromArgb(220, 38, 38),
            Color.FromArgb(37, 99, 235),
            Color.FromArgb(217, 119, 6),
            Color.FromArgb(22, 163, 74)
        };
        Color[] sideCols = new Color[] {
            Color.FromArgb(135, 18, 18),
            Color.FromArgb(18, 50, 140),
            Color.FromArgb(138, 70, 4),
            Color.FromArgb(12, 98, 42)
        };
        string[] lets = new string[] { "A", "B", "C", "D" };

        for (int i = 0; i < 4; i++)
        {
            Rectangle rc = new Rectangle((int)(btnRects[i].X + sx), btnRects[i].Y, btnRects[i].Width, btnRects[i].Height);
            bool dis = disabledOpts[i] || (penaltyTimer > 0.0);
            int lift = (!dis && i == pressBtn) ? 4 : ((!dis && i == hoverBtn) ? -3 : 0);
            int depth = (!dis && i == pressBtn) ? 3 : 8;
            Rectangle face = new Rectangle(rc.X, rc.Y + lift, rc.Width, rc.Height - 8);
            Rectangle lip = new Rectangle(rc.X, face.Bottom, rc.Width, depth);

            Color fCol = disabledOpts[i] ? Color.FromArgb(71, 85, 105) : (penaltyTimer > 0.0 ? Color.FromArgb(100, 116, 139) : topCols[i]);
            Color sCol = disabledOpts[i] ? Color.FromArgb(42, 52, 68) : (penaltyTimer > 0.0 ? Color.FromArgb(62, 74, 92) : sideCols[i]);

            using (SolidBrush lipBr = new SolidBrush(sCol)) g.FillRectangle(lipBr, lip);
            using (SolidBrush faceBr = new SolidBrush(fCol)) g.FillRectangle(faceBr, face);
            if (!dis)
            {
                using (SolidBrush gloss = new SolidBrush(Color.FromArgb(42, 255, 255, 255)))
                    g.FillRectangle(gloss, face.X + 2, face.Y + 2, face.Width - 4, face.Height / 3);
            }
            using (Pen bPen = new Pen((!dis && i == hoverBtn) ? Color.Yellow : Color.FromArgb(160, 255, 255, 255), (!dis && i == hoverBtn) ? 2.5f : 1.2f))
                g.DrawRectangle(bPen, face);

            Rectangle badge = new Rectangle(face.X + 12, face.Y + 15, 44, 44);
            using (SolidBrush bdgBr = new SolidBrush(Color.FromArgb(70, 0, 0, 0))) g.FillRectangle(bdgBr, badge);
            using (Font fLet = new Font("Segoe UI", 15.0f, FontStyle.Bold))
            {
                StringFormat sfc = new StringFormat();
                sfc.Alignment = StringAlignment.Center;
                sfc.LineAlignment = StringAlignment.Center;
                g.DrawString(disabledOpts[i] ? "✖" : lets[i], fLet, Brushes.White, badge, sfc);
            }

            string optText = qOpts[gatePassed * 4 + i];
            using (Font fOpt = new Font("Segoe UI", 12.2f, FontStyle.Bold))
            {
                StringFormat sfo = new StringFormat();
                sfo.Alignment = StringAlignment.Near;
                sfo.LineAlignment = StringAlignment.Center;
                Rectangle optRc = new Rectangle(face.X + 66, face.Y + 4, face.Width - 76, face.Height - 8);
                g.DrawString(optText, fOpt, disabledOpts[i] ? Brushes.LightGray : Brushes.White, optRc, sfo);
            }
        }
    }

    // ================= THẾ GIỚI 1..4: CAO TỐC / ĐẠI DƯƠNG / RỪNG XANH / CƯỠI RỒNG 3D TOÀN MÀN HÌNH =================
    private void PaintCorridorWorld3D(Graphics g, int w, int h)
    {
        float shakeX = (shakeTimer > 0.0) ? (float)(Math.Sin(animTime * 55.0) * 8.0) : 0.0f;
        int hy = (int)(h * 0.37f);

        Color skyTop = Color.FromArgb(15, 23, 66);
        Color skyBot = Color.FromArgb(249, 115, 22);
        if (mode == "ocean") { skyTop = Color.FromArgb(3, 105, 161); skyBot = Color.FromArgb(125, 211, 252); }
        else if (mode == "jungle") { skyTop = Color.FromArgb(6, 78, 59); skyBot = Color.FromArgb(110, 231, 183); }
        else if (mode == "dragon") { skyTop = Color.FromArgb(46, 16, 101); skyBot = Color.FromArgb(244, 114, 182); }

        using (LinearGradientBrush sky = new LinearGradientBrush(new Point(0, 0), new Point(0, hy + 10), skyTop, skyBot))
            g.FillRectangle(sky, 0, 0, w, hy + 10);

        // Mặt trời / Mặt trăng phép thuật trên đường chân trời
        using (SolidBrush orbGlow = new SolidBrush(Color.FromArgb(80, 254, 240, 138)))
            g.FillEllipse(orbGlow, w * 0.5f - 85 + shakeX, hy - 95, 170, 170);
        using (SolidBrush orb = new SolidBrush(Color.FromArgb(235, 254, 249, 195)))
            g.FillEllipse(orb, w * 0.5f - 52 + shakeX, hy - 68, 104, 104);

        // Dãy núi / Đảo xa trên chân trời 3D
        PointF[] mt = new PointF[] {
            new PointF(0, hy),
            new PointF(w * 0.14f, hy - 56),
            new PointF(w * 0.28f, hy - 22),
            new PointF(w * 0.44f, hy - 78),
            new PointF(w * 0.60f, hy - 26),
            new PointF(w * 0.78f, hy - 68),
            new PointF(w, hy - 34),
            new PointF(w, hy)
        };
        Color mtCol = (mode == "ocean") ? Color.FromArgb(14, 116, 144) : (mode == "jungle" ? Color.FromArgb(6, 95, 70) : Color.FromArgb(49, 46, 129));
        using (SolidBrush mtBr = new SolidBrush(mtCol)) g.FillPolygon(mtBr, mt);

        int slices = 60;
        double maxDist = 125.0;
        float roadScale = w * 0.44f;

        for (int s = slices; s >= 1; s--)
        {
            double zFar = (s / (double)slices) * maxDist;
            double zNear = ((s - 1) / (double)slices) * maxDist;
            if (zNear < 1.2) zNear = 1.2;

            double pFar = 14.0 / (zFar + 6.0);
            double pNear = 14.0 / (zNear + 6.0);

            float waveFar = (mode == "ocean") ? (float)(Math.Sin((camZ + zFar) * 0.18 + animTime * 4.0) * 4.0 * pFar) : 0.0f;
            float waveNear = (mode == "ocean") ? (float)(Math.Sin((camZ + zNear) * 0.18 + animTime * 4.0) * 4.0 * pNear) : 0.0f;

            float yFar = (float)(hy + (h - hy) * Math.Pow(pFar / (14.0 / 7.2), 1.15)) + waveFar;
            float yNear = (float)(hy + (h - hy) * Math.Pow(pNear / (14.0 / 7.2), 1.15)) + waveNear;
            if (yNear <= yFar) continue;

            double worldZ = camZ + zNear;
            int band = ((int)Math.Floor(worldZ / 6.5)) % 2;
            if (band < 0) band += 2;

            double curveFar = Math.Sin((camZ + zFar) * 0.020) * (zFar * 0.9);
            double curveNear = Math.Sin((camZ + zNear) * 0.020) * (zNear * 0.9);

            float cxFar = (float)(w * 0.5 + curveFar - playerX * 95.0 * pFar + shakeX);
            float cxNear = (float)(w * 0.5 + curveNear - playerX * 95.0 * pNear + shakeX);

            float rwFar = (float)(40.0 + roadScale * pFar);
            float rwNear = (float)(40.0 + roadScale * pNear);

            // Môi trường nền hai bên theo chủ đề 3D
            Color envCol;
            Color laneCol;
            Color curbCol;
            if (mode == "ocean")
            {
                envCol = (band == 0) ? Color.FromArgb(2, 132, 199) : Color.FromArgb(3, 105, 161);
                laneCol = (band == 0) ? Color.FromArgb(14, 165, 233) : Color.FromArgb(2, 132, 199);
                curbCol = (band == 0) ? Color.FromArgb(224, 242, 254) : Color.FromArgb(56, 189, 248);
            }
            else if (mode == "jungle")
            {
                envCol = (band == 0) ? Color.FromArgb(20, 83, 45) : Color.FromArgb(22, 101, 52);
                laneCol = (band == 0) ? Color.FromArgb(120, 113, 108) : Color.FromArgb(87, 83, 78);
                curbCol = (band == 0) ? Color.FromArgb(161, 98, 7) : Color.FromArgb(77, 124, 15);
            }
            else if (mode == "dragon")
            {
                envCol = (band == 0) ? Color.FromArgb(59, 7, 100) : Color.FromArgb(76, 29, 149);
                laneCol = (band == 0) ? Color.FromArgb(109, 40, 217) : Color.FromArgb(91, 33, 182);
                curbCol = (band == 0) ? Color.FromArgb(250, 204, 21) : Color.FromArgb(192, 132, 252);
            }
            else
            {
                envCol = (band == 0) ? Color.FromArgb(21, 128, 61) : Color.FromArgb(22, 101, 52);
                laneCol = (band == 0) ? Color.FromArgb(51, 65, 85) : Color.FromArgb(62, 76, 98);
                curbCol = (band == 0) ? Color.FromArgb(220, 38, 38) : Color.FromArgb(248, 250, 252);
            }

            using (SolidBrush eBr = new SolidBrush(envCol))
                g.FillRectangle(eBr, 0, yFar, w, yNear - yFar + 1.6f);

            PointF[] curbPoly = new PointF[] {
                new PointF(cxFar - rwFar * 1.10f, yFar),
                new PointF(cxFar + rwFar * 1.10f, yFar),
                new PointF(cxNear + rwNear * 1.10f, yNear),
                new PointF(cxNear - rwNear * 1.10f, yNear)
            };
            using (SolidBrush cBr = new SolidBrush(curbCol)) g.FillPolygon(cBr, curbPoly);

            PointF[] roadPoly = new PointF[] {
                new PointF(cxFar - rwFar, yFar),
                new PointF(cxFar + rwFar, yFar),
                new PointF(cxNear + rwNear, yNear),
                new PointF(cxNear - rwNear, yNear)
            };
            using (SolidBrush rBr = new SolidBrush(laneCol)) g.FillPolygon(rBr, roadPoly);

            if (band == 0)
            {
                float lwNear = Math.Max(2.0f, rwNear * 0.03f);
                for (int ln = -1; ln <= 1; ln += 2)
                {
                    float lxF = cxFar + ln * rwFar * 0.33f;
                    float lxN = cxNear + ln * rwNear * 0.33f;
                    g.DrawLine(Pens.White, lxF, yFar, lxN, yNear);
                }
                float _ = lwNear;
            }

            // Vật thể 3D hai bên hành trình (Cây thông / Đảo dừa / Cây cổ thụ / Đảo bay phép thuật)
            int propIdx = (int)Math.Floor((camZ + zNear) / 20.0);
            double propRem = (camZ + zNear) - propIdx * 20.0;
            if (propRem < (zFar - zNear + 0.9) && zNear > 4.5)
            {
                float ph = (float)(120.0 * pNear);
                float pw = (float)(52.0 * pNear);
                for (int side = -1; side <= 1; side += 2)
                {
                    float px = cxNear + side * (rwNear * 1.46f);
                    if (mode == "ocean")
                    {
                        using (SolidBrush sand = new SolidBrush(Color.FromArgb(253, 224, 71)))
                            g.FillEllipse(sand, px - pw * 0.8f, yNear - ph * 0.22f, pw * 1.6f, ph * 0.32f);
                        using (Pen palm = new Pen(Color.FromArgb(120, 53, 15), Math.Max(2f, pw * 0.14f)))
                            g.DrawLine(palm, px, yNear - ph * 0.12f, px + side * pw * 0.2f, yNear - ph * 0.85f);
                        using (SolidBrush frond = new SolidBrush(Color.FromArgb(22, 163, 74)))
                            g.FillEllipse(frond, px - pw * 0.45f, yNear - ph, pw * 1.1f, ph * 0.35f);
                    }
                    else if (mode == "dragon")
                    {
                        // Đảo đá bay lơ lửng trên trời 3D
                        float fy = yNear - ph * 0.9f;
                        PointF[] rock = new PointF[] {
                            new PointF(px - pw * 0.8f, fy),
                            new PointF(px + pw * 0.8f, fy),
                            new PointF(px, fy + ph * 0.55f)
                        };
                        using (SolidBrush rkBr = new SolidBrush(Color.FromArgb(71, 85, 105))) g.FillPolygon(rkBr, rock);
                        using (SolidBrush topGrass = new SolidBrush(Color.FromArgb(168, 85, 247)))
                            g.FillEllipse(topGrass, px - pw * 0.82f, fy - ph * 0.12f, pw * 1.64f, ph * 0.24f);
                    }
                    else
                    {
                        using (SolidBrush trunk = new SolidBrush(Color.FromArgb(92, 54, 24)))
                            g.FillRectangle(trunk, px - pw * 0.14f, yNear - ph * 0.35f, pw * 0.28f, ph * 0.35f);
                        PointF[] cr = new PointF[] {
                            new PointF(px, yNear - ph * (mode == "jungle" ? 1.25f : 1.0f)),
                            new PointF(px - pw * 0.7f, yNear - ph * 0.28f),
                            new PointF(px + pw * 0.7f, yNear - ph * 0.28f)
                        };
                        using (SolidBrush lf = new SolidBrush(mode == "jungle" ? Color.FromArgb(5, 150, 105) : Color.FromArgb(21, 128, 61)))
                            g.FillPolygon(lf, cr);
                    }
                }
            }
        }

        // Vẽ Sao vàng năng lượng 3D trên đường
        for (int i = 0; i < starZ.Length; i++)
        {
            if (starTaken[i]) continue;
            double rz = starZ[i] - camZ;
            if (rz < 2.0 || rz > maxDist) continue;
            double ps = 14.0 / (rz + 6.0);
            float sy = (float)(hy + (h - hy) * Math.Pow(ps / (14.0 / 7.2), 1.15));
            double cv = Math.Sin(starZ[i] * 0.020) * (rz * 0.9);
            float rw = (float)(40.0 + roadScale * ps);
            float sx = (float)(w * 0.5 + cv - playerX * 95.0 * ps + starLane[i] * rw + shakeX);
            float sr = Math.Max(5.0f, (float)(28.0 * ps));
            float bounce = (float)(Math.Sin(animTime * 7.0 + i) * 6.0 * ps);
            using (SolidBrush gl = new SolidBrush(Color.FromArgb(95, 250, 204, 21)))
                g.FillEllipse(gl, sx - sr * 1.4f, sy - sr * 2.2f + bounce, sr * 2.8f, sr * 2.8f);
            g.FillEllipse(Brushes.Gold, sx - sr * 0.8f, sy - sr * 1.6f + bounce, sr * 1.6f, sr * 1.6f);
            g.DrawEllipse(Pens.White, sx - sr * 0.8f, sy - sr * 1.6f + bounce, sr * 1.6f, sr * 1.6f);
        }

        // Vẽ Chướng ngại vật 3D trên làn đường (học sinh lách ◀ ▶ để né)
        for (int i = 0; i < obsZ.Length; i++)
        {
            if (obsHit[i]) continue;
            double rz = obsZ[i] - camZ;
            if (rz < 2.0 || rz > maxDist) continue;
            double ps = 14.0 / (rz + 6.0);
            float sy = (float)(hy + (h - hy) * Math.Pow(ps / (14.0 / 7.2), 1.15));
            double cv = Math.Sin(obsZ[i] * 0.020) * (rz * 0.9);
            float rw = (float)(40.0 + roadScale * ps);
            float ox = (float)(w * 0.5 + cv - playerX * 95.0 * ps + obsLane[i] * rw + shakeX);
            float ow = Math.Max(14.0f, (float)(54.0 * ps));
            float oh = Math.Max(14.0f, (float)(42.0 * ps));
            RectangleF oRc = new RectangleF(ox - ow * 0.5f, sy - oh, ow, oh);
            using (SolidBrush oBg = new SolidBrush(Color.FromArgb(235, 220, 38, 38))) g.FillRectangle(oBg, oRc);
            using (Pen oStr = new Pen(Color.Gold, Math.Max(2.0f, ow * 0.14f)))
            {
                g.DrawLine(oStr, oRc.Left + 3, oRc.Top + oh * 0.35f, oRc.Right - 3, oRc.Top + oh * 0.35f);
                g.DrawLine(oStr, oRc.Left + 3, oRc.Top + oh * 0.72f, oRc.Right - 3, oRc.Top + oh * 0.72f);
            }
            using (Pen oPen = new Pen(Color.White, 1.4f)) g.DrawRectangle(oPen, oRc.X, oRc.Y, oRc.Width, oRc.Height);
        }

        // Vẽ Cổng Chướng ngại vật chặn vòng 3D (trả lời đúng mới hạ rào qua vòng)
        for (int k = totalGates + 1; k >= 1; k--)
        {
            bool isFin = (k == totalGates + 1);
            double gz = k * GATE_SPACING;
            double rz = gz - camZ;
            if (rz < 2.0 || rz > maxDist) continue;

            double pg = 14.0 / (rz + 6.0);
            float gy = (float)(hy + (h - hy) * Math.Pow(pg / (14.0 / 7.2), 1.15));
            double cv = Math.Sin(gz * 0.020) * (rz * 0.9);
            float gcx = (float)(w * 0.5 + cv - playerX * 95.0 * pg + shakeX);
            float grw = (float)(40.0 + roadScale * pg);
            float pw = Math.Max(6.0f, grw * 0.12f);
            float gh = Math.Max(26.0f, grw * 0.72f);

            bool opened = isFin ? finished : (gatePassed >= k);
            Color gCol = isFin ? Color.Gold : (opened ? Color.FromArgb(34, 197, 94) : Color.FromArgb(245, 158, 11));

            using (SolidBrush pBr = new SolidBrush(gCol))
            {
                g.FillRectangle(pBr, gcx - grw - pw, gy - gh, pw, gh);
                g.FillRectangle(pBr, gcx + grw, gy - gh, pw, gh);
            }
            RectangleF ban = new RectangleF(gcx - grw - pw, gy - gh - gh * 0.24f, (grw + pw) * 2.0f, Math.Max(14.0f, gh * 0.26f));
            using (SolidBrush bBg = new SolidBrush(Color.FromArgb(235, 15, 23, 42))) g.FillRectangle(bBg, ban);
            using (Pen bPen = new Pen(gCol, 2.2f)) g.DrawRectangle(bPen, ban.X, ban.Y, ban.Width, ban.Height);

            if (!opened && !isFin)
            {
                // Rào chắn chướng ngại vật vàng-đen + tia laser đỏ chặn ngang toàn bộ mặt đường
                RectangleF barRc = new RectangleF(gcx - grw, gy - gh * 0.42f, grw * 2.0f, Math.Max(8.0f, gh * 0.24f));
                using (SolidBrush hazBg = new SolidBrush(Color.FromArgb(225, 245, 158, 11))) g.FillRectangle(hazBg, barRc);
                using (Pen hazStripe = new Pen(Color.FromArgb(220, 15, 23, 42), Math.Max(2.0f, barRc.Height * 0.28f)))
                {
                    int stripes = 7;
                    float step = barRc.Width / stripes;
                    for (int st = 0; st < stripes; st++)
                    {
                        float sx0 = barRc.Left + st * step;
                        g.DrawLine(hazStripe, sx0, barRc.Bottom, sx0 + step * 0.55f, barRc.Top);
                    }
                }
                using (Pen laser = new Pen(Color.FromArgb(200, 239, 68, 68), Math.Max(2.2f, pw * 0.34f)))
                {
                    g.DrawLine(laser, gcx - grw, gy - gh * 0.58f, gcx + grw, gy - gh * 0.58f);
                    g.DrawLine(laser, gcx - grw, gy - gh * 0.78f, gcx + grw, gy - gh * 0.78f);
                }
            }

            if (ban.Height >= 15.0f)
            {
                using (Font fB = new Font("Segoe UI", Math.Min(15.0f, Math.Max(8.0f, ban.Height * 0.48f)), FontStyle.Bold))
                {
                    StringFormat sfa = new StringFormat();
                    sfa.Alignment = StringAlignment.Center;
                    sfa.LineAlignment = StringAlignment.Center;
                    string txt = isFin ? "🏁 ĐÍCH ĐẾN VINH QUANG" : (opened ? ("✔ ĐÃ QUA VÒNG #" + k) : ("🚧 CHƯỚNG NGẠI VẬT VÒNG #" + k + " — TRẢ LỜI ĐỂ QUA"));
                    g.DrawString(txt, fB, Brushes.White, ban, sfa);
                }
            }
        }

        // Vẽ Nhân vật / Phương tiện 3D ở tiền cảnh Toàn màn hình
        float heroX = w * 0.5f + (float)(playerX * w * 0.22);
        float heroY = h - 78.0f + (float)(Math.Sin(animTime * 18.0) * (speed > 2.0 ? 2.8 : 0.6));
        PaintHeroAvatar3D(g, heroX, heroY);
    }

    private void PaintHeroAvatar3D(Graphics g, float cx, float cy)
    {
        float tilt = (float)(bankAngle * 14.0);
        if (mode == "ocean")
        {
            // Chiến hạm / Tàu buồm 3D rẽ sóng
            using (SolidBrush wake = new SolidBrush(Color.FromArgb(150, 224, 242, 254)))
                g.FillEllipse(wake, cx - 84, cy - 8, 168, 34);
            PointF[] hull = new PointF[] {
                new PointF(cx - 68, cy - 14 + tilt),
                new PointF(cx + 68, cy - 14 - tilt),
                new PointF(cx + 48, cy + 14),
                new PointF(cx - 48, cy + 14)
            };
            using (SolidBrush hBr = new SolidBrush(Color.FromArgb(120, 53, 15))) g.FillPolygon(hBr, hull);
            using (Pen mast = new Pen(Color.FromArgb(254, 243, 199), 5.0f))
                g.DrawLine(mast, cx, cy - 14, cx + tilt, cy - 112);
            PointF[] sail = new PointF[] {
                new PointF(cx + tilt, cy - 108),
                new PointF(cx + 58 + tilt, cy - 62),
                new PointF(cx - 52 + tilt, cy - 30)
            };
            using (SolidBrush sBr = new SolidBrush(Color.FromArgb(248, 250, 252))) g.FillPolygon(sBr, sail);
            using (Pen sPen = new Pen(Color.FromArgb(239, 68, 68), 2.5f)) g.DrawPolygon(sPen, sail);
        }
        else if (mode == "jungle")
        {
            // Nhà thám hiểm 3D chạy xuyên rừng
            float stride = (speed > 2.0) ? (float)(Math.Sin(animTime * 22.0) * 14.0) : 0.0f;
            using (SolidBrush sh = new SolidBrush(Color.FromArgb(120, 0, 0, 0)))
                g.FillEllipse(sh, cx - 36, cy + 4, 72, 20);
            using (SolidBrush leg = new SolidBrush(Color.FromArgb(68, 64, 60)))
            {
                g.FillRectangle(leg, cx - 18, cy - 22 + stride * 0.4f, 13, 28);
                g.FillRectangle(leg, cx + 5, cy - 22 - stride * 0.4f, 13, 28);
            }
            using (SolidBrush coat = new SolidBrush(Color.FromArgb(22, 163, 74)))
                g.FillRectangle(coat, cx - 22, cy - 62, 44, 42);
            using (SolidBrush pack = new SolidBrush(Color.FromArgb(180, 83, 9)))
                g.FillRectangle(pack, cx - 16, cy - 56, 32, 28);
            using (SolidBrush hat = new SolidBrush(Color.FromArgb(234, 179, 8)))
            {
                g.FillEllipse(hat, cx - 26, cy - 82, 52, 16);
                g.FillEllipse(hat, cx - 16, cy - 94, 32, 22);
            }
        }
        else if (mode == "dragon")
        {
            // Rồng thần 3D đập cánh sinh động + Hiệp sĩ trên lưng
            float wingY = (float)(Math.Sin(animTime * 12.0) * 38.0);
            PointF[] wingL = new PointF[] {
                new PointF(cx - 16, cy - 36),
                new PointF(cx - 135, cy - 78 + wingY),
                new PointF(cx - 82, cy - 12 + wingY * 0.5f)
            };
            PointF[] wingR = new PointF[] {
                new PointF(cx + 16, cy - 36),
                new PointF(cx + 135, cy - 78 + wingY),
                new PointF(cx + 82, cy - 12 + wingY * 0.5f)
            };
            using (SolidBrush wBr = new SolidBrush(Color.FromArgb(220, 190, 24, 93)))
            {
                g.FillPolygon(wBr, wingL);
                g.FillPolygon(wBr, wingR);
            }
            using (SolidBrush body = new SolidBrush(Color.FromArgb(225, 29, 72)))
                g.FillEllipse(body, cx - 28, cy - 58, 56, 54);
            // Hiệp sĩ cưỡi trên lưng rồng
            g.FillRectangle(Brushes.SteelBlue, cx - 10, cy - 78, 20, 24);
            g.FillEllipse(Brushes.Gold, cx - 9, cy - 94, 18, 18);
            if (nitroTimer > 0.0)
            {
                PointF[] fire = new PointF[] {
                    new PointF(cx - 14, cy - 58),
                    new PointF(cx + 14, cy - 58),
                    new PointF(cx, cy - 165)
                };
                using (SolidBrush fBr = new SolidBrush(Color.FromArgb(215, 251, 146, 60))) g.FillPolygon(fBr, fire);
            }
        }
        else
        {
            // Siêu xe thể thao 3D (có nghiêng thân khi đánh lái + lửa Nitro)
            using (SolidBrush shadow = new SolidBrush(Color.FromArgb(145, 0, 0, 0)))
                g.FillEllipse(shadow, cx - 92, cy - 8, 184, 36);
            using (SolidBrush tire = new SolidBrush(Color.FromArgb(17, 24, 39)))
            {
                g.FillRectangle(tire, cx - 84, cy - 22 + tilt * 0.3f, 26, 30);
                g.FillRectangle(tire, cx + 58, cy - 22 - tilt * 0.3f, 26, 30);
            }
            PointF[] body = new PointF[] {
                new PointF(cx - 80, cy + 4 + tilt * 0.3f),
                new PointF(cx + 80, cy + 4 - tilt * 0.3f),
                new PointF(cx + 70, cy - 28 - tilt * 0.3f),
                new PointF(cx - 70, cy - 28 + tilt * 0.3f)
            };
            using (SolidBrush bBr = new SolidBrush(Color.FromArgb(220, 38, 38))) g.FillPolygon(bBr, body);
            PointF[] cabin = new PointF[] {
                new PointF(cx - 56, cy - 28),
                new PointF(cx + 56, cy - 28),
                new PointF(cx + 38, cy - 54),
                new PointF(cx - 38, cy - 54)
            };
            using (SolidBrush cBr = new SolidBrush(Color.FromArgb(56, 189, 248))) g.FillPolygon(cBr, cabin);
            using (SolidBrush wing = new SolidBrush(Color.FromArgb(15, 23, 42)))
                g.FillRectangle(wing, cx - 78, cy - 46, 156, 8);
            if (nitroTimer > 0.0)
            {
                float fl = 34.0f + (float)(Math.Sin(animTime * 55.0) * 12.0);
                g.FillPolygon(Brushes.DeepSkyBlue, new PointF[] { new PointF(cx - 32, cy + 4), new PointF(cx - 14, cy + 4), new PointF(cx - 23, cy + 4 + fl) });
                g.FillPolygon(Brushes.DeepSkyBlue, new PointF[] { new PointF(cx + 14, cy + 4), new PointF(cx + 32, cy + 4), new PointF(cx + 23, cy + 4 + fl) });
            }
        }
    }

    // ================= THẾ GIỚI 5: PHI THUYỀN KHÔNG GIAN 3D TOÀN MÀN HÌNH =================
    private void PaintSpaceFull3D(Graphics g, int w, int h)
    {
        using (LinearGradientBrush bg = new LinearGradientBrush(new Point(0, 0), new Point(0, h), Color.FromArgb(3, 7, 24), Color.FromArgb(26, 12, 58)))
            g.FillRectangle(bg, 0, 0, w, h);

        float vpx = w * 0.5f - (float)(playerX * 140.0);
        float vpy = h * 0.44f;

        // Hành tinh Sao Thổ có vành đai 3D trong không gian
        float px = w * 0.22f;
        float py = h * 0.24f;
        using (Pen ringPen = new Pen(Color.FromArgb(130, 253, 224, 71), 8.0f))
            g.DrawEllipse(ringPen, px - 92, py - 22, 184, 44);
        using (LinearGradientBrush plBr = new LinearGradientBrush(new RectangleF(px - 44, py - 44, 88, 88), Color.FromArgb(251, 146, 60), Color.FromArgb(124, 45, 18), 45f))
            g.FillEllipse(plBr, px - 44, py - 44, 88, 88);

        // Trường sao 3D bay lướt theo chiều sâu Z
        for (int s = 0; s < partX.Length; s++)
        {
            float sc = 360.0f / partZ[s];
            float sx = vpx + partX[s] * sc * 2.2f;
            float sy = vpy + partY[s] * sc * 1.6f;
            if (sx < 0 || sx > w || sy < 0 || sy > h) continue;
            float r = Math.Max(1.5f, 6.5f - partZ[s] * 0.055f);
            if (nitroTimer > 0.0)
            {
                float sxPrev = vpx + partX[s] * (360.0f / (partZ[s] + 9.0f)) * 2.2f;
                float syPrev = vpy + partY[s] * (360.0f / (partZ[s] + 9.0f)) * 1.6f;
                using (Pen wp = new Pen(Color.FromArgb(190, 125, 211, 252), 2.0f))
                    g.DrawLine(wp, sxPrev, syPrev, sx, sy);
            }
            g.FillEllipse(Brushes.White, sx - r * 0.5f, sy - r * 0.5f, r, r);
        }

        // Vòng Cổng Dịch Chuyển Tinh Vân 3D (Stargate Rings) ở mỗi chặng
        for (int k = totalGates + 1; k >= 1; k--)
        {
            bool isFin = (k == totalGates + 1);
            double rz = k * GATE_SPACING - camZ;
            if (rz < 2.0 || rz > 130.0) continue;
            float sc = (float)(22.0 / (rz + 5.0));
            float rr = 48.0f + w * 0.42f * sc;
            bool opened = isFin ? finished : (gatePassed >= k);
            Color ringCol = isFin ? Color.Gold : (opened ? Color.FromArgb(52, 211, 153) : Color.FromArgb(56, 189, 248));
            using (Pen rp = new Pen(ringCol, Math.Max(3.0f, rr * 0.07f)))
                g.DrawEllipse(rp, vpx - rr, vpy - rr * 0.68f, rr * 2.0f, rr * 1.36f);
            if (rr > 55.0f)
            {
                using (Font fR = new Font("Segoe UI", Math.Min(15.0f, rr * 0.11f), FontStyle.Bold))
                {
                    StringFormat sfr = new StringFormat();
                    sfr.Alignment = StringAlignment.Center;
                    string lbl = isFin ? "🏁 TRẠM VŨ TRỤ ĐÍCH" : ("🌀 CỔNG TINH VÂN #" + k);
                    g.DrawString(lbl, fR, Brushes.Cyan, vpx, vpy - rr * 0.68f - 24.0f, sfr);
                }
            }
        }

        // Sao năng lượng vũ trụ 3D
        for (int i = 0; i < starZ.Length; i++)
        {
            if (starTaken[i]) continue;
            double rz = starZ[i] - camZ;
            if (rz < 2.0 || rz > 120.0) continue;
            float sc = (float)(22.0 / (rz + 5.0));
            float sx = vpx + (float)(starLane[i] * w * 0.55 * sc);
            float sy = vpy + 120.0f * sc;
            float sr = Math.Max(5.0f, 34.0f * sc);
            g.FillEllipse(Brushes.Gold, sx - sr, sy - sr, sr * 2.0f, sr * 2.0f);
        }

        // Phi thuyền Chiến đấu 3D ở tiền cảnh
        float shipX = w * 0.5f + (float)(playerX * w * 0.24);
        float shipY = h - 95.0f + (float)(Math.Sin(animTime * 8.0) * 6.0);
        float tilt = (float)(bankAngle * 22.0);
        PointF[] wings = new PointF[] {
            new PointF(shipX, shipY - 46),
            new PointF(shipX + 96, shipY + 18 - tilt),
            new PointF(shipX, shipY + 4),
            new PointF(shipX - 96, shipY + 18 + tilt)
        };
        using (SolidBrush wBr = new SolidBrush(Color.FromArgb(148, 163, 184))) g.FillPolygon(wBr, wings);
        using (Pen wPen = new Pen(Color.FromArgb(56, 189, 248), 2.0f)) g.DrawPolygon(wPen, wings);
        PointF[] hull = new PointF[] {
            new PointF(shipX, shipY - 64),
            new PointF(shipX + 24, shipY + 16),
            new PointF(shipX - 24, shipY + 16)
        };
        using (SolidBrush hBr = new SolidBrush(Color.FromArgb(241, 245, 249))) g.FillPolygon(hBr, hull);
        g.FillEllipse(Brushes.DeepSkyBlue, shipX - 10, shipY - 36, 20, 28);
        float thr = (nitroTimer > 0.0) ? 58.0f : 26.0f;
        g.FillEllipse(Brushes.Cyan, shipX - 20, shipY + 10, 14, thr);
        g.FillEllipse(Brushes.Cyan, shipX + 6, shipY + 10, 14, thr);
    }

    // ================= THẾ GIỚI 6: CHINH PHỤC FANSIPAN 3.143m TOÀN MÀN HÌNH 3D =================
    private void PaintFansipanFull3D(Graphics g, int w, int h)
    {
        using (LinearGradientBrush sky = new LinearGradientBrush(new Point(0, 0), new Point(0, h), Color.FromArgb(8, 47, 73), Color.FromArgb(56, 189, 248)))
            g.FillRectangle(sky, 0, 0, w, h);

        PointF peak = new PointF(w * 0.62f, 96.0f);
        PointF leftBase = new PointF(w * 0.06f, h);
        PointF centerRidge = new PointF(w * 0.54f, h);
        PointF rightBase = new PointF(w * 0.96f, h);

        using (LinearGradientBrush litFace = new LinearGradientBrush(peak, leftBase, Color.FromArgb(100, 116, 139), Color.FromArgb(21, 128, 61)))
            g.FillPolygon(litFace, new PointF[] { peak, centerRidge, leftBase });
        using (LinearGradientBrush darkFace = new LinearGradientBrush(peak, rightBase, Color.FromArgb(51, 65, 85), Color.FromArgb(15, 23, 42)))
            g.FillPolygon(darkFace, new PointF[] { peak, rightBase, centerRidge });

        PointF snowL = new PointF(peak.X - (peak.X - leftBase.X) * 0.28f, peak.Y + (h - peak.Y) * 0.28f);
        PointF snowM = new PointF(peak.X - (peak.X - centerRidge.X) * 0.31f, peak.Y + (h - peak.Y) * 0.31f);
        PointF snowR = new PointF(peak.X + (rightBase.X - peak.X) * 0.26f, peak.Y + (h - peak.Y) * 0.26f);
        g.FillPolygon(Brushes.AliceBlue, new PointF[] { peak, snowM, snowL });
        using (SolidBrush snowShade = new SolidBrush(Color.FromArgb(203, 213, 225)))
            g.FillPolygon(snowShade, new PointF[] { peak, snowR, snowM });

        // Chóp Inox 3.143m + Cờ đỏ sao vàng trên đỉnh núi
        g.FillPolygon(Brushes.WhiteSmoke, new PointF[] { new PointF(peak.X, peak.Y - 30), new PointF(peak.X - 18, peak.Y + 6), new PointF(peak.X, peak.Y + 8) });
        g.FillPolygon(Brushes.Silver, new PointF[] { new PointF(peak.X, peak.Y - 30), new PointF(peak.X, peak.Y + 8), new PointF(peak.X + 18, peak.Y + 6) });
        using (Pen pole = new Pen(Color.Gold, 3.0f))
            g.DrawLine(pole, peak.X + 22, peak.Y + 4, peak.X + 22, peak.Y - 42);
        float wave = (float)(Math.Sin(animTime * 6.0) * 4.0);
        g.FillPolygon(Brushes.Red, new PointF[] {
            new PointF(peak.X + 22, peak.Y - 42),
            new PointF(peak.X + 58, peak.Y - 38 + wave),
            new PointF(peak.X + 58, peak.Y - 20 + wave),
            new PointF(peak.X + 22, peak.Y - 24)
        });
        g.FillEllipse(Brushes.Yellow, peak.X + 36, peak.Y - 34 + wave * 0.5f, 8, 8);

        int steps = Math.Max(1, totalGates);
        PointF[] campPts = new PointF[steps + 1];
        campPts[0] = new PointF(w * 0.18f, h - 42.0f);
        for (int k = 1; k <= steps; k++)
        {
            float t = k / (float)steps;
            float bx = w * 0.18f + (peak.X - w * 0.18f) * t;
            float zig = (k == steps) ? 0.0f : (((k % 2 == 1) ? -1.0f : 1.0f) * (1.0f - t) * (w * 0.08f));
            float cy = (h - 42.0f) - ((h - 42.0f) - (peak.Y + 10.0f)) * t;
            campPts[k] = new PointF(bx + zig, cy);
        }
        using (Pen trPen = new Pen(Color.FromArgb(253, 224, 71), 4.0f))
        {
            trPen.DashStyle = DashStyle.Dash;
            g.DrawLines(trPen, campPts);
        }
        using (Font fC = new Font("Segoe UI", 10.0f, FontStyle.Bold))
        {
            for (int k = 1; k <= steps; k++)
            {
                PointF cp = campPts[k];
                g.FillEllipse((gatePassed >= k) ? Brushes.LimeGreen : Brushes.Gold, cp.X - 8, cp.Y - 8, 16, 16);
                g.DrawEllipse(Pens.White, cp.X - 8, cp.Y - 8, 16, 16);
                int alt = (int)Math.Round(3143.0 * (k / (double)steps));
                g.DrawString("Trạm #" + k + " (" + alt + "m)", fC, Brushes.White, cp.X + 12, cp.Y - 10);
            }
        }

        double maxZ = Math.Max(1.0, totalGates * GATE_SPACING);
        double prog01 = Math.Max(0.0, Math.Min(1.0, (camZ + 14.0) / maxZ));
        if (finished) prog01 = 1.0;
        double segF = prog01 * steps;
        int segIdx = Math.Min(steps - 1, (int)Math.Floor(segF));
        float frac = (float)(segF - segIdx);
        float hx = campPts[segIdx].X + (campPts[segIdx + 1].X - campPts[segIdx].X) * frac;
        float hy2 = campPts[segIdx].Y + (campPts[segIdx + 1].Y - campPts[segIdx].Y) * frac;
        float bob = (speed > 2.0) ? (float)Math.Abs(Math.Sin(animTime * 14.0)) * 7.0f : 0.0f;

        using (SolidBrush aura = new SolidBrush(Color.FromArgb(95, 250, 204, 21)))
            g.FillEllipse(aura, hx - 24, hy2 - 40 - bob, 48, 48);
        g.FillRectangle(Brushes.DarkOrange, hx - 14, hy2 - 28 - bob, 10, 18);
        g.FillRectangle(Brushes.Crimson, hx - 8, hy2 - 30 - bob, 16, 22);
        g.FillEllipse(Brushes.Gold, hx - 8, hy2 - 44 - bob, 16, 16);

        for (int s = 0; s < partX.Length; s++)
        {
            float sx = (partX[s] * 0.5f + 0.5f) * w;
            float sy = (partY[s] * 0.5f + 0.5f) * h;
            using (SolidBrush sn = new SolidBrush(Color.FromArgb(195, 255, 255, 255)))
                g.FillEllipse(sn, sx, sy, 4.0f, 4.0f);
        }
    }
}
'@ -ReferencedAssemblies System.Windows.Forms,System.Drawing

$payload = Get-Content -LiteralPath '__GFILE__' -Raw -Encoding UTF8 | ConvertFrom-Json
$qs = @($payload.questions)
$n = $qs.Count
if ($n -le 0) { exit 0 }

$qTexts = New-Object string[] $n
$qOpts = New-Object string[] ($n * 4)
$qCorrects = New-Object int[] $n

for ($i = 0; $i -lt $n; $i++) {
    $qTexts[$i] = [string]$qs[$i].text
    $qCorrects[$i] = [int]$qs[$i].correct
    for ($k = 0; $k -lt 4; $k++) {
        $qOpts[$i * 4 + $k] = [string]$qs[$i].options[$k]
    }
}

$form = New-Object Qlpm3DGameForm([string]$payload.mode, [string]$payload.title, [string]$payload.player, $qTexts, $qOpts, $qCorrects)
[void]$form.ShowDialog()
"#.replace("__GFILE__", &gfile);

        let mut child = match spawn_ps_script(&ps, "qlpm_game.ps1") {
            Ok(c) => c,
            Err(e) => {
                state::send_log(false, format!("Không mở được trò chơi: {e}"));
                return;
            }
        };
        let my_pid = child.id();
        ACTIVE_GAME_PID.store(my_pid, Ordering::Relaxed);

        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if let Some(rest) = trimmed.strip_prefix("PROG|") {
                    let parts: Vec<&str> = rest.split('|').collect();
                    if parts.len() >= 6 {
                        let m = parts[0].to_string();
                        let gp = parts[1].parse::<u32>().unwrap_or(0);
                        let tg = parts[2].parse::<u32>().unwrap_or(1);
                        let wr = parts[3].parse::<u32>().unwrap_or(0);
                        let el = parts[4].parse::<f32>().unwrap_or(0.0);
                        let fin = parts[5] == "1";
                        state::send(
                            qlpm_common::proto::ToTeacher::GameProgress {
                                mode: m,
                                gate_passed: gp,
                                total_gates: tg,
                                wrong_attempts: wr,
                                elapsed_s: el,
                                finished: fin,
                            },
                            Vec::new(),
                        );
                    }
                }
            }
        }
        let status = child.wait();
        let _ = ACTIVE_GAME_PID.compare_exchange(my_pid, 0, Ordering::Relaxed, Ordering::Relaxed);
        report_ps_error("qlpm_game.ps1", status.ok());
    });
}

/// Ghi script PowerShell ra tệp .ps1 (UTF-8 BOM) rồi chạy bằng -File.
/// Script trò chơi 3D dài hơn 32.767 ký tự nên KHÔNG thể truyền qua -Command
/// (Windows từ chối tạo tiến trình -> trò chơi không hiện trên máy học sinh).
fn spawn_ps_script(ps: &str, name: &str) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    let dir = std::env::temp_dir();
    let path = dir.join(name);
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(ps.as_bytes());
    std::fs::write(&path, bytes)?;
    let err_path = dir.join(format!("{name}.err.log"));
    let stderr = std::fs::File::create(&err_path).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
    std::process::Command::new("powershell.exe")
        .arg("-NoProfile")
        .arg("-Sta")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-File")
        .arg(&path)
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(stderr)
        .spawn()
}

/// Gửi lỗi PowerShell (nếu có) về máy giáo viên để dễ chẩn đoán.
fn report_ps_error(name: &str, status: Option<std::process::ExitStatus>) {
    let err_path = std::env::temp_dir().join(format!("{name}.err.log"));
    let err = std::fs::read_to_string(&err_path).unwrap_or_default();
    let failed = status.map(|s| !s.success()).unwrap_or(true);
    let err = err.trim();
    if !err.is_empty() && failed {
        let short: String = err.chars().take(400).collect();
        state::send_log(false, format!("Trò chơi gặp lỗi trên máy trạm: {short}"));
    }
}

unsafe fn draw_text(hdc: HDC, text: &str, rect: &mut RECT, size: i32, bold: bool, color: COLORREF) {
    let face = wide("Segoe UI");
    let font = CreateFontW(-size, 0, 0, 0, if bold { 700 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_DEFAULT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32, CLEARTYPE_QUALITY as u32, (DEFAULT_PITCH | FF_DONTCARE) as u32, face.as_ptr());
    let old = SelectObject(hdc, font);
    SetTextColor(hdc, color);
    SetBkMode(hdc, TRANSPARENT as i32);
    let mut w: Vec<u16> = text.encode_utf16().collect();
    DrawTextW(hdc, w.as_mut_ptr(), w.len() as i32, rect, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
    SelectObject(hdc, old);
    DeleteObject(font);
}

unsafe fn fill(hdc: HDC, r: &RECT, color: COLORREF) {
    let b = CreateSolidBrush(color);
    FillRect(hdc, r, b);
    DeleteObject(b);
}

unsafe fn paint_overlay(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
    let mem = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w.max(1), h.max(1));
    let old = SelectObject(mem, bmp);

    // vùng màn hình chính trong toạ độ cửa sổ phủ
    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
    let pw = GetSystemMetrics(SM_CXSCREEN);
    let ph = GetSystemMetrics(SM_CYSCREEN);
    let prim = RECT { left: -vx, top: -vy, right: -vx + pw, bottom: -vy + ph };
    let scale = (ph as f32 / 1080.0).max(0.6);
    let px = |v: f32| (v * scale) as i32;

    let mode = MODE.load(Ordering::Relaxed);
    let s = st();
    match mode {
        x if x == Mode::Broadcast as u32 => {
            fill(mem, &rc, rgb(0, 0, 0));
            if let Some(f) = &s.broadcast {
                let fw = f.w as f32;
                let fh = f.h as f32;
                let k = (pw as f32 / fw).min(ph as f32 / fh);
                let dw = (fw * k) as i32;
                let dh = (fh * k) as i32;
                let dx = prim.left + (pw - dw) / 2;
                let dy = prim.top + (ph - dh) / 2;
                let mut bmi: BITMAPINFO = std::mem::zeroed();
                bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = f.w as i32;
                bmi.bmiHeader.biHeight = -(f.h as i32);
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB;
                SetStretchBltMode(mem, HALFTONE);
                SetBrushOrgEx(mem, 0, 0, null_mut());
                StretchDIBits(mem, dx, dy, dw, dh, 0, 0, f.w as i32, f.h as i32, f.bgra.as_ptr() as _, &bmi, DIB_RGB_COLORS, SRCCOPY);
            }
        }
        x if x == Mode::Lock as u32 => {
            fill(mem, &rc, rgb(0x1E, 0x3A, 0x8A));
            let cw = px(900.0);
            let chh = px(380.0);
            let card = RECT {
                left: prim.left + (pw - cw) / 2,
                top: prim.top + (ph - chh) / 2,
                right: prim.left + (pw + cw) / 2,
                bottom: prim.top + (ph + chh) / 2,
            };
            fill(mem, &card, rgb(0x0F, 0x17, 0x2A));
            let mut r1 = RECT { left: card.left + 20, top: card.top + px(60.0), right: card.right - 20, bottom: card.top + px(170.0) };
            draw_text(mem, "MÁY ĐANG BỊ KHÓA", &mut r1, px(64.0), true, rgb(0xF5, 0x9E, 0x0B));
            let msg = if s.lock_message.trim().is_empty() { "Vui lòng chú ý nghe giảng" } else { s.lock_message.as_str() };
            let mut r2 = RECT { left: card.left + 30, top: card.top + px(180.0), right: card.right - 30, bottom: card.bottom - px(60.0) };
            draw_text(mem, msg, &mut r2, px(30.0), false, rgb(255, 255, 255));
            let who = [s.station_name.as_str(), s.student_name.as_str()].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
            let mut r3 = RECT { left: card.left, top: card.bottom - px(50.0), right: card.right, bottom: card.bottom - 10 };
            draw_text(mem, &who, &mut r3, px(20.0), false, rgb(0x94, 0xA3, 0xB8));
        }
        x if x == Mode::Blank as u32 => {
            fill(mem, &rc, rgb(0x05, 0x08, 0x10));
            let mut r = RECT { left: prim.left, top: prim.top + ph / 2 - px(20.0), right: prim.right, bottom: prim.top + ph / 2 + px(40.0) };
            draw_text(mem, "Màn hình đang được che bởi giáo viên", &mut r, px(26.0), false, rgb(0x64, 0x74, 0x8B));
        }
        x if x == Mode::BigText as u32 => {
            fill(mem, &rc, rgb(0x0F, 0x17, 0x2A));
            let text = s.big_text.as_ref().map(|t| t.0.clone()).unwrap_or_default();
            let mut r = RECT { left: prim.left + px(120.0), top: prim.top + ph / 3, right: prim.right - px(120.0), bottom: prim.bottom - px(80.0) };
            draw_text(mem, &text, &mut r, px(72.0), true, rgb(255, 255, 255));
            let mut r2 = RECT { left: prim.left, top: prim.bottom - px(70.0), right: prim.right, bottom: prim.bottom - px(20.0) };
            draw_text(mem, "Thông báo từ giáo viên — bấm chuột để đóng", &mut r2, px(20.0), false, rgb(0x94, 0xA3, 0xB8));
        }
        _ => fill(mem, &rc, rgb(0, 0, 0)),
    }
    drop(s);

    BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
    EndPaint(hwnd, &ps);
}

unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_overlay(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER if wp == TIMER_TOPMOST => {
            update_overlay();
            0
        }
        WM_LBUTTONDOWN => {
            if MODE.load(Ordering::Relaxed) == Mode::BigText as u32 && !BLOCK_INPUT.load(Ordering::Relaxed) {
                st().big_text = None;
                update_overlay();
            }
            0
        }
        WM_CLOSE | WM_SYSCOMMAND if msg == WM_CLOSE || (wp & 0xFFF0) == SC_CLOSE as usize => 0,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn exam_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            fill(hdc, &rc, rgb(0x0F, 0x17, 0x2A));
            let bdr = RECT { left: 0, top: 0, right: 6, bottom: rc.bottom };
            let (title, secs_left) = {
                let s = st();
                match &s.exam {
                    Some((t, end_t)) => (t.clone(), end_t.saturating_duration_since(Instant::now()).as_secs()),
                    None => (String::new(), 0),
                }
            };
            let urgent = secs_left <= 120;
            fill(hdc, &bdr, if urgent { rgb(0xDC, 0x26, 0x26) } else { rgb(0xF5, 0x9E, 0x0B) });
            let mut r1 = RECT { left: 12, top: 5, right: rc.right - 8, bottom: 26 };
            let clip_t: String = title.chars().take(28).collect();
            draw_text(hdc, &format!("GIỜ THI: {clip_t}"), &mut r1, 14, true, rgb(0xE2, 0xE8, 0xF0));
            let mut r2 = RECT { left: 12, top: 25, right: rc.right - 8, bottom: rc.bottom - 3 };
            draw_text(
                hdc,
                &format!("Thời gian còn lại: {:02}:{:02}", secs_left / 60, secs_left % 60),
                &mut r2,
                19,
                true,
                if urgent { rgb(0xF8, 0x71, 0x71) } else { rgb(0xFA, 0xCC, 0x15) },
            );
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER if wp == TIMER_EXAM => {
            update_exam_banner();
            0
        }
        WM_CLOSE => 0,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == TASKBAR_CREATED.load(Ordering::Relaxed) && msg != 0 {
        update_tray(true);
        return 0;
    }
    match msg {
        WM_APP_REFRESH => {
            update_overlay();
            0
        }
        WM_APP_QUIT => {
            remove_tray();
            PostQuitMessage(0);
            0
        }
        WM_APP_NOSLEEP => {
            use windows_sys::Win32::System::Power::*;
            if wp != 0 {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            } else {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
            0
        }
        WM_TRAY => {
            let ev = (lp & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP || ev == WM_LBUTTONUP {
                show_tray_menu(hwnd);
            }
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION | WM_DESTROY => {
            remove_tray();
            if msg == WM_DESTROY {
                PostQuitMessage(0);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn kb_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lp as *const KBDLLHOOKSTRUCT);
        if k.flags & LLKHF_INJECTED == 0 {
            if wp == WM_KEYDOWN as usize || wp == WM_SYSKEYDOWN as usize {
                KEYS.fetch_add(1, Ordering::Relaxed);
            }
            if BLOCK_INPUT.load(Ordering::Relaxed) {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

unsafe extern "system" fn mouse_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let m = &*(lp as *const MSLLHOOKSTRUCT);
        if m.flags & LLMHF_INJECTED == 0 {
            if wp == WM_LBUTTONDOWN as usize || wp == WM_RBUTTONDOWN as usize {
                CLICKS.fetch_add(1, Ordering::Relaxed);
            }
            if BLOCK_INPUT.load(Ordering::Relaxed) && MODE.load(Ordering::Relaxed) != Mode::BigText as u32 {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

/// Vòng lặp giao diện chính (chạy trên luồng main).
pub fn run() {
    unsafe {
        let hinst = GetModuleHandleW(null());
        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::Relaxed);

        let main_cls = wide("QLPM_MayTram_Main");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(main_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = main_cls.as_ptr();
        RegisterClassW(&wc);

        let ov_cls = wide("QLPM_MayTram_Overlay");
        let mut wc2: WNDCLASSW = std::mem::zeroed();
        wc2.lpfnWndProc = Some(overlay_proc);
        wc2.hInstance = hinst;
        wc2.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc2.lpszClassName = ov_cls.as_ptr();
        RegisterClassW(&wc2);

        let ex_cls = wide("QLPM_MayTram_Exam");
        let mut wc3: WNDCLASSW = std::mem::zeroed();
        wc3.lpfnWndProc = Some(exam_proc);
        wc3.hInstance = hinst;
        wc3.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc3.lpszClassName = ex_cls.as_ptr();
        RegisterClassW(&wc3);

        let title = wide("Máy trạm phòng máy");
        let main = CreateWindowExW(0, main_cls.as_ptr(), title.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        MAIN_HWND.store(main as isize, Ordering::Relaxed);

        let ov = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            ov_cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            100,
            100,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        OVERLAY_HWND.store(ov as isize, Ordering::Relaxed);
        SetTimer(ov, TIMER_TOPMOST, 400, None);

        let ex = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            ex_cls.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            296,
            54,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        EXAM_HWND.store(ex as isize, Ordering::Relaxed);
        SetTimer(ex, TIMER_EXAM, 1000, None);

        SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook), hinst, 0);
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), hinst, 0);

        update_tray(true);
        update_overlay();

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        remove_tray();
    }
}
