#![allow(dead_code)]
use crate::model::{
    AppHistoryEntry, AppState, ClassRoster, CustomGame, PolicySettings, QuickLaunchItem, QuizSet,
    RepairLogEntry, RoomSettings, SavedStationProfile, SubmissionEntry, Workstation,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
pub struct PersistedData {
    pub settings: RoomSettings,
    pub policy: PolicySettings,
    #[serde(default)]
    pub real_stations: Vec<Workstation>,
    #[serde(default)]
    pub known_profiles: HashMap<String, SavedStationProfile>,
    pub classes: Vec<ClassRoster>,
    pub quizzes: Vec<QuizSet>,
    pub block_apps_text: String,
    pub block_sites_text: String,
    pub quick_launch_items: Vec<QuickLaunchItem>,
    pub custom_games: Vec<CustomGame>,
    pub repair_logs: Vec<RepairLogEntry>,
    pub submissions: Vec<SubmissionEntry>,
    pub app_history: Vec<AppHistoryEntry>,
    #[serde(default)]
    pub push_dest_base: usize,
    #[serde(default)]
    pub push_subfolder: String,
    #[serde(default)]
    pub collect_subfolder: String,
    #[serde(default)]
    pub map_cols: usize,
    #[serde(default)]
    pub map_zoom: f32,
    #[serde(default = "default_true")]
    pub map_fit_all: bool,
    #[serde(default)]
    pub report_cfg: crate::reports::ActivityReportConfig,
    #[serde(default)]
    pub game_grade_banks: Vec<crate::model::GradeGameBank>,
    #[serde(default)]
    pub active_game_grade: String,
    #[serde(default = "default_true")]
    pub auto_grade_by_class: bool,
    #[serde(default)]
    pub game_questions: Vec<crate::model::QuizQuestion>,
    #[serde(default)]
    pub game_title_input: String,
    #[serde(default)]
    pub puzzle_topic: String,
    #[serde(default)]
    pub puzzle_keyword: String,
    #[serde(default)]
    pub puzzle_tiles: Vec<crate::model::PuzzleTile>,
    #[serde(default)]
    pub synced_lan_sub_ids: Vec<String>,
    #[serde(default = "default_true")]
    pub lan_exam_auto_tx: bool,
    #[serde(default)]
    pub lan_exam_tx_col: usize,
    #[serde(default)]
    pub hide_seated_in_sidebar: bool,
}

pub fn data_root() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let dir = base.join("QuanLiPhongMay").join("GiaoVien");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn state_file() -> PathBuf {
    data_root().join("state.json")
}

pub fn backups_dir() -> PathBuf {
    let d = data_root().join("backups");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn submissions_dir() -> PathBuf {
    let d = data_root().join("bai_nop");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn exports_dir() -> PathBuf {
    let d = data_root().join("xuat_excel");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn save_state(state: &AppState) -> Result<(), String> {
    let mut known_profiles = state.known_profiles.clone();
    for s in state.stations.iter().filter(|s| s.is_real_lan) {
        let prev_fixed = known_profiles
            .get(&s.id)
            .map(|p| p.fixed_ip.clone())
            .unwrap_or_default();
        let fixed_ip = if crate::model::is_valid_lan_ip(&s.ip) {
            s.ip.clone()
        } else {
            prev_fixed
        };
        known_profiles.insert(
            s.id.clone(),
            SavedStationProfile {
                name: s.name.clone(),
                num: s.num,
                mac: s.mac.clone(),
                fixed_ip,
                map_x: s.map_x,
                map_y: s.map_y,
            },
        );
    }
    let real_stations: Vec<Workstation> = state
        .stations
        .iter()
        .filter(|s| s.is_real_lan && (!state.settings.auto_remove_offline || s.online))
        .cloned()
        .collect();
    let payload = PersistedData {
        settings: state.settings.clone(),
        policy: state.policy.clone(),
        real_stations,
        known_profiles,
        classes: state.classes.clone(),
        quizzes: state.quizzes.clone(),
        block_apps_text: state.block_apps_text.clone(),
        block_sites_text: state.block_sites_text.clone(),
        quick_launch_items: state.quick_launch_items.clone(),
        custom_games: state.custom_games.clone(),
        repair_logs: state.repair_logs.clone(),
        submissions: state.submissions.clone(),
        app_history: state.app_history.clone(),
        push_dest_base: state.push_dest_base,
        push_subfolder: state.push_subfolder.clone(),
        collect_subfolder: state.collect_subfolder.clone(),
        map_cols: state.view_opts.map_cols,
        map_zoom: state.view_opts.map_zoom,
        map_fit_all: state.view_opts.map_fit_all,
        report_cfg: state.report_cfg.clone(),
        game_grade_banks: state.snapshot_grade_banks(),
        active_game_grade: state.active_game_grade.clone(),
        auto_grade_by_class: state.auto_grade_by_class,
        game_questions: state.game_questions.clone(),
        game_title_input: state.game_title_input.clone(),
        puzzle_topic: state.puzzle.topic.clone(),
        puzzle_keyword: state.puzzle.keyword.clone(),
        puzzle_tiles: state.puzzle.tiles.clone(),
        synced_lan_sub_ids: state.synced_lan_sub_ids.iter().cloned().collect(),
        lan_exam_auto_tx: state.lan_exam_auto_tx,
        lan_exam_tx_col: state.lan_exam_tx_col,
        hide_seated_in_sidebar: state.hide_seated_in_sidebar,
    };
    let json = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    let path = state_file();
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn load_state_into(state: &mut AppState) -> bool {
    let path = state_file();
    let Ok(txt) = std::fs::read_to_string(&path) else {
        return false;
    };
    let Ok(data) = serde_json::from_str::<PersistedData>(&txt) else {
        return false;
    };
    state.settings = data.settings;
    state.policy = data.policy;
    state.known_profiles = data.known_profiles;
    for mut rs in data.real_stations.into_iter().rev() {
        // Ghi nhớ hồ sơ tên máy, IP cố định & địa chỉ MAC để khi máy bật lại hoặc gọi Wake-on-LAN vẫn dùng được
        state.known_profiles.entry(rs.id.clone()).or_insert(SavedStationProfile {
            name: rs.name.clone(),
            num: rs.num,
            mac: rs.mac.clone(),
            fixed_ip: if crate::model::is_valid_lan_ip(&rs.ip) {
                rs.ip.clone()
            } else {
                String::new()
            },
            map_x: rs.map_x,
            map_y: rs.map_y,
        });
        // Nếu bật "Tự động loại bỏ máy ngoại tuyến" (mặc định), KHÔNG nạp máy ngoại tuyến cũ lên màn hình!
        if !state.settings.auto_remove_offline {
            rs.online = false;
            rs.is_real_lan = true;
            rs.active_app.clear();
            rs.window_title.clear();
            if !state.stations.iter().any(|s| s.id == rs.id) {
                state.stations.insert(0, rs);
            }
        }
    }
    // Chấp nhận cả danh sách lớp trống (khi giáo viên đã xóa hết lớp mẫu)
    // Đồng thời tự động loại bỏ 3 lớp mẫu cũ ("Nguyễn Minh Anh"...) nếu còn sót trong state.json cũ
    let is_legacy_demo = data.classes.len() == 3
        && data.classes[0].name == "Lớp 7A"
        && data.classes[0]
            .students
            .first()
            .map(|s| s.name == "Nguyễn Minh Anh")
            .unwrap_or(false);
    state.classes = if is_legacy_demo { Vec::new() } else { data.classes };
    state.active_class_idx = 0;
    if !data.quizzes.is_empty() {
        state.quizzes = data.quizzes;
    }
    state.block_apps_text = data.block_apps_text;
    state.block_sites_text = data.block_sites_text;
    if !data.quick_launch_items.is_empty() {
        state.quick_launch_items = data.quick_launch_items;
    }
    state.custom_games = data.custom_games;
    state.repair_logs = data.repair_logs;
    state.submissions = data.submissions;
    state.app_history = data.app_history;
    if !data.push_subfolder.is_empty() || data.push_dest_base > 0 {
        state.push_dest_base = data.push_dest_base.min(4);
        state.push_subfolder = data.push_subfolder;
    }
    if !data.collect_subfolder.is_empty() {
        state.collect_subfolder = data.collect_subfolder;
    }
    if data.map_cols >= 2 {
        state.view_opts.map_cols = data.map_cols.clamp(2, 16);
    }
    if data.map_zoom >= 0.3 {
        state.view_opts.map_zoom = data.map_zoom.clamp(0.35, 1.5);
    }
    state.view_opts.map_fit_all = data.map_fit_all;
    state.report_cfg = data.report_cfg;
    state.auto_grade_by_class = data.auto_grade_by_class;
    state.synced_lan_sub_ids = data.synced_lan_sub_ids.into_iter().collect();
    state.lan_exam_auto_tx = data.lan_exam_auto_tx;
    state.lan_exam_tx_col = data.lan_exam_tx_col;
    state.hide_seated_in_sidebar = data.hide_seated_in_sidebar;

    let cur_level = state.settings.education_level;
    if !data.game_grade_banks.is_empty() {
        state.game_grade_banks = data.game_grade_banks;
        // Đảm bảo luôn có đủ các khối chuẩn của cấp học đang dùng (không ghi đè bộ giáo viên đã soạn)
        state.ensure_grade_banks_for_level(cur_level);
        let target_g = if !data.active_game_grade.trim().is_empty() {
            data.active_game_grade
        } else {
            cur_level.default_grade().to_string()
        };
        state.active_game_grade = target_g.clone();
        if let Some(b) = state.game_grade_banks.iter().find(|b| b.grade_key == target_g).cloned() {
            state.game_title_input = b.title;
            state.game_questions = b.questions;
            if !b.puzzle_tiles.is_empty() {
                state.puzzle.topic = b.puzzle_topic;
                state.puzzle.keyword = b.puzzle_keyword;
                state.puzzle.tiles = b.puzzle_tiles;
            }
        }
    } else {
        // Nâng cấp từ bản cũ (chưa chia khối): giữ lại bộ câu hỏi giáo viên đã soạn vào đúng Khối của lớp đầu tiên!
        let inferred_grade = state
            .classes
            .first()
            .and_then(|c| AppState::extract_grade_label(&c.name))
            .unwrap_or_else(|| cur_level.default_grade().to_string());
        state.game_grade_banks = AppState::default_grade_game_banks_for_level(cur_level);
        if !data.game_questions.is_empty() {
            if let Some(b) = state.game_grade_banks.iter_mut().find(|b| b.grade_key == inferred_grade) {
                b.questions = data.game_questions.clone();
                if !data.game_title_input.is_empty() {
                    b.title = data.game_title_input.clone();
                }
                if !data.puzzle_tiles.is_empty() {
                    b.puzzle_topic = data.puzzle_topic.clone();
                    b.puzzle_keyword = data.puzzle_keyword.clone();
                    b.puzzle_tiles = data.puzzle_tiles.clone();
                }
            }
        }
        state.active_game_grade = inferred_grade.clone();
        if let Some(b) = state.game_grade_banks.iter().find(|b| b.grade_key == inferred_grade).cloned() {
            state.game_title_input = b.title;
            state.game_questions = b.questions;
            if !b.puzzle_tiles.is_empty() {
                state.puzzle.topic = b.puzzle_topic;
                state.puzzle.keyword = b.puzzle_keyword;
                state.puzzle.tiles = b.puzzle_tiles;
            }
        }
    }
    for t in &mut state.puzzle.tiles {
        t.opened = false;
        t.wrong = false;
    }
    state.sync_game_grade_for_active_class();
    true
}

pub fn create_backup(state: &AppState) -> Result<String, String> {
    save_state(state)?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let fname = format!("backup_{ts}.json");
    let dst = backups_dir().join(&fname);
    std::fs::copy(state_file(), &dst).map_err(|e| e.to_string())?;

    // Keep 20 most recent backups (matching mechanics.json backup retention = 20)
    if let Ok(entries) = std::fs::read_dir(backups_dir()) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
            .collect();
        files.sort();
        if files.len() > 20 {
            for old in &files[..files.len() - 20] {
                let _ = std::fs::remove_file(old);
            }
        }
    }
    Ok(fname)
}

pub fn list_backups() -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(backups_dir()) {
        let mut files: Vec<_> = entries.flatten().collect();
        files.sort_by_key(|e| e.file_name());
        files.reverse();
        for e in files.into_iter().take(20) {
            let name = e.file_name().to_string_lossy().to_string();
            let sz = e.metadata().map(|m| m.len() / 1024).unwrap_or(0);
            out.push((name.clone(), format!("{name} ({} KB)", sz.max(1))));
        }
    }
    out
}

/// Write UTF-8 with BOM CSV file so Microsoft Excel renders Vietnamese diacritics accurately!
pub fn export_csv(filename: &str, headers: &[&str], rows: &[Vec<String>]) -> Result<PathBuf, String> {
    let path = exports_dir().join(filename);
    let mut content = String::from("\u{FEFF}"); // UTF-8 BOM for Excel
    content.push_str(&headers.iter().map(|h| csv_escape(h)).collect::<Vec<_>>().join(","));
    content.push('\n');
    for row in rows {
        content.push_str(&row.iter().map(|c| csv_escape(c)).collect::<Vec<_>>().join(","));
        content.push('\n');
    }
    std::fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(path)
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn open_in_explorer(path: &std::path::Path) {
    let _ = std::process::Command::new("explorer").arg(path).spawn();
}
