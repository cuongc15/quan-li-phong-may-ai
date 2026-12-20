//! Giao thức khung (frame) qua TCP:
//! `[u32 LE độ dài JSON][u32 LE độ dài nhị phân][JSON][nhị phân]`
//! JSON mô tả lệnh, phần nhị phân chứa ảnh JPEG / nội dung tệp.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

pub const MAX_JSON: usize = 4 * 1024 * 1024;
pub const MAX_BIN: usize = 1024 * 1024 * 1024;

/// Lệnh từ máy giáo viên gửi xuống máy trạm.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "t")]
pub enum ToAgent {
    /// Bước bắt tay: nonce của giáo viên + bằng chứng giáo viên biết mã phòng.
    Challenge { nonce: String, proof: String, room_name: String },
    /// Xác thực thành công.
    Welcome { thumb_interval_ms: u64, station_name: String, student_name: String },
    Ping,
    Lock { on: bool, message: String },
    Blank { on: bool },
    InputLock { on: bool },
    /// Hộp thoại thông báo (big = chữ lớn toàn màn hình trong vài giây).
    Message { title: String, text: String, big: bool },
    /// shutdown | restart | logoff | cancel
    Power { action: String },
    Run { program: String, args: String },
    KillProcess { name: String },
    CleanApps,
    ListProcesses,
    ListInstalled,
    BlockApps { names: Vec<String> },
    BlockSites { domains: Vec<String> },
    Policy { block_taskmgr: bool, block_cp: bool, block_wall: bool, no_sleep: bool },
    /// Kèm nội dung tệp ở phần nhị phân.
    PushFile { name: String, subfolder: String, open_after: bool },
    /// Tạo thư mục mới trên máy học sinh (hỗ trợ cả Desktop\... và ổ đĩa D:\..., E:\...).
    CreateDir { path: String },
    /// Kèm nội dung tệp cài đặt; chạy với tham số sau khi nhận (`args` = "AUTO" | "PORTABLE" | "INTERACTIVE" | tham số tùy chọn).
    InstallFile { name: String, args: String },
    /// Tự động tải & cài ngầm phần mềm từ kho Microsoft Winget trên máy trạm.
    WingetInstall { pkg_id: String, app_name: String },
    /// Gỡ cài đặt phần mềm từ xa theo tên hiển thị trong Windows Uninstall Registry.
    UninstallApp { app_name: String },
    CollectFiles { subfolder: String },
    ListDir { subpath: String },
    FetchFile { subpath: String },
    Exec { id: u64, command: String },
    StreamStart { max_w: u32, quality: u8, fps: u8 },
    StreamStop,
    /// Bật luồng thu hình Camera/Webcam trực tiếp trên máy trạm.
    CamStart { cam_idx: u8, max_w: u32, quality: u8, fps: u8 },
    /// Tắt luồng thu hình Camera/Webcam trên máy trạm.
    CamStop,
    /// Yêu cầu máy trạm quét lại danh sách thiết bị Camera/Webcam.
    ListCameras,
    /// Điều khiển từ xa: kind = move|down|up|wheel|key|text
    Input { kind: String, x: f32, y: f32, button: u8, delta: i32, vk: u16, down: bool, text: String },
    /// Khung hình trình chiếu (JPEG ở phần nhị phân).
    BroadcastFrame { lock_input: bool },
    BroadcastStop,
    Chat { text: String },
    SetIdentity { station_name: String, student_name: String },
    Thumbnail { interval_ms: u64 },
    QuizQuestion { question_idx: usize, text: String, options: [String; 4], time_limit_s: u32 },
    QuizEnd,
    /// Mở màn hình Trò chơi tương tác trực tiếp trên máy học sinh (`mode` = "race" | "fansipan").
    GameStart {
        mode: String,
        title: String,
        player_label: String,
        questions: Vec<GameQuestionItem>,
    },
    /// Đóng ngay mọi cửa sổ Trò chơi / Câu hỏi đang hiển thị trên màn hình học sinh.
    GameStop,
    SetUsbLock { locked: bool },
    SetMute { muted: bool },
    ExamState { active: bool, title: String, remaining_s: u32 },
    SetAdminHash { hash: String },
}

/// Thông tin máy trạm gửi lên khi kết nối.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct AgentInfo {
    pub version: String,
    pub machine_id: String,
    pub hostname: String,
    pub user: String,
    pub ip: String,
    pub mac: String,
    pub os: String,
    pub cpu: String,
    pub ram_gb: u32,
    pub screen_w: u32,
    pub screen_h: u32,
    #[serde(default)]
    pub cameras: Vec<String>,
    #[serde(default)]
    pub proto_rev: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct AgentStatus {
    pub cpu_pct: u32,
    pub ram_pct: u32,
    pub disk_pct: u32,
    pub active_app: String,
    pub window_title: String,
    pub locked: bool,
    pub blanked: bool,
    pub input_locked: bool,
    pub raised_hand: bool,
    pub clicks_5s: u32,
    pub keys_5s: u32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub usb_locked: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub title: String,
    pub ram_mb: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct GameQuestionItem {
    pub text: String,
    pub options: [String; 4],
    pub correct: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

/// Dữ liệu từ máy trạm gửi lên máy giáo viên.
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "t")]
pub enum ToTeacher {
    Hello { info: AgentInfo, nonce: String },
    Auth { proof: String },
    Status { status: AgentStatus },
    /// Ảnh thu nhỏ JPEG ở phần nhị phân.
    Thumb { w: u32, h: u32 },
    /// Khung hình xem/điều khiển từ xa (JPEG).
    Frame { w: u32, h: u32 },
    /// Khung hình Camera/Webcam trực tiếp (JPEG).
    CamFrame { w: u32, h: u32 },
    /// Danh sách tên các thiết bị Camera/Webcam trên máy trạm.
    CameraList { cameras: Vec<String> },
    /// Báo trạng thái không mở được Camera (chưa cắm webcam, đang bận, tắt quyền riêng tư...).
    CameraError { error: String },
    Processes { list: Vec<ProcInfo> },
    Installed { list: Vec<(String, String)> },
    /// Tiến độ cài đặt / gỡ phần mềm theo thời gian thực trên máy trạm.
    InstallProgress {
        app_name: String,
        state: String,
        done: bool,
        ok: bool,
        detail: String,
    },
    /// Tệp bài nộp (nội dung ở phần nhị phân). `rel_path` tương đối trong thư mục nộp.
    FileData { rel_path: String, source: String },
    CollectDone { count: u32, total_bytes: u64 },
    DirList { subpath: String, entries: Vec<DirEntry> },
    ExecResult { id: u64, output: String },
    RaiseHand { on: bool },
    Chat { text: String },
    QuizAnswer { question_idx: usize, option_idx: usize, elapsed_s: f32 },
    /// Tiến độ học sinh chơi trò chơi trực tiếp trên máy trạm (Đua xe kiến thức / Leo núi Fansipan).
    GameProgress {
        mode: String,
        gate_passed: u32,
        total_gates: u32,
        wrong_attempts: u32,
        elapsed_s: f32,
        finished: bool,
    },
    Log { ok: bool, text: String },
    Pong,
}

/// Ghi một khung lên luồng.
pub fn write_frame<W: Write, T: Serialize>(w: &mut W, msg: &T, bin: &[u8]) -> io::Result<()> {
    let json = serde_json::to_vec(msg).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut head = [0u8; 8];
    head[..4].copy_from_slice(&(json.len() as u32).to_le_bytes());
    head[4..].copy_from_slice(&(bin.len() as u32).to_le_bytes());
    w.write_all(&head)?;
    w.write_all(&json)?;
    if !bin.is_empty() {
        w.write_all(bin)?;
    }
    w.flush()
}

/// Đọc một khung từ luồng.
pub fn read_frame<R: Read, T: for<'de> Deserialize<'de>>(r: &mut R) -> io::Result<(T, Vec<u8>)> {
    let mut head = [0u8; 8];
    r.read_exact(&mut head)?;
    let jl = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
    let bl = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    if jl > MAX_JSON || bl > MAX_BIN {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "khung quá lớn"));
    }
    let mut json = vec![0u8; jl];
    r.read_exact(&mut json)?;
    let mut bin = vec![0u8; bl];
    if bl > 0 {
        r.read_exact(&mut bin)?;
    }
    let msg = serde_json::from_slice(&json).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok((msg, bin))
}

/// Đọc một khung từ luồng nhưng bỏ qua an toàn nếu gặp lệnh JSON mới chưa nhận diện (không ngắt kết nối TCP).
pub fn read_frame_tolerant<R: Read, T: for<'de> Deserialize<'de>>(r: &mut R) -> io::Result<(Option<T>, Vec<u8>)> {
    let mut head = [0u8; 8];
    r.read_exact(&mut head)?;
    let jl = u32::from_le_bytes(head[..4].try_into().unwrap()) as usize;
    let bl = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    if jl > MAX_JSON || bl > MAX_BIN {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "khung quá lớn"));
    }
    let mut json = vec![0u8; jl];
    r.read_exact(&mut json)?;
    let mut bin = vec![0u8; bl];
    if bl > 0 {
        r.read_exact(&mut bin)?;
    }
    match serde_json::from_slice::<T>(&json) {
        Ok(msg) => Ok((Some(msg), bin)),
        Err(_) => Ok((None, Vec::new())),
    }
}

/// Gói UDP khám phá: giáo viên phát định kỳ để máy trạm tự tìm.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Beacon {
    pub magic: String, // "QLPM"
    pub room_tag: String,
    pub room_name: String,
    pub ip: String,
    pub port: u16,
}

impl ToAgent {
    pub fn input(kind: &str) -> ToAgent {
        ToAgent::Input { kind: kind.into(), x: 0.0, y: 0.0, button: 0, delta: 0, vk: 0, down: false, text: String::new() }
    }
}
