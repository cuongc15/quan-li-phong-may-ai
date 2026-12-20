//! Trạng thái dùng chung giữa các luồng của máy trạm + cấu hình.

use qlpm_common::proto::ToTeacher;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{Sender, SyncSender};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct AgentConfig {
    pub room_key: String,
    /// IP (hoặc ip:port) máy giáo viên cố định. Để trống = tự tìm qua UDP.
    pub server: String,
    /// Lưu tự động IP máy giáo viên kết nối thành công gần nhất để lần sau vào thẳng qua TCP (<5ms) kể cả khi mạng chặn UDP.
    #[serde(default)]
    pub last_teacher_ip: String,
    pub tcp_port: u16,
    pub udp_port: u16,
    /// Bật tiến trình canh gác chống học sinh tự tắt MayTram.exe
    pub watchdog_enabled: bool,
    /// Băm SHA-256 của mật khẩu giáo viên để cho phép gỡ cài đặt
    pub uninstall_hash: String,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            room_key: qlpm_common::DEFAULT_ROOM_KEY.into(),
            server: String::new(),
            last_teacher_ip: String::new(),
            tcp_port: qlpm_common::DEFAULT_TCP_PORT,
            udp_port: qlpm_common::DEFAULT_UDP_PORT,
            watchdog_enabled: false,
            uninstall_hash: qlpm_common::admin_hash("123456"),
        }
    }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    PathBuf::from(base).join("QuanLiPhongMay")
}

impl AgentConfig {
    pub fn path() -> PathBuf {
        // Ưu tiên tệp agent.json đặt cạnh MayTram.exe (bản chạy di động)
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let p = dir.join("agent.json");
                if p.exists() {
                    return p;
                }
            }
        }
        data_dir().join("agent.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<PathBuf> {
        let json = serde_json::to_string_pretty(self).unwrap();
        let mut saved_path: Option<PathBuf> = None;
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let local_p = dir.join("agent.json");
                if std::fs::write(&local_p, &json).is_ok() {
                    saved_path = Some(local_p);
                }
            }
        }
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let std_dir = PathBuf::from(local_app).join("QuanLiPhongMay").join("MayTram");
            if std_dir.exists() {
                let std_p = std_dir.join("agent.json");
                if std::fs::write(&std_p, &json).is_ok() && saved_path.is_none() {
                    saved_path = Some(std_p);
                }
            }
        }
        let p = data_dir().join("agent.json");
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::write(&p, &json).is_ok() {
            return Ok(p);
        }
        if let Some(ok_p) = saved_path {
            return Ok(ok_p);
        }
        std::fs::write(&p, json)?;
        Ok(p)
    }
}

/// Kiểm tra xem bộ cài đặt có đang gửi lệnh dừng hợp lệ (đúng mật khẩu giáo viên) hay không.
pub fn is_authorized_stop(cfg: &AgentConfig) -> bool {
    let mut paths = vec![data_dir().join("stop.token")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            paths.push(dir.join("stop.token"));
        }
    }
    let now_min = qlpm_common::current_epoch_min();
    for p in paths {
        if let Ok(tok) = std::fs::read_to_string(&p) {
            let tok = tok.trim();
            for m in [now_min, now_min.saturating_sub(1), now_min + 1] {
                if tok == qlpm_common::stop_token(&cfg.uninstall_hash, m) {
                    return true;
                }
            }
        }
    }
    false
}

pub struct BroadcastFrame {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

pub struct Shared {
    pub connected: bool,
    pub teacher_addr: String,
    pub room_name: String,
    pub station_name: String,
    pub student_name: String,
    pub last_error: String,
    pub disconnected_at: Option<Instant>,

    pub locked: bool,
    pub lock_message: String,
    pub blanked: bool,
    pub input_locked: bool,
    pub raised_hand: bool,

    pub broadcast: Option<BroadcastFrame>,
    pub broadcast_lock_input: bool,
    pub broadcast_last: Option<Instant>,

    pub big_text: Option<(String, Instant)>,

    pub thumb_interval_ms: u64,
    pub stream: Option<(u32, u8, u8)>, // (max_w, quality, fps)
    pub cam_stream: Option<(u8, u32, u8, u8)>, // (cam_idx, max_w, quality, fps)

    pub block_apps: Vec<String>,
    pub collect_subfolder: String,
    pub last_received_dir: String,
    pub muted: bool,
    pub usb_locked: bool,
    pub exam: Option<(String, Instant)>,
}

pub static STATE: LazyLock<Mutex<Shared>> = LazyLock::new(|| {
    Mutex::new(Shared {
        connected: false,
        teacher_addr: String::new(),
        room_name: String::new(),
        station_name: String::new(),
        student_name: String::new(),
        last_error: String::new(),
        disconnected_at: Some(Instant::now()),
        locked: false,
        lock_message: String::new(),
        blanked: false,
        input_locked: false,
        raised_hand: false,
        broadcast: None,
        broadcast_lock_input: false,
        broadcast_last: None,
        big_text: None,
        thumb_interval_ms: 2000,
        stream: None,
        cam_stream: None,
        block_apps: Vec::new(),
        collect_subfolder: "NopBai".into(),
        last_received_dir: r"Desktop\BaiTapNhan".into(),
        muted: false,
        usb_locked: false,
        exam: None,
    })
});

pub fn st() -> std::sync::MutexGuard<'static, Shared> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Kênh gửi lên máy giáo viên: (điều khiển, ảnh)
pub struct Outbox {
    pub ctrl: Sender<(ToTeacher, Vec<u8>)>,
    pub img: SyncSender<(ToTeacher, Vec<u8>)>,
}

pub static OUTBOX: LazyLock<Mutex<Option<Outbox>>> = LazyLock::new(|| Mutex::new(None));

/// Gửi gói điều khiển (không chặn). Trả false nếu đang mất kết nối.
pub fn send(msg: ToTeacher, bin: Vec<u8>) -> bool {
    let g = OUTBOX.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_ref() {
        Some(o) => o.ctrl.send((msg, bin)).is_ok(),
        None => false,
    }
}

/// Gửi ảnh (bỏ qua nếu hàng đợi đầy để không nghẽn mạng).
pub fn send_img(msg: ToTeacher, bin: Vec<u8>) {
    let g = OUTBOX.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(o) = g.as_ref() {
        let _ = o.img.try_send((msg, bin));
    }
}

pub fn send_log(ok: bool, text: impl Into<String>) {
    let text = text.into();
    log(&text);
    send(ToTeacher::Log { ok, text }, Vec::new());
}

/// Ghi nhật ký vào %ProgramData%\QuanLiPhongMay\logs\maytram_<user>.log (giới hạn ~1MB).
pub fn log(line: &str) {
    let dir = data_dir().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
    let p = dir.join(format!("maytram_{user}.log"));
    if std::fs::metadata(&p).map(|m| m.len() > 1_000_000).unwrap_or(false) {
        let _ = std::fs::rename(&p, dir.join(format!("maytram_{user}.old.log")));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        use std::io::Write;
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let _ = writeln!(f, "[{t}] {line}");
    }
}
