//! Thực thi lệnh hệ thống trên máy trạm.

use crate::state::{send, send_img, send_log, st};
use qlpm_common::proto::{DirEntry, ProcInfo, ToAgent, ToTeacher};
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{Disks, ProcessesToUpdate, System};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hidden(cmd: &str) -> Command {
    let mut c = Command::new(cmd);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// Các luồng nền: trạng thái + chặn ứng dụng, ảnh thu nhỏ, luồng xem từ xa, canh gác tự bảo vệ.
pub fn start_background_workers(initial_cfg: crate::state::AgentConfig) {
    // Luồng tự bảo vệ (Watchdog đối xứng) nếu được bật khi cài đặt máy học sinh
    if initial_cfg.watchdog_enabled {
        thread::spawn(|| loop {
            thread::sleep(Duration::from_millis(2500));
            let cfg = crate::state::AgentConfig::load();
            if crate::state::is_authorized_stop(&cfg) {
                crate::ui::quit_app();
                return;
            }
            if cfg.watchdog_enabled && !crate::ui::mutex_exists("Local\\QLPM_MayTram_Watchdog") {
                if let Ok(exe) = std::env::current_exe() {
                    let mut cmd = hidden(&exe.to_string_lossy());
                    cmd.arg("--watchdog");
                    if let Some(dir) = exe.parent() {
                        cmd.current_dir(dir);
                    }
                    let _ = cmd.spawn();
                }
            }
        });
    }

    // Trạng thái mỗi 2 giây
    thread::spawn(|| {
        let mut sys = System::new();
        let mut disks = Disks::new_with_refreshed_list();
        let mut tick = 0u32;
        loop {
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            sys.refresh_processes(ProcessesToUpdate::All, true);
            enforce_block_apps(&sys);
            if tick % 15 == 0 {
                disks.refresh(true);
            }
            tick = tick.wrapping_add(1);

            let (connected, disconnected_for) = {
                let s = st();
                (s.connected, s.disconnected_at.map(|t| t.elapsed()))
            };
            // Mất kết nối quá 45 giây: tự mở khóa để máy không bị kẹt
            if !connected {
                if let Some(d) = disconnected_for {
                    if d > Duration::from_secs(45) {
                        let mut s = st();
                        if s.locked || s.blanked || s.input_locked {
                            s.locked = false;
                            s.blanked = false;
                            s.input_locked = false;
                            drop(s);
                            crate::ui::refresh();
                        }
                    }
                }
            }
            if connected {
                let (app, title) = foreground_app(&sys);
                let disk_pct = disks
                    .list()
                    .iter()
                    .find(|d| d.mount_point().to_string_lossy().to_uppercase().starts_with("C:"))
                    .map(|d| {
                        let t = d.total_space().max(1);
                        (((t - d.available_space()) as f64 / t as f64) * 100.0) as u32
                    })
                    .unwrap_or(0);
                let (clicks, keys) = crate::ui::take_counters();
                let status = {
                    let s = st();
                    qlpm_common::proto::AgentStatus {
                        cpu_pct: sys.global_cpu_usage().round() as u32,
                        ram_pct: ((sys.used_memory() as f64 / sys.total_memory().max(1) as f64) * 100.0) as u32,
                        disk_pct,
                        active_app: app,
                        window_title: title,
                        locked: s.locked,
                        blanked: s.blanked,
                        input_locked: s.input_locked,
                        raised_hand: s.raised_hand,
                        clicks_5s: clicks * 5 / 2,
                        keys_5s: keys * 5 / 2,
                        muted: s.muted,
                        usb_locked: s.usb_locked,
                    }
                };
                send(ToTeacher::Status { status }, Vec::new());
            }
            thread::sleep(Duration::from_secs(2));
        }
    });

    // Ảnh thu nhỏ
    thread::spawn(|| {
        let mut last = Instant::now() - Duration::from_secs(60);
        loop {
            let (connected, interval, streaming) = {
                let s = st();
                (s.connected, s.thumb_interval_ms, s.stream.is_some())
            };
            if connected && last.elapsed() >= Duration::from_millis(interval) {
                last = Instant::now();
                // đang xem từ xa thì giảm tần suất ảnh nhỏ
                if !streaming || interval >= 4000 {
                    if let Some((w, h, jpg)) = qlpm_common::capture::capture_primary(480, 55, false) {
                        send_img(ToTeacher::Thumb { w, h }, jpg);
                    }
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
    });

    // Luồng xem / điều khiển từ xa
    thread::spawn(|| loop {
        let cfg = st().stream;
        match cfg {
            Some((max_w, q, fps)) => {
                let t0 = Instant::now();
                if let Some((w, h, jpg)) = qlpm_common::capture::capture_primary(max_w, q, true) {
                    send_img(ToTeacher::Frame { w, h }, jpg);
                }
                let period = Duration::from_millis(1000 / fps.max(1) as u64);
                if let Some(rest) = period.checked_sub(t0.elapsed()) {
                    thread::sleep(rest);
                }
            }
            None => thread::sleep(Duration::from_millis(150)),
        }
    });

    // Luồng thu hình Camera / Webcam theo yêu cầu của máy chủ
    crate::webcam::start_webcam_worker();

    // Khôi phục chặn website (chế độ không cần quyền quản trị)
    restore_site_block();
}

fn norm_exe(n: &str) -> String {
    let n = n.trim().to_lowercase();
    if n.is_empty() || n.ends_with(".exe") {
        n
    } else {
        format!("{n}.exe")
    }
}

fn enforce_block_apps(sys: &System) {
    let list = st().block_apps.clone();
    if list.is_empty() {
        return;
    }
    for p in sys.processes().values() {
        let name = p.name().to_string_lossy().to_lowercase();
        if list.iter().any(|b| *b == name) {
            if p.kill() {
                send_log(false, format!("Đã chặn ứng dụng bị cấm: {name}"));
            }
        }
    }
}

#[cfg(windows)]
fn foreground_app(sys: &System) -> (String, String) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return ("explorer.exe".into(), "Desktop".into());
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let name = sys
            .process(sysinfo::Pid::from_u32(pid))
            .map(|p| p.name().to_string_lossy().to_lowercase())
            .unwrap_or_default();
        (name, title)
    }
}

/// Danh sách cửa sổ ứng dụng đang hiện: (pid, tiêu đề)
#[cfg(windows)]
fn visible_windows() -> Vec<(u32, String)> {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let out = &mut *(lp as *mut Vec<(u32, String)>);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW != 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n <= 0 {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        out.push((pid, String::from_utf16_lossy(&buf[..n as usize])));
        1
    }
    let mut v: Vec<(u32, String)> = Vec::new();
    unsafe {
        EnumWindows(Some(cb), &mut v as *mut _ as LPARAM);
    }
    v
}

const PROTECTED: &[&str] = &[
    "explorer.exe", "maytram.exe", "textinputhost.exe", "shellexperiencehost.exe",
    "startmenuexperiencehost.exe", "searchhost.exe", "searchapp.exe", "lockapp.exe", "dwm.exe",
    "csrss.exe", "winlogon.exe", "systemsettings.exe", "taskmgr.exe", "applicationframehost.exe",
];

fn windowed_processes() -> Vec<ProcInfo> {
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut out: Vec<ProcInfo> = Vec::new();
    for (pid, title) in visible_windows() {
        if out.iter().any(|p| p.pid == pid) {
            continue;
        }
        if let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)) {
            out.push(ProcInfo {
                pid,
                name: p.name().to_string_lossy().to_lowercase(),
                title,
                ram_mb: (p.memory() / 1024 / 1024) as u32,
            });
        }
    }
    out
}

fn kill_by_name(name: &str) -> u32 {
    let target = norm_exe(name);
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut n = 0;
    for p in sys.processes().values() {
        if p.name().to_string_lossy().to_lowercase() == target && p.kill() {
            n += 1;
        }
    }
    n
}

pub fn desktop_dir() -> PathBuf {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Com::CoTaskMemFree;
        use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath};
        let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Desktop, 0, std::ptr::null_mut(), &mut p) == 0 && !p.is_null() {
            let mut len = 0;
            while *p.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            CoTaskMemFree(p as _);
            return PathBuf::from(s);
        }
    }
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Desktop")
}

fn profile_dir() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\Public".into()))
}

fn documents_dir() -> PathBuf {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Com::CoTaskMemFree;
        use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath};
        let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Documents, 0, std::ptr::null_mut(), &mut p) == 0 && !p.is_null() {
            let mut len = 0;
            while *p.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            CoTaskMemFree(p as _);
            return PathBuf::from(s);
        }
    }
    profile_dir().join("Documents")
}

/// Làm sạch chuỗi thư mục con (chặn `..`, kí tự cấm tên tệp của Windows, giữ nguyên tiếng Việt).
fn sanitize_rel_segments(sub: &str) -> PathBuf {
    let mut p = PathBuf::new();
    for c in Path::new(&sub.replace('/', "\\")).components() {
        if let Component::Normal(x) = c {
            let clean: String = x
                .to_string_lossy()
                .chars()
                .map(|ch| if r#"\/:*?"<>|"#.contains(ch) { '_' } else { ch })
                .collect();
            let clean = clean.trim().trim_matches('.').to_string();
            if !clean.is_empty() {
                p.push(clean);
            }
        }
    }
    p
}

/// Phân giải đường dẫn đích trên máy học sinh:
/// - Hỗ trợ đường dẫn ổ đĩa đầy đủ như `D:\BaiTap\Lop7A`, `E:\ThucHanh`, `D:\` (tự dự phòng về Desktop nếu máy học sinh không có ổ D:)
/// - Hỗ trợ tiền tố `Desktop\...`, `Documents\...`, `Downloads\...`
/// - Hỗ trợ tên thư mục ngắn gọn (mặc định nằm ngoài `Desktop\<tên>` nếu `default_desktop = true`).
/// Trả về `(đường_dẫn_thực_tế, đã_dự_phòng_về_desktop_do_thiếu_ổ_đĩa)`.
pub fn resolve_student_path(raw: &str, default_desktop: bool) -> (PathBuf, bool) {
    let s = raw.trim().trim_matches('"').replace('/', "\\");
    let bytes = s.as_bytes();

    // 1. Đường dẫn có ký tự ổ đĩa (VD: D:\BaiTap, D:, E:\Lop7A)
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = (bytes[0] as char).to_ascii_uppercase();
        let rest = s[2..].trim_start_matches('\\');
        let rel = sanitize_rel_segments(rest);

        // Bảo vệ thư mục hệ thống Windows trên ổ C:
        if drive == 'C' {
            if let Some(first) = rel.components().next() {
                let f = first.as_os_str().to_string_lossy().to_lowercase();
                if matches!(f.as_str(), "windows" | "program files" | "program files (x86)" | "programdata") {
                    return (desktop_dir().join(rel), true);
                }
            }
        }

        let root = PathBuf::from(format!("{drive}:\\"));
        if root.exists() {
            return (root.join(rel), false);
        } else {
            // Máy học sinh không có ổ đĩa này -> tự động lưu ra Desktop để không mất bài
            let fb = if rel.as_os_str().is_empty() {
                desktop_dir().join("BaiTapNhan")
            } else {
                desktop_dir().join(rel)
            };
            return (fb, true);
        }
    }

    let low = s.to_lowercase();
    if low == "desktop" || low.starts_with("desktop\\") {
        let rest = s.get(7..).unwrap_or("").trim_start_matches('\\');
        return (desktop_dir().join(sanitize_rel_segments(rest)), false);
    }
    if low == "documents" || low.starts_with("documents\\") {
        let rest = s.get(9..).unwrap_or("").trim_start_matches('\\');
        return (documents_dir().join(sanitize_rel_segments(rest)), false);
    }
    if low == "downloads" || low.starts_with("downloads\\") {
        let rest = s.get(9..).unwrap_or("").trim_start_matches('\\');
        return (profile_dir().join("Downloads").join(sanitize_rel_segments(rest)), false);
    }

    if s.is_empty() || s == "." {
        return if default_desktop {
            (desktop_dir(), false)
        } else {
            (profile_dir(), false)
        };
    }

    let base = if default_desktop { desktop_dir() } else { profile_dir() };
    (base.join(sanitize_rel_segments(&s)), false)
}

fn safe_name(name: &str) -> String {
    let n: String = name.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
    let n = n.trim().trim_matches('.').to_string();
    if n.is_empty() { "tep_nhan".into() } else { n }
}

fn open_path(target: &str, args: &str) -> std::io::Result<()> {
    let clean = target.trim().replace('"', "");
    if clean.starts_with("http://") || clean.starts_with("https://") {
        let ps = format!("Start-Process -FilePath '{}'", clean.replace('\'', "''"));
        let mut c = hidden("powershell");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps]);
        return c.spawn().map(|_| ());
    }
    let mut c = hidden("cmd");
    c.raw_arg(format!("/c start \"\" \"{}\" {}", clean, args));
    c.spawn().map(|_| ())
}

/// Gửi toàn bộ tệp trong thư mục nộp bài lên máy giáo viên (hỗ trợ cả Desktop\... và D:\...).
pub fn submit_folder(subfolder: &str, source: &str) -> (u32, u64) {
    let (root, _) = resolve_student_path(subfolder, true);
    let _ = std::fs::create_dir_all(&root);
    let mut count = 0u32;
    let mut total = 0u64;
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let Ok(meta) = e.metadata() else { continue };
            if total + meta.len() > 500 * 1024 * 1024 {
                send_log(false, "Dừng thu bài: vượt quá 500 MB.");
                return (count, total);
            }
            if let Ok(bytes) = std::fs::read(&p) {
                let rel = p.strip_prefix(&root).map(|r| r.to_string_lossy().to_string()).unwrap_or_default();
                total += bytes.len() as u64;
                count += 1;
                send(ToTeacher::FileData { rel_path: rel, source: source.into() }, bytes);
            }
        }
    }
    send(ToTeacher::CollectDone { count, total_bytes: total }, Vec::new());
    (count, total)
}

fn set_reg_policy(path: &str, name: &str, on: bool) -> bool {
    let key = format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Policies\{path}");
    let ok = if on {
        hidden("reg").args(["add", &key, "/v", name, "/t", "REG_DWORD", "/d", "1", "/f"]).status()
    } else {
        hidden("reg").args(["delete", &key, "/v", name, "/f"]).status()
    };
    ok.map(|s| s.success() || !on).unwrap_or(false)
}

fn apply_hosts_block(domains: &[String]) -> Result<usize, String> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let path = PathBuf::from(root).join(r"System32\drivers\etc\hosts");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut out = String::new();
    let mut skip = false;
    for line in old.lines() {
        if line.trim() == "# QLPM-BEGIN" {
            skip = true;
            continue;
        }
        if line.trim() == "# QLPM-END" {
            skip = false;
            continue;
        }
        if !skip {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    let mut n = 0;
    if !domains.is_empty() {
        out.push_str("# QLPM-BEGIN\r\n");
        for d in domains {
            let d = d.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_lowercase();
            if d.is_empty() || d.contains(' ') {
                continue;
            }
            let bare = d.trim_start_matches("www.");
            out.push_str(&format!("0.0.0.0 {bare}\r\n0.0.0.0 www.{bare}\r\n"));
            n += 1;
        }
        out.push_str("# QLPM-END\r\n");
    }
    std::fs::write(&path, out).map_err(|e| e.to_string())?;
    let _ = hidden("ipconfig").arg("/flushdns").status();
    Ok(n)
}

// ===== Chặn website không cần quyền quản trị: giám sát tiêu đề cửa sổ trình duyệt =====
static SITE_KEYWORDS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static SITE_WATCHER: std::sync::Once = std::sync::Once::new();

fn site_keywords_file() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").ok().map(|l| PathBuf::from(l).join(r"QuanLiPhongMay\MayTram\blocked_sites.txt"))
}

fn domain_keywords(d: &str) -> Vec<String> {
    let d = d.trim().to_lowercase();
    let d = d.trim_start_matches("https://").trim_start_matches("http://");
    let d = d.split('/').next().unwrap_or("").trim_start_matches("www.").to_string();
    if d.is_empty() || d.contains(' ') {
        return Vec::new();
    }
    const SUFFIX: &[&str] = &["com", "vn", "net", "org", "edu", "gov", "co", "io", "tv", "me", "info", "biz", "app", "gg", "us", "uk"];
    let mut labels: Vec<&str> = d.split('.').filter(|s| !s.is_empty()).collect();
    while labels.len() > 1 && SUFFIX.contains(labels.last().unwrap()) {
        labels.pop();
    }
    let mut out = vec![d.clone()];
    if let Some(main) = labels.last() {
        if main.len() >= 3 && !out.iter().any(|x| x == main) {
            out.push(main.to_string());
        }
    }
    out
}

/// Đặt danh sách website bị chặn cho chế độ giám sát trình duyệt. Trả về số website.
fn set_site_keywords(domains: &[String]) -> usize {
    let mut kws: Vec<String> = Vec::new();
    let mut n = 0;
    for d in domains {
        let k = domain_keywords(d);
        if !k.is_empty() {
            n += 1;
            for x in k {
                if !kws.contains(&x) {
                    kws.push(x);
                }
            }
        }
    }
    if let Some(f) = site_keywords_file() {
        if kws.is_empty() {
            let _ = std::fs::remove_file(&f);
        } else {
            if let Some(p) = f.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            let _ = std::fs::write(&f, kws.join("\n"));
        }
    }
    *SITE_KEYWORDS.lock().unwrap_or_else(|e| e.into_inner()) = kws;
    if n > 0 {
        ensure_site_watcher();
    }
    n
}

/// Khôi phục danh sách chặn đã lưu (sau khi máy trạm khởi động lại).
pub fn restore_site_block() {
    if let Some(f) = site_keywords_file() {
        if let Ok(s) = std::fs::read_to_string(&f) {
            let kws: Vec<String> = s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            if !kws.is_empty() {
                *SITE_KEYWORDS.lock().unwrap_or_else(|e| e.into_inner()) = kws;
                ensure_site_watcher();
            }
        }
    }
}

fn ensure_site_watcher() {
    SITE_WATCHER.call_once(|| {
        thread::spawn(|| {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            loop {
                thread::sleep(Duration::from_millis(600));
                let kws = SITE_KEYWORDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if kws.is_empty() {
                    continue;
                }
                unsafe {
                    let hwnd = GetForegroundWindow();
                    if hwnd.is_null() {
                        continue;
                    }
                    let mut cls = [0u16; 128];
                    let cn = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
                    let class = String::from_utf16_lossy(&cls[..cn.max(0) as usize]);
                    let is_browser = class == "Chrome_WidgetWin_1" || class == "MozillaWindowClass" || class.starts_with("OperaWindowClass");
                    if !is_browser {
                        continue;
                    }
                    let mut buf = [0u16; 512];
                    let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
                    let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]).to_lowercase();
                    // chỉ xét cửa sổ trình duyệt thật (tránh ứng dụng Electron khác)
                    let looks_browser = ["chrome", "edge", "firefox", "cốc cốc", "coc coc", "opera", "brave", "chromium"].iter().any(|b| title.contains(b));
                    if !looks_browser {
                        continue;
                    }
                    let Some(hit) = kws.iter().find(|k| title.contains(k.as_str())) else {
                        continue;
                    };
                    // Gửi Ctrl+W để đóng tab bị cấm
                    let mk = |vk: u16, up: bool| INPUT {
                        r#type: INPUT_KEYBOARD,
                        Anonymous: INPUT_0 {
                            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
                        },
                    };
                    let inputs = [mk(VK_CONTROL, false), mk(0x57, false), mk(0x57, true), mk(VK_CONTROL, true)];
                    SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
                    send_log(false, format!("Đã đóng trang web bị cấm: {hit}"));
                    thread::sleep(Duration::from_millis(1200));
                }
            }
        });
    });
}

fn installed_apps() -> Vec<(String, String)> {
    let ps = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -and -not $_.SystemComponent } | Sort-Object DisplayName -Unique | ForEach-Object { $_.DisplayName + '|' + $_.DisplayVersion }"#;
    let out = hidden("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps]).output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| {
                let mut it = l.splitn(2, '|');
                let n = it.next()?.trim().to_string();
                if n.is_empty() {
                    return None;
                }
                Some((n, it.next().unwrap_or("").trim().to_string()))
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

fn exec_cmd(command: &str) -> String {
    let child = hidden("cmd")
        .raw_arg(format!("/c chcp 65001>nul & {command}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => return format!("Lỗi chạy lệnh: {e}"),
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > Duration::from_secs(60) => {
                let _ = child.kill();
                return "Quá thời gian 60 giây, đã dừng lệnh.".into();
            }
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(e) => return format!("Lỗi: {e}"),
        }
    }
    match child.wait_with_output() {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).to_string();
            let e = String::from_utf8_lossy(&o.stderr);
            if !e.trim().is_empty() {
                s.push_str(&e);
            }
            if s.len() > 60_000 {
                s.truncate(60_000);
                s.push_str("\n...(đã cắt bớt)");
            }
            s
        }
        Err(e) => format!("Lỗi: {e}"),
    }
}

/// Chạy các lệnh từ máy giáo viên (trên luồng riêng).
pub fn run_command(msg: ToAgent, bin: Vec<u8>) {
    match msg {
        ToAgent::Power { action } => {
            let args: &[&str] = match action.as_str() {
                "shutdown" => &["/s", "/f", "/t", "5", "/c", "Giáo viên đã tắt máy."],
                "restart" => &["/r", "/f", "/t", "5", "/c", "Giáo viên đã khởi động lại máy."],
                "logoff" => &["/l", "/f"],
                _ => &["/a"],
            };
            match hidden("shutdown").args(args).status() {
                Ok(s) if s.success() => send_log(true, format!("Đã thực hiện lệnh nguồn: {action}")),
                _ => send_log(false, format!("Không thực hiện được lệnh nguồn: {action}")),
            }
        }
        ToAgent::Run { program, args } => match open_path(&program, &args) {
            Ok(()) => send_log(true, format!("Đã mở: {program}")),
            Err(e) => send_log(false, format!("Không mở được {program}: {e}")),
        },
        ToAgent::KillProcess { name } => {
            let n = kill_by_name(&name);
            send_log(n > 0, format!("Đã đóng {n} tiến trình {}", norm_exe(&name)));
            send(ToTeacher::Processes { list: windowed_processes() }, Vec::new());
        }
        ToAgent::CleanApps => {
            let my_pid = std::process::id();
            let mut sys = System::new();
            sys.refresh_processes(ProcessesToUpdate::All, true);
            let mut n = 0;
            for p in windowed_processes() {
                if p.pid == my_pid || PROTECTED.contains(&p.name.as_str()) {
                    continue;
                }
                if let Some(pr) = sys.process(sysinfo::Pid::from_u32(p.pid)) {
                    if pr.kill() {
                        n += 1;
                    }
                }
            }
            send_log(true, format!("Đã dọn dẹp {n} ứng dụng."));
            send(ToTeacher::Processes { list: windowed_processes() }, Vec::new());
        }
        ToAgent::ListProcesses => {
            send(ToTeacher::Processes { list: windowed_processes() }, Vec::new());
        }
        ToAgent::ListInstalled => {
            send(ToTeacher::Installed { list: installed_apps() }, Vec::new());
        }
        ToAgent::ListCameras => {
            send(
                ToTeacher::CameraList {
                    cameras: crate::webcam::list_cameras(),
                },
                Vec::new(),
            );
        }
        ToAgent::BlockApps { names } => {
            let list: Vec<String> = names.iter().map(|n| norm_exe(n)).filter(|n| !n.is_empty() && !PROTECTED.contains(&n.as_str())).collect();
            let cnt = list.len();
            st().block_apps = list;
            send_log(true, format!("Đã áp dụng danh sách chặn {cnt} ứng dụng."));
        }
        ToAgent::BlockSites { domains } => match apply_hosts_block(&domains) {
            Ok(n) => {
                set_site_keywords(&[]);
                send_log(true, format!("Đã chặn {n} website (tệp hosts)."))
            }
            Err(_) => {
                // Máy trạm chạy bằng tài khoản thường -> không ghi được hosts.
                // Chuyển sang chế độ giám sát trình duyệt (không cần quyền quản trị).
                let n = set_site_keywords(&domains);
                if n == 0 {
                    send_log(true, "Đã bỏ chặn website.")
                } else {
                    send_log(true, format!("Đã chặn {n} website (chế độ giám sát trình duyệt — tự đóng tab bị cấm)."))
                }
            }
        },
        ToAgent::Policy { block_taskmgr, block_cp, block_wall, no_sleep } => {
            let a = set_reg_policy("System", "DisableTaskMgr", block_taskmgr);
            let b = set_reg_policy("Explorer", "NoControlPanel", block_cp);
            let c = set_reg_policy("ActiveDesktop", "NoChangingWallPaper", block_wall);
            crate::ui::set_no_sleep(no_sleep);
            send_log(a && b && c, "Đã áp dụng chính sách máy trạm.");
        }
        ToAgent::PushFile { name, subfolder, open_after } => {
            let (mut dir, mut fell_back) = resolve_student_path(&subfolder, true);
            let clean = safe_name(&name);
            let mut path = dir.join(&clean);
            let mut res = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &bin));
            // Nếu tệp đích đang bị Word/Excel mở khóa (Sharing Violation), tự lưu với tên dự phòng `(2)`, `(3)`...
            if res.is_err() && path.exists() {
                let stem = Path::new(&clean)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("tep_nhan");
                let ext = Path::new(&clean).extension().and_then(|s| s.to_str()).unwrap_or("");
                for idx in 2..=20 {
                    let alt = if ext.is_empty() {
                        format!("{stem} ({idx})")
                    } else {
                        format!("{stem} ({idx}).{ext}")
                    };
                    let alt_path = dir.join(alt);
                    if std::fs::write(&alt_path, &bin).is_ok() {
                        path = alt_path;
                        res = Ok(());
                        break;
                    }
                }
            }
            // Nếu thư mục đích bị chặn quyền ghi, tự dự phòng lưu về Desktop\BaiTapNhan để học sinh không bị mất bài
            if res.is_err() {
                let fb_dir = desktop_dir().join("BaiTapNhan");
                let fb_path = fb_dir.join(&clean);
                if std::fs::create_dir_all(&fb_dir).and_then(|_| std::fs::write(&fb_path, &bin)).is_ok() {
                    dir = fb_dir;
                    path = fb_path;
                    fell_back = true;
                    res = Ok(());
                }
            }
            match res {
                Ok(()) => {
                    st().last_received_dir = dir.to_string_lossy().to_string();
                    let note = if fell_back {
                        " (lưu dự phòng về Desktop\\BaiTapNhan)"
                    } else {
                        ""
                    };
                    send_log(
                        true,
                        format!("Đã nhận tệp {} ({} KB){note}", path.display(), (bin.len() / 1024).max(1)),
                    );
                    if open_after {
                        let _ = open_path(&path.to_string_lossy(), "");
                    }
                }
                Err(e) => send_log(false, format!("Lỗi lưu tệp {name} vào {}: {e}", dir.display())),
            }
        }
        ToAgent::CreateDir { path } => {
            let (dir, fell_back) = resolve_student_path(&path, true);
            match std::fs::create_dir_all(&dir) {
                Ok(()) => {
                    st().last_received_dir = dir.to_string_lossy().to_string();
                    let note = if fell_back {
                        " (ổ đĩa yêu cầu không có nên tạo ngoài Desktop)"
                    } else {
                        ""
                    };
                    send_log(true, format!("Đã tạo thư mục mới: {}{note}", dir.display()));
                }
                Err(e) => send_log(false, format!("Không tạo được thư mục {}: {e}", dir.display())),
            }
        }
        ToAgent::InstallFile { name, args } => {
            handle_install_file(&name, &args, &bin);
        }
        ToAgent::WingetInstall { pkg_id, app_name } => {
            handle_winget_install(&pkg_id, &app_name);
        }
        ToAgent::UninstallApp { app_name } => {
            handle_uninstall_app(&app_name);
        }
        ToAgent::CollectFiles { subfolder } => {
            st().collect_subfolder = subfolder.clone();
            submit_folder(&subfolder, "collect");
        }
        ToAgent::ListDir { subpath } => {
            let trimmed = subpath.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("DRIVES") {
                let mut entries = vec![
                    DirEntry { name: "Desktop".into(), is_dir: true, size: 0 },
                    DirEntry { name: "Documents".into(), is_dir: true, size: 0 },
                    DirEntry { name: "Downloads".into(), is_dir: true, size: 0 },
                ];
                for drv in b'C'..=b'Z' {
                    let root = format!("{}:\\", drv as char);
                    if Path::new(&root).exists() {
                        entries.push(DirEntry {
                            name: root,
                            is_dir: true,
                            size: 0,
                        });
                    }
                }
                send(ToTeacher::DirList { subpath: String::new(), entries }, Vec::new());
            } else {
                let (dir, _) = resolve_student_path(trimmed, false);
                let _ = std::fs::create_dir_all(&dir);
                let mut entries: Vec<DirEntry> = std::fs::read_dir(&dir)
                    .map(|rd| {
                        rd.flatten()
                            .take(300)
                            .map(|e| {
                                let m = e.metadata().ok();
                                DirEntry {
                                    name: e.file_name().to_string_lossy().to_string(),
                                    is_dir: m.as_ref().map(|m| m.is_dir()).unwrap_or(false),
                                    size: m.map(|m| m.len()).unwrap_or(0),
                                }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                entries.sort_by(|a, b| (!a.is_dir, a.name.to_lowercase()).cmp(&(!b.is_dir, b.name.to_lowercase())));
                send(ToTeacher::DirList { subpath: dir.to_string_lossy().to_string(), entries }, Vec::new());
            }
        }
        ToAgent::FetchFile { subpath } => {
            let (p, _) = resolve_student_path(&subpath, false);
            match std::fs::read(&p) {
                Ok(b) => {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    send(ToTeacher::FileData { rel_path: name, source: "fetch".into() }, b);
                }
                Err(e) => send_log(false, format!("Không đọc được {}: {e}", p.display())),
            }
        }
        ToAgent::Exec { id, command } => {
            let output = exec_cmd(&command);
            send(ToTeacher::ExecResult { id, output }, Vec::new());
        }
        ToAgent::SetUsbLock { locked } => {
            let ok = apply_usb_lock(locked);
            st().usb_locked = locked;
            send_log(
                ok,
                if locked {
                    "Đã khóa cổng USB lưu trữ trên máy trạm."
                } else {
                    "Đã mở khóa cổng USB lưu trữ."
                },
            );
        }
        ToAgent::SetMute { muted } => {
            let ok = apply_system_mute(muted);
            st().muted = muted;
            send_log(
                ok,
                if muted {
                    "Đã tắt âm thanh (Mute) máy trạm."
                } else {
                    "Đã mở lại âm thanh máy trạm."
                },
            );
        }
        ToAgent::SetAdminHash { hash } => {
            if !hash.trim().is_empty() {
                let mut cfg = crate::state::AgentConfig::load();
                cfg.uninstall_hash = hash;
                let _ = cfg.save();
            }
        }
        _ => {}
    }
}

fn report_install(app_name: &str, state: &str, done: bool, ok: bool, detail: impl Into<String>) {
    send(
        ToTeacher::InstallProgress {
            app_name: app_name.to_string(),
            state: state.to_string(),
            done,
            ok,
            detail: detail.into(),
        },
        Vec::new(),
    );
}

fn contains_ascii_nocase(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || hay.len() < needle.len() {
        return false;
    }
    hay.windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

fn contains_utf16le_nocase(hay: &[u8], needle: &[u8]) -> bool {
    let need_len = needle.len() * 2;
    if needle.is_empty() || hay.len() < need_len {
        return false;
    }
    let mut i = 0;
    while i + need_len <= hay.len() {
        let mut matched = true;
        for (k, &nb) in needle.iter().enumerate() {
            let lo = hay[i + k * 2];
            let hi = hay[i + k * 2 + 1];
            if hi != 0 || !lo.eq_ignore_ascii_case(&nb) {
                matched = false;
                break;
            }
        }
        if matched {
            return true;
        }
        i += 1;
    }
    false
}

fn sig_match(buf: &[u8], sig: &[u8]) -> bool {
    contains_ascii_nocase(buf, sig) || contains_utf16le_nocase(buf, sig)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExeDetectedKind {
    SilentInstaller(&'static str, &'static str),
    LikelyPortableExe,
}

/// Nhận diện thông minh loại bộ cài `.exe` qua chữ ký nhị phân (Inno Setup, NSIS, WiX Burn, InstallShield, Squirrel, Python, VS Code, 7-Zip...).
fn inspect_exe_installer(bin: &[u8], filename: &str) -> ExeDetectedKind {
    let low = filename.to_lowercase();
    if low.starts_with("python-") {
        return ExeDetectedKind::SilentInstaller(
            "Python Installer",
            "/quiet InstallAllUsers=0 PrependPath=1 Include_test=0",
        );
    }
    if low.contains("vscode") {
        return ExeDetectedKind::SilentInstaller(
            "VS Code Setup",
            "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /MERGETASKS=!runcode,desktopicon,addtopath",
        );
    }
    if low.starts_with("7z") && low.ends_with(".exe") {
        return ExeDetectedKind::SilentInstaller("7-Zip Setup", "/S");
    }

    // Lấy mẫu 4 MB đầu + 1 MB cuối để quét cực nhanh cả tệp cài đặt lớn hàng trăm MB
    let sample: Vec<u8> = if bin.len() <= 5 * 1024 * 1024 {
        bin.to_vec()
    } else {
        let mut v = Vec::with_capacity(5 * 1024 * 1024);
        v.extend_from_slice(&bin[..4 * 1024 * 1024]);
        v.extend_from_slice(&bin[bin.len() - 1024 * 1024..]);
        v
    };

    if sig_match(&sample, b"Inno Setup") || sig_match(&sample, b"JR.Inno.Setup") {
        return ExeDetectedKind::SilentInstaller(
            "Inno Setup",
            "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-",
        );
    }
    if sig_match(&sample, b"NullsoftInst") || sig_match(&sample, b"Nullsoft.NSIS") || sig_match(&sample, b"NSIS Error") {
        return ExeDetectedKind::SilentInstaller("NSIS", "/S");
    }
    if sig_match(&sample, b"WixBurn") || sig_match(&sample, b".wixburn") || sig_match(&sample, b"Burn v3") || sig_match(&sample, b"Burn v4") {
        return ExeDetectedKind::SilentInstaller("WiX Burn", "/quiet /norestart");
    }
    if sig_match(&sample, b"Squirrel.Windows") || sig_match(&sample, b"--squirrel-install") {
        return ExeDetectedKind::SilentInstaller("Squirrel", "--silent");
    }
    if sig_match(&sample, b"InstallShield") {
        return ExeDetectedKind::SilentInstaller("InstallShield", "/s /v\"/qn /norestart\"");
    }
    if sig_match(&sample, b"7zS.sfx") || sig_match(&sample, b"7-Zip") {
        return ExeDetectedKind::SilentInstaller("7z SFX", "/S");
    }

    let name_looks_installer = ["setup", "install", "cai", "update", "redist", "runtime", "driver", "patch"]
        .iter()
        .any(|k| low.contains(k));
    let manifest_admin = sig_match(&sample, b"requireAdministrator") || sig_match(&sample, b"WindowsInstaller");
    if name_looks_installer || manifest_admin {
        ExeDetectedKind::SilentInstaller("EXE Setup", "/S")
    } else {
        ExeDetectedKind::LikelyPortableExe
    }
}

fn portable_apps_root() -> PathBuf {
    if Path::new(r"D:\").exists() {
        PathBuf::from(r"D:\PhanMemHocTap")
    } else {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| profile_dir().join("AppData\\Local").to_string_lossy().to_string());
        PathBuf::from(local).join("Programs")
    }
}

/// Tạo biểu tượng `.lnk` chuẩn Unicode UTF-16 ngoài Desktop học sinh bằng COM `IShellLinkW`.
fn create_desktop_shortcut_unicode(shortcut_title: &str, target_exe: &Path) -> bool {
    let clean_title: String = shortcut_title
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) { ' ' } else { c })
        .collect();
    let clean_title = clean_title.trim();
    if clean_title.is_empty() {
        return false;
    }
    let work_dir = target_exe
        .parent()
        .unwrap_or_else(|| Path::new(r"C:\"))
        .to_string_lossy()
        .replace('\'', "''");
    let target_s = target_exe.to_string_lossy().replace('\'', "''");
    let lnk_name = format!("{clean_title}.lnk").replace('\'', "''");

    let ps = format!(
        r#"
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;

[ComImport, Guid("00021401-0000-0000-C000-000000000046")]
internal class ShellLinkCoClass {{ }}

[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("000214F9-0000-0000-C000-000000000046")]
internal interface IShellLinkW {{
    void GetPath([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder pszFile, int cchMaxPath, IntPtr pfd, int fFlags);
    void GetIDList(out IntPtr ppidl);
    void SetIDList(IntPtr pidl);
    void GetDescription([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder pszName, int cchMaxName);
    void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string pszName);
    void GetWorkingDirectory([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder pszDir, int cchMaxPath);
    void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string pszDir);
    void GetArguments([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder pszArgs, int cchMaxPath);
    void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string pszArgs);
    void GetHotkey(out short pwHotkey);
    void SetHotkey(short wHotkey);
    void GetShowCmd(out int piShowCmd);
    void SetShowCmd(int iShowCmd);
    void GetIconLocation([Out, MarshalAs(UnmanagedType.LPWStr)] System.Text.StringBuilder pszIconPath, int cchIconPath, out int piIcon);
    void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string pszIconPath, int iIcon);
    void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string pszPathRel, int dwReserved);
    void Resolve(IntPtr hwnd, int fFlags);
    void SetPath([MarshalAs(UnmanagedType.LPWStr)] string pszFile);
}}

public static class QlpmShortcut {{
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);

    public static void Create(string lnkPath, string targetPath, string workDir) {{
        IShellLinkW link = (IShellLinkW)(new ShellLinkCoClass());
        link.SetPath(targetPath);
        link.SetWorkingDirectory(workDir);
        link.SetIconLocation(targetPath, 0);
        ((IPersistFile)link).Save(lnkPath, true);
        SHChangeNotify(0x08000000, 0x0000, IntPtr.Zero, IntPtr.Zero);
    }}
}}
'@
$desk = [Environment]::GetFolderPath('Desktop')
if ([string]::IsNullOrWhiteSpace($desk)) {{ $desk = Join-Path $env:USERPROFILE 'Desktop' }}
$lnk = Join-Path $desk '{lnk_name}'
[QlpmShortcut]::Create($lnk, '{target_s}', '{work_dir}')
"#
    );

    hidden("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Tìm tệp `.exe` chính trong thư mục phần mềm Portable sau khi giải nén `.zip`.
fn find_main_exe_in_dir(root: &Path, preferred_stem: &str) -> Option<PathBuf> {
    let mut candidates: Vec<(usize, u64, PathBuf)> = Vec::new();
    let pref = preferred_stem.to_lowercase();
    let mut stack: Vec<(usize, PathBuf)> = vec![(0, root.to_path_buf())];
    while let Some((depth, dir)) = stack.pop() {
        if depth > 3 {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push((depth + 1, p));
                continue;
            }
            let fname = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !fname.ends_with(".exe") {
                continue;
            }
            if ["unins", "crash", "updater", "vc_redist", "dxsetup", "helper"]
                .iter()
                .any(|bad| fname.contains(bad))
            {
                continue;
            }
            let sz = e.metadata().map(|m| m.len()).unwrap_or(0);
            let mut score = 100usize.saturating_sub(depth * 20);
            let stem = p.file_stem().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !pref.is_empty() && (stem == pref || pref.contains(&stem) || stem.contains(&pref)) {
                score += 50;
            }
            if fname.contains("64") {
                score += 5;
            }
            candidates.push((score, sz, p));
        }
    }
    candidates.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
    candidates.into_iter().next().map(|(_, _, p)| p)
}

/// Chạy tiến trình cài đặt có giới hạn thời gian và tự động nâng quyền UAC (`RunAs`) nếu gặp lỗi OS 740.
fn run_installer_process(prog: &str, raw_args: &str, interactive: bool, timeout_secs: u64) -> Result<i32, String> {
    let mut cmd = if interactive {
        Command::new(prog)
    } else {
        hidden(prog)
    };
    if !raw_args.trim().is_empty() {
        cmd.raw_arg(raw_args);
    }

    match cmd.spawn() {
        Ok(mut child) => {
            let start = Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(st)) => return Ok(st.code().unwrap_or(0)),
                    Ok(None) if start.elapsed() > Duration::from_secs(timeout_secs) => {
                        let _ = child.kill();
                        return Err(format!("Quá thời gian chờ cài đặt ({timeout_secs} giây)"));
                    }
                    Ok(None) => thread::sleep(Duration::from_millis(250)),
                    Err(e) => return Err(e.to_string()),
                }
            }
        }
        Err(e) if e.raw_os_error() == Some(740) => {
            // Bộ cài yêu cầu quyền Quản trị viên (ERROR_ELEVATION_REQUIRED = 740) -> gọi qua Start-Process -Verb RunAs
            let p_esc = prog.replace('\'', "''");
            let a_esc = raw_args.replace('\'', "''");
            let win_style = if interactive { "Normal" } else { "Hidden" };
            let ps = if a_esc.trim().is_empty() {
                format!(
                    "$p = Start-Process -FilePath '{p_esc}' -Verb RunAs -WindowStyle {win_style} -Wait -PassThru; exit $p.ExitCode"
                )
            } else {
                format!(
                    "$p = Start-Process -FilePath '{p_esc}' -ArgumentList '{a_esc}' -Verb RunAs -WindowStyle {win_style} -Wait -PassThru; exit $p.ExitCode"
                )
            };
            let mut c = hidden("powershell");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps]);
            match c.spawn() {
                Ok(mut child) => {
                    let start = Instant::now();
                    loop {
                        match child.try_wait() {
                            Ok(Some(st)) => return Ok(st.code().unwrap_or(0)),
                            Ok(None) if start.elapsed() > Duration::from_secs(timeout_secs) => {
                                let _ = child.kill();
                                return Err(format!("Quá thời gian chờ cài đặt nâng quyền ({timeout_secs} giây)"));
                            }
                            Ok(None) => thread::sleep(Duration::from_millis(250)),
                            Err(e2) => return Err(e2.to_string()),
                        }
                    }
                }
                Err(e2) => Err(format!("Cần quyền Admin nhưng không nâng quyền được: {e2}")),
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

fn is_installer_exit_ok(code: i32) -> bool {
    // 0 = Thành công, 3010 / 1641 = Thành công và chờ khởi động lại máy
    matches!(code, 0 | 3010 | 1641)
}

fn deploy_portable_package(safe_fname: &str, temp_path: &Path, is_zip: bool) -> Result<String, String> {
    let raw_stem = Path::new(safe_fname)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "PhanMem".into());
    let clean_stem: String = raw_stem
        .trim_end_matches("-x64")
        .trim_end_matches("_x64")
        .trim_end_matches("-win64")
        .trim_end_matches("-portable")
        .trim()
        .to_string();
    let app_folder = if clean_stem.is_empty() { raw_stem.clone() } else { clean_stem };
    let dest_dir = portable_apps_root().join(safe_name(&app_folder));
    std::fs::create_dir_all(&dest_dir).map_err(|e| format!("Không tạo được thư mục {}: {e}", dest_dir.display()))?;

    if is_zip {
        let zip_s = temp_path.to_string_lossy().replace('\'', "''");
        let dst_s = dest_dir.to_string_lossy().replace('\'', "''");
        let ps = format!("Expand-Archive -LiteralPath '{zip_s}' -DestinationPath '{dst_s}' -Force");
        let st = hidden("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .status()
            .map_err(|e| format!("Lỗi giải nén ZIP: {e}"))?;
        if !st.success() {
            return Err("Giải nén gói .ZIP không thành công.".into());
        }
        if let Some(main_exe) = find_main_exe_in_dir(&dest_dir, &app_folder) {
            let sc_ok = create_desktop_shortcut_unicode(&app_folder, &main_exe);
            let sc_note = if sc_ok { " + đã tạo icon ngoài Desktop" } else { "" };
            Ok(format!("Đã giải nén vào {}{sc_note}", dest_dir.display()))
        } else {
            Ok(format!("Đã giải nén gói tệp vào {}", dest_dir.display()))
        }
    } else {
        let target_exe = dest_dir.join(safe_fname);
        std::fs::copy(temp_path, &target_exe)
            .map_err(|e| format!("Không chép được tệp vào {}: {e}", target_exe.display()))?;
        let sc_ok = create_desktop_shortcut_unicode(&app_folder, &target_exe);
        let sc_note = if sc_ok { " + đã tạo icon ngoài Desktop" } else { "" };
        Ok(format!("Đã cài Portable tại {}{sc_note}", target_exe.display()))
    }
}

fn handle_install_file(name: &str, args: &str, bin: &[u8]) {
    let safe = safe_name(name);
    let size_mb = (bin.len() as f64) / (1024.0 * 1024.0);
    report_install(
        &safe,
        "Đang lưu bộ cài...",
        false,
        true,
        format!("Đã nhận {:.1} MB từ máy chủ", size_mb.max(0.1)),
    );

    let dir = std::env::temp_dir().join("QLPM_CaiDat");
    let path = dir.join(&safe);
    if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, bin)) {
        let msg = format!("Lỗi lưu bộ cài: {e}");
        report_install(&safe, "Thất bại", true, false, &msg);
        send_log(false, msg);
        return;
    }

    let p = path.to_string_lossy().to_string();
    let low = safe.to_lowercase();
    let mode_trim = args.trim();
    let is_auto = mode_trim.is_empty() || mode_trim.eq_ignore_ascii_case("AUTO");
    let is_portable = mode_trim.eq_ignore_ascii_case("PORTABLE") || low.ends_with(".zip");
    let is_interactive = mode_trim.eq_ignore_ascii_case("INTERACTIVE");

    // 1) Gói Portable hoặc tệp nén .ZIP
    if is_portable {
        report_install(&safe, "Đang bung gói Portable...", false, true, "Tự tạo thư mục & biểu tượng Desktop");
        match deploy_portable_package(&safe, &path, low.ends_with(".zip")) {
            Ok(detail) => {
                let _ = std::fs::remove_file(&path);
                report_install(&safe, "Hoàn tất", true, true, &detail);
                send_log(true, format!("Cài đặt {safe}: {detail}"));
                send(ToTeacher::Installed { list: installed_apps() }, Vec::new());
            }
            Err(err) => {
                report_install(&safe, "Thất bại", true, false, &err);
                send_log(false, format!("Lỗi bung gói {safe}: {err}"));
            }
        }
        return;
    }

    // 2) Bộ cài .MSI / .MSP
    let exec_res = if low.ends_with(".msi") {
        let msi_flags = if is_interactive {
            format!("/i \"{p}\"")
        } else if is_auto {
            format!("/i \"{p}\" /qn /norestart ALLUSERS=2 MSIINSTALLPERUSER=1")
        } else {
            format!("/i \"{p}\" {mode_trim}")
        };
        report_install(&safe, "Đang cài MSI...", false, true, "Windows Installer (msiexec)");
        run_installer_process("msiexec.exe", &msi_flags, is_interactive, 600)
    } else if low.ends_with(".bat") || low.ends_with(".cmd") {
        report_install(&safe, "Đang chạy kịch bản cài đặt...", false, true, "Batch Script (.bat/.cmd)");
        run_installer_process("cmd.exe", &format!("/c \"\"{p}\" {mode_trim}\""), is_interactive, 600)
    } else if low.ends_with(".ps1") {
        report_install(&safe, "Đang chạy PowerShell...", false, true, "PowerShell Script (.ps1)");
        let ps_args = format!("-NoProfile -ExecutionPolicy Bypass -File \"{p}\"");
        run_installer_process("powershell.exe", &ps_args, is_interactive, 600)
    } else if is_interactive {
        report_install(&safe, "Đang mở bộ cài trên máy trạm...", false, true, "Chế độ tương tác trực tiếp");
        run_installer_process(&p, "", true, 900)
    } else if is_auto {
        match inspect_exe_installer(bin, &safe) {
            ExeDetectedKind::SilentInstaller(engine, auto_flags) => {
                report_install(
                    &safe,
                    "Đang tự động cài ngầm...",
                    false,
                    true,
                    format!("Nhận diện {engine} ({auto_flags})"),
                );
                run_installer_process(&p, auto_flags, false, 600)
            }
            ExeDetectedKind::LikelyPortableExe => {
                report_install(
                    &safe,
                    "Đang cài ứng dụng chạy ngay...",
                    false,
                    true,
                    "Tệp .EXE độc lập -> lưu & tạo icon Desktop",
                );
                match deploy_portable_package(&safe, &path, false) {
                    Ok(detail) => {
                        let _ = std::fs::remove_file(&path);
                        report_install(&safe, "Hoàn tất", true, true, &detail);
                        send_log(true, format!("Cài đặt {safe}: {detail}"));
                        send(ToTeacher::Installed { list: installed_apps() }, Vec::new());
                        return;
                    }
                    Err(err) => Err(err),
                }
            }
        }
    } else {
        report_install(&safe, "Đang chạy bộ cài...", false, true, format!("Tham số: {mode_trim}"));
        run_installer_process(&p, mode_trim, false, 600)
    };

    let _ = std::fs::remove_file(&path);
    match exec_res {
        Ok(code) if is_installer_exit_ok(code) => {
            let note = if code == 3010 || code == 1641 {
                format!("Thành công (mã {code} — có hiệu lực đầy đủ sau khi khởi động lại)")
            } else {
                "Đã cài đặt tự động thành công".to_string()
            };
            report_install(&safe, "Hoàn tất", true, true, &note);
            send_log(true, format!("Đã cài đặt xong {safe}: {note}"));
            send(ToTeacher::Installed { list: installed_apps() }, Vec::new());
        }
        Ok(code) => {
            let detail = format!("Bộ cài trả về mã thoát {code} (có thể cần thử chế độ Hiện cửa sổ hoặc kiểm tra lại gói cài)");
            report_install(&safe, "Thất bại", true, false, &detail);
            send_log(false, format!("Cài đặt {safe} chưa hoàn tất: mã thoát {code}"));
        }
        Err(e) => {
            report_install(&safe, "Thất bại", true, false, &e);
            send_log(false, format!("Không chạy được bộ cài {safe}: {e}"));
        }
    }
}

fn resolve_winget_exe() -> String {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local).join(r"Microsoft\WindowsApps\winget.exe");
        if p.exists() {
            return p.to_string_lossy().to_string();
        }
    }
    "winget.exe".into()
}

fn handle_winget_install(pkg_id: &str, app_name: &str) {
    let label = if app_name.trim().is_empty() { pkg_id } else { app_name };
    report_install(
        label,
        "Đang tải & cài qua Winget...",
        false,
        true,
        format!("Gói chuẩn: {pkg_id}"),
    );
    let winget = resolve_winget_exe();
    let args = format!(
        "install --id \"{}\" --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity",
        pkg_id.trim().replace('"', "")
    );
    match run_installer_process(&winget, &args, false, 900) {
        Ok(code) if is_installer_exit_ok(code) || code == -1978335189 => {
            let detail = if code == -1978335189 {
                "Ứng dụng đã có sẵn phiên bản mới nhất trên máy trạm".to_string()
            } else {
                format!("Đã tải và cài đặt tự động {label} thành công")
            };
            report_install(label, "Hoàn tất", true, true, &detail);
            send_log(true, detail);
            send(ToTeacher::Installed { list: installed_apps() }, Vec::new());
        }
        Ok(code) => {
            let detail = format!("Winget kết thúc với mã {code} (kiểm tra kết nối Internet máy trạm hoặc dùng Đẩy tệp .EXE qua LAN)");
            report_install(label, "Thất bại", true, false, &detail);
            send_log(false, format!("Cài Winget {label} thất bại (mã {code})"));
        }
        Err(e) => {
            let detail = format!("Máy trạm chưa có Winget hoặc lỗi chạy lệnh: {e} (hãy dùng mục Đẩy bộ cài .EXE/.MSI qua LAN)");
            report_install(label, "Thất bại", true, false, &detail);
            send_log(false, detail);
        }
    }
}

fn handle_uninstall_app(app_name: &str) {
    let target = app_name.trim();
    if target.is_empty() {
        return;
    }
    report_install(
        target,
        "Đang gỡ cài đặt...",
        false,
        true,
        "Đang tìm trình gỡ cài đặt trong Registry...",
    );

    let escaped = target.replace('\'', "''");
    let ps = format!(
        r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$target = '{escaped}'
$hives = @(
    'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*',
    'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
)
$item = Get-ItemProperty $hives -ErrorAction SilentlyContinue | Where-Object {{ $_.DisplayName -eq $target }} | Select-Object -First 1
if (-not $item) {{
    $item = Get-ItemProperty $hives -ErrorAction SilentlyContinue | Where-Object {{ $_.DisplayName -and $_.DisplayName.ToLower().Contains($target.ToLower()) }} | Select-Object -First 1
}}
if (-not $item) {{
    Write-Output 'NOT_FOUND'
    exit 404
}}
$quiet = [string]$item.QuietUninstallString
$uninst = [string]$item.UninstallString
if (-not [string]::IsNullOrWhiteSpace($quiet)) {{
    $p = Start-Process -FilePath 'cmd.exe' -ArgumentList ('/c ' + $quiet) -WindowStyle Hidden -Wait -PassThru
    Write-Output ('OK|' + $item.DisplayName)
    exit $p.ExitCode
}}
if ($uninst -match '\{{[0-9A-Fa-f\-]{{36}}\}}') {{
    $guid = $Matches[0]
    $p = Start-Process -FilePath 'msiexec.exe' -ArgumentList "/x $guid /qn /norestart" -WindowStyle Hidden -Wait -PassThru
    Write-Output ('OK|' + $item.DisplayName)
    exit $p.ExitCode
}}
if (-not [string]::IsNullOrWhiteSpace($uninst)) {{
    $extra = if ($uninst.ToLower().Contains('unins')) {{ ' /VERYSILENT /SUPPRESSMSGBOXES /NORESTART' }} else {{ ' /S' }}
    $p = Start-Process -FilePath 'cmd.exe' -ArgumentList ('/c ' + $uninst + $extra) -WindowStyle Hidden -Wait -PassThru
    Write-Output ('OK|' + $item.DisplayName)
    exit $p.ExitCode
}}
exit 405
"#
    );

    match hidden("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .output()
    {
        Ok(out) => {
            let code = out.status.code().unwrap_or(-1);
            let label = format!("Gỡ: {target}");
            if is_installer_exit_ok(code) {
                let detail = format!("Đã gỡ cài đặt '{target}' thành công");
                report_install(&label, "Hoàn tất", true, true, &detail);
                send_log(true, detail);
                send(ToTeacher::Installed { list: installed_apps() }, Vec::new());
            } else if code == 404 {
                let detail = format!("Không tìm thấy '{target}' trong danh sách phần mềm Windows");
                report_install(&label, "Thất bại", true, false, &detail);
                send_log(false, detail);
            } else {
                let detail = format!("Trình gỡ cài đặt trả về mã {code} (một số phần mềm yêu cầu xác nhận trực tiếp)");
                report_install(&label, "Thất bại", true, false, &detail);
                send_log(false, detail);
            }
        }
        Err(e) => {
            let detail = format!("Lỗi khởi chạy trình gỡ '{target}': {e}");
            report_install(&format!("Gỡ: {target}"), "Thất bại", true, false, &detail);
            send_log(false, detail);
        }
    }
}

/// Khóa / Mở USB lưu trữ (RemovableStorageDevices theo User/Machine + dịch vụ USBSTOR).
fn apply_usb_lock(locked: bool) -> bool {
    let guid = "{53f5630d-b6bf-11d0-94f2-00a0c91efb8b}";
    let hkcu = format!(r"HKCU\Software\Policies\Microsoft\Windows\RemovableStorageDevices\{guid}");
    let hklm = format!(r"HKLM\Software\Policies\Microsoft\Windows\RemovableStorageDevices\{guid}");
    let mut ok = false;
    if locked {
        for root in [&hkcu, &hklm] {
            for val in ["Deny_Read", "Deny_Write", "Deny_Execute"] {
                if hidden("reg")
                    .args(["add", root, "/v", val, "/t", "REG_DWORD", "/d", "1", "/f"])
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false)
                {
                    ok = true;
                }
            }
        }
        let _ = hidden("reg")
            .args([
                "add",
                r"HKLM\SYSTEM\CurrentControlSet\Services\USBSTOR",
                "/v",
                "Start",
                "/t",
                "REG_DWORD",
                "/d",
                "4",
                "/f",
            ])
            .status();
    } else {
        for root in [&hkcu, &hklm] {
            let _ = hidden("reg").args(["delete", root, "/f"]).status();
        }
        let _ = hidden("reg")
            .args([
                "add",
                r"HKLM\SYSTEM\CurrentControlSet\Services\USBSTOR",
                "/v",
                "Start",
                "/t",
                "REG_DWORD",
                "/d",
                "3",
                "/f",
            ])
            .status();
        ok = true;
    }
    ok
}

/// Đặt trạng thái Tắt tiếng / Mở tiếng chính xác bằng Windows CoreAudio (IAudioEndpointVolume).
fn apply_system_mute(muted: bool) -> bool {
    let flag = if muted { "$true" } else { "$false" };
    let ps = format!(
        r#"Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioEndpointVolume {{
    int f0(); int f1(); int f2(); int f3(); int f4(); int f5(); int f6(); int f7(); int f8(); int f9(); int f10();
    int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, Guid pguidEventContext);
}}
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {{
    int Activate(ref Guid id, int clsCtx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object iface);
}}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {{
    int f0();
    int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);
}}
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorComObject {{ }}
public class AudioCtl {{
    public static void SetMute(bool m) {{
        var e = (IMMDeviceEnumerator)(new MMDeviceEnumeratorComObject());
        IMMDevice dev; e.GetDefaultAudioEndpoint(0, 1, out dev);
        var iid = typeof(IAudioEndpointVolume).GUID;
        object o; dev.Activate(ref iid, 23, IntPtr.Zero, out o);
        ((IAudioEndpointVolume)o).SetMute(m, Guid.Empty);
    }}
}}
'@; [AudioCtl]::SetMute({flag})"#,
    );
    hidden("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Điều khiển từ xa: giả lập chuột / bàn phím bằng SendInput.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
pub fn inject_input(kind: &str, x: f32, y: f32, button: u8, delta: i32, vk: u16, down: bool, text: &str) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let mouse = |flags: MOUSE_EVENT_FLAGS, data: i32| {
        let mut i: INPUT = unsafe { std::mem::zeroed() };
        i.r#type = INPUT_MOUSE;
        i.Anonymous.mi = MOUSEINPUT {
            dx: (x.clamp(0.0, 1.0) * 65535.0) as i32,
            dy: (y.clamp(0.0, 1.0) * 65535.0) as i32,
            mouseData: data as _,
            dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE,
            time: 0,
            dwExtraInfo: 0,
        };
        i
    };
    let key = |vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS| {
        let mut i: INPUT = unsafe { std::mem::zeroed() };
        i.r#type = INPUT_KEYBOARD;
        i.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 };
        i
    };
    let mut inputs: Vec<INPUT> = Vec::new();
    match kind {
        "move" => inputs.push(mouse(0, 0)),
        "down" | "up" => {
            let f = match (button, kind == "down") {
                (1, true) => MOUSEEVENTF_RIGHTDOWN,
                (1, false) => MOUSEEVENTF_RIGHTUP,
                (2, true) => MOUSEEVENTF_MIDDLEDOWN,
                (2, false) => MOUSEEVENTF_MIDDLEUP,
                (_, true) => MOUSEEVENTF_LEFTDOWN,
                (_, false) => MOUSEEVENTF_LEFTUP,
            };
            inputs.push(mouse(f, 0));
        }
        "wheel" => inputs.push(mouse(MOUSEEVENTF_WHEEL, delta)),
        "key" => {
            let ext = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0xA3 | 0xA5);
            let mut f: KEYBD_EVENT_FLAGS = 0;
            if !down {
                f |= KEYEVENTF_KEYUP;
            }
            if ext {
                f |= KEYEVENTF_EXTENDEDKEY;
            }
            inputs.push(key(vk, 0, f));
        }
        "text" => {
            for u in text.encode_utf16() {
                inputs.push(key(0, u, KEYEVENTF_UNICODE));
                inputs.push(key(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
        _ => {}
    }
    if !inputs.is_empty() {
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }
}
