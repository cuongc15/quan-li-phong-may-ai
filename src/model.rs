#![allow(dead_code)]
use qlpm_common::proto::{DirEntry, ToAgent};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MainTab {
    Room,
    Teach,
    Control,
    Files,
    Quiz,
    Games,
    Task,
    Students,
    Picker,
    Tech,
    Settings,
    Exam,
    Reports,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RoomView {
    Grid,
    Map,
    Cameras,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StationFilter {
    All,
    Online,
    Offline,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortBy {
    Name,
    Num,
    Ip,
    Student,
    MapPos,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActiveGame {
    Catalog,
    Puzzle,
    Race,
    GoldenBell,
    Fansipan,
    Space,
    Ocean,
    Jungle,
    Dragon,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TechGroup {
    Diag,
    Apps,
    Log,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsGroup {
    Accounts,
    Room,
    Ai,
    Workstation,
    Backup,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunningApp {
    pub exe: String,
    pub title: String,
    pub ram_mb: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workstation {
    pub id: String,
    pub num: u32,
    pub name: String,
    pub mac: String,
    pub ip: String,
    pub online: bool,
    #[serde(default)]
    pub is_real_lan: bool,
    pub student_name: String,
    pub active_app: String,
    pub window_title: String,
    pub locked: bool,
    pub blanked: bool,
    pub input_locked: bool,
    pub raised_hand: bool,
    pub abnormal_alert: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub usb_locked: bool,
    pub map_x: f32,
    pub map_y: f32,
    pub seats: Vec<String>,
    pub cpu_pct: u32,
    pub ram_pct: u32,
    pub disk_pct: u32,
    pub temp_c: u32,
    pub lan_mbps: u32,
    pub os_info: String,
    pub cpu_model: String,
    pub ram_gb: u32,
    pub running_apps: Vec<RunningApp>,
    pub installed_apps: Vec<(String, String, String)>, // (name, version, level: ok/warn/bad)
}

pub fn default_score_columns() -> Vec<String> {
    vec![
        "TX 1".into(),
        "TX 2".into(),
        "TX 3".into(),
        "Giữa kỳ".into(),
        "Cuối kỳ".into(),
    ]
}

pub fn format_score_cell(v: f32) -> String {
    if (v - v.round()).abs() < 0.01 {
        format!("{:.0}", v)
    } else {
        format!("{:.1}", v)
    }
}

pub fn parse_score_cell(raw: &str) -> Option<f32> {
    let norm = raw.trim().replace(',', ".");
    if norm.is_empty() {
        return None;
    }
    let val = norm.parse::<f32>().ok()?;
    if (0.0..=10.0).contains(&val) {
        Some(val)
    } else {
        None
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StudentRecord {
    pub name: String,
    pub present: bool,
    pub scores: Vec<f32>,
    #[serde(default)]
    pub score_cells: Vec<String>,
    #[serde(default)]
    pub assigned_station: String,
    #[serde(default)]
    pub note: String,
    pub picked_this_round: bool,
}

/// Chuẩn hóa mã máy học sinh từ Excel/CSV (VD: "may01", "Máy 6", "M06", "PC12", "6" -> Some((6, "may06"))).
pub fn normalize_station_code(raw: &str) -> Option<(u32, String)> {
    let t = raw.trim();
    if t.is_empty() || t.len() > 24 {
        return None;
    }
    let low = t.to_lowercase();
    // Bỏ qua ngày sinh, điểm số thập phân, email, URL...
    if low.contains('/') || low.contains('.') || low.contains(',') || low.contains(':') || low.contains('@') {
        return None;
    }
    let stripped = low
        .trim_start_matches("máy tính")
        .trim_start_matches("may tinh")
        .trim_start_matches("máy")
        .trim_start_matches("may")
        .trim_start_matches("pc")
        .trim_start_matches("m")
        .trim_start_matches([' ', '-', '_', '#', 's', 'ố', 'o'])
        .trim();
    if stripped.is_empty() || !stripped.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let num = stripped.parse::<u32>().ok()?;
    if num == 0 || num > 99 {
        return None;
    }
    Some((num, format!("may{:02}", num)))
}

impl StudentRecord {
    pub fn avg(&self) -> Option<f32> {
        if !self.score_cells.is_empty() {
            let vals: Vec<f32> = self.score_cells.iter().filter_map(|s| parse_score_cell(s)).collect();
            if vals.is_empty() {
                None
            } else {
                Some(vals.iter().sum::<f32>() / vals.len() as f32)
            }
        } else if self.scores.is_empty() {
            None
        } else {
            Some(self.scores.iter().sum::<f32>() / self.scores.len() as f32)
        }
    }

    pub fn sync_scores_from_cells(&mut self) {
        self.scores = self
            .score_cells
            .iter()
            .filter_map(|s| parse_score_cell(s))
            .collect();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClassRoster {
    pub name: String,
    pub seats_per_desk: usize,
    #[serde(default = "default_score_columns")]
    pub score_columns: Vec<String>,
    pub students: Vec<StudentRecord>,
    pub round: u32,
    /// Chỗ ngồi riêng của từng lớp trên từng máy: `station_id -> danh sách tên học sinh ngồi tại máy đó`.
    #[serde(default)]
    pub station_seats: HashMap<String, Vec<String>>,
    /// Tọa độ bàn máy riêng theo từng lớp (nếu giáo viên kéo thả bố cục riêng cho lớp đó).
    #[serde(default)]
    pub station_positions: HashMap<String, (f32, f32)>,
    /// Đánh dấu giáo viên chủ động bấm "Xóa xếp chỗ" ở lớp này để không tự xếp lại ngoài ý muốn.
    #[serde(default)]
    pub seats_cleared_manually: bool,
}

impl ClassRoster {
    /// Đồng bộ kích thước các ô điểm của từng học sinh khớp với số cột điểm hiện tại của lớp.
    pub fn ensure_score_grid(&mut self) {
        if self.score_columns.is_empty() {
            self.score_columns = default_score_columns();
        }
        let max_legacy = self.students.iter().map(|s| s.scores.len()).max().unwrap_or(0);
        while self.score_columns.len() < max_legacy {
            self.score_columns.push(format!("Cột {}", self.score_columns.len() + 1));
        }
        let n_cols = self.score_columns.len();
        for st in &mut self.students {
            if st.score_cells.is_empty() && !st.scores.is_empty() {
                st.score_cells = st.scores.iter().map(|&v| format_score_cell(v)).collect();
            }
            st.score_cells.resize(n_cols, String::new());
            st.sync_scores_from_cells();
        }
    }

    /// Ghi thêm 1 điểm (VD từ vòng quay gọi tên) vào ô trống đầu tiên của học sinh `stu_idx` (tự mở thêm cột nếu đã kín).
    pub fn record_quick_score(&mut self, stu_idx: usize, val: f32) {
        self.ensure_score_grid();
        let Some(st) = self.students.get_mut(stu_idx) else { return };
        let txt = format_score_cell(val);
        if let Some(empty_slot) = st.score_cells.iter_mut().find(|c| c.trim().is_empty()) {
            *empty_slot = txt;
            st.sync_scores_from_cells();
        } else {
            let new_col_num = self.score_columns.len() + 1;
            self.score_columns.push(format!("Cột {new_col_num}"));
            let n_cols = self.score_columns.len();
            for (i, s) in self.students.iter_mut().enumerate() {
                s.score_cells.resize(n_cols, String::new());
                if i == stu_idx {
                    s.score_cells[n_cols - 1] = txt.clone();
                }
                s.sync_scores_from_cells();
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuizQuestion {
    pub text: String,
    pub options: [String; 4],
    pub correct: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuizSet {
    pub id: String,
    pub subject: String,
    pub grade: String,
    pub lesson: String,
    pub title: String,
    pub questions: Vec<QuizQuestion>,
}

#[derive(Clone, Debug)]
pub struct QuizPlayerScore {
    pub station_name: String,
    pub student_name: String,
    pub points: i32,
    pub correct_count: u32,
    pub answered_count: u32,
    pub streak: u32,
    pub retries_earned: u32,
    pub total_time_s: f32,
    pub last_answer: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct LiveQuizState {
    pub active: bool,
    pub finished: bool,
    pub quiz_idx: usize,
    pub current_q: usize,
    pub time_left: f32,
    pub revealed: bool,
    pub players: Vec<QuizPlayerScore>,
}

#[derive(Clone, Debug)]
pub struct PuzzleState {
    pub topic: String,
    pub keyword: String,
    pub tiles: Vec<PuzzleTile>,
    pub teams: Vec<(String, i32)>,
    pub current_team: usize,
    pub active_tile: Option<usize>,
    pub keyword_input: String,
    pub solved: bool,
    pub last_feedback: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PuzzleTile {
    pub question: String,
    pub options: [String; 4],
    pub correct: usize,
    #[serde(default)]
    pub opened: bool,
    #[serde(default)]
    pub wrong: bool,
}

/// Bộ câu hỏi trò chơi & mảnh ghép phân hóa riêng theo từng Khối lớp (Khối 6, 7, 8, 9...) hoặc riêng từng Lớp học.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GradeGameBank {
    pub grade_key: String,
    pub title: String,
    pub questions: Vec<QuizQuestion>,
    #[serde(default)]
    pub puzzle_topic: String,
    #[serde(default)]
    pub puzzle_keyword: String,
    #[serde(default)]
    pub puzzle_tiles: Vec<PuzzleTile>,
}

#[derive(Clone, Debug)]
pub struct RacerState {
    pub station_id: String,
    pub name: String,
    pub color_idx: usize,
    pub progress: f32, // 0.0 ..= 100.0
    pub correct: u32,
    pub wrong_attempts: u32,
    pub elapsed_s: f32,
    pub fuel: f32,
    pub nitro: u32,
    pub finished_rank: Option<u32>,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct RaceState {
    pub running: bool,
    pub finished: bool,
    pub elapsed: f32,
    pub gates: usize,
    pub racers: Vec<RacerState>,
}

#[derive(Clone, Debug)]
pub struct GoldenBellSurvivor {
    pub station_id: String,
    pub station_name: String,
    pub student_name: String,
    pub alive: bool,
    pub last_answer: Option<usize>,
    pub correct_count: u32,
}

#[derive(Clone, Debug)]
pub struct GoldenBellState {
    pub running: bool,
    pub question_active: bool,
    pub revealed: bool,
    pub mode: usize,
    pub question_idx: usize,
    pub time_left: f32,
    pub survivors: Vec<GoldenBellSurvivor>,
}

#[derive(Clone, Debug)]
pub struct FansipanState {
    pub running: bool,
    pub finished: bool,
    pub elapsed: f32,
    pub total_stages: usize,
    pub climbers: Vec<RacerState>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomGame {
    pub icon: String,
    pub name: String,
    pub note: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuickLaunchItem {
    pub name: String,
    pub prog: String,
    pub args: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppHistoryEntry {
    pub time: String,
    pub station: String,
    pub student: String,
    pub exe: String,
    pub title: String,
    pub duration_min: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubmissionEntry {
    pub date: String,
    pub station: String,
    pub student: String,
    pub filename: String,
    pub size_kb: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroupSubmission {
    pub group_name: String,
    pub stations: String,
    pub answer_text: String,
    pub has_drawing: bool,
    pub has_table: bool,
    pub score: Option<f32>,
    pub comment: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HelpEvent {
    pub time: String,
    pub station_id: String,
    pub station_name: String,
    pub student: String,
    pub kind: String, // "hand", "chat", "submit", "alert", "teacher"
    pub text: String,
    pub unread: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepairLogEntry {
    pub date: String,
    pub station: String,
    pub kind: String,
    pub summary: String,
    pub status: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PolicySettings {
    pub block_install: bool,
    pub block_cp: bool,
    pub block_wall: bool,
    pub lock_icons: bool,
    pub block_taskmgr: bool,
    pub block_devmgr: bool,
    pub no_sleep: bool,
    pub activity_alert_on: bool,
    pub click_threshold_5s: u32,
    pub key_threshold_5s: u32,
}

fn default_admin_pw() -> String {
    "123456".to_string()
}

fn default_auto_remove_offline() -> bool {
    true
}

/// Kiểm tra địa chỉ IPv4 có phải IP mạng LAN hợp lệ (không phải localhost / APIPA `169.254.x.x`).
pub fn is_valid_lan_ip(ip: &str) -> bool {
    let s = ip.trim();
    !s.is_empty() && s != "127.0.0.1" && s != "0.0.0.0" && !s.starts_with("169.254.")
}

/// Trích số thứ tự (1..=999) từ tên máy tính chuẩn phòng máy (VD: `may01`, `MAY32`, `MÁY 05`, `PC12`, `HS08`, `MT24`).
/// Không khớp nhầm các tên ngẫu nhiên như `DESKTOP-31VC24B`.
pub fn extract_station_num_from_name(name: &str) -> Option<u32> {
    let t = name.trim();
    if t.is_empty() {
        return None;
    }
    let low = t.to_lowercase();
    let rest = if let Some(r) = low.strip_prefix("máy") {
        r
    } else if let Some(r) = low.strip_prefix("may") {
        r
    } else if let Some(r) = low.strip_prefix("pc") {
        r
    } else if let Some(r) = low.strip_prefix("hs") {
        r
    } else if let Some(r) = low.strip_prefix("mt") {
        r
    } else if let Some(r) = low.strip_prefix("station") {
        r
    } else if let Some(r) = low.strip_prefix("lab") {
        r
    } else {
        return None;
    };
    let digits = rest.trim_start_matches(|c: char| c == ' ' || c == '-' || c == '_' || c == '.');
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(n) = digits.parse::<u32>() {
            if (1..=999).contains(&n) {
                return Some(n);
            }
        }
    }
    None
}

/// Hồ sơ lưu ngầm của máy trạm từng kết nối (để khi tự động gỡ máy ngoại tuyến khỏi màn hình,
/// lúc máy đó bật lại vẫn nhớ đúng Tên máy, IP cố định đi kèm, vị trí bàn và địa chỉ MAC cho Wake-on-LAN).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedStationProfile {
    pub name: String,
    pub num: u32,
    pub mac: String,
    #[serde(default)]
    pub fixed_ip: String,
    pub map_x: f32,
    pub map_y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EducationLevel {
    TieuHoc,
    Thcs,
    Thpt,
    DaiHoc,
    LienCap,
}

impl Default for EducationLevel {
    fn default() -> Self {
        Self::Thcs
    }
}

impl EducationLevel {
    pub const fn all() -> &'static [Self] {
        &[Self::TieuHoc, Self::Thcs, Self::Thpt, Self::DaiHoc, Self::LienCap]
    }

    pub const fn short_label(&self) -> &'static str {
        match self {
            Self::TieuHoc => "Tiểu học",
            Self::Thcs => "THCS",
            Self::Thpt => "THPT",
            Self::DaiHoc => "ĐH / CĐ / Trung tâm",
            Self::LienCap => "Liên cấp (Tất cả)",
        }
    }

    pub const fn full_label(&self) -> &'static str {
        match self {
            Self::TieuHoc => "Tiểu học (Khối 1 – 5)",
            Self::Thcs => "THCS (Khối 6 – 9)",
            Self::Thpt => "THPT (Khối 10 – 12)",
            Self::DaiHoc => "Đại học / Cao đẳng / Trung tâm",
            Self::LienCap => "Liên cấp / Nhiều cấp học (Khối 1 – 12 & ĐH)",
        }
    }

    pub const fn learner_label(&self) -> &'static str {
        match self {
            Self::DaiHoc => "Sinh viên / Học viên",
            _ => "Học sinh",
        }
    }

    pub const fn learner_short(&self) -> &'static str {
        match self {
            Self::DaiHoc => "SV",
            _ => "HS",
        }
    }

    pub const fn class_hint(&self) -> &'static str {
        match self {
            Self::TieuHoc => "VD: Lớp 3A, 4B, 5C",
            Self::Thcs => "VD: Lớp 6E, 7A, 8B, 9C",
            Self::Thpt => "VD: Lớp 10A1, 11B2, 12C1",
            Self::DaiHoc => "VD: CNTT-K24, KTPM01, MOS-01",
            Self::LienCap => "VD: Lớp 3A, 6E, 10A1, K24...",
        }
    }

    pub const fn grade_hint(&self) -> &'static str {
        match self {
            Self::TieuHoc => "VD: Khối 3, Khối 4, CLB Tin...",
            Self::Thcs => "VD: Khối 6, Khối 8, Đội tuyển...",
            Self::Thpt => "VD: Khối 10, Khối 12, HSG...",
            Self::DaiHoc => "VD: Năm 1, Năm 2, MOS/IC3...",
            Self::LienCap => "VD: Khối 5, Khối 10, Năm 1...",
        }
    }

    pub const fn standard_grades(&self) -> &'static [&'static str] {
        match self {
            Self::TieuHoc => &["Khối 1", "Khối 2", "Khối 3", "Khối 4", "Khối 5"],
            Self::Thcs => &["Khối 6", "Khối 7", "Khối 8", "Khối 9"],
            Self::Thpt => &["Khối 10", "Khối 11", "Khối 12"],
            Self::DaiHoc => &["Năm 1", "Năm 2", "Năm 3", "Năm 4", "Chứng chỉ CNTT"],
            Self::LienCap => &[
                "Khối 1", "Khối 2", "Khối 3", "Khối 4", "Khối 5",
                "Khối 6", "Khối 7", "Khối 8", "Khối 9",
                "Khối 10", "Khối 11", "Khối 12",
                "Năm 1", "Năm 2", "Năm 3", "Năm 4", "Chứng chỉ CNTT",
            ],
        }
    }

    pub const fn default_grade(&self) -> &'static str {
        match self {
            Self::TieuHoc => "Khối 3",
            Self::Thcs => "Khối 6",
            Self::Thpt => "Khối 10",
            Self::DaiHoc => "Năm 1",
            Self::LienCap => "Khối 6",
        }
    }

    pub fn is_builtin_grade_key(key: &str) -> bool {
        Self::LienCap.standard_grades().contains(&key)
    }

    pub fn matches_grade_filter(&self, grade_key: &str) -> bool {
        if *self == Self::LienCap {
            return true;
        }
        // Luôn hiển thị các khối chuẩn của cấp đang chọn + các bộ riêng/tùy chỉnh do giáo viên tạo
        self.standard_grades().contains(&grade_key) || !Self::is_builtin_grade_key(grade_key)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomSettings {
    pub room_name: String,
    pub room_key: String,
    pub thumb_interval_s: u32,
    pub tcp_port: u16,
    pub udp_port: u16,
    pub ai_provider: String,
    pub ai_model: String,
    pub ai_api_key: String,
    pub teacher_account: String,
    pub auth_enabled: bool,
    #[serde(default = "default_admin_pw")]
    pub admin_password: String,
    #[serde(default = "default_auto_remove_offline")]
    pub auto_remove_offline: bool,
    #[serde(default)]
    pub extra_scan_subnets: String,
    #[serde(default)]
    pub education_level: EducationLevel,
    #[serde(default)]
    pub school_name: String,
}

#[derive(Clone, Debug)]
pub struct ExamState {
    pub title: String,
    pub duration_min: u32,
    pub file_odd: String,
    pub file_even: String,
    pub dest_subfolder: String,
    pub open_exam_after: bool,
    pub collect_subfolder: String,
    pub block_browsers: bool,
    pub block_usb: bool,
    pub mute_audio: bool,
    pub auto_collect_and_lock: bool,
    pub active: bool,
    pub remaining_s: f32,
    pub last_sync_sec: u32,
}

#[derive(Clone, Debug)]
pub struct RoomFurniture {
    pub board_pos: egui::Pos2,
    pub teacher_pos: egui::Pos2,
    pub door_pos: egui::Pos2,
}

#[derive(Clone, Debug)]
pub struct ViewOptions {
    pub thumb_width: f32,
    pub show_apps: bool,
    pub show_student: bool,
    pub hover_zoom: bool,
    pub compact_grid: bool,
    pub dark_grid: bool,
    pub sort_by: SortBy,
    pub filter: StationFilter,
    pub map_cols: usize,
    pub map_zoom: f32,
    pub map_fit_all: bool,
}

#[derive(Clone, Debug)]
pub struct DeployJobStatus {
    pub time: String,
    pub station_id: String,
    pub station_name: String,
    pub app_name: String,
    pub state: String,
    pub done: bool,
    pub ok: bool,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub is_error: bool,
    pub created_at: f64,
}

pub struct AppState {
    pub active_tab: MainTab,
    pub room_view: RoomView,
    pub active_game: ActiveGame,
    pub tech_group: TechGroup,
    pub settings_group: SettingsGroup,

    pub stations: Vec<Workstation>,
    pub selected: HashSet<String>,
    pub furniture: RoomFurniture,
    pub view_opts: ViewOptions,

    // Classes & Picker
    pub classes: Vec<ClassRoster>,
    pub active_class_idx: usize,
    pub picker_spinning: bool,
    pub picker_spin_timer: f32,
    pub picker_display: String,
    pub picker_picked_idx: Option<usize>,
    pub picker_no_repeat: bool,
    pub picker_show_on_stations: bool,
    pub picker_count: usize,
    pub picker_search: String,
    pub new_class_name: String,
    pub new_students_bulk: String,
    pub add_student_single: String,
    pub add_students_existing_bulk: String,
    pub show_bulk_add_existing: bool,
    pub show_bulk_import_modal: bool,
    pub bulk_import_text: String,
    pub bulk_import_default_class: String,
    pub bulk_import_with_scores: bool,
    pub bulk_import_replace_existing: bool,
    pub class_import_file: String,
    pub new_score_col_name: String,
    pub custom_score_input: f32,

    // Broadcast & Teaching
    pub broadcasting: bool,
    pub broadcast_source: String,
    pub broadcast_student_id: Option<String>,
    pub broadcast_monitor: usize,
    pub broadcast_quality: usize,
    pub broadcast_lock_input: bool,
    pub laser_on: bool,
    pub msg_title: String,
    pub msg_text: String,

    // Web & App Control
    pub control_station_idx: usize,
    pub kill_exe_input: String,
    pub block_apps_text: String,
    pub block_sites_text: String,
    pub open_prog_input: String,
    pub open_args_input: String,
    pub app_history: Vec<AppHistoryEntry>,
    pub hist_search: String,
    pub quick_launch_items: Vec<QuickLaunchItem>,
    pub ql_new_name: String,
    pub ql_new_prog: String,

    // Files
    pub teacher_dir: std::path::PathBuf,
    pub student_dir_idx: usize,
    pub student_subpath: String,
    pub push_file_name: String,
    pub push_dest_base: usize,
    pub push_subfolder: String,
    pub push_open_after: bool,
    pub new_remote_folder_name: String,
    pub collect_subfolder: String,
    pub submissions: Vec<SubmissionEntry>,

    // Quiz & Poll
    pub quizzes: Vec<QuizSet>,
    pub selected_quiz_idx: usize,
    pub quiz_search: String,
    pub live_quiz: LiveQuizState,
    pub show_ai_quiz_modal: bool,
    pub ai_subj: String,
    pub ai_grade: String,
    pub ai_lesson: String,
    pub ai_count: usize,
    pub ai_source_text: String,
    pub ai_source_file: String,
    pub quiz_import_path: String,
    pub exam: ExamState,
    pub show_poll_modal: bool,
    pub poll_question: String,
    pub poll_options: [String; 4],
    pub poll_votes: [u32; 4],
    pub poll_active: bool,

    // Games
    pub game_grade_banks: Vec<GradeGameBank>,
    pub active_game_grade: String,
    pub auto_grade_by_class: bool,
    pub show_all_level_grades: bool,
    pub new_game_grade_input: String,
    pub game_questions: Vec<QuizQuestion>,
    pub game_title_input: String,
    pub show_game_q_editor: bool,
    pub new_gq_text: String,
    pub new_gq_opts: [String; 4],
    pub new_gq_correct: usize,
    pub show_bulk_gq_box: bool,
    pub bulk_gq_text: String,
    pub copy_from_quiz_idx: usize,
    pub show_puzzle_editor: bool,
    pub puzzle: PuzzleState,
    pub race: RaceState,
    pub space_race: RaceState,
    pub ocean_race: RaceState,
    pub jungle_race: RaceState,
    pub dragon_race: RaceState,
    pub golden_bell: GoldenBellState,
    pub fansipan: FansipanState,
    pub custom_games: Vec<CustomGame>,
    pub new_game_name: String,
    pub new_game_note: String,
    pub new_game_url: String,

    // Group Task
    pub task_title: String,
    pub task_prompt: String,
    pub task_link: String,
    pub task_active: bool,
    pub task_submissions: Vec<GroupSubmission>,
    pub projected_group_idx: Option<usize>,

    // Technician
    pub tech_station_idx: usize,
    pub inst_file: String,
    pub inst_queue: Vec<String>,
    pub inst_mode: usize,
    pub inst_args: String,
    pub inst_filter: String,
    pub deploy_logs: Vec<DeployJobStatus>,
    pub uninst_name: String,
    pub cmd_input: String,
    pub cmd_output: String,
    pub tech_ai_advice: String,
    pub repair_logs: Vec<RepairLogEntry>,
    pub rep_station: String,
    pub rep_kind: String,
    pub rep_summary: String,

    // Events & Help Drawer
    pub show_events_panel: bool,
    pub events: Vec<HelpEvent>,
    pub chat_reply_input: String,
    pub chat_target_station: String,

    // Settings & Policies
    pub settings: RoomSettings,
    pub policy: PolicySettings,
    pub backups: Vec<(String, String)>,

    // Modals & Overlays
    pub remote_control_station: Option<String>,
    pub rc_allow_control: bool,
    pub rc_quality: usize,
    pub rc_show_files: bool,
    pub rc_show_pip_cam: bool,
    pub camera_watch_station: Option<String>,
    pub cam_selected_idx: u8,
    pub cam_hd_quality: usize,
    pub cam_wall_quality: usize,
    pub cam_wall_paused: bool,
    pub show_quick_launch_modal: bool,
    pub show_view_settings_modal: bool,
    pub show_help_modal: bool,
    pub help_topic_idx: usize,
    pub show_about_modal: bool,
    pub show_update_modal: bool,
    pub show_license_modal: bool,
    pub license_state: qlpm_common::license::LicenseState,
    pub license_key_input: String,
    pub license_feedback: Option<(String, bool)>,
    pub last_license_check_clock: f64,
    pub rename_modal: Option<(String, String, String)>, // (station_id, name, student)
    pub seat_assign_modal: Option<(String, usize)>,   // (station_id, seat_idx)

    // LAN server status & real-time state
    pub lan_status: String,
    pub lan_listening: bool,
    pub local_ip: String,
    pub lan_only_mode: bool,
    pub real_connected_count: usize,
    pub pending_lan_cmds: Vec<(Vec<String>, ToAgent, Vec<u8>)>,
    pub live_screens: HashMap<String, egui::TextureHandle>,
    pub remote_screens: HashMap<String, egui::TextureHandle>,
    pub active_rc_stream: Option<(String, usize)>,
    pub camera_screens: HashMap<String, egui::TextureHandle>,
    pub camera_jpegs: HashMap<String, Vec<u8>>,
    pub station_cameras: HashMap<String, Vec<String>>,
    pub camera_errors: HashMap<String, String>,
    pub active_cam_streams: HashMap<String, (u8, u32, u8, u8)>,
    pub agent_proto_revs: HashMap<String, u32>,
    pub agent_versions: HashMap<String, String>,
    pub rejected_auth_logs: Vec<(String, String, String)>, // (giờ, tên máy, IP)
    pub pending_picked_installers: std::sync::Arc<std::sync::Mutex<Option<Vec<String>>>>,
    pub picking_installers: bool,
    pub report_cfg: crate::reports::ActivityReportConfig,
    pub report_rt: crate::reports::ReportRuntimeState,
    pub exam_web: crate::exam_server::ExamServerHandle,
    pub quiz_sub_mode: usize,
    pub lan_exam_selected_id: String,
    pub lan_exam_period: String,
    pub lan_exam_block_usb: bool,
    pub lan_exam_import_dur: u32,
    pub lan_exam_auto_tx: bool,
    pub lan_exam_tx_col: usize, // 0 = Tự động cột TX trống, 1 = TX 1, 2 = TX 2, 3 = TX 3...
    pub lan_exam_right_tab: usize, // 0 = Bài nộp trực tiếp, 1 = Xem trước đề & Đáp án
    pub lan_exam_also_quiz_bank: bool,
    pub synced_lan_sub_ids: HashSet<String>,
    pub last_exam_store_ver: u64,
    pub hide_seated_in_sidebar: bool,
    pub seat_modal_only_unseated: bool,
    pub remote_dir_entries: HashMap<String, Vec<DirEntry>>,
    pub known_profiles: HashMap<String, SavedStationProfile>,
    /// Thời điểm (sim_clock) máy trạm tạm mất kết nối — giữ ân hạn 18s để chống văng khỏi phòng khi chớp mạng LAN.
    pub offline_since: HashMap<String, f64>,
    pub exec_seq: u64,
    pub synced_map_sig: (usize, String, usize, usize, usize, bool),
    pub dirty_save: bool,

    // Toasts
    pub toasts: Vec<Toast>,
    pub sim_clock: f64,
}

impl AppState {
    pub fn new(local_ip: String, lan_listening: bool, lan_status: String) -> Self {
        let classes = Self::default_classes();
        let stations = Self::default_stations(classes.first());
        let quizzes = Self::default_quizzes();
        let app_history = Self::default_history();
        let submissions = Self::default_submissions();
        let events = Self::default_events();
        let repair_logs = Self::default_repairs();
        let task_submissions = Self::default_task_subs();

        let grade_banks = Self::default_grade_game_banks();
        let init_questions = grade_banks
            .first()
            .map(|b| b.questions.clone())
            .unwrap_or_else(Self::default_game_questions);
        let init_game_title = grade_banks
            .first()
            .map(|b| b.title.clone())
            .unwrap_or_else(|| "Đường đua Tin học — Khối 6".to_string());
        let mut init_puzzle = Self::default_puzzle();
        if let Some(b0) = grade_banks.first() {
            if !b0.puzzle_tiles.is_empty() {
                init_puzzle.topic = b0.puzzle_topic.clone();
                init_puzzle.keyword = b0.puzzle_keyword.clone();
                init_puzzle.tiles = b0.puzzle_tiles.clone();
            }
        }

        let teacher_dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));

        Self {
            active_tab: MainTab::Room,
            room_view: RoomView::Grid,
            active_game: ActiveGame::Catalog,
            tech_group: TechGroup::Diag,
            settings_group: SettingsGroup::Room,
            stations,
            selected: HashSet::new(),
            furniture: RoomFurniture {
                board_pos: egui::pos2(260.0, 14.0),
                teacher_pos: egui::pos2(400.0, 62.0),
                door_pos: egui::pos2(16.0, 64.0),
            },
            view_opts: ViewOptions {
                thumb_width: 224.0,
                show_apps: true,
                show_student: true,
                hover_zoom: false,
                compact_grid: false,
                dark_grid: false,
                sort_by: SortBy::Num,
                filter: StationFilter::All,
                map_cols: 6,
                map_zoom: 1.0,
                map_fit_all: true,
            },
            classes,
            active_class_idx: 0,
            picker_spinning: false,
            picker_spin_timer: 0.0,
            picker_display: "?".to_string(),
            picker_picked_idx: None,
            picker_no_repeat: true,
            picker_show_on_stations: true,
            picker_count: 1,
            picker_search: String::new(),
            new_class_name: String::new(),
            new_students_bulk: String::new(),
            add_student_single: String::new(),
            add_students_existing_bulk: String::new(),
            show_bulk_add_existing: false,
            show_bulk_import_modal: false,
            bulk_import_text: String::new(),
            bulk_import_default_class: String::new(),
            bulk_import_with_scores: false,
            bulk_import_replace_existing: false,
            class_import_file: String::new(),
            new_score_col_name: String::new(),
            custom_score_input: 8.5,
            broadcasting: false,
            broadcast_source: "Màn hình giáo viên".to_string(),
            broadcast_student_id: None,
            broadcast_monitor: 0,
            broadcast_quality: 0,
            broadcast_lock_input: true,
            laser_on: false,
            msg_title: String::new(),
            msg_text: String::new(),
            control_station_idx: 0,
            kill_exe_input: String::new(),
            block_apps_text: "zalo.exe\nsteam.exe\nrobloxplayerbeta.exe".to_string(),
            block_sites_text: "facebook.com\ntiktok.com\ngamevui.vn".to_string(),
            open_prog_input: String::new(),
            open_args_input: String::new(),
            app_history,
            hist_search: String::new(),
            quick_launch_items: vec![
                QuickLaunchItem { name: "Word".into(), prog: "winword".into(), args: "".into() },
                QuickLaunchItem { name: "Excel".into(), prog: "excel".into(), args: "".into() },
                QuickLaunchItem { name: "PowerPoint".into(), prog: "powerpnt".into(), args: "".into() },
                QuickLaunchItem { name: "Paint".into(), prog: "mspaint".into(), args: "".into() },
                QuickLaunchItem { name: "Google".into(), prog: "https://www.google.com".into(), args: "".into() },
            ],
            ql_new_name: String::new(),
            ql_new_prog: String::new(),
            teacher_dir,
            student_dir_idx: 0,
            student_subpath: r"Desktop\BaiTapNhan".to_string(),
            push_file_name: "BaiTap_ThucHanh_TinHoc.docx".to_string(),
            push_dest_base: 0,
            push_subfolder: "BaiTapNhan".to_string(),
            push_open_after: false,
            new_remote_folder_name: String::new(),
            collect_subfolder: "NopBai".to_string(),
            submissions,
            quizzes,
            selected_quiz_idx: 0,
            quiz_search: String::new(),
            live_quiz: LiveQuizState {
                active: false,
                finished: false,
                quiz_idx: 0,
                current_q: 0,
                time_left: 20.0,
                revealed: false,
                players: vec![],
            },
            show_ai_quiz_modal: false,
            ai_subj: "Tin học".into(),
            ai_grade: "Khối 7".into(),
            ai_lesson: "Mạng máy tính và Internet".into(),
            ai_count: 5,
            ai_source_text: String::new(),
            ai_source_file: String::new(),
            quiz_import_path: String::new(),
            exam: ExamState {
                title: "Kiểm tra thực hành Tin học 15 phút".into(),
                duration_min: 15,
                file_odd: String::new(),
                file_even: String::new(),
                dest_subfolder: "DeThi".into(),
                open_exam_after: true,
                collect_subfolder: "NopBai".into(),
                block_browsers: true,
                block_usb: true,
                mute_audio: true,
                auto_collect_and_lock: true,
                active: false,
                remaining_s: 0.0,
                last_sync_sec: 0,
            },
            show_poll_modal: false,
            poll_question: "Các em đã hoàn thành bài thực hành số 1 chưa?".into(),
            poll_options: [
                "Đã xong hoàn toàn".into(),
                "Đang hoàn thiện".into(),
                "Cần thầy/cô hướng dẫn thêm".into(),
                "Chưa bắt đầu".into(),
            ],
            poll_votes: [8, 4, 2, 0],
            poll_active: false,
            game_grade_banks: grade_banks,
            active_game_grade: "Khối 6".into(),
            auto_grade_by_class: true,
            show_all_level_grades: false,
            new_game_grade_input: String::new(),
            game_questions: init_questions,
            game_title_input: init_game_title,
            show_game_q_editor: false,
            new_gq_text: String::new(),
            new_gq_opts: [String::new(), String::new(), String::new(), String::new()],
            new_gq_correct: 0,
            show_bulk_gq_box: false,
            bulk_gq_text: String::new(),
            copy_from_quiz_idx: 0,
            show_puzzle_editor: false,
            puzzle: init_puzzle,
            race: Self::default_race(),
            space_race: Self::default_race(),
            ocean_race: Self::default_race(),
            jungle_race: Self::default_race(),
            dragon_race: Self::default_race(),
            golden_bell: GoldenBellState {
                running: false,
                question_active: false,
                revealed: false,
                mode: 0,
                question_idx: 0,
                time_left: 20.0,
                survivors: vec![],
            },
            fansipan: FansipanState {
                running: false,
                finished: false,
                elapsed: 0.0,
                total_stages: 6,
                climbers: vec![],
            },
            custom_games: vec![
                CustomGame { icon: "G".into(), name: "Ôn tập từ vựng Tin học".into(), note: "Tin học 7".into(), url: "https://wordwall.net".into() },
                CustomGame { icon: "L".into(), name: "Mô phỏng mạch điện PhET".into(), note: "KHTN 8".into(), url: "https://phet.colorado.edu".into() },
            ],
            new_game_name: String::new(),
            new_game_note: String::new(),
            new_game_url: String::new(),
            task_title: "Tìm hiểu các thành phần cơ bản của máy tính".into(),
            task_prompt: "Các nhóm thảo luận, liệt kê thiết bị vào/ra và vẽ sơ đồ khối minh họa rồi nộp bài.".into(),
            task_link: String::new(),
            task_active: false,
            task_submissions,
            projected_group_idx: None,
            tech_station_idx: 0,
            inst_file: String::new(),
            inst_queue: Vec::new(),
            inst_mode: 0,
            inst_args: "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART".into(),
            inst_filter: String::new(),
            deploy_logs: Vec::new(),
            uninst_name: String::new(),
            cmd_input: "ipconfig".into(),
            cmd_output: "[MÁY 01] IPv4 Address: 192.168.1.101 | Subnet: 255.255.255.0 | Gateway: 192.168.1.1\n".into(),
            tech_ai_advice: String::new(),
            repair_logs,
            rep_station: "MÁY 05".into(),
            rep_kind: "Bảo trì / vệ sinh".into(),
            rep_summary: String::new(),
            show_events_panel: false,
            events,
            chat_reply_input: String::new(),
            chat_target_station: "ALL".into(),
            settings: RoomSettings {
                room_name: "Phòng máy 1".into(),
                room_key: "phongmay".into(),
                thumb_interval_s: 2,
                tcp_port: 8686,
                udp_port: 45454,
                ai_provider: "gemini".into(),
                ai_model: "gemini-flash-lite-latest".into(),
                ai_api_key: String::new(),
                teacher_account: "giaovien".into(),
                auth_enabled: false,
                admin_password: "123456".into(),
                auto_remove_offline: true,
                extra_scan_subnets: String::new(),
                education_level: EducationLevel::Thcs,
                school_name: String::new(),
            },
            policy: PolicySettings {
                block_install: true,
                block_cp: false,
                block_wall: false,
                lock_icons: false,
                block_taskmgr: false,
                block_devmgr: false,
                no_sleep: true,
                activity_alert_on: true,
                click_threshold_5s: 40,
                key_threshold_5s: 90,
            },
            backups: vec![
                ("2026-11-24 07:30".into(), "backup_20261124_0730.zip (1.4 MB)".into()),
                ("2026-11-23 16:45".into(), "backup_20261123_1645.zip (1.3 MB)".into()),
                ("2026-11-22 17:00".into(), "backup_20261122_1700.zip (1.3 MB)".into()),
            ],
            remote_control_station: None,
            rc_allow_control: true,
            rc_quality: 1,
            rc_show_files: false,
            rc_show_pip_cam: false,
            camera_watch_station: None,
            cam_selected_idx: 0,
            cam_hd_quality: 1,
            cam_wall_quality: 1,
            cam_wall_paused: false,
            show_quick_launch_modal: false,
            show_view_settings_modal: false,
            show_help_modal: false,
            help_topic_idx: 0,
            show_about_modal: false,
            show_update_modal: false,
            show_license_modal: false,
            license_state: qlpm_common::license::load_saved_license(),
            license_key_input: String::new(),
            license_feedback: None,
            last_license_check_clock: 0.0,
            rename_modal: None,
            seat_assign_modal: None,
            lan_status,
            lan_listening,
            local_ip,
            lan_only_mode: true,
            real_connected_count: 0,
            pending_lan_cmds: Vec::new(),
            live_screens: HashMap::new(),
            remote_screens: HashMap::new(),
            active_rc_stream: None,
            camera_screens: HashMap::new(),
            camera_jpegs: HashMap::new(),
            station_cameras: HashMap::new(),
            camera_errors: HashMap::new(),
            active_cam_streams: HashMap::new(),
            agent_proto_revs: HashMap::new(),
            agent_versions: HashMap::new(),
            rejected_auth_logs: Vec::new(),
            pending_picked_installers: std::sync::Arc::new(std::sync::Mutex::new(None)),
            picking_installers: false,
            report_cfg: crate::reports::ActivityReportConfig::default(),
            report_rt: crate::reports::ReportRuntimeState::new(),
            exam_web: crate::exam_server::start_exam_server(8688),
            quiz_sub_mode: 0,
            lan_exam_selected_id: String::new(),
            lan_exam_period: "Tiết 1".into(),
            lan_exam_block_usb: true,
            lan_exam_import_dur: 15,
            lan_exam_auto_tx: true,
            lan_exam_tx_col: 0,
            lan_exam_right_tab: 0,
            lan_exam_also_quiz_bank: true,
            synced_lan_sub_ids: HashSet::new(),
            last_exam_store_ver: 0,
            hide_seated_in_sidebar: false,
            seat_modal_only_unseated: true,
            remote_dir_entries: HashMap::new(),
            known_profiles: HashMap::new(),
            offline_since: HashMap::new(),
            exec_seq: 1,
            synced_map_sig: (usize::MAX, String::new(), 0, 0, 0, true),
            dirty_save: false,
            toasts: vec![],
            sim_clock: 0.0,
        }
    }

    /// Tính đường dẫn thư mục nhận thực tế trên máy học sinh (hỗ trợ Desktop, ổ đĩa D:\, E:\, Documents hoặc đường dẫn tùy ý).
    pub fn effective_push_dest(&self) -> String {
        let raw = self.push_subfolder.trim().trim_matches('"').replace('/', "\\");
        let b = raw.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            return raw;
        }
        let low = raw.to_lowercase();
        if low == "desktop"
            || low.starts_with("desktop\\")
            || low == "documents"
            || low.starts_with("documents\\")
            || low == "downloads"
            || low.starts_with("downloads\\")
        {
            return raw;
        }
        let sub = raw.trim_matches('\\');
        match self.push_dest_base {
            1 => {
                if sub.is_empty() {
                    "D:\\".into()
                } else {
                    format!("D:\\{sub}")
                }
            }
            2 => {
                if sub.is_empty() {
                    "E:\\".into()
                } else {
                    format!("E:\\{sub}")
                }
            }
            3 => {
                if sub.is_empty() {
                    "Documents".into()
                } else {
                    format!("Documents\\{sub}")
                }
            }
            4 => {
                if sub.is_empty() {
                    "D:\\BaiTap".into()
                } else {
                    raw
                }
            }
            _ => {
                if sub.is_empty() {
                    "Desktop".into()
                } else {
                    format!("Desktop\\{sub}")
                }
            }
        }
    }

    pub fn dispatch_cmd(&mut self, station_ids: Vec<String>, cmd: ToAgent) {
        self.pending_lan_cmds.push((station_ids, cmd, Vec::new()));
    }

    pub fn dispatch_cmd_bin(&mut self, station_ids: Vec<String>, cmd: ToAgent, bin: Vec<u8>) {
        self.pending_lan_cmds.push((station_ids, cmd, bin));
    }

    pub fn dispatch_to_targets(&mut self, cmd: ToAgent) {
        let ids: Vec<String> = self
            .target_station_indices()
            .into_iter()
            .map(|i| self.stations[i].id.clone())
            .collect();
        self.dispatch_cmd(ids, cmd);
    }

    pub fn dispatch_to_targets_bin(&mut self, cmd: ToAgent, bin: Vec<u8>) {
        let ids: Vec<String> = self
            .target_station_indices()
            .into_iter()
            .map(|i| self.stations[i].id.clone())
            .collect();
        self.dispatch_cmd_bin(ids, cmd, bin);
    }

    pub fn mark_dirty(&mut self) {
        self.dirty_save = true;
    }

    /// Tự động đồng bộ điểm bài kiểm tra từ Phòng thi AI nội bộ LAN vào cột điểm Thường xuyên (TX) trong Sổ điểm.
    /// Trả về `(số_học_sinh_được_ghi_điểm, số_bài_nộp_đã_khớp)`.
    pub fn sync_lan_submissions_to_gradebook(
        &mut self,
        only_exam_id: Option<&str>,
        force_all: bool,
    ) -> (usize, usize) {
        if self.classes.is_empty() {
            return (0, 0);
        }
        let subs = self.exam_web.submission_summaries(only_exam_id);
        if subs.is_empty() {
            return (0, 0);
        }

        // Xây bản đồ tên máy -> danh sách tên học sinh hiện ngồi (để dự phòng đối khớp theo số máy)
        let mut station_seat_names: HashMap<String, Vec<String>> = HashMap::new();
        for st in &self.stations {
            if self.lan_only_mode && !st.is_real_lan {
                continue;
            }
            let names: Vec<String> = st
                .seats
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !names.is_empty() {
                station_seat_names.insert(st.name.to_lowercase(), names.clone());
                if st.num > 0 {
                    station_seat_names.insert(format!("may{:02}", st.num), names);
                }
            }
        }

        let mut recorded_students = 0usize;
        let mut matched_subs = 0usize;

        for sub in subs {
            if sub.id.is_empty() {
                continue;
            }
            if !force_all && self.synced_lan_sub_ids.contains(&sub.id) {
                continue;
            }

            // 1. Xác định danh sách lớp ưu tiên để tìm học sinh
            let mut candidate_classes: Vec<usize> = Vec::new();
            let sub_cls_low = sub.student_class.trim().to_lowercase();
            if !sub_cls_low.is_empty() {
                for (ci, c) in self.classes.iter().enumerate() {
                    let cn = c.name.trim().to_lowercase();
                    if cn == sub_cls_low || cn.contains(&sub_cls_low) || sub_cls_low.contains(&cn) {
                        candidate_classes.push(ci);
                    }
                }
            }
            if self.active_class_idx < self.classes.len() && !candidate_classes.contains(&self.active_class_idx) {
                candidate_classes.push(self.active_class_idx);
            }
            for ci in 0..self.classes.len() {
                if !candidate_classes.contains(&ci) {
                    candidate_classes.push(ci);
                }
            }

            // 2. Tách danh sách tên ứng viên từ bài nộp (hỗ trợ cả 2 HS ngồi chung 1 máy ngăn cách bởi dấu phẩy)
            let raw_names: Vec<String> = sub
                .student_name
                .split([',', ';', '/'])
                .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|s| !s.is_empty())
                .collect();

            let norm_comp = normalize_station_code(&sub.computer_number);
            let mut matched_targets: Vec<(usize, usize)> = Vec::new();

            'cls_search: for &ci in &candidate_classes {
                let cls = &self.classes[ci];
                // Ưu tiên khớp đúng Họ tên học sinh
                for rname in &raw_names {
                    let rlow = rname.to_lowercase();
                    if let Some(si) = cls
                        .students
                        .iter()
                        .position(|s| s.name.trim().to_lowercase() == rlow)
                    {
                        if !matched_targets.contains(&(ci, si)) {
                            matched_targets.push((ci, si));
                        }
                    }
                }
                if !matched_targets.is_empty() {
                    break 'cls_search;
                }

                // Dự phòng 1: khớp theo chỗ ngồi đang gán trên Sơ đồ máy (computer_number -> station.seats)
                let comp_key = norm_comp
                    .as_ref()
                    .map(|(_, c)| c.clone())
                    .unwrap_or_else(|| sub.computer_number.trim().to_lowercase());
                if !comp_key.is_empty() {
                    if let Some(seat_names) = station_seat_names.get(&comp_key) {
                        for sn in seat_names {
                            let slow = sn.to_lowercase();
                            if let Some(si) = cls
                                .students
                                .iter()
                                .position(|s| s.name.trim().to_lowercase() == slow)
                            {
                                if !matched_targets.contains(&(ci, si)) {
                                    matched_targets.push((ci, si));
                                }
                            }
                        }
                    }
                }
                if !matched_targets.is_empty() {
                    break 'cls_search;
                }

                // Dự phòng 2: khớp theo cột `assigned_station` nhập từ Excel
                if let Some((cnum, ref ccode)) = norm_comp {
                    for (si, st) in cls.students.iter().enumerate() {
                        if let Some((snum, ref scode)) = normalize_station_code(&st.assigned_station) {
                            if snum == cnum || scode.eq_ignore_ascii_case(ccode) {
                                matched_targets.push((ci, si));
                            }
                        }
                    }
                }
                if !matched_targets.is_empty() {
                    break 'cls_search;
                }
            }

            if matched_targets.is_empty() {
                continue;
            }

            let rounded = ((sub.score as f32).clamp(0.0, 10.0) * 10.0).round() / 10.0;
            let score_txt = format_score_cell(rounded);
            let tx_choice = self.lan_exam_tx_col;

            for (ci, si) in matched_targets {
                let cls = &mut self.classes[ci];
                cls.ensure_score_grid();
                let mut tx_indices: Vec<usize> = cls
                    .score_columns
                    .iter()
                    .enumerate()
                    .filter(|(_, col)| {
                        let cl = col.trim().to_lowercase();
                        cl.starts_with("tx") || cl.contains("thường xuyên") || cl.contains("đđg tx")
                    })
                    .map(|(idx, _)| idx)
                    .collect();
                if tx_indices.is_empty() {
                    cls.score_columns.insert(0, "TX 1".into());
                    for s in &mut cls.students {
                        s.score_cells.insert(0, String::new());
                    }
                    tx_indices.push(0);
                }

                let target_col = if tx_choice == 0 {
                    // Tự động chọn ô TX trống đầu tiên của học sinh này; nếu tất cả cột TX đều kín thì tự mở thêm TX mới
                    if let Some(&empty_ci) = tx_indices.iter().find(|&&cidx| {
                        cls.students[si]
                            .score_cells
                            .get(cidx)
                            .map(|v| v.trim().is_empty())
                            .unwrap_or(true)
                    }) {
                        empty_ci
                    } else {
                        let insert_at = tx_indices.last().copied().unwrap_or(0) + 1;
                        let new_tx_name = format!("TX {}", tx_indices.len() + 1);
                        cls.score_columns.insert(insert_at, new_tx_name);
                        for s in &mut cls.students {
                            s.score_cells.insert(insert_at, String::new());
                        }
                        insert_at
                    }
                } else {
                    let want_idx = tx_choice - 1;
                    while tx_indices.len() <= want_idx {
                        let insert_at = tx_indices.last().copied().unwrap_or(0) + 1;
                        let new_tx_name = format!("TX {}", tx_indices.len() + 1);
                        cls.score_columns.insert(insert_at, new_tx_name);
                        for s in &mut cls.students {
                            s.score_cells.insert(insert_at, String::new());
                        }
                        tx_indices.push(insert_at);
                    }
                    tx_indices[want_idx]
                };

                if let Some(cell) = cls.students[si].score_cells.get_mut(target_col) {
                    *cell = score_txt.clone();
                }
                cls.students[si].sync_scores_from_cells();
                recorded_students += 1;
            }

            self.synced_lan_sub_ids.insert(sub.id);
            matched_subs += 1;
        }

        if recorded_students > 0 {
            self.mark_dirty();
        }
        (recorded_students, matched_subs)
    }

    pub fn toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toasts.push(Toast {
            message: msg.into(),
            is_error,
            created_at: self.sim_clock,
        });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    pub fn visible_station_count(&self) -> usize {
        self.stations
            .iter()
            .filter(|s| !self.lan_only_mode || s.is_real_lan)
            .count()
    }

    pub fn target_station_indices(&self) -> Vec<usize> {
        if self.selected.is_empty() {
            self.stations
                .iter()
                .enumerate()
                .filter(|(_, s)| s.online && (!self.lan_only_mode || s.is_real_lan))
                .map(|(i, _)| i)
                .collect()
        } else {
            self.stations
                .iter()
                .enumerate()
                .filter(|(_, s)| self.selected.contains(&s.id) && (!self.lan_only_mode || s.is_real_lan))
                .map(|(i, _)| i)
                .collect()
        }
    }

    pub fn online_count(&self) -> usize {
        self.stations
            .iter()
            .filter(|s| s.online && (!self.lan_only_mode || s.is_real_lan))
            .count()
    }

    pub fn unread_events_count(&self) -> usize {
        self.events.iter().filter(|e| e.unread).count()
    }

    /// Tính tọa độ bàn chuẩn theo chỉ số thứ tự `slot` và số cột mỗi hàng `cols_per_row`.
    pub fn desk_slot_pos(slot: usize, cols_per_row: usize) -> (f32, f32) {
        let cols = cols_per_row.max(2);
        let row = slot / cols;
        let col = slot % cols;
        let aisle = if col >= cols / 2 { 60.0 } else { 0.0 };
        let x = 36.0 + col as f32 * (142.0 + 22.0) + aisle;
        let y = 144.0 + row as f32 * (116.0 + 24.0);
        (x, y)
    }

    pub fn auto_layout_map(&mut self) {
        let cols = self.view_opts.map_cols.max(2);
        let lan_only = self.lan_only_mode;
        // Giữ đúng vị trí ô lưới theo số máy (VD: may01 -> ô 0, may05 -> ô 4, may06 ngoại tuyến giữ trống ô 5, may07 -> ô 6)
        let mut used_slots: HashSet<usize> = HashSet::new();
        let mut real_fallback = 0usize;
        let mut demo_slot = 0usize;
        for st in &mut self.stations {
            if st.is_real_lan {
                let slot = if st.num > 0 {
                    let ideal = (st.num - 1) as usize;
                    if used_slots.insert(ideal) {
                        ideal
                    } else {
                        while used_slots.contains(&real_fallback) {
                            real_fallback += 1;
                        }
                        used_slots.insert(real_fallback);
                        real_fallback
                    }
                } else {
                    while used_slots.contains(&real_fallback) {
                        real_fallback += 1;
                    }
                    used_slots.insert(real_fallback);
                    real_fallback
                };
                let (x, y) = Self::desk_slot_pos(slot, cols);
                st.map_x = x;
                st.map_y = y;
            } else {
                let idx = if lan_only {
                    demo_slot
                } else {
                    while used_slots.contains(&demo_slot) {
                        demo_slot += 1;
                    }
                    used_slots.insert(demo_slot);
                    demo_slot
                };
                let (x, y) = Self::desk_slot_pos(idx, cols);
                st.map_x = x;
                st.map_y = y;
                demo_slot += 1;
            }
        }
        let total_w = 36.0 + (cols as f32) * (142.0 + 22.0) + 60.0;
        let center_x = (total_w * 0.5).max(320.0);
        self.furniture.board_pos = egui::pos2((center_x - 210.0).max(20.0), 14.0);
        self.furniture.teacher_pos = egui::pos2((center_x - 105.0).max(160.0), 62.0);
        self.furniture.door_pos = egui::pos2(16.0, 64.0);
        self.save_active_class_positions_only();
    }

    fn compute_map_sig(&self) -> (usize, String, usize, usize, usize, bool) {
        let vis = self.visible_station_count();
        if let Some(c) = self.classes.get(self.active_class_idx) {
            (
                self.active_class_idx,
                c.name.clone(),
                c.students.len(),
                c.seats_per_desk.max(1),
                vis,
                self.lan_only_mode,
            )
        } else {
            (usize::MAX, String::new(), 0, 2, vis, self.lan_only_mode)
        }
    }

    /// Lưu lại vị trí bàn của lớp đang chọn.
    pub fn save_active_class_positions_only(&mut self) {
        let lan_only = self.lan_only_mode;
        let Some(cls) = self.classes.get_mut(self.active_class_idx) else { return };
        for st in &self.stations {
            if lan_only && !st.is_real_lan {
                continue;
            }
            cls.station_positions.insert(st.id.clone(), (st.map_x, st.map_y));
        }
        self.dirty_save = true;
    }

    /// Lưu lại toàn bộ chỗ ngồi + vị trí bàn máy hiện tại vào hồ sơ riêng của lớp đang chọn.
    pub fn save_active_class_map_snapshot(&mut self) {
        let lan_only = self.lan_only_mode;
        let Some(cls) = self.classes.get_mut(self.active_class_idx) else { return };
        for st in &self.stations {
            if lan_only && !st.is_real_lan {
                continue;
            }
            cls.station_seats.insert(st.id.clone(), st.seats.clone());
            cls.station_positions.insert(st.id.clone(), (st.map_x, st.map_y));
        }
        self.dirty_save = true;
    }

    /// Áp dụng sơ đồ bàn máy & danh sách chỗ ngồi của lớp đang chọn lên toàn bộ các máy trạm
    /// (nếu lớp chưa từng xếp chỗ cho các máy này, tự động phân bổ học sinh của lớp vào các máy theo thứ tự MÁY 01, 02...).
    pub fn apply_active_class_to_map(&mut self, push_lan_identity: bool) {
        let lan_only = self.lan_only_mode;
        let mut vis_indices: Vec<usize> = self
            .stations
            .iter()
            .enumerate()
            .filter(|(_, s)| !lan_only || s.is_real_lan)
            .map(|(i, _)| i)
            .collect();
        vis_indices.sort_by(|&a, &b| {
            self.stations[a]
                .num
                .cmp(&self.stations[b].num)
                .then_with(|| self.stations[a].name.cmp(&self.stations[b].name))
        });

        if self.classes.is_empty() {
            for &idx in &vis_indices {
                self.stations[idx].seats = vec![String::new(); 2];
                if !self.stations[idx].is_real_lan {
                    self.stations[idx].student_name.clear();
                }
            }
            self.synced_map_sig = self.compute_map_sig();
            return;
        }

        if self.active_class_idx >= self.classes.len() {
            self.active_class_idx = 0;
        }

        let seats_per = self.classes[self.active_class_idx].seats_per_desk.max(1);
        let cleared_manually = self.classes[self.active_class_idx].seats_cleared_manually;
        let all_class_names: Vec<String> = self.classes[self.active_class_idx]
            .students
            .iter()
            .map(|s| s.name.clone())
            .collect();
        let valid_set: HashSet<String> = all_class_names.iter().cloned().collect();

        // Bước 1: Khôi phục tọa độ bàn (nếu lớp có lưu riêng) & các ghế đã gán trước đó của lớp này
        let mut already_seated: HashSet<String> = HashSet::new();
        let mut uninitialized_station_indices: Vec<usize> = Vec::new();

        for &idx in &vis_indices {
            let sid = self.stations[idx].id.clone();
            if let Some(&(px, py)) = self.classes[self.active_class_idx].station_positions.get(&sid) {
                self.stations[idx].map_x = px;
                self.stations[idx].map_y = py;
            }
            if let Some(saved_seats) = self.classes[self.active_class_idx].station_seats.get(&sid).cloned() {
                let mut row_seats = vec![String::new(); seats_per];
                for (si, name) in saved_seats.into_iter().take(seats_per).enumerate() {
                    if !name.is_empty() && valid_set.contains(&name) && !already_seated.contains(&name) {
                        already_seated.insert(name.clone());
                        row_seats[si] = name;
                    }
                }
                self.stations[idx].seats = row_seats;
            } else {
                self.stations[idx].seats = vec![String::new(); seats_per];
                uninitialized_station_indices.push(idx);
            }
        }

        // Bước 1B: Ưu tiên xếp các học sinh có sẵn mã máy (từ Excel `assigned_station`, VD may01, may07...)
        // vào đúng máy tương ứng nếu máy đó chưa có sơ đồ thủ công.
        let mut changed_save = false;
        let student_hints: Vec<(String, String)> = self.classes[self.active_class_idx]
            .students
            .iter()
            .filter(|s| !s.assigned_station.trim().is_empty())
            .map(|s| (s.name.clone(), s.assigned_station.clone()))
            .collect();
        if !cleared_manually && !student_hints.is_empty() {
            for (stu_name, raw_code) in &student_hints {
                if already_seated.contains(stu_name) {
                    continue;
                }
                let norm = normalize_station_code(raw_code);
                let matched_idx = vis_indices.iter().copied().find(|&idx| {
                    let st = &self.stations[idx];
                    if let Some((num, ref code)) = norm {
                        st.num == num || st.name.eq_ignore_ascii_case(code)
                    } else {
                        st.name.eq_ignore_ascii_case(raw_code.trim())
                    }
                });
                if let Some(idx) = matched_idx {
                    if let Some(slot) = self.stations[idx].seats.iter_mut().find(|s| s.is_empty()) {
                        *slot = stu_name.clone();
                        already_seated.insert(stu_name.clone());
                        let sid = self.stations[idx].id.clone();
                        let seats_clone = self.stations[idx].seats.clone();
                        self.classes[self.active_class_idx]
                            .station_seats
                            .insert(sid, seats_clone);
                        changed_save = true;
                    }
                }
            }
        }

        // Bước 2: Với các máy chưa có sơ đồ chỗ ngồi của lớp này (VD lần đầu chọn lớp hoặc có máy mới kết nối),
        // tự động xếp các học sinh còn lại của lớp vào các ghế còn trống theo thứ tự danh sách!
        if !cleared_manually && !uninitialized_station_indices.is_empty() {
            let unseated: Vec<String> = all_class_names
                .into_iter()
                .filter(|n| !already_seated.contains(n))
                .collect();
            let mut cursor = 0usize;
            for idx in uninitialized_station_indices {
                for slot in 0..seats_per {
                    if self.stations[idx].seats[slot].is_empty() && cursor < unseated.len() {
                        self.stations[idx].seats[slot] = unseated[cursor].clone();
                        cursor += 1;
                    }
                }
                let sid = self.stations[idx].id.clone();
                let seats_clone = self.stations[idx].seats.clone();
                self.classes[self.active_class_idx]
                    .station_seats
                    .insert(sid, seats_clone);
                changed_save = true;
            }
        }

        // Bước 3: Cập nhật tên hiển thị dưới màn hình từng máy & đồng bộ xuống máy trạm LAN nếu cần
        let mut lan_updates: Vec<(String, String, String)> = Vec::new();
        for &idx in &vis_indices {
            let joined = self.stations[idx]
                .seats
                .iter()
                .filter(|s| !s.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            if self.stations[idx].student_name != joined {
                self.stations[idx].student_name = joined.clone();
                if push_lan_identity && self.stations[idx].is_real_lan && self.stations[idx].online {
                    lan_updates.push((
                        self.stations[idx].id.clone(),
                        self.stations[idx].name.clone(),
                        joined,
                    ));
                }
            } else if push_lan_identity && self.stations[idx].is_real_lan && self.stations[idx].online {
                lan_updates.push((
                    self.stations[idx].id.clone(),
                    self.stations[idx].name.clone(),
                    joined,
                ));
            }
        }

        for (id, sname, stuname) in lan_updates {
            self.dispatch_cmd(
                vec![id],
                ToAgent::SetIdentity {
                    station_name: sname,
                    student_name: stuname,
                },
            );
        }

        if changed_save {
            self.dirty_save = true;
        }
        self.synced_map_sig = self.compute_map_sig();
    }

    /// Chuyển sang lớp học khác: tự lưu sơ đồ lớp cũ, nạp ngay sơ đồ + học sinh của lớp mới và tự động chuyển Bộ câu hỏi trò chơi đúng Khối lớp đó!
    pub fn switch_active_class(&mut self, new_idx: usize) {
        if new_idx >= self.classes.len() {
            return;
        }
        if new_idx != self.active_class_idx {
            self.save_active_class_map_snapshot();
            self.active_class_idx = new_idx;
            self.picker_picked_idx = None;
            self.picker_display = "?".into();
            self.apply_active_class_to_map(true);
            let cname = self.classes[new_idx].name.clone();
            let cnt = self.classes[new_idx].students.len();
            self.sync_game_grade_for_active_class();
            let gname = self.active_game_grade.clone();
            self.mark_dirty();
            self.toast(
                format!("Đã chuyển sang {cname} ({cnt} HS) · Bộ câu hỏi trò chơi: {gname}!"),
                false,
            );
        } else {
            self.sync_game_grade_for_active_class();
        }
    }

    /// Tự động nhận diện tên Khối / Năm học từ tên lớp cho mọi cấp học:
    /// - Tiểu học / THCS / THPT: "Lớp 3A", "6E", "10A1", "12/3" -> "Khối 3", "Khối 6", "Khối 10", "Khối 12"
    /// - Đại học / Cao đẳng / Trung tâm: "Năm 1", "Nam 2", "SV3", "MOS-01", "IC3" -> "Năm 1".."Năm 4", "Chứng chỉ CNTT"
    pub fn extract_grade_label(class_name: &str) -> Option<String> {
        let low = class_name.to_lowercase();
        if low.contains("mos") || low.contains("ic3") || low.contains("chứng chỉ") || low.contains("chung chi") || low.contains("udcntt") {
            return Some("Chứng chỉ CNTT".to_string());
        }
        let is_uni_year = low.contains("năm") || low.contains("nam ") || low.starts_with("nam") || low.contains("đh") || low.contains("dh") || low.contains("sv") || low.contains("year");
        let mut digits = String::new();
        for ch in class_name.chars() {
            if ch.is_ascii_digit() {
                digits.push(ch);
            } else if !digits.is_empty() {
                break;
            }
        }
        if let Ok(n) = digits.parse::<u32>() {
            if is_uni_year && (1..=4).contains(&n) {
                return Some(format!("Năm {n}"));
            }
            if (1..=12).contains(&n) {
                return Some(format!("Khối {n}"));
            }
        }
        None
    }

    /// Bổ sung đầy đủ các bộ câu hỏi mẫu chuẩn cho cấp học đã chọn (KHÔNG ghi đè hay xóa bộ giáo viên đã tự soạn).
    pub fn ensure_grade_banks_for_level(&mut self, level: EducationLevel) {
        for def_bank in Self::default_grade_game_banks_for_level(level) {
            if !self.game_grade_banks.iter().any(|b| b.grade_key == def_bank.grade_key) {
                self.game_grade_banks.push(def_bank);
            }
        }
    }

    /// Chuyển đổi Cấp học sử dụng (Tiểu học, THCS, THPT, Đại học/Trung tâm, Liên cấp).
    pub fn apply_education_level(&mut self, level: EducationLevel) {
        self.save_working_game_to_active_bank();
        self.settings.education_level = level;
        self.ensure_grade_banks_for_level(level);
        if !level.matches_grade_filter(&self.active_game_grade) {
            let target = level.default_grade().to_string();
            self.switch_game_grade(&target);
        }
        self.ai_grade = level.default_grade().to_string();
        self.dirty_save = true;
    }

    /// Ghi dữ liệu câu hỏi & mảnh ghép đang mở vào ngân hàng của Khối / Lớp hiện tại (`active_game_grade`).
    pub fn save_working_game_to_active_bank(&mut self) {
        let key = if self.active_game_grade.trim().is_empty() {
            self.settings.education_level.default_grade().to_string()
        } else {
            self.active_game_grade.trim().to_string()
        };
        let clean_tiles: Vec<PuzzleTile> = self
            .puzzle
            .tiles
            .iter()
            .map(|t| {
                let mut c = t.clone();
                c.opened = false;
                c.wrong = false;
                c
            })
            .collect();
        if let Some(b) = self.game_grade_banks.iter_mut().find(|b| b.grade_key == key) {
            b.title = self.game_title_input.clone();
            b.questions = self.game_questions.clone();
            b.puzzle_topic = self.puzzle.topic.clone();
            b.puzzle_keyword = self.puzzle.keyword.clone();
            b.puzzle_tiles = clean_tiles;
        } else {
            self.game_grade_banks.push(GradeGameBank {
                grade_key: key.clone(),
                title: self.game_title_input.clone(),
                questions: self.game_questions.clone(),
                puzzle_topic: self.puzzle.topic.clone(),
                puzzle_keyword: self.puzzle.keyword.clone(),
                puzzle_tiles: clean_tiles,
            });
        }
    }

    /// Bản chụp không thay đổi trạng thái dùng cho `persistence::save_state`.
    pub fn snapshot_grade_banks(&self) -> Vec<GradeGameBank> {
        let mut banks = self.game_grade_banks.clone();
        let key = if self.active_game_grade.trim().is_empty() {
            self.settings.education_level.default_grade().to_string()
        } else {
            self.active_game_grade.trim().to_string()
        };
        let clean_tiles: Vec<PuzzleTile> = self
            .puzzle
            .tiles
            .iter()
            .map(|t| {
                let mut c = t.clone();
                c.opened = false;
                c.wrong = false;
                c
            })
            .collect();
        if let Some(b) = banks.iter_mut().find(|b| b.grade_key == key) {
            b.title = self.game_title_input.clone();
            b.questions = self.game_questions.clone();
            b.puzzle_topic = self.puzzle.topic.clone();
            b.puzzle_keyword = self.puzzle.keyword.clone();
            b.puzzle_tiles = clean_tiles;
        } else {
            banks.push(GradeGameBank {
                grade_key: key,
                title: self.game_title_input.clone(),
                questions: self.game_questions.clone(),
                puzzle_topic: self.puzzle.topic.clone(),
                puzzle_keyword: self.puzzle.keyword.clone(),
                puzzle_tiles: clean_tiles,
            });
        }
        banks
    }

    /// Chuyển sang Bộ câu hỏi của một Khối / Lớp khác (lưu bộ cũ trước khi nạp bộ mới).
    pub fn switch_game_grade(&mut self, target_grade: &str) {
        let target = target_grade.trim();
        if target.is_empty() {
            return;
        }
        self.save_working_game_to_active_bank();
        if !self.game_grade_banks.iter().any(|b| b.grade_key == target) {
            self.game_grade_banks.push(GradeGameBank {
                grade_key: target.to_string(),
                title: format!("Trò chơi Tin học — {target}"),
                questions: Self::default_game_questions(),
                puzzle_topic: format!("Từ khóa Tin học — {target}"),
                puzzle_keyword: "MAY TINH".into(),
                puzzle_tiles: Self::default_puzzle().tiles,
            });
        }
        self.active_game_grade = target.to_string();
        if let Some(b) = self.game_grade_banks.iter().find(|b| b.grade_key == target).cloned() {
            self.game_title_input = b.title;
            self.game_questions = b.questions;
            if !b.puzzle_tiles.is_empty() {
                self.puzzle.topic = b.puzzle_topic;
                self.puzzle.keyword = b.puzzle_keyword;
                self.puzzle.tiles = b.puzzle_tiles;
                self.puzzle.active_tile = None;
                self.puzzle.solved = false;
            }
        }
        self.dirty_save = true;
    }

    /// Tự động đồng bộ Bộ câu hỏi trò chơi theo Lớp đang dạy (ưu tiên bộ riêng của lớp đó nếu giáo viên đã tạo, nếu không lấy theo Khối 6/7/8/9).
    pub fn sync_game_grade_for_active_class(&mut self) {
        if !self.auto_grade_by_class {
            return;
        }
        let Some(cname) = self.classes.get(self.active_class_idx).map(|c| c.name.trim().to_string()) else {
            return;
        };
        if cname.is_empty() {
            return;
        }
        let custom_cls_key = format!("Riêng {cname}");
        if self.game_grade_banks.iter().any(|b| b.grade_key.eq_ignore_ascii_case(&custom_cls_key)) {
            if self.active_game_grade != custom_cls_key {
                self.switch_game_grade(&custom_cls_key);
            }
            return;
        }
        if self.game_grade_banks.iter().any(|b| b.grade_key.eq_ignore_ascii_case(&cname)) {
            if self.active_game_grade != cname {
                self.switch_game_grade(&cname);
            }
            return;
        }
        if let Some(grade_lbl) = Self::extract_grade_label(&cname) {
            if self.active_game_grade != grade_lbl {
                self.switch_game_grade(&grade_lbl);
            }
        }
    }

    /// Tự động đồng bộ mỗi khung hình nếu danh sách lớp, chế độ LAN hoặc số máy kết nối thay đổi.
    pub fn ensure_map_synced_with_class(&mut self) {
        let cur = self.compute_map_sig();
        if cur != self.synced_map_sig {
            self.apply_active_class_to_map(true);
            self.sync_game_grade_for_active_class();
        }
    }

    fn default_classes() -> Vec<ClassRoster> {
        // Mặc định để trống hoàn toàn để giáo viên tự tạo lớp và danh sách học sinh thực tế
        Vec::new()
    }

    fn default_stations(cls: Option<&ClassRoster>) -> Vec<Workstation> {
        let apps = [
            ("winword.exe", "BaiTap_TinHoc7.docx - Word"),
            ("excel.exe", "BangTinh_ChiTieu.xlsx - Excel"),
            ("powerpnt.exe", "TrinhChieu_Nhom1.pptx - PowerPoint"),
            ("chrome.exe", "Tìm hiểu mạng LAN - Google Chrome"),
            ("mspaint.exe", "SoDoKhoi.png - Paint"),
            ("msedge.exe", "Học lập trình Scratch - Edge"),
            ("notepad.exe", "ghichu.txt - Notepad"),
            ("explorer.exe", "Desktop\\BaiTapNhan"),
        ];
        let mut out = Vec::new();
        for i in 0..16usize {
            let num = (i + 1) as u32;
            let online = true;
            let (exe, title) = apps[i % apps.len()];
            let student = cls
                .and_then(|c| c.students.get(i))
                .map(|s| s.name.clone())
                .unwrap_or_default();
            let seat2 = cls
                .and_then(|c| c.students.get(i + 16))
                .map(|s| s.name.clone())
                .unwrap_or_default();
            let row = i / 4;
            let col = i % 4;
            let aisle = if col >= 2 { 60.0 } else { 0.0 };
            out.push(Workstation {
                id: format!("pc-{:02}", num),
                num,
                name: format!("MÁY {:02}", num),
                mac: format!("00:1A:2B:3C:4D:{:02X}", 0x10 + num),
                ip: format!("192.168.1.{}", 100 + num),
                online,
                is_real_lan: false,
                student_name: student.clone(),
                active_app: if online { exe.into() } else { String::new() },
                window_title: if online { title.into() } else { String::new() },
                locked: i == 11,
                blanked: false,
                input_locked: false,
                raised_hand: i == 2,
                abnormal_alert: i == 6,
                muted: false,
                usb_locked: false,
                map_x: 40.0 + col as f32 * (148.0 + 26.0) + aisle,
                map_y: 148.0 + row as f32 * (126.0 + 26.0),
                seats: vec![student, seat2],
                cpu_pct: if online { 18 + (i as u32 * 7) % 62 } else { 0 },
                ram_pct: if online { 34 + (i as u32 * 9) % 48 } else { 0 },
                disk_pct: 42 + (i as u32 * 5) % 45,
                temp_c: if online { 44 + (i as u32 * 4) % 34 } else { 0 },
                lan_mbps: if online { if i == 9 { 100 } else { 1000 } } else { 0 },
                os_info: "Windows 11 Pro 64-bit".into(),
                cpu_model: "Intel Core i5-12400".into(),
                ram_gb: 8,
                running_apps: vec![
                    RunningApp { exe: exe.into(), title: title.into(), ram_mb: 145 + (i as u32 * 13) % 180 },
                    RunningApp { exe: "explorer.exe".into(), title: "Windows Explorer".into(), ram_mb: 68 },
                    RunningApp { exe: "notepad.exe".into(), title: "Ghi chú bài học".into(), ram_mb: 14 },
                ],
                installed_apps: vec![
                    ("Microsoft Office 2021".into(), "16.0".into(), "ok".into()),
                    ("Google Chrome".into(), "130.0".into(), "ok".into()),
                    ("Scratch 3 Desktop".into(), "3.29".into(), "ok".into()),
                    ("Python 3.12".into(), "3.12.6".into(), "ok".into()),
                    if i % 4 == 2 {
                        ("Roblox Player".into(), "2.64".into(), "warn".into())
                    } else {
                        ("7-Zip".into(), "24.08".into(), "ok".into())
                    },
                ],
            });
        }
        out
    }

    fn default_quizzes() -> Vec<QuizSet> {
        vec![
            QuizSet {
                id: "q1".into(),
                subject: "Tin học".into(),
                grade: "Khối 7".into(),
                lesson: "Bài 3: Mạng máy tính và Internet".into(),
                title: "Kiểm tra nhanh Mạng LAN & Thiết bị".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Thiết bị nào dùng để kết nối các máy tính trong phòng máy thành mạng LAN?".into(),
                        options: ["Switch (Bộ chuyển mạch)".into(), "Máy in".into(), "Loa ngoài".into(), "Máy quét ảnh".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Đơn vị cơ bản để đo dung lượng lưu trữ thông tin trong máy tính là gì?".into(),
                        options: ["Hertz (Hz)".into(), "Byte (B)".into(), "Watt (W)".into(), "Pixel (px)".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Phím tắt nào dùng để sao chép vùng dữ liệu đang chọn trên Windows?".into(),
                        options: ["Ctrl + X".into(), "Ctrl + V".into(), "Ctrl + C".into(), "Ctrl + Z".into()],
                        correct: 2,
                    },
                    QuizQuestion {
                        text: "Phần mềm bảng tính nào thường dùng để tính toán và vẽ biểu đồ?".into(),
                        options: ["Paint".into(), "Notepad".into(), "Word".into(), "Excel".into()],
                        correct: 3,
                    },
                ],
            },
            QuizSet {
                id: "q2".into(),
                subject: "Tin học".into(),
                grade: "Khối 8".into(),
                lesson: "Bài 5: Sử dụng bảng tính nâng cao".into(),
                title: "Hàm SUM, AVERAGE, IF cơ bản".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Hàm nào dùng để tính giá trị trung bình cộng các ô từ B2 đến B10?".into(),
                        options: ["=SUM(B2:B10)".into(), "=AVERAGE(B2:B10)".into(), "=COUNT(B2:B10)".into(), "=MAX(B2:B10)".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Ký tự nào bắt buộc đứng đầu mỗi công thức trong Excel?".into(),
                        options: ["Dấu =".into(), "Dấu +".into(), "Dấu #".into(), "Dấu @".into()],
                        correct: 0,
                    },
                ],
            },
            QuizSet {
                id: "q_th_3".into(),
                subject: "Tin học".into(),
                grade: "Khối 3".into(),
                lesson: "Chủ đề 1: Máy tính và em (Tiểu học)".into(),
                title: "Làm quen máy tính, chuột và bàn phím".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Bộ phận nào của máy tính giúp em nhìn thấy hình ảnh và chữ viết?".into(),
                        options: ["Màn hình".into(), "Loa".into(), "Bàn phím".into(), "Chuột máy tính".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Khi gõ bàn phím bằng 10 ngón, hai phím có gai nổi ở hàng cơ sở là phím nào?".into(),
                        options: ["A và S".into(), "F và J".into(), "Q và P".into(), "Z và M".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Tư thế ngồi học với máy tính nào là đúng và an toàn cho mắt?".into(),
                        options: ["Ngồi thẳng lưng, mắt cách màn hình khoảng 50–80 cm".into(), "Cúi sát mặt vào màn hình".into(), "Nằm dài trên bàn".into(), "Tắt hết đèn tối om".into()],
                        correct: 0,
                    },
                ],
            },
            QuizSet {
                id: "q_thpt_10".into(),
                subject: "Tin học".into(),
                grade: "Khối 10".into(),
                lesson: "Chủ đề 5: Giải quyết vấn đề với Python (THPT)".into(),
                title: "Kiểu dữ liệu & Câu lệnh cơ bản trong Python".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Trong Python, lệnh nào dùng để hiển thị thông tin ra màn hình?".into(),
                        options: ["echo()".into(), "print()".into(), "write()".into(), "show()".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Kết quả của biểu thức 17 // 5 trong ngôn ngữ lập trình Python là gì?".into(),
                        options: ["3.4".into(), "3".into(), "2".into(), "4".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Trong hệ nhị phân, số thập phân 10 được biểu diễn là gì?".into(),
                        options: ["1001".into(), "1010".into(), "1100".into(), "1110".into()],
                        correct: 1,
                    },
                ],
            },
            QuizSet {
                id: "q_dh_1".into(),
                subject: "CNTT / Lập trình".into(),
                grade: "Năm 1".into(),
                lesson: "Nhập môn Khoa học máy tính & CSDL".into(),
                title: "Kiến trúc máy tính, Mạng & SQL cơ bản".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Câu lệnh SQL nào dùng để truy vấn và lấy dữ liệu từ một bảng?".into(),
                        options: ["INSERT".into(), "UPDATE".into(), "SELECT".into(), "DELETE".into()],
                        correct: 2,
                    },
                    QuizQuestion {
                        text: "Độ phức tạp thời gian trung bình của thuật toán Tìm kiếm nhị phân (Binary Search) là bao nhiêu?".into(),
                        options: ["O(1)".into(), "O(log n)".into(), "O(n)".into(), "O(n^2)".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Giao thức truyền tải tin cậy, có thiết lập kết nối ở tầng Transport (mô hình OSI/TCP-IP) là gì?".into(),
                        options: ["UDP".into(), "TCP".into(), "ICMP".into(), "ARP".into()],
                        correct: 1,
                    },
                ],
            },
        ]
    }

    fn default_history() -> Vec<AppHistoryEntry> {
        Vec::new()
    }

    fn default_submissions() -> Vec<SubmissionEntry> {
        Vec::new()
    }

    fn default_events() -> Vec<HelpEvent> {
        Vec::new()
    }

    fn default_repairs() -> Vec<RepairLogEntry> {
        Vec::new()
    }

    fn default_task_subs() -> Vec<GroupSubmission> {
        Vec::new()
    }

    pub fn default_grade_game_banks() -> Vec<GradeGameBank> {
        vec![
            GradeGameBank {
                grade_key: "Khối 6".into(),
                title: "Trò chơi Tin học 6 — Thông tin, Mạng & Internet".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Vật mang tin là gì trong quá trình thu nhận và lưu trữ thông tin?".into(),
                        options: [
                            "Phương tiện dùng để lưu trữ và truyền tải thông tin (trang giấy, thẻ nhớ, đĩa cứng...)".into(),
                            "Chỉ riêng màn hình tivi".into(),
                            "Chỉ riêng bàn phím máy tính".into(),
                            "Dây nguồn điện 220V".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Theo chuẩn nhị phân, 1 Megabyte (MB) xấp xỉ bằng bao nhiêu Kilobyte (KB)?".into(),
                        options: ["10 KB".into(), "100 KB".into(), "1024 KB".into(), "10000 KB".into()],
                        correct: 2,
                    },
                    QuizQuestion {
                        text: "Thiết bị nào dùng để kết nối các máy tính trong cùng phòng học thành mạng LAN?".into(),
                        options: ["Switch (Bộ chuyển mạch)".into(), "Máy in".into(), "Loa ngoài".into(), "Chuột quang".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Phần mềm nào sau đây là Trình duyệt web dùng để truy cập trang thông tin trên Internet?".into(),
                        options: ["Microsoft Paint".into(), "Google Chrome".into(), "Calculator".into(), "Notepad".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Trong Sơ đồ tư duy (Mindmap), chủ đề chính thường được đặt ở vị trí nào?".into(),
                        options: ["Ở góc dưới phải".into(), "Ở chính giữa sơ đồ".into(), "Ở ngoài lề trang giấy".into(), "Không cần ghi chủ đề".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Tổ hợp phím tắt nào trong phần mềm soạn thảo Word giúp Lưu (Save) văn bản?".into(),
                        options: ["Ctrl + P".into(), "Ctrl + S".into(), "Ctrl + X".into(), "Ctrl + Z".into()],
                        correct: 1,
                    },
                ],
                puzzle_topic: "Mạng máy tính & Khai thác thông tin (Khối 6)".into(),
                puzzle_keyword: "INTERNET".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Đơn vị nhỏ nhất biểu diễn dữ liệu số trong máy tính là gì?".into(), options: ["Bit".into(), "Gram".into(), "Mét".into(), "Lít".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "WWW là viết tắt của cụm từ nào?".into(), options: ["World Wide Web".into(), "Wide Word Windows".into(), "Web World Work".into(), "Windows Web Wide".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Để tìm kiếm chính xác cụm từ trên máy tìm kiếm, ta đặt cụm từ trong dấu gì?".into(), options: ["Dấu ngoặc kép \" \"".into(), "Dấu chấm hỏi ?".into(), "Dấu cộng +".into(), "Dấu phẩy ,".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Thư điện tử trên mạng được gọi là gì?".into(), options: ["Email".into(), "Paint".into(), "Folder".into(), "Driver".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Mật khẩu nào dưới đây an toàn nhất?".into(), options: ["123456".into(), "abcdef".into(), "TinHoc6@2026!".into(), "ngaythang".into()], correct: 2, opened: false, wrong: false },
                    PuzzleTile { question: "Định dạng đuôi tệp mặc định của Microsoft Word là gì?".into(), options: [".docx".into(), ".mp3".into(), ".jpg".into(), ".exe".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 7".into(),
                title: "Trò chơi Tin học 7 — Hệ điều hành & Bảng tính Excel".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Nhóm thiết bị nào dưới đây đều là Thiết bị vào (Input) của máy tính?".into(),
                        options: [
                            "Bàn phím, Chuột, Micro, Máy quét".into(),
                            "Màn hình, Máy in, Loa".into(),
                            "Máy chiếu, Tai nghe".into(),
                            "Loa thùng, Máy in màu".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Phần mềm nào dưới đây là Hệ điều hành quản lí toàn bộ hoạt động máy tính?".into(),
                        options: ["Microsoft Excel".into(), "Windows 11".into(), "PowerPoint".into(), "Unikey".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Trong bảng tính Excel, ký tự nào BẮT BUỘC đứng đầu mọi công thức tính toán?".into(),
                        options: ["Dấu =".into(), "Dấu :".into(), "Dấu #".into(), "Dấu &".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Hàm nào trong Excel dùng để tính trung bình cộng của vùng dữ liệu C2:C15?".into(),
                        options: ["=SUM(C2:C15)".into(), "=AVERAGE(C2:C15)".into(), "=MAX(C2:C15)".into(), "=COUNT(C2:C15)".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Khi giao tiếp trên mạng xã hội, hành vi nào sau đây là ứng xử văn minh và an toàn?".into(),
                        options: [
                            "Chia sẻ mật khẩu cá nhân công khai".into(),
                            "Tôn trọng người khác, kiểm chứng thông tin và bảo mật tài khoản".into(),
                            "Đăng thông tin riêng tư của bạn bè chưa xin phép".into(),
                            "Nhấp vào mọi đường link lạ trúng thưởng".into(),
                        ],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Trong phần mềm trình chiếu PowerPoint, phím nào dùng để bắt đầu trình chiếu từ trang đầu?".into(),
                        options: ["F1".into(), "F2".into(), "F5".into(), "Esc".into()],
                        correct: 2,
                    },
                ],
                puzzle_topic: "Phần mềm bảng tính & Quản lí dữ liệu (Khối 7)".into(),
                puzzle_keyword: "BANG TINH".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Giao của một cột và một hàng trong Excel được gọi là gì?".into(), options: ["Ô tính (Cell)".into(), "Trang chiếu".into(), "Thư mục".into(), "Thanh trượt".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Hàm =MAX(4, 9, 2, 7) cho kết quả bằng bao nhiêu?".into(), options: ["2".into(), "4".into(), "9".into(), "22".into()], correct: 2, opened: false, wrong: false },
                    PuzzleTile { question: "Hàm =SUM(5, 10, 15) trả về giá trị nào?".into(), options: ["10".into(), "25".into(), "30".into(), "3".into()], correct: 2, opened: false, wrong: false },
                    PuzzleTile { question: "Phần mở rộng mặc định của tệp bảng tính Excel là gì?".into(), options: [".xlsx".into(), ".docx".into(), ".pptx".into(), ".png".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Phím tắt Ctrl + Z dùng để làm gì?".into(), options: ["Hoàn tác thao tác vừa làm (Undo)".into(), "Đóng máy tính".into(), "In tài liệu".into(), "Phóng to màn hình".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Hàm nào dùng để đếm số ô chứa dữ liệu số trong vùng chọn?".into(), options: ["COUNT".into(), "MIN".into(), "LEFT".into(), "NOW".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 8".into(),
                title: "Trò chơi Tin học 8 — Excel Nâng cao & Lập trình Scratch".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Trong Excel, địa chỉ ô nào dưới đây là Địa chỉ tuyệt đối (cố định cả cột và hàng khi sao chép)?".into(),
                        options: ["A1".into(), "$A$1".into(), "A:1".into(), "#A#1".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Khi sao chép công thức =A1+$B$1 từ ô C1 xuống ô C2, công thức tại ô C2 sẽ là gì?".into(),
                        options: ["=A2+$B$2".into(), "=A2+$B$1".into(), "=A1+$B$2".into(), "=B2+$B$1".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Loại biểu đồ nào trong Excel thích hợp nhất để thể hiện tỉ lệ phần trăm (%) các thành phần trong tổng thể?".into(),
                        options: ["Biểu đồ hình quạt tròn (Pie Chart)".into(), "Biểu đồ đường gấp khúc".into(), "Biểu đồ phân tán".into(), "Bảng văn bản".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong lập trình trực quan Scratch, khối lệnh 'nếu ... thì ... nếu không thì ...' biểu diễn cấu trúc nào?".into(),
                        options: ["Cấu trúc tuần tự".into(), "Cấu trúc rẽ nhánh".into(), "Khai báo âm thanh".into(), "Đổi phông nền".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Biến (Variable) trong chương trình máy tính dùng để làm gì?".into(),
                        options: [
                            "Lưu trữ giá trị dữ liệu có thể thay đổi trong quá trình thực hiện chương trình".into(),
                            "Tăng độ sáng màn hình".into(),
                            "Tắt kết nối mạng LAN".into(),
                            "Chỉ để vẽ hình tròn".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Hành vi nào vi phạm đạo đức và pháp luật về bản quyền trong môi trường số?".into(),
                        options: [
                            "Trích dẫn rõ nguồn và tên tác giả".into(),
                            "Dùng phần mềm nguồn mở hợp pháp".into(),
                            "Sao chép bài viết, phần mềm có bản quyền rồi mạo danh là của mình".into(),
                            "Tự chụp ảnh phong cảnh để làm bài thuyết trình".into(),
                        ],
                        correct: 2,
                    },
                ],
                puzzle_topic: "Thuật toán & Xử lí dữ liệu bảng tính (Khối 8)".into(),
                puzzle_keyword: "THUAT TOAN".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Phím tắt nào trong Excel giúp chuyển nhanh địa chỉ tương đối sang tuyệt đối ($)?".into(), options: ["Phím F4".into(), "Phím F1".into(), "Phím Tab".into(), "Phím Home".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Chức năng Filter trong Excel dùng để làm gì?".into(), options: ["Lọc các hàng thỏa mãn điều kiện".into(), "Xóa toàn bộ bảng tính".into(), "Đổi phông chữ Windows".into(), "Chèn âm thanh".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Chức năng Sort A -> Z dùng để làm gì?".into(), options: ["Sắp xếp dữ liệu tăng dần".into(), "Sắp xếp giảm dần".into(), "Gộp ô tính".into(), "Tô màu nền".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Lỗi sửa chương trình để tìm và khắc phục sai sót trong lập trình gọi là gì?".into(), options: ["Gỡ lỗi (Debug)".into(), "Sao lưu (Backup)".into(), "Nén tệp (Zip)".into(), "Định dạng (Format)".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Thế hệ máy tính điện tử đầu tiên sử dụng linh kiện chính nào?".into(), options: ["Đèn điện tử chân không".into(), "Vi xử lí AI".into(), "Mạch tích hợp VLSI".into(), "Cáp quang".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Vòng lặp 'lặp lại 10 lần' sẽ thực hiện khối lệnh bên trong bao nhiêu lần?".into(), options: ["1 lần".into(), "5 lần".into(), "10 lần".into(), "Vô hạn lần".into()], correct: 2, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 9".into(),
                title: "Trò chơi Tin học 9 — Hàm điều kiện, Giải quyết vấn đề & Nghề CNTT".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Công thức =IF(D2>=5, \"Đạt\", \"Chưa đạt\") sẽ trả về kết quả gì nếu ô D2 có giá trị là 8.5?".into(),
                        options: ["\"Chưa đạt\"".into(), "\"Đạt\"".into(), "8.5".into(), "#VALUE!".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Hàm nào trong Excel dùng để ĐẾM số ô trong một vùng thỏa mãn một điều kiện cho trước?".into(),
                        options: ["COUNTIF".into(), "AVERAGE".into(), "PRODUCT".into(), "LOWER".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Hàm nào trong Excel dùng để TÍNH TỔNG các giá trị thỏa mãn một điều kiện cho trước?".into(),
                        options: ["COUNT".into(), "SUMIF".into(), "MAX".into(), "MID".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Trong quy trình giải quyết vấn đề bằng máy tính, bước ĐẦU TIÊN cần thực hiện là gì?".into(),
                        options: [
                            "Viết mã lệnh ngay lập tức".into(),
                            "Xác định bài toán (Input và Output)".into(),
                            "Đóng gói bộ cài đặt".into(),
                            "Xóa dữ liệu cũ".into(),
                        ],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Công cụ Xác thực dữ liệu (Data Validation) trong bảng tính Excel giúp ích gì?".into(),
                        options: [
                            "Kiểm soát và hạn chế kiểu/giá trị dữ liệu nhập vào ô để giảm sai sót".into(),
                            "Tự động tắt máy sau 5 phút".into(),
                            "Tăng dung lượng ổ cứng".into(),
                            "Chỉnh âm lượng loa".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Nhóm nghề nào chuyên thiết kế, viết mã, kiểm thử và bảo trì các ứng dụng máy tính / di động?".into(),
                        options: ["Phát triển phần mềm".into(), "Sửa chữa cơ khí ô tô".into(), "Trồng trọt nông nghiệp".into(), "Chế biến thực phẩm".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Phân tích dữ liệu & Giải quyết vấn đề số (Khối 9)".into(),
                puzzle_keyword: "DU LIEU SO".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Cú pháp chuẩn của hàm COUNTIF trong Excel là gì?".into(), options: ["=COUNTIF(range, criteria)".into(), "=COUNTIF(a + b)".into(), "=COUNTIF()".into(), "=COUNTIF(value)".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong bài toán tin học, dữ liệu đưa vào ban đầu được gọi là gì?".into(), options: ["Input (Đầu vào)".into(), "Output (Đầu ra)".into(), "Printer".into(), "Speaker".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Phần mềm mô phỏng thí nghiệm ảo (như PhET, Crocodile Physics) có ưu điểm gì?".into(), options: ["Trực quan, an toàn, lặp lại được nhiều lần".into(), "Làm hỏng thiết bị thật".into(), "Tốn hóa chất thật".into(), "Không quan sát được".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Nghề Quản trị mạng và an toàn thông tin có nhiệm vụ chính là gì?".into(), options: ["Vận hành mạng ổn định và bảo vệ hệ thống khỏi tấn công mạng".into(), "Vẽ tranh sơn dầu".into(), "Soạn nhạc giao hưởng".into(), "Đóng bàn ghế gỗ".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Công thức =IF(10>20, 100, 200) cho kết quả bằng bao nhiêu?".into(), options: ["10".into(), "20".into(), "100".into(), "200".into()], correct: 3, opened: false, wrong: false },
                    PuzzleTile { question: "Khi chia sẻ tệp làm việc nhóm trực tuyến, quyền 'Chỉ xem' (Viewer) có ý nghĩa gì?".into(), options: ["Được đọc nội dung nhưng không được sửa xóa dữ liệu gốc".into(), "Được xóa toàn bộ tệp".into(), "Đổi mật khẩu chủ sở hữu".into(), "Gỡ cài đặt hệ điều hành".into()], correct: 0, opened: false, wrong: false },
                ],
            },
        ]
    }

    /// Bộ câu hỏi trò chơi & mảnh ghép chuẩn cho từng Cấp học (Tiểu học, THCS, THPT, Đại học/Trung tâm, Liên cấp).
    pub fn default_grade_game_banks_for_level(level: EducationLevel) -> Vec<GradeGameBank> {
        match level {
            EducationLevel::TieuHoc => Self::default_primary_grade_banks(),
            EducationLevel::Thcs => Self::default_grade_game_banks(),
            EducationLevel::Thpt => Self::default_highschool_grade_banks(),
            EducationLevel::DaiHoc => Self::default_university_grade_banks(),
            EducationLevel::LienCap => {
                let mut all = Self::default_primary_grade_banks();
                all.extend(Self::default_grade_game_banks());
                all.extend(Self::default_highschool_grade_banks());
                all.extend(Self::default_university_grade_banks());
                all
            }
        }
    }

    /// Bộ câu hỏi trò chơi mẫu cấp TIỂU HỌC (Khối 1 – Khối 5).
    pub fn default_primary_grade_banks() -> Vec<GradeGameBank> {
        vec![
            GradeGameBank {
                grade_key: "Khối 1".into(),
                title: "Trò chơi Làm quen Máy tính — Khối 1".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Bộ phận nào của máy tính giúp em nhìn thấy hình ảnh và chữ viết?".into(),
                        options: ["Màn hình".into(), "Chuột máy tính".into(), "Bàn phím".into(), "Loa".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Em dùng bộ phận nào để di chuyển mũi tên (con trỏ) trên màn hình?".into(),
                        options: ["Loa".into(), "Chuột máy tính".into(), "Máy in".into(), "Tai nghe".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Bộ phận nào có nhiều nút chữ cái và chữ số để em gõ chữ?".into(),
                        options: ["Bàn phím".into(), "Màn hình".into(), "Ổ đĩa".into(), "Míc-rô".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Khi ngồi học máy tính, em nên ngồi như thế nào cho đúng tư thế?".into(),
                        options: ["Ngồi thẳng lưng, không cúi sát màn hình".into(), "Nằm lên bàn".into(), "Cúi sát mặt vào màn hình".into(), "Vừa ăn vừa uống nước lên bàn phím".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Làm quen với máy tính (Khối 1)".into(),
                puzzle_keyword: "MAY TINH".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Bộ phận nào phát ra âm thanh khi nghe nhạc?".into(), options: ["Loa".into(), "Bàn phím".into(), "Chuột".into(), "Máy quét".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Phím dài nhất trên bàn phím dùng để tạo dấu cách là phím nào?".into(), options: ["Phím Cách (Space)".into(), "Phím Enter".into(), "Phím Esc".into(), "Phím Shift".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Muốn vẽ tranh đơn giản trên Windows, em mở phần mềm nào?".into(), options: ["Paint".into(), "Calculator".into(), "Clock".into(), "Notepad".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Có nên dùng tay ướt chạm vào dây điện máy tính không?".into(), options: ["Tuyệt đối không, rất nguy hiểm".into(), "Có thể chạm".into(), "Chạm cho mát tay".into(), "Không sao cả".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 2".into(),
                title: "Trò chơi Khám phá Máy tính — Khối 2".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Thao tác bấm nút trái chuột hai lần liên tiếp thật nhanh gọi là gì?".into(),
                        options: ["Nháy đúp chuột".into(), "Kéo thả chuột".into(), "Nháy nút phải chuột".into(), "Cuộn con lăn".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Phím nào dùng để xuống dòng mới khi em gõ văn bản?".into(),
                        options: ["Phím Enter".into(), "Phím Space".into(), "Phím Caps Lock".into(), "Phím Esc".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Công cụ hình thùng sơn đổ màu trong phần mềm Paint dùng để làm gì?".into(),
                        options: ["Tô màu cho một vùng khép kín".into(), "Xóa hình vẽ".into(), "Vẽ đường thẳng".into(), "Phóng to chữ".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Phím Backspace trên bàn phím dùng để làm gì?".into(),
                        options: ["Xóa ký tự ở bên trái con trỏ soạn thảo".into(), "Tắt máy tính ngay".into(), "In bài ra giấy".into(), "Lưu tệp".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Thao tác chuột & Bàn phím (Khối 2)".into(),
                puzzle_keyword: "BAN PHIM".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Để gõ chữ IN HOA liên tục, em nhấn phím nào?".into(), options: ["Caps Lock".into(), "Tab".into(), "Esc".into(), "Delete".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Nút nào ở góc trên cùng bên phải cửa sổ dùng để đóng cửa sổ?".into(), options: ["Nút dấu nhân (X)".into(), "Nút dấu trừ (-)".into(), "Nút ô vuông".into(), "Nút phóng to".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Công cụ hình cục tẩy trong Paint dùng để làm gì?".into(), options: ["Tẩy xóa chi tiết vẽ bị nhầm".into(), "Vẽ hình tròn".into(), "Gõ chữ".into(), "Đổ màu nền".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Thư mục (Folder) trên máy tính thường có biểu tượng màu gì?".into(), options: ["Màu vàng".into(), "Màu tím".into(), "Màu đen".into(), "Màu đỏ đậm".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 3".into(),
                title: "Trò chơi Tin học 3 — Máy tính, Internet & Bàn phím".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Hai phím có gai nổi ở hàng phím cơ sở giúp em đặt đúng 10 ngón tay là phím nào?".into(),
                        options: ["F và J".into(), "A và S".into(), "D và K".into(), "G và H".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Bốn thành phần cơ bản của một máy tính để bàn gồm những gì?".into(),
                        options: [
                            "Thân máy, màn hình, bàn phím và chuột".into(),
                            "Chỉ có màn hình và loa".into(),
                            "Máy in, loa, quạt và đèn".into(),
                            "Bàn phím, máy chiếu và bảng trắng".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Để bảo vệ thông tin cá nhân trên Internet, em KHÔNG nên làm điều nào sau đây?".into(),
                        options: [
                            "Gửi mật khẩu và địa chỉ nhà riêng cho người lạ".into(),
                            "Hỏi ý kiến cha mẹ hoặc thầy cô khi gặp trang web lạ".into(),
                            "Đặt mật khẩu đủ mạnh và giữ bí mật".into(),
                            "Tắt quảng cáo đáng ngờ".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong phần mềm trình chiếu PowerPoint, mỗi trang nội dung được gọi là gì?".into(),
                        options: ["Trang chiếu (Slide)".into(), "Trang tính (Sheet)".into(), "Thư mục (Folder)".into(), "Ổ đĩa (Drive)".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Sắp xếp tệp vào các thư mục hợp lý trên máy tính mang lại lợi ích gì?".into(),
                        options: ["Tìm kiếm bài học nhanh chóng và gọn gàng".into(), "Làm máy tính nặng hơn".into(), "Xóa mất hết hình ảnh".into(), "Không mở được tệp".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Tin học lớp 3 — Gõ 10 ngón & An toàn mạng".into(),
                puzzle_keyword: "THU MUC".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Con người thu nhận thông tin qua bao nhiêu giác quan chính?".into(), options: ["5 giác quan".into(), "2 giác quan".into(), "1 giác quan".into(), "10 giác quan".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong kiểu gõ Telex, để gõ chữ 'ă' em nhấn tổ hợp phím nào?".into(), options: ["aw".into(), "aa".into(), "as".into(), "af".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong kiểu gõ Telex, để gõ dấu sắc em nhấn phím chữ cái nào?".into(), options: ["s".into(), "f".into(), "r".into(), "x".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Tổ hợp phím Ctrl + S trong các phần mềm soạn thảo dùng để làm gì?".into(), options: ["Lưu tệp".into(), "Xóa tệp".into(), "Đóng máy tính".into(), "In văn bản".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 4".into(),
                title: "Trò chơi Tin học 4 — Word, PowerPoint & Lập trình Scratch".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Phần mềm nào dùng để soạn thảo văn bản như bài văn, thời khóa biểu?".into(),
                        options: ["Microsoft Word".into(), "Paint".into(), "Windows Media Player".into(), "Calculator".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong Microsoft Word, nút chữ B (hoặc phím Ctrl + B) có tác dụng gì?".into(),
                        options: ["In đậm chữ".into(), "In nghiêng chữ".into(), "Gạch chân chữ".into(), "Đổi màu nền".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong phần mềm lập trình trực quan Scratch, nhân vật mặc định ban đầu là con vật nào?".into(),
                        options: ["Chú mèo Scratch".into(), "Chú cá voi".into(), "Chú voi xanh".into(), "Chú thỏ trắng".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Khối lệnh màu xanh dương 'di chuyển 10 bước' trong Scratch thuộc nhóm lệnh nào?".into(),
                        options: ["Chuyển động (Motion)".into(), "Âm thanh (Sound)".into(), "Hiển thị (Looks)".into(), "Sự kiện (Events)".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Để tìm kiếm thông tin trên Internet, em cần mở phần mềm nào?".into(),
                        options: ["Trình duyệt web (Chrome, Edge, Cốc Cốc...)".into(), "Phần mềm vẽ Paint".into(), "Máy tính bỏ túi".into(), "Ghi âm".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Tin học lớp 4 — Soạn thảo & Scratch".into(),
                puzzle_keyword: "SCRATCH".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Tổ hợp phím Ctrl + C dùng để làm gì?".into(), options: ["Sao chép".into(), "Dán".into(), "Cắt".into(), "Hoàn tác".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Tổ hợp phím Ctrl + V dùng để làm gì?".into(), options: ["Dán nội dung đã sao chép".into(), "Xóa văn bản".into(), "In đậm".into(), "Lưu bài".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Nút lá cờ xanh trong Scratch dùng để làm gì?".into(), options: ["Chạy chương trình".into(), "Xóa nhân vật".into(), "Đóng phần mềm".into(), "Tắt âm thanh".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong PowerPoint, muốn trình chiếu từ trang đầu tiên em nhấn phím nào?".into(), options: ["F5".into(), "F1".into(), "Esc".into(), "Tab".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 5".into(),
                title: "Trò chơi Tin học 5 — Đạo đức số, Đa phương tiện & Scratch".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Khi sử dụng hình ảnh hoặc bài viết của người khác trên mạng để làm bài thuyết trình, em cần làm gì?".into(),
                        options: [
                            "Ghi rõ nguồn và tôn trọng bản quyền tác giả".into(),
                            "Ghi tên mình là tác giả".into(),
                            "Tự ý xóa tên tác giả gốc".into(),
                            "Không cần quan tâm nguồn gốc".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong Scratch, cấu trúc lặp 'lặp lại 4 lần { di chuyển 100 bước; xoay phải 90 độ }' sẽ vẽ ra hình gì?".into(),
                        options: ["Hình vuông".into(), "Hình tam giác".into(), "Hình tròn".into(), "Đoạn thẳng".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong Scratch, nhóm lệnh 'Điều khiển' (Control) chứa những khối lệnh nào sau đây?".into(),
                        options: ["Lặp lại, Liên tục, Nếu ... thì ...".into(), "Chơi âm thanh, Đổi âm lượng".into(), "Đổi phông nền, Nói Xin chào".into(), "Đi tới vị trí ngẫu nhiên".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Để tạo một biến lưu điểm số trong trò chơi Scratch, em vào nhóm lệnh nào?".into(),
                        options: ["Các biến số (Variables)".into(), "Cảm biến (Sensing)".into(), "Hiển thị (Looks)".into(), "Âm thanh (Sound)".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Tổ hợp phím Ctrl + Z khi soạn thảo văn bản hoặc thiết kế có tác dụng gì?".into(),
                        options: ["Hoàn tác (quay lại bước ngay trước đó)".into(), "Đóng tài liệu".into(), "Chèn bảng".into(), "Căn giữa đoạn văn".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Tin học lớp 5 — Bản quyền số & Thuật toán Scratch".into(),
                puzzle_keyword: "BAN QUYEN".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Để chèn hình ảnh vào bài soạn Word, em chọn thẻ (Tab) nào?".into(), options: ["Insert (Chèn)".into(), "View (Xem)".into(), "Review".into(), "Help".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong Scratch, khối lệnh 'nếu ... thì ...' thể hiện cấu trúc nào?".into(), options: ["Cấu trúc rẽ nhánh".into(), "Cấu trúc tuần tự".into(), "Cấu trúc lặp vô hạn".into(), "Hàm toán học".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Đuôi tệp chuẩn của bài trình chiếu PowerPoint hiện đại là gì?".into(), options: [".pptx".into(), ".docx".into(), ".mp3".into(), ".jpg".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Khi bạn bè gửi đường link lạ trúng thưởng trên mạng, em nên làm gì?".into(), options: ["Không bấm vào và báo cho người lớn".into(), "Bấm vào ngay để nhận quà".into(), "Gửi tiếp cho cả lớp".into(), "Nhập mật khẩu tài khoản vào".into()], correct: 0, opened: false, wrong: false },
                ],
            },
        ]
    }

    /// Bộ câu hỏi trò chơi mẫu cấp THPT (Khối 10 – Khối 12 — GDPT 2018).
    pub fn default_highschool_grade_banks() -> Vec<GradeGameBank> {
        vec![
            GradeGameBank {
                grade_key: "Khối 10".into(),
                title: "Trò chơi Tin học 10 — Dữ liệu nhị phân, Mạng & Lập trình Python".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Số thập phân 13 được biểu diễn trong hệ nhị phân (cơ số 2) là gì?".into(),
                        options: ["1101".into(), "1011".into(), "1110".into(), "1001".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong Python, kết quả của phép toán 19 % 5 (chia lấy dư) bằng bao nhiêu?".into(),
                        options: ["3".into(), "4".into(), "5".into(), "3.8".into()],
                        correct: 1,
                    },
                    QuizQuestion {
                        text: "Trong Python, lệnh nào dùng để nhận dữ liệu kiểu chuỗi từ bàn phím?".into(),
                        options: ["input()".into(), "print()".into(), "read()".into(), "scan()".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Câu lệnh `for i in range(1, 5):` trong Python lặp qua các giá trị nào của i?".into(),
                        options: ["1, 2, 3, 4".into(), "1, 2, 3, 4, 5".into(), "0, 1, 2, 3, 4".into(), "2, 3, 4, 5".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Kiểu dữ liệu `list` trong Python được khai báo bằng cặp dấu ngoặc nào?".into(),
                        options: ["[ ] (ngoặc vuông)".into(), "{ } (ngoặc nhọn)".into(), "( ) (ngoặc tròn)".into(), "< >".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "IoT (Internet of Things) dùng để chỉ khái niệm nào?".into(),
                        options: [
                            "Internet vạn vật — các thiết bị thông minh kết nối và trao đổi dữ liệu qua mạng".into(),
                            "Một phần mềm soạn thảo văn bản".into(),
                            "Một loại cáp quang biển".into(),
                            "Hệ điều hành mã nguồn mở".into(),
                        ],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Lập trình Python & Biểu diễn dữ liệu (Khối 10)".into(),
                puzzle_keyword: "PYTHON".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Hàm `len(\"TinHoc10\")` trong Python trả về kết quả bằng bao nhiêu?".into(), options: ["6".into(), "7".into(), "8".into(), "9".into()], correct: 2, opened: false, wrong: false },
                    PuzzleTile { question: "Từ khóa nào dùng để định nghĩa một hàm (function) trong Python?".into(), options: ["def".into(), "func".into(), "var".into(), "class".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "1 Byte gồm bao nhiêu Bit?".into(), options: ["4 bit".into(), "8 bit".into(), "16 bit".into(), "32 bit".into()], correct: 1, opened: false, wrong: false },
                    PuzzleTile { question: "Trong Python, dấu nào dùng để viết ghi chú (comment) trên một dòng?".into(), options: ["#".into(), "//".into(), "--".into(), "/*".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 11".into(),
                title: "Trò chơi Tin học 11 — Hệ điều hành, CSDL Quan hệ & SQL".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Trong Cơ sở dữ liệu quan hệ, Khóa chính (Primary Key) có đặc điểm bắt buộc nào?".into(),
                        options: [
                            "Xác định duy nhất mỗi bản ghi và không được chứa giá trị rỗng (NULL)".into(),
                            "Có thể trùng lặp tùy ý".into(),
                            "Luôn luôn là kiểu ngày tháng".into(),
                            "Chỉ dùng để trang trí bảng".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Khóa ngoài (Foreign Key) trong CSDL quan hệ dùng để làm gì?".into(),
                        options: [
                            "Liên kết dữ liệu giữa hai bảng và đảm bảo toàn vẹn tham chiếu".into(),
                            "Mã hóa mật khẩu Windows".into(),
                            "Xóa toàn bộ cơ sở dữ liệu".into(),
                            "Tăng tốc độ card màn hình".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Câu lệnh SQL nào dùng để lọc các bản ghi thỏa mãn điều kiện trong truy vấn SELECT?".into(),
                        options: ["WHERE".into(), "DROP".into(), "CREATE".into(), "INSERT".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Hệ điều hành nào sau đây là hệ điều hành mã nguồn mở phổ biến?".into(),
                        options: ["Linux (Ubuntu, Fedora...)".into(), "Windows 11".into(), "macOS".into(), "iOS".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong SQL, mệnh đề `ORDER BY Diem DESC` có tác dụng gì?".into(),
                        options: [
                            "Sắp xếp kết quả theo cột Diem giảm dần".into(),
                            "Sắp xếp tăng dần".into(),
                            "Xóa cột Diem".into(),
                            "Tính tổng cột Diem".into(),
                        ],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Cơ sở dữ liệu Quan hệ & SQL (Khối 11)".into(),
                puzzle_keyword: "CSDL SQL".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "SQL là viết tắt của cụm từ tiếng Anh nào?".into(), options: ["Structured Query Language".into(), "Simple Quick Logic".into(), "System Quality List".into(), "Standard Queue Link".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Câu lệnh SQL nào dùng để thêm một bản ghi mới vào bảng?".into(), options: ["INSERT INTO".into(), "SELECT".into(), "DELETE".into(), "ALTER".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Mỗi hàng (dòng) trong bảng dữ liệu của CSDL quan hệ gọi là gì?".into(), options: ["Bản ghi (Record / Tuple)".into(), "Trường (Field)".into(), "Khóa chính".into(), "Biểu mẫu".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Cổng logic AND cho kết quả bằng 1 khi nào?".into(), options: ["Khi tất cả các đầu vào đều bằng 1".into(), "Khi có ít nhất một đầu vào bằng 1".into(), "Khi tất cả đầu vào bằng 0".into(), "Luôn bằng 1".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Khối 12".into(),
                title: "Trò chơi Tin học 12 — Trí tuệ nhân tạo (AI), Mạng & Thiết kế Web HTML/CSS".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Trong HTML, thẻ nào dùng để tạo một siêu liên kết (hyperlink) tới trang web khác?".into(),
                        options: ["<a>".into(), "<p>".into(), "<img>".into(), "<table>".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Thuộc tính CSS nào dùng để đổi màu chữ của một phần tử HTML?".into(),
                        options: ["color".into(), "background-color".into(), "font-size".into(), "border".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Thiết bị mạng nào có chức năng định tuyến (chuyển tiếp gói tin) giữa các mạng khác nhau (như LAN ra Internet)?".into(),
                        options: ["Router (Bộ định tuyến)".into(), "Hub".into(), "Bàn phím".into(), "Switch không quản lí".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Giao thức TCP/IP đảm bảo việc truyền dữ liệu trên Internet hoạt động như thế nào?".into(),
                        options: [
                            "IP định địa chỉ và dẫn đường gói tin; TCP đảm bảo truyền tin cậy, đúng thứ tự".into(),
                            "Chỉ dùng để in tài liệu qua USB".into(),
                            "Chỉ chạy trong một máy tính đơn lẻ".into(),
                            "Dùng để nén hình ảnh JPEG".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trí tuệ nhân tạo (AI) tạo sinh (Generative AI) có khả năng nổi bật nào?".into(),
                        options: [
                            "Tạo ra văn bản, hình ảnh, âm thanh, mã nguồn mới dựa trên dữ liệu đã học".into(),
                            "Chỉ cộng trừ số nguyên".into(),
                            "Thay thế hoàn toàn nguồn điện máy tính".into(),
                            "Không cần dữ liệu huấn luyện".into(),
                        ],
                        correct: 0,
                    },
                ],
                puzzle_topic: "AI, Mạng máy tính & HTML/CSS (Khối 12)".into(),
                puzzle_keyword: "HTML CSS".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Trong HTML, thẻ tiêu đề lớn nhất là thẻ nào?".into(), options: ["<h1>".into(), "<h6>".into(), "<head>".into(), "<title>".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Thuộc tính nào của thẻ <img> dùng để chỉ đường dẫn tới tệp ảnh?".into(), options: ["src".into(), "href".into(), "class".into(), "type".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "DNS trên Internet có chức năng chính là gì?".into(), options: ["Phân giải tên miền thành địa chỉ IP".into(), "Diệt virus".into(), "Tăng dung lượng RAM".into(), "Chỉnh màu màn hình".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong CSS, ký hiệu dấu chấm `.box` dùng để chọn theo đối tượng nào?".into(), options: ["Class (Lớp)".into(), "ID".into(), "Tên thẻ HTML".into(), "Toàn bộ trang".into()], correct: 0, opened: false, wrong: false },
                ],
            },
        ]
    }

    /// Bộ câu hỏi trò chơi mẫu cấp ĐẠI HỌC / CAO ĐẲNG / TRUNG TÂM TIN HỌC.
    pub fn default_university_grade_banks() -> Vec<GradeGameBank> {
        vec![
            GradeGameBank {
                grade_key: "Năm 1".into(),
                title: "Trò chơi CNTT Năm 1 — Nhập môn Lập trình & Kiến trúc Máy tính".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Trong kiến trúc Von Neumann, hai thành phần chính của CPU là gì?".into(),
                        options: ["ALU (Khối số học - logic) và CU (Khối điều khiển)".into(), "SSD và HDD".into(), "GPU và Card mạng".into(), "BIOS và USB".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong lập trình C/C++, toán tử `&x` dùng để lấy giá trị nào của biến `x`?".into(),
                        options: ["Địa chỉ bộ nhớ của biến x".into(), "Giá trị bình phương của x".into(), "Kiểu dữ liệu của x".into(), "Độ dài chuỗi x".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Đệ quy (Recursion) bắt buộc phải có thành phần nào để không bị lặp vô hạn (Stack Overflow)?".into(),
                        options: ["Điều kiện dừng (Base case)".into(), "Biến toàn cục".into(), "Vòng lặp while(true)".into(), "Con trỏ hàm".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Hệ thập lục phân (Hexadecimal) sử dụng các ký tự nào để biểu diễn số?".into(),
                        options: ["0–9 và A–F".into(), "0–7".into(), "0 và 1".into(), "0–9 và A–Z".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Nhập môn Khoa học Máy tính (Năm 1)".into(),
                puzzle_keyword: "LAP TRINH".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Bộ nhớ đệm tốc độ siêu cao nằm ngay trong CPU gọi là gì?".into(), options: ["Cache (L1/L2/L3)".into(), "HDD".into(), "DVD".into(), "Flash USB".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Vùng nhớ nào lưu trữ biến cục bộ và địa chỉ trả về khi gọi hàm?".into(), options: ["Stack".into(), "ROM".into(), "Disk".into(), "Swap".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Giá trị thập phân của số Hex `0xFF` là bao nhiêu?".into(), options: ["255".into(), "128".into(), "16".into(), "512".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Lệnh Git nào dùng để tạo một bản lưu cục bộ (commit) các thay đổi đã stage?".into(), options: ["git commit".into(), "git clone".into(), "git status".into(), "git fetch".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Năm 2".into(),
                title: "Trò chơi CNTT Năm 2 — Cấu trúc Dữ liệu, Giải thuật & CSDL".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Cấu trúc dữ liệu Ngăn xếp (Stack) hoạt động theo nguyên tắc nào?".into(),
                        options: ["LIFO (Vào sau ra trước)".into(), "FIFO (Vào trước ra trước)".into(), "Ngẫu nhiên".into(), "Ưu tiên nhỏ nhất".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Độ phức tạp thời gian trung bình của thuật toán QuickSort / MergeSort là bao nhiêu?".into(),
                        options: ["O(n log n)".into(), "O(n^2)".into(), "O(1)".into(), "O(2^n)".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong CSDL quan hệ, tính chất ACID đại diện cho điều gì?".into(),
                        options: [
                            "Atomicity, Consistency, Isolation, Durability (đảm bảo toàn vẹn giao dịch)".into(),
                            "Tốc độ mạng LAN".into(),
                            "Định dạng nén ảnh".into(),
                            "Giao thức gửi email".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong Lập trình hướng đối tượng (OOP), 4 tính chất cơ bản gồm những gì?".into(),
                        options: [
                            "Đóng gói, Kế thừa, Đa hình, Trừu tượng".into(),
                            "Tuần tự, Rẽ nhánh, Lặp, Hàm".into(),
                            "Thêm, Sửa, Xóa, Tìm kiếm".into(),
                            "TCP, UDP, HTTP, DNS".into(),
                        ],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Cấu trúc Dữ liệu & Giải thuật (Năm 2)".into(),
                puzzle_keyword: "GIAI THUAT".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Hàng đợi (Queue) hoạt động theo nguyên tắc nào?".into(), options: ["FIFO (Vào trước ra trước)".into(), "LIFO".into(), "Đệ quy".into(), "Ngẫu nhiên".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Thuật toán duyệt đồ thị theo chiều rộng viết tắt là gì?".into(), options: ["BFS".into(), "DFS".into(), "SQL".into(), "DNS".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong SQL, loại JOIN nào chỉ trả về các dòng khớp nhau ở cả hai bảng?".into(), options: ["INNER JOIN".into(), "LEFT JOIN".into(), "CROSS JOIN".into(), "FULL JOIN".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Chỉ mục (Index) trong bảng CSDL thường dùng cấu trúc cây nào?".into(), options: ["B-Tree / B+Tree".into(), "Stack".into(), "Queue".into(), "Linked List".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Năm 3".into(),
                title: "Trò chơi CNTT Năm 3 — Mạng Máy tính, Hệ điều hành & Web".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Mô hình tham chiếu OSI gồm bao nhiêu tầng?".into(),
                        options: ["7 tầng".into(), "4 tầng".into(), "5 tầng".into(), "3 tầng".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Mã trạng thái HTTP `404` mang ý nghĩa gì?".into(),
                        options: ["Not Found — Không tìm thấy tài nguyên yêu cầu".into(), "OK — Thành công".into(), "Internal Server Error".into(), "Unauthorized".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Tình trạng hai hay nhiều tiến trình chờ đợi lẫn nhau giải phóng tài nguyên mãi mãi gọi là gì?".into(),
                        options: ["Deadlock (Bế tắc)".into(), "Caching".into(), "Pipelining".into(), "Paging".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Giao thức HTTPS sử dụng lớp bảo mật nào để mã hóa dữ liệu truyền tải?".into(),
                        options: ["TLS / SSL".into(), "FTP".into(), "Telnet".into(), "ICMP".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Mạng Máy tính & Hệ điều hành (Năm 3)".into(),
                puzzle_keyword: "HE DIEU HANH".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Cổng (Port) mặc định của giao thức HTTPS là số nào?".into(), options: ["443".into(), "80".into(), "21".into(), "22".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong REST API, phương thức HTTP nào dùng để lấy dữ liệu mà không làm thay đổi trạng thái?".into(), options: ["GET".into(), "POST".into(), "DELETE".into(), "PATCH".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Docker đóng gói ứng dụng cùng môi trường chạy vào đơn vị nào?".into(), options: ["Container".into(), "BIOS".into(), "Driver".into(), "Cookie".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Giao thức nào tự động cấp phát địa chỉ IP cho máy trạm trong mạng LAN?".into(), options: ["DHCP".into(), "SMTP".into(), "SSH".into(), "FTP".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Năm 4".into(),
                title: "Trò chơi CNTT Năm 4 — Kỹ nghệ Phần mềm, Cloud & AI".into(),
                questions: vec![
                    QuizQuestion {
                        text: "CI/CD trong quy trình phát triển phần mềm hiện đại viết tắt của cụm từ nào?".into(),
                        options: [
                            "Continuous Integration / Continuous Delivery (hoặc Deployment)".into(),
                            "Central Input / Central Display".into(),
                            "Code Inspection / Code Deletion".into(),
                            "Computer Interface / Cloud Disk".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong Học máy (Machine Learning), hiện tượng mô hình học thuộc lòng tập huấn luyện nhưng dự đoán kém trên dữ liệu mới gọi là gì?".into(),
                        options: ["Overfitting (Quá khớp)".into(), "Normalization".into(), "Clustering".into(), "Tokenization".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Kiểm thử đơn vị (Unit Testing) tập trung kiểm tra thành phần nào?".into(),
                        options: ["Từng hàm, phương thức hoặc mô-đun độc lập nhỏ nhất".into(), "Chỉ giao diện người dùng cuối".into(), "Chỉ băng thông mạng".into(), "Chỉ tốc độ ổ cứng".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong bảo mật web, lỗ hổng chèn mã SQL độc hại qua ô nhập liệu gọi là gì?".into(),
                        options: ["SQL Injection".into(), "DDoS".into(), "Phishing".into(), "Brute Force".into()],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Kỹ nghệ Phần mềm & AI (Năm 4)".into(),
                puzzle_keyword: "PHAN MEM".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Nguyên tắc chữ S trong bộ quy tắc thiết kế SOLID là gì?".into(), options: ["Single Responsibility Principle".into(), "Simple Routing Protocol".into(), "Static RAM Pool".into(), "Secure Runtime Process".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Kiến trúc chia hệ thống lớn thành nhiều dịch vụ nhỏ độc lập gọi là gì?".into(), options: ["Microservices".into(), "Monolith".into(), "Mainframe".into(), "BIOS".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Kỹ thuật RAG trong ứng dụng LLM kết hợp mô hình ngôn ngữ với điều gì?".into(), options: ["Truy xuất tri thức từ cơ sở dữ liệu bên ngoài".into(), "Ép xung CPU".into(), "Nén tệp ZIP".into(), "Chỉnh màu màn hình".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "JWT thường được dùng trong ứng dụng web cho mục đích nào?".into(), options: ["Xác thực và truyền tải thông tin phiên an toàn".into(), "Vẽ đồ họa 3D".into(), "Chỉnh sửa video".into(), "Diệt virus".into()], correct: 0, opened: false, wrong: false },
                ],
            },
            GradeGameBank {
                grade_key: "Chứng chỉ CNTT".into(),
                title: "Trò chơi Tin học Văn phòng & Chứng chỉ CNTT (MOS / IC3 / UDCNTT)".into(),
                questions: vec![
                    QuizQuestion {
                        text: "Trong Microsoft Excel, hàm `VLOOKUP` dùng để làm gì?".into(),
                        options: [
                            "Dò tìm giá trị theo cột đầu tiên của bảng tham chiếu và trả về giá trị tương ứng cùng hàng".into(),
                            "Tính trung bình cộng".into(),
                            "Vẽ biểu đồ tròn".into(),
                            "Đổi chữ hoa thành chữ thường".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong Microsoft Word, tính năng Mail Merge (Trộn thư) dùng để làm gì?".into(),
                        options: [
                            "Tạo hàng loạt văn bản cá nhân hóa (giấy mời, phiếu điểm) từ một mẫu và danh sách Excel".into(),
                            "Gộp hai hình ảnh thành một".into(),
                            "Kiểm tra chính tả tiếng Anh".into(),
                            "Chuyển Word sang MP3".into(),
                        ],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong Excel, địa chỉ ô tuyệt đối (cố định cả cột và hàng khi sao chép công thức) được viết như thế nào?".into(),
                        options: ["$A$1".into(), "A1".into(), "$A1".into(), "A$1".into()],
                        correct: 0,
                    },
                    QuizQuestion {
                        text: "Trong PowerPoint, tính năng Slide Master giúp người thiết kế làm gì?".into(),
                        options: [
                            "Thiết lập bố cục, phông chữ, logo đồng bộ cho toàn bộ các trang chiếu".into(),
                            "Tự động dịch tiếng Việt sang tiếng Anh".into(),
                            "Xóa toàn bộ hiệu ứng".into(),
                            "Chuyển trang chiếu sang Excel".into(),
                        ],
                        correct: 0,
                    },
                ],
                puzzle_topic: "Tin học Văn phòng & Chứng chỉ CNTT".into(),
                puzzle_keyword: "CHUNG CHI".into(),
                puzzle_tiles: vec![
                    PuzzleTile { question: "Phím tắt tạo mục lục tự động hoặc cập nhật trường trong Word sau khi chọn toàn bộ (Ctrl+A) là gì?".into(), options: ["F9".into(), "F2".into(), "F12".into(), "F1".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Trong Excel, PivotTable được dùng chủ yếu để làm gì?".into(), options: ["Tổng hợp, phân tích và thống kê dữ liệu lớn nhanh chóng".into(), "Vẽ hình học không gian".into(), "Soạn thảo hợp đồng".into(), "Gửi email hàng loạt".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Định dạng tệp nào giúp giữ nguyên bố cục văn bản khi in ấn và chia sẻ trên mọi thiết bị?".into(), options: ["PDF".into(), "TXT".into(), "WAV".into(), "BMP".into()], correct: 0, opened: false, wrong: false },
                    PuzzleTile { question: "Tổ hợp phím Ctrl + Shift + L trong Excel dùng để bật/tắt tính năng nào?".into(), options: ["Bộ lọc dữ liệu (Filter)".into(), "In ấn".into(), "Lưu tệp".into(), "Xóa hàng".into()], correct: 0, opened: false, wrong: false },
                ],
            },
        ]
    }

    pub fn default_game_questions() -> Vec<QuizQuestion> {
        vec![
            QuizQuestion {
                text: "Thiết bị nào dùng để kết nối các máy tính trong phòng học thành mạng LAN?".into(),
                options: [
                    "Switch (Bộ chuyển mạch)".into(),
                    "Máy in Laser".into(),
                    "Loa vi tính".into(),
                    "Máy chiếu".into(),
                ],
                correct: 0,
            },
            QuizQuestion {
                text: "1 Kilobyte (KB) bằng bao nhiêu Byte theo chuẩn nhị phân?".into(),
                options: ["100 Byte".into(), "512 Byte".into(), "1024 Byte".into(), "2048 Byte".into()],
                correct: 2,
            },
            QuizQuestion {
                text: "Bộ nhớ nào sẽ bị mất dữ liệu ngay khi tắt nguồn máy tính?".into(),
                options: ["Ổ cứng SSD".into(), "RAM".into(), "USB Flash".into(), "Thẻ nhớ SD".into()],
                correct: 1,
            },
            QuizQuestion {
                text: "Tổ hợp phím tắt nào dùng để Sao chép (Copy) nội dung đang chọn?".into(),
                options: ["Ctrl + X".into(), "Ctrl + V".into(), "Ctrl + C".into(), "Ctrl + Z".into()],
                correct: 2,
            },
            QuizQuestion {
                text: "Ký tự nào bắt buộc phải gõ đầu tiên khi nhập công thức trong Excel?".into(),
                options: ["Dấu =".into(), "Dấu +".into(), "Dấu #".into(), "Dấu @".into()],
                correct: 0,
            },
            QuizQuestion {
                text: "Phần mềm nào dưới đây là Hệ điều hành máy tính?".into(),
                options: ["Microsoft Word".into(), "Google Chrome".into(), "Windows 11".into(), "Scratch 3".into()],
                correct: 2,
            },
        ]
    }

    fn default_puzzle() -> PuzzleState {
        let tiles = vec![
            PuzzleTile { question: "CPU là viết tắt của cụm từ nào?".into(), options: ["Central Processing Unit".into(), "Computer Power Unit".into(), "Core Print Utility".into(), "Control Panel User".into()], correct: 0, opened: false, wrong: false },
            PuzzleTile { question: "1 Kilobyte (KB) bằng bao nhiêu Byte theo hệ nhị phân?".into(), options: ["100 Byte".into(), "512 Byte".into(), "1024 Byte".into(), "2048 Byte".into()], correct: 2, opened: false, wrong: false },
            PuzzleTile { question: "Bộ nhớ nào mất dữ liệu khi tắt nguồn điện?".into(), options: ["Ổ cứng SSD".into(), "RAM".into(), "USB Flash".into(), "ROM".into()], correct: 1, opened: false, wrong: false },
            PuzzleTile { question: "Phần mềm nào là hệ điều hành?".into(), options: ["Microsoft Word".into(), "Paint".into(), "Windows 11".into(), "Chrome".into()], correct: 2, opened: false, wrong: false },
            PuzzleTile { question: "Mạng cục bộ trong một phòng máy viết tắt là gì?".into(), options: ["WAN".into(), "LAN".into(), "GPS".into(), "USB".into()], correct: 1, opened: false, wrong: false },
            PuzzleTile { question: "Đuôi tệp của bài trình chiếu PowerPoint là gì?".into(), options: [".docx".into(), ".xlsx".into(), ".pptx".into(), ".mp3".into()], correct: 2, opened: false, wrong: false },
        ];
        PuzzleState {
            topic: "Kiến thức Tin học cơ bản".into(),
            keyword: "MAY TINH".into(),
            tiles,
            teams: Vec::new(),
            current_team: 0,
            active_tile: None,
            keyword_input: String::new(),
            solved: false,
            last_feedback: "Bấm vào một mảnh ghép để phát câu hỏi xuống màn hình các máy học sinh thật!".into(),
        }
    }

    fn default_race() -> RaceState {
        RaceState {
            running: false,
            finished: false,
            elapsed: 0.0,
            gates: 6,
            racers: Vec::new(),
        }
    }
}
