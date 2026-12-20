//! Hệ thống Tự động Báo cáo Hoạt động Máy trạm theo Từng Ngày & Theo Yêu cầu.
//! - Tự động ghi nhận liên tục trong quá trình phòng máy vận hành (không tốn thêm băng thông LAN).
//! - Lưu trữ độc lập từng ngày (`YYYY-MM-DD.json`) tại `%LOCALAPPDATA%\QuanLiPhongMay\GiaoVien\bao_cao_ngay\`
//! - Tự động xuất tệp Excel `.CSV` hàng ngày ra `Documents\QuanLiPhongMay\BaoCaoHoatDong\` và hỗ trợ xuất trang `.HTML` in ấn ký duyệt.

use crate::lan;
use crate::model::AppState;
use crate::theme::{ACCENT, AMBER, BLUE2, BLUE3, DANGER, INK, LINE, MUTED, OK, PANEL, PURPLE};
use crate::views_learning::card_frame;
use egui::{Color32, RichText, Stroke, Ui, Vec2};
use qlpm_common::proto::AgentStatus;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn def_true() -> bool {
    true
}
fn def_interval_min() -> u32 {
    5
}
fn def_hw_pct() -> u32 {
    90
}
fn def_watch_keywords() -> String {
    "youtube, facebook, tiktok, roblox, steam, game, chatgpt, gemini, zalo".into()
}

/// Cấu hình báo cáo tự động theo yêu cầu của giáo viên (được lưu bền vững trong state.json).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActivityReportConfig {
    #[serde(default = "def_true")]
    pub enabled: bool,
    #[serde(default = "def_true")]
    pub auto_export_csv: bool,
    #[serde(default = "def_interval_min")]
    pub auto_export_interval_min: u32,
    #[serde(default = "def_true")]
    pub track_sessions: bool,
    #[serde(default = "def_true")]
    pub track_apps: bool,
    #[serde(default = "def_true")]
    pub track_violations: bool,
    #[serde(default = "def_true")]
    pub track_learning: bool,
    #[serde(default = "def_true")]
    pub track_hardware: bool,
    #[serde(default = "def_hw_pct")]
    pub hw_alert_pct: u32,
    #[serde(default = "def_watch_keywords")]
    pub watch_keywords: String,
    /// Danh sách máy trạm cần báo cáo riêng theo yêu cầu (để trống = tự động báo cáo tất cả máy trạm).
    #[serde(default)]
    pub requested_stations: String,
}

impl Default for ActivityReportConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_export_csv: true,
            auto_export_interval_min: 5,
            track_sessions: true,
            track_apps: true,
            track_violations: true,
            track_learning: true,
            track_hardware: true,
            hw_alert_pct: 90,
            watch_keywords: def_watch_keywords(),
            requested_stations: String::new(),
        }
    }
}

impl ActivityReportConfig {
    pub fn matches_station(&self, station_name: &str, station_ip: &str) -> bool {
        let req = self.requested_stations.trim();
        if req.is_empty() {
            return true;
        }
        let sname_low = station_name.to_lowercase();
        let sip_low = station_ip.to_lowercase();
        req.split([',', ';', '\n'])
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .any(|tok| sname_low.contains(&tok) || sip_low == tok)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct StationDailySummary {
    pub station_id: String,
    pub station_name: String,
    pub ip: String,
    pub classes_seen: Vec<String>,
    pub students_seen: Vec<String>,
    pub first_seen: String,
    pub last_seen: String,
    pub online_secs: u32,
    pub connect_count: u32,
    pub disconnect_count: u32,
    pub submissions_count: u32,
    pub raise_hand_count: u32,
    pub quiz_answers_count: u32,
    pub violation_count: u32,
    pub app_secs: HashMap<String, u32>,
    pub last_window_title: String,
    pub peak_cpu: u32,
    pub peak_ram: u32,
}

impl StationDailySummary {
    pub fn top_apps_str(&self, limit: usize) -> String {
        let mut pairs: Vec<(&String, &u32)> = self
            .app_secs
            .iter()
            .filter(|(k, &v)| !k.is_empty() && *k != "explorer.exe" && v >= 2)
            .collect();
        pairs.sort_by(|a, b| b.1.cmp(a.1));
        if pairs.is_empty() {
            return "Màn hình Desktop".into();
        }
        pairs
            .into_iter()
            .take(limit)
            .map(|(app, &sec)| format!("{} ({})", app, fmt_duration_short(sec)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActivityLogEvent {
    pub time: String,
    pub class_name: String,
    pub station_id: String,
    pub station_name: String,
    pub student_name: String,
    /// "connect" | "app" | "alert" | "learn" | "hw"
    pub category: String,
    pub summary: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct DailyActivityReport {
    pub date: String,
    pub stations: HashMap<String, StationDailySummary>,
    pub events: Vec<ActivityLogEvent>,
}

pub struct ReportRuntimeState {
    pub today: DailyActivityReport,
    pub viewing_date: String,
    pub historical: Option<DailyActivityReport>,
    pub available_dates: Vec<String>,
    pub filter_station: String, // "ALL" hoặc station_name
    pub filter_class: String,   // "ALL" hoặc tên lớp
    pub filter_cat: String,     // "ALL" | "connect" | "app" | "alert" | "learn" | "hw"
    pub search_query: String,
    pub sub_tab: usize, // 0 = Tổng hợp theo từng máy, 1 = Nhật ký chi tiết theo giờ
    pub show_config: bool,
    pub dirty: bool,
    pub last_flush_clock: f64,
    pub last_status_clock: HashMap<String, f64>,
    pub last_app_title: HashMap<String, (String, String)>,
    pub alert_cooldowns: HashMap<(String, String), f64>,
}

impl ReportRuntimeState {
    pub fn new() -> Self {
        let today_str = lan::date_folder_str();
        let today_rep = load_report_json(&today_str).unwrap_or_else(|| DailyActivityReport {
            date: today_str.clone(),
            stations: HashMap::new(),
            events: Vec::new(),
        });
        let mut avail = list_saved_report_dates();
        if !avail.contains(&today_str) {
            avail.insert(0, today_str.clone());
        }
        Self {
            today: today_rep,
            viewing_date: today_str,
            historical: None,
            available_dates: avail,
            filter_station: "ALL".into(),
            filter_class: "ALL".into(),
            filter_cat: "ALL".into(),
            search_query: String::new(),
            sub_tab: 0,
            show_config: false,
            dirty: false,
            last_flush_clock: 0.0,
            last_status_clock: HashMap::new(),
            last_app_title: HashMap::new(),
            alert_cooldowns: HashMap::new(),
        }
    }

    pub fn active_report(&self) -> &DailyActivityReport {
        if self.viewing_date == self.today.date {
            &self.today
        } else {
            self.historical.as_ref().unwrap_or(&self.today)
        }
    }
}

pub fn fmt_duration_short(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}g {m:02}p")
    } else if m > 0 {
        format!("{m}p {s:02}s")
    } else {
        format!("{s}s")
    }
}

pub fn reports_json_dir() -> PathBuf {
    let d = crate::persistence::data_root().join("bao_cao_ngay");
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn reports_export_dir() -> PathBuf {
    let base = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    let docs = PathBuf::from(&base).join("Documents");
    let d = if docs.exists() {
        docs.join("QuanLiPhongMay").join("BaoCaoHoatDong")
    } else {
        crate::persistence::exports_dir().join("BaoCaoHoatDong")
    };
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn list_saved_report_dates() -> Vec<String> {
    let mut dates = Vec::new();
    if let Ok(rd) = std::fs::read_dir(reports_json_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    if stem.len() == 10 && stem.chars().nth(4) == Some('-') {
                        dates.push(stem.to_string());
                    }
                }
            }
        }
    }
    dates.sort();
    dates.reverse();
    dates
}

pub fn load_report_json(date: &str) -> Option<DailyActivityReport> {
    let p = reports_json_dir().join(format!("{date}.json"));
    let txt = std::fs::read_to_string(p).ok()?;
    serde_json::from_str::<DailyActivityReport>(&txt).ok()
}

pub fn save_report_json(rep: &DailyActivityReport) -> Result<PathBuf, String> {
    if rep.date.trim().is_empty() {
        return Err("Ngày báo cáo trống".into());
    }
    let p = reports_json_dir().join(format!("{}.json", rep.date));
    let tmp = p.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(rep).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(p)
}

/// Kiểm tra sang ngày mới (qua 00:00) thì tự động chốt sổ ngày hôm trước và khởi tạo sổ ngày mới.
fn ensure_current_date(cfg: &ActivityReportConfig, rt: &mut ReportRuntimeState, room_name: &str) {
    let now_date = lan::date_folder_str();
    if rt.today.date != now_date {
        if !rt.today.stations.is_empty() || !rt.today.events.is_empty() {
            let _ = save_report_json(&rt.today);
            if cfg.auto_export_csv {
                let _ = export_daily_summary_csv(&rt.today, None);
                let _ = export_daily_timeline_csv(&rt.today, None);
            }
            let _ = room_name;
        }
        let was_viewing_today = rt.viewing_date == rt.today.date;
        rt.today = load_report_json(&now_date).unwrap_or_else(|| DailyActivityReport {
            date: now_date.clone(),
            stations: HashMap::new(),
            events: Vec::new(),
        });
        if !rt.available_dates.contains(&now_date) {
            rt.available_dates.insert(0, now_date.clone());
        }
        if was_viewing_today {
            rt.viewing_date = now_date;
        }
        rt.last_status_clock.clear();
        rt.last_app_title.clear();
        rt.alert_cooldowns.clear();
        rt.dirty = false;
    }
}

fn push_event(rep: &mut DailyActivityReport, ev: ActivityLogEvent) {
    rep.events.insert(0, ev);
    if rep.events.len() > 3000 {
        rep.events.truncate(3000);
    }
}

#[allow(clippy::too_many_arguments)]
fn touch_station<'a>(
    rep: &'a mut DailyActivityReport,
    station_id: &str,
    station_name: &str,
    ip: &str,
    student_name: &str,
    class_name: &str,
    now_hms: &str,
) -> &'a mut StationDailySummary {
    let entry = rep
        .stations
        .entry(station_id.to_string())
        .or_insert_with(|| StationDailySummary {
            station_id: station_id.to_string(),
            station_name: station_name.to_string(),
            ip: ip.to_string(),
            first_seen: now_hms.to_string(),
            last_seen: now_hms.to_string(),
            ..Default::default()
        });
    if !station_name.is_empty() {
        entry.station_name = station_name.to_string();
    }
    if !ip.is_empty() {
        entry.ip = ip.to_string();
    }
    if entry.first_seen.is_empty() {
        entry.first_seen = now_hms.to_string();
    }
    entry.last_seen = now_hms.to_string();
    let cname = class_name.trim();
    if !cname.is_empty() && !entry.classes_seen.iter().any(|c| c == cname) {
        entry.classes_seen.push(cname.to_string());
    }
    let sname = student_name.trim();
    if !sname.is_empty() && !entry.students_seen.iter().any(|s| s == sname) {
        entry.students_seen.push(sname.to_string());
    }
    entry
}

pub fn on_station_connected(
    cfg: &ActivityReportConfig,
    rt: &mut ReportRuntimeState,
    room_name: &str,
    class_name: &str,
    station_id: &str,
    station_name: &str,
    ip: &str,
    student_name: &str,
    sim_clock: f64,
) {
    if !cfg.enabled || !cfg.matches_station(station_name, ip) {
        return;
    }
    ensure_current_date(cfg, rt, room_name);
    let now_hms = lan::now_hms_str();
    let st = touch_station(&mut rt.today, station_id, station_name, ip, student_name, class_name, &now_hms);
    st.connect_count = st.connect_count.saturating_add(1);
    rt.last_status_clock.insert(station_id.to_string(), sim_clock);
    if cfg.track_sessions {
        push_event(
            &mut rt.today,
            ActivityLogEvent {
                time: now_hms,
                class_name: class_name.to_string(),
                station_id: station_id.to_string(),
                station_name: station_name.to_string(),
                student_name: student_name.to_string(),
                category: "connect".into(),
                summary: "Kết nối vào phòng máy".into(),
                detail: format!("IP {ip} · Bắt đầu phiên hoạt động"),
            },
        );
    }
    rt.dirty = true;
}

pub fn on_station_disconnected(
    cfg: &ActivityReportConfig,
    rt: &mut ReportRuntimeState,
    room_name: &str,
    class_name: &str,
    station_id: &str,
    station_name: &str,
    ip: &str,
    student_name: &str,
) {
    if !cfg.enabled || !cfg.matches_station(station_name, ip) {
        return;
    }
    ensure_current_date(cfg, rt, room_name);
    let now_hms = lan::now_hms_str();
    let total_sec = {
        let st = touch_station(&mut rt.today, station_id, station_name, ip, student_name, class_name, &now_hms);
        st.disconnect_count = st.disconnect_count.saturating_add(1);
        st.online_secs
    };
    rt.last_status_clock.remove(station_id);
    if cfg.track_sessions {
        push_event(
            &mut rt.today,
            ActivityLogEvent {
                time: now_hms,
                class_name: class_name.to_string(),
                station_id: station_id.to_string(),
                station_name: station_name.to_string(),
                student_name: student_name.to_string(),
                category: "connect".into(),
                summary: "Ngắt kết nối / Tắt máy".into(),
                detail: format!("Tổng thời gian hoạt động trong ngày: {}", fmt_duration_short(total_sec)),
            },
        );
    }
    rt.dirty = true;
}

#[allow(clippy::too_many_arguments)]
pub fn on_station_status(
    cfg: &ActivityReportConfig,
    rt: &mut ReportRuntimeState,
    room_name: &str,
    class_name: &str,
    station_id: &str,
    station_name: &str,
    ip: &str,
    student_name: &str,
    status: &AgentStatus,
    abnormal_input: bool,
    sim_clock: f64,
) {
    if !cfg.enabled || !cfg.matches_station(station_name, ip) {
        return;
    }
    ensure_current_date(cfg, rt, room_name);
    let now_hms = lan::now_hms_str();

    let delta_secs = rt
        .last_status_clock
        .insert(station_id.to_string(), sim_clock)
        .map(|prev| (sim_clock - prev).round().clamp(1.0, 10.0) as u32)
        .unwrap_or(2);

    let app_clean = status.active_app.trim().to_lowercase();
    let title_clean = status.window_title.trim().to_string();

    {
        let st = touch_station(&mut rt.today, station_id, station_name, ip, student_name, class_name, &now_hms);
        if st.connect_count == 0 {
            st.connect_count = 1;
        }
        st.online_secs = st.online_secs.saturating_add(delta_secs);
        st.peak_cpu = st.peak_cpu.max(status.cpu_pct);
        st.peak_ram = st.peak_ram.max(status.ram_pct);
        if !app_clean.is_empty() {
            let e = st.app_secs.entry(app_clean.clone()).or_insert(0);
            *e = e.saturating_add(delta_secs);
        }
        if !title_clean.is_empty() {
            st.last_window_title = title_clean.clone();
        }
    }

    // 1) Theo dõi chuyển ứng dụng / tiêu đề trang web
    let prev_pair = rt
        .last_app_title
        .insert(station_id.to_string(), (app_clean.clone(), title_clean.clone()));
    let changed = prev_pair
        .as_ref()
        .map(|(pa, pt)| *pa != app_clean || (*pt != title_clean && !title_clean.is_empty()))
        .unwrap_or(true);

    if changed && !app_clean.is_empty() && app_clean != "explorer.exe" && cfg.track_apps {
        push_event(
            &mut rt.today,
            ActivityLogEvent {
                time: now_hms.clone(),
                class_name: class_name.to_string(),
                station_id: station_id.to_string(),
                station_name: station_name.to_string(),
                student_name: student_name.to_string(),
                category: "app".into(),
                summary: format!("Mở {app_clean}"),
                detail: if title_clean.is_empty() {
                    "Cửa sổ không tiêu đề".into()
                } else {
                    title_clean.clone()
                },
            },
        );
    }

    // 2) Kiểm tra từ khóa giám sát theo yêu cầu & thao tác bất thường
    if cfg.track_violations {
        let hay = format!("{app_clean} {}", title_clean.to_lowercase());
        for kw in cfg
            .watch_keywords
            .split([',', ';', '\n'])
            .map(|k| k.trim().to_lowercase())
            .filter(|k| !k.is_empty())
        {
            if hay.contains(&kw) {
                let key = (station_id.to_string(), format!("kw:{kw}"));
                let cool_ok = rt
                    .alert_cooldowns
                    .get(&key)
                    .map(|&last| sim_clock - last >= 45.0)
                    .unwrap_or(true);
                if cool_ok {
                    rt.alert_cooldowns.insert(key, sim_clock);
                    if let Some(st) = rt.today.stations.get_mut(station_id) {
                        st.violation_count = st.violation_count.saturating_add(1);
                    }
                    push_event(
                        &mut rt.today,
                        ActivityLogEvent {
                            time: now_hms.clone(),
                            class_name: class_name.to_string(),
                            station_id: station_id.to_string(),
                            station_name: station_name.to_string(),
                            student_name: student_name.to_string(),
                            category: "alert".into(),
                            summary: format!("Phát hiện từ khóa giám sát '{kw}'"),
                            detail: format!("{app_clean} — {title_clean}"),
                        },
                    );
                }
                break;
            }
        }

        if abnormal_input {
            let key = (station_id.to_string(), "abnormal_input".into());
            let cool_ok = rt
                .alert_cooldowns
                .get(&key)
                .map(|&last| sim_clock - last >= 30.0)
                .unwrap_or(true);
            if cool_ok {
                rt.alert_cooldowns.insert(key, sim_clock);
                if let Some(st) = rt.today.stations.get_mut(station_id) {
                    st.violation_count = st.violation_count.saturating_add(1);
                }
                push_event(
                    &mut rt.today,
                    ActivityLogEvent {
                        time: now_hms.clone(),
                        class_name: class_name.to_string(),
                        station_id: station_id.to_string(),
                        station_name: station_name.to_string(),
                        student_name: student_name.to_string(),
                        category: "alert".into(),
                        summary: "Thao tác chuột / bàn phím bất thường".into(),
                        detail: format!(
                            "{} nhấp chuột / {} phím trong 5 giây (đang mở: {})",
                            status.clicks_5s, status.keys_5s, app_clean
                        ),
                    },
                );
            }
        }
    }

    // 3) Cảnh báo phần cứng vượt ngưỡng
    if cfg.track_hardware && (status.cpu_pct >= cfg.hw_alert_pct || status.ram_pct >= cfg.hw_alert_pct) {
        let key = (station_id.to_string(), "hw_overload".into());
        let cool_ok = rt
            .alert_cooldowns
            .get(&key)
            .map(|&last| sim_clock - last >= 120.0)
            .unwrap_or(true);
        if cool_ok {
            rt.alert_cooldowns.insert(key, sim_clock);
            push_event(
                &mut rt.today,
                ActivityLogEvent {
                    time: now_hms,
                    class_name: class_name.to_string(),
                    station_id: station_id.to_string(),
                    station_name: station_name.to_string(),
                    student_name: student_name.to_string(),
                    category: "hw".into(),
                    summary: format!("Tải cao: CPU {}% · RAM {}%", status.cpu_pct, status.ram_pct),
                    detail: format!("Ổ cứng {}% · Ứng dụng chính: {}", status.disk_pct, app_clean),
                },
            );
        }
    }

    rt.dirty = true;
}

#[allow(clippy::too_many_arguments)]
pub fn on_learning_event(
    cfg: &ActivityReportConfig,
    rt: &mut ReportRuntimeState,
    room_name: &str,
    class_name: &str,
    station_id: &str,
    station_name: &str,
    ip: &str,
    student_name: &str,
    kind: &str, // "submit" | "hand" | "chat" | "quiz"
    summary: String,
    detail: String,
) {
    if !cfg.enabled || !cfg.matches_station(station_name, ip) {
        return;
    }
    ensure_current_date(cfg, rt, room_name);
    let now_hms = lan::now_hms_str();
    {
        let st = touch_station(&mut rt.today, station_id, station_name, ip, student_name, class_name, &now_hms);
        match kind {
            "submit" => st.submissions_count = st.submissions_count.saturating_add(1),
            "hand" => st.raise_hand_count = st.raise_hand_count.saturating_add(1),
            "quiz" => st.quiz_answers_count = st.quiz_answers_count.saturating_add(1),
            _ => {}
        }
    }
    if cfg.track_learning {
        push_event(
            &mut rt.today,
            ActivityLogEvent {
                time: now_hms,
                class_name: class_name.to_string(),
                station_id: station_id.to_string(),
                station_name: station_name.to_string(),
                student_name: student_name.to_string(),
                category: "learn".into(),
                summary,
                detail,
            },
        );
    }
    rt.dirty = true;
}

/// Ghi định kỳ báo cáo ngày ra đĩa và tự động cập nhật tệp Excel `.CSV` theo chu kỳ cấu hình.
pub fn tick_periodic_autosave(
    cfg: &ActivityReportConfig,
    rt: &mut ReportRuntimeState,
    room_name: &str,
    sim_clock: f64,
) {
    ensure_current_date(cfg, rt, room_name);
    if !rt.dirty {
        return;
    }
    let interval_secs = (cfg.auto_export_interval_min.clamp(1, 60) as f64) * 60.0;
    if sim_clock - rt.last_flush_clock >= interval_secs {
        flush_now(cfg, rt, room_name);
        rt.last_flush_clock = sim_clock;
    }
}

pub fn flush_now(cfg: &ActivityReportConfig, rt: &mut ReportRuntimeState, _room_name: &str) {
    if rt.today.stations.is_empty() && rt.today.events.is_empty() {
        rt.dirty = false;
        return;
    }
    let _ = save_report_json(&rt.today);
    if cfg.auto_export_csv {
        let _ = export_daily_summary_csv(&rt.today, None);
        let _ = export_daily_timeline_csv(&rt.today, None);
    }
    rt.dirty = false;
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn write_utf8_bom_csv(path: &Path, headers: &[&str], rows: &[Vec<String>]) -> Result<PathBuf, String> {
    let mut out = String::from("\u{FEFF}");
    out.push_str(&headers.iter().map(|h| csv_cell(h)).collect::<Vec<_>>().join(","));
    out.push('\n');
    for r in rows {
        out.push_str(&r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    std::fs::write(path, out).map_err(|e| e.to_string())?;
    Ok(path.to_path_buf())
}

pub fn export_daily_summary_csv(
    rep: &DailyActivityReport,
    station_filter: Option<&str>,
) -> Result<PathBuf, String> {
    let mut list: Vec<&StationDailySummary> = rep
        .stations
        .values()
        .filter(|s| station_filter.map(|f| f == "ALL" || s.station_name == f).unwrap_or(true))
        .collect();
    list.sort_by(|a, b| a.station_name.cmp(&b.station_name));

    let rows: Vec<Vec<String>> = list
        .into_iter()
        .map(|s| {
            vec![
                rep.date.clone(),
                s.station_name.clone(),
                s.ip.clone(),
                s.classes_seen.join("; "),
                s.students_seen.join("; "),
                s.first_seen.clone(),
                s.last_seen.clone(),
                fmt_duration_short(s.online_secs),
                s.connect_count.to_string(),
                s.top_apps_str(4),
                s.submissions_count.to_string(),
                s.raise_hand_count.to_string(),
                s.violation_count.to_string(),
                format!("{}% / {}%", s.peak_cpu, s.peak_ram),
            ]
        })
        .collect();

    let suffix = match station_filter {
        Some(st) if st != "ALL" && !st.is_empty() => {
            let clean: String = st.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
            format!("_{clean}")
        }
        _ => String::new(),
    };
    let path = reports_export_dir().join(format!("BaoCao_TongHop_{}{}.csv", rep.date, suffix));
    write_utf8_bom_csv(
        &path,
        &[
            "Ngày",
            "Máy trạm",
            "Địa chỉ IP",
            "Các lớp đã học",
            "Học sinh đã ngồi",
            "Giờ bắt đầu",
            "Giờ cuối",
            "Tổng thời gian bật",
            "Số lần kết nối",
            "Ứng dụng sử dụng nhiều nhất",
            "Số bài nộp",
            "Lượt giơ tay",
            "Số cảnh báo theo yêu cầu",
            "Đỉnh CPU / RAM",
        ],
        &rows,
    )
}

pub fn export_daily_timeline_csv(
    rep: &DailyActivityReport,
    station_filter: Option<&str>,
) -> Result<PathBuf, String> {
    let rows: Vec<Vec<String>> = rep
        .events
        .iter()
        .filter(|e| station_filter.map(|f| f == "ALL" || e.station_name == f).unwrap_or(true))
        .map(|e| {
            let cat_vn = match e.category.as_str() {
                "connect" => "Kết nối Bật/Tắt",
                "app" => "Ứng dụng & Web",
                "alert" => "Cảnh báo theo yêu cầu",
                "learn" => "Học tập & Nộp bài",
                "hw" => "Phần cứng",
                _ => "Khác",
            };
            vec![
                rep.date.clone(),
                e.time.clone(),
                e.class_name.clone(),
                e.station_name.clone(),
                e.student_name.clone(),
                cat_vn.to_string(),
                e.summary.clone(),
                e.detail.clone(),
            ]
        })
        .collect();

    let suffix = match station_filter {
        Some(st) if st != "ALL" && !st.is_empty() => {
            let clean: String = st.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
            format!("_{clean}")
        }
        _ => String::new(),
    };
    let path = reports_export_dir().join(format!("NhatKy_ChiTiet_{}{}.csv", rep.date, suffix));
    write_utf8_bom_csv(
        &path,
        &[
            "Ngày",
            "Giờ",
            "Lớp",
            "Máy trạm",
            "Học sinh",
            "Phân loại",
            "Hoạt động",
            "Chi tiết cửa sổ / Nội dung",
        ],
        &rows,
    )
}

fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Xuất trang Báo cáo Hoạt động Phòng máy định dạng HTML chuẩn đẹp (mở trên trình duyệt để In giấy / Xuất PDF ký duyệt).
pub fn export_printable_html(
    rep: &DailyActivityReport,
    room_name: &str,
    station_filter: &str,
    class_filter: &str,
) -> Result<PathBuf, String> {
    let mut stations: Vec<&StationDailySummary> = rep
        .stations
        .values()
        .filter(|s| station_filter == "ALL" || s.station_name == station_filter)
        .filter(|s| class_filter == "ALL" || s.classes_seen.iter().any(|c| c == class_filter))
        .collect();
    stations.sort_by(|a, b| a.station_name.cmp(&b.station_name));

    let total_secs: u32 = stations.iter().map(|s| s.online_secs).sum();
    let total_subs: u32 = stations.iter().map(|s| s.submissions_count).sum();
    let total_alerts: u32 = stations.iter().map(|s| s.violation_count).sum();

    let mut st_rows = String::new();
    for (idx, s) in stations.iter().enumerate() {
        let alert_style = if s.violation_count > 0 {
            "color:#dc2626;font-weight:700;"
        } else {
            "color:#16a34a;"
        };
        st_rows.push_str(&format!(
            "<tr><td>{}</td><td><b>{}</b><br><small>{}</small></td><td>{}</td><td>{}</td><td>{} – {}</td><td><b>{}</b></td><td>{}</td><td>{}</td><td style=\"{alert_style}\">{}</td></tr>\n",
            idx + 1,
            html_esc(&s.station_name),
            html_esc(&s.ip),
            html_esc(&s.classes_seen.join(", ")),
            html_esc(&s.students_seen.join(", ")),
            html_esc(&s.first_seen),
            html_esc(&s.last_seen),
            html_esc(&fmt_duration_short(s.online_secs)),
            html_esc(&s.top_apps_str(4)),
            s.submissions_count,
            s.violation_count
        ));
    }

    let mut ev_rows = String::new();
    for e in rep
        .events
        .iter()
        .filter(|e| station_filter == "ALL" || e.station_name == station_filter)
        .filter(|e| class_filter == "ALL" || e.class_name == class_filter)
        .take(400)
    {
        let (badge_txt, badge_bg) = match e.category.as_str() {
            "alert" => ("Cảnh báo", "#fee2e2;color:#991b1b"),
            "learn" => ("Học tập", "#dcfce7;color:#166534"),
            "connect" => ("Kết nối", "#e0f2fe;color:#075985"),
            "hw" => ("Phần cứng", "#fef3c7;color:#92400e"),
            _ => ("Ứng dụng", "#f1f5f9;color:#334155"),
        };
        ev_rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td><b>{}</b></td><td>{}</td><td><span style=\"padding:2px 8px;border-radius:4px;font-size:12px;background:{badge_bg}\">{}</span></td><td><b>{}</b> — {}</td></tr>\n",
            html_esc(&e.time),
            html_esc(&e.class_name),
            html_esc(&e.station_name),
            html_esc(&e.student_name),
            badge_txt,
            html_esc(&e.summary),
            html_esc(&e.detail),
        ));
    }

    let scope_note = match (station_filter == "ALL", class_filter == "ALL") {
        (true, true) => "Toàn bộ phòng máy".to_string(),
        (false, true) => format!("Máy trạm: {station_filter}"),
        (true, false) => format!("Lớp học: {class_filter}"),
        (false, false) => format!("Máy {station_filter} · Lớp {class_filter}"),
    };

    let html = format!(
        r#"<!DOCTYPE html>
<html lang="vi">
<head>
<meta charset="utf-8">
<title>Báo cáo Hoạt động Phòng máy — Ngày {date}</title>
<style>
  body {{ font-family: "Segoe UI", Tahoma, Arial, sans-serif; color: #0f172a; margin: 24px auto; max-width: 1180px; line-height: 1.45; }}
  h1 {{ color: #1e3a8a; margin-bottom: 4px; font-size: 22px; text-transform: uppercase; }}
  .meta {{ color: #475569; font-size: 14px; margin-bottom: 16px; }}
  .kpis {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 12px; margin-bottom: 20px; }}
  .kpi {{ border: 1px solid #cbd5e1; border-radius: 8px; padding: 10px 14px; background: #f8fafc; }}
  .kpi .v {{ font-size: 20px; font-weight: 700; color: #0f172a; }}
  .kpi .l {{ font-size: 12px; color: #64748b; }}
  table {{ width: 100%; border-collapse: collapse; margin-bottom: 24px; font-size: 13px; }}
  th, td {{ border: 1px solid #cbd5e1; padding: 7px 9px; text-align: left; vertical-align: top; }}
  th {{ background: #eff6ff; color: #1e3a8a; font-weight: 700; }}
  tr:nth-child(even) {{ background: #f8fafc; }}
  .sign {{ display: flex; justify-content: space-between; margin-top: 28px; font-size: 14px; }}
  .btn-print {{ background: #2563eb; color: #fff; border: none; padding: 8px 16px; border-radius: 6px; cursor: pointer; font-weight: 600; float: right; }}
  @media print {{ .btn-print {{ display: none; }} body {{ margin: 0; }} }}
</style>
</head>
<body>
  <button class="btn-print" onclick="window.print()">🖨 In báo cáo / Lưu PDF</button>
  <h1>Báo cáo Hoạt động Máy trạm Hàng ngày</h1>
  <div class="meta">
    <b>Đơn vị / Phòng máy:</b> {room} &nbsp;|&nbsp; <b>Ngày hoạt động:</b> {date} &nbsp;|&nbsp; <b>Phạm vi lọc:</b> {scope}
  </div>
  <div class="kpis">
    <div class="kpi"><div class="v">{st_cnt} máy</div><div class="l">Số máy trạm hoạt động</div></div>
    <div class="kpi"><div class="v">{tot_dur}</div><div class="l">Tổng thời lượng vận hành</div></div>
    <div class="kpi"><div class="v">{tot_sub} lượt</div><div class="l">Bài thực hành đã nộp</div></div>
    <div class="kpi"><div class="v" style="color:#dc2626">{tot_al} cảnh báo</div><div class="l">Phát hiện theo yêu cầu giám sát</div></div>
  </div>

  <h2 style="font-size:16px;color:#1e3a8a">I. Tổng hợp hoạt động theo từng máy trạm trong ngày</h2>
  <table>
    <thead>
      <tr><th>STT</th><th>Máy trạm</th><th>Lớp</th><th>Học sinh sử dụng</th><th>Khung giờ</th><th>Tổng thời gian</th><th>Ứng dụng sử dụng chính</th><th>Bài nộp</th><th>Cảnh báo</th></tr>
    </thead>
    <tbody>
      {st_rows}
    </tbody>
  </table>

  <h2 style="font-size:16px;color:#1e3a8a">II. Nhật ký chi tiết quá trình hoạt động ({ev_cnt} sự kiện gần nhất)</h2>
  <table>
    <thead>
      <tr><th>Giờ</th><th>Lớp</th><th>Máy trạm</th><th>Học sinh</th><th>Loại</th><th>Nội dung hoạt động chi tiết</th></tr>
    </thead>
    <tbody>
      {ev_rows}
    </tbody>
  </table>

  <div class="sign">
    <div><i>Hệ thống Quản lí phòng máy AI — {author}</i></div>
    <div style="text-align:center;min-width:240px">
      <b>Giáo viên / Cán bộ phụ trách phòng máy</b><br>
      <i>(Ký và ghi rõ họ tên)</i><br><br><br><br>
    </div>
  </div>
</body>
</html>"#,
        date = html_esc(&rep.date),
        room = html_esc(room_name),
        scope = html_esc(&scope_note),
        st_cnt = stations.len(),
        tot_dur = html_esc(&fmt_duration_short(total_secs)),
        tot_sub = total_subs,
        tot_al = total_alerts,
        st_rows = st_rows,
        ev_cnt = rep.events.len().min(400),
        ev_rows = ev_rows,
        author = html_esc(qlpm_common::AUTHOR_SHORT),
    );

    let suffix = if station_filter != "ALL" {
        let clean: String = station_filter.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        format!("_{clean}")
    } else {
        String::new()
    };
    let path = reports_export_dir().join(format!("BaoCao_PhongMay_{}{}.html", rep.date, suffix));
    std::fs::write(&path, html).map_err(|e| e.to_string())?;
    Ok(path)
}

/// ================= GIAO DIỆN BÁO CÁO HOẠT ĐỘNG TỰ ĐỘNG THEO NGÀY =================
pub fn draw_reports_tab(ui: &mut Ui, state: &mut AppState) {
    let today_date = state.report_rt.today.date.clone();

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(4.0);

        // THANH TIÊU ĐỀ & CHỌN NGÀY / XUẤT BÁO CÁO NHANH
        card_frame().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("📊 Báo cáo Hoạt động Máy trạm Tự động theo Từng Ngày")
                        .size(16.0)
                        .strong()
                        .color(BLUE3),
                );
                let status_pill = if state.report_cfg.enabled {
                    ("● ĐANG TỰ ĐỘNG GHI NHẬN", OK)
                } else {
                    ("⏸ ĐANG TẠM DỪNG GHI", AMBER)
                };
                ui.label(RichText::new(status_pill.0).size(12.0).strong().color(status_pill.1));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("📂 Mở thư mục Báo cáo").clicked() {
                        let d = reports_export_dir();
                        crate::persistence::open_in_explorer(&d);
                    }
                    let cfg_lbl = if state.report_rt.show_config {
                        "▲ Ẩn cấu hình yêu cầu"
                    } else {
                        "⚙ Thiết lập yêu cầu báo cáo tự động"
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(cfg_lbl).strong().color(Color32::WHITE))
                                .fill(if state.report_rt.show_config { BLUE3 } else { PURPLE }),
                        )
                        .clicked()
                    {
                        state.report_rt.show_config = !state.report_rt.show_config;
                    }
                });
            });

            // KHUNG CẤU HÌNH YÊU CẦU BÁO CÁO TỰ ĐỘNG (MỞ KHI BẤM NÚT)
            if state.report_rt.show_config {
                ui.add_space(8.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xF8, 0xFA, 0xFC))
                    .stroke(Stroke::new(1.0_f32, BLUE2))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        let mut changed = false;
                        ui.horizontal_wrapped(|ui| {
                            changed |= ui
                                .checkbox(
                                    &mut state.report_cfg.enabled,
                                    RichText::new("Bật tự động ghi nhận hoạt động máy trạm suốt quá trình vận hành").strong(),
                                )
                                .changed();
                            ui.separator();
                            changed |= ui
                                .checkbox(
                                    &mut state.report_cfg.auto_export_csv,
                                    "Tự động xuất & cập nhật tệp Excel (.CSV) theo từng ngày",
                                )
                                .changed();
                            if state.report_cfg.auto_export_csv {
                                ui.label("Chu kỳ lưu:");
                                changed |= ui
                                    .add(egui::Slider::new(&mut state.report_cfg.auto_export_interval_min, 1..=30).suffix(" phút"))
                                    .changed();
                            }
                        });

                        ui.add_space(4.0);
                        ui.label(RichText::new("Chọn các nội dung cần đưa vào báo cáo tự động:").size(12.5).strong().color(BLUE3));
                        ui.horizontal_wrapped(|ui| {
                            changed |= ui.checkbox(&mut state.report_cfg.track_sessions, "Thời gian Bật/Tắt & Tổng giờ máy").changed();
                            changed |= ui.checkbox(&mut state.report_cfg.track_apps, "Phần mềm & Tiêu đề trang Web").changed();
                            changed |= ui.checkbox(&mut state.report_cfg.track_violations, "Cảnh báo từ khóa & Thao tác bất thường").changed();
                            changed |= ui.checkbox(&mut state.report_cfg.track_learning, "Nộp bài, Trắc nghiệm & Giơ tay").changed();
                            changed |= ui.checkbox(&mut state.report_cfg.track_hardware, "Quá tải phần cứng").changed();
                            if state.report_cfg.track_hardware {
                                changed |= ui
                                    .add(egui::Slider::new(&mut state.report_cfg.hw_alert_pct, 75..=99).prefix("CPU/RAM > ").suffix("%"))
                                    .changed();
                            }
                        });

                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Từ khóa giám sát theo yêu cầu (báo cáo ngay khi xuất hiện trên cửa sổ máy trạm):").size(12.0));
                            changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.report_cfg.watch_keywords)
                                        .desired_width(430.0)
                                        .hint_text("VD: youtube, facebook, tiktok, roblox, chatgpt..."),
                                )
                                .changed();
                        });

                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Máy trạm yêu cầu theo dõi riêng (để trống = tất cả máy):").size(12.0));
                            changed |= ui
                                .add(
                                    egui::TextEdit::singleline(&mut state.report_cfg.requested_stations)
                                        .desired_width(260.0)
                                        .hint_text("Để trống = Toàn phòng, hoặc VD: may02, may08"),
                                )
                                .changed();
                            if !state.selected.is_empty() && ui.small_button("Lấy các máy đang chọn trên sơ đồ").clicked() {
                                let names: Vec<String> = state
                                    .stations
                                    .iter()
                                    .filter(|s| state.selected.contains(&s.id))
                                    .map(|s| s.name.clone())
                                    .collect();
                                state.report_cfg.requested_stations = names.join(", ");
                                changed = true;
                            }
                            if !state.report_cfg.requested_stations.is_empty() && ui.small_button("Đặt lại Toàn phòng").clicked() {
                                state.report_cfg.requested_stations.clear();
                                changed = true;
                            }
                        });

                        if changed {
                            state.dirty_save = true;
                        }
                    });
            }

            ui.add_space(8.0);

            // DÒNG LỌC THEO NGÀY - MÁY TRẠM - LỚP HỌC - XUẤT BÁO CÁO
            let mut picked_new_date: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("📅 Ngày hoạt động:").strong());
                let cur_date_lbl = if state.report_rt.viewing_date == today_date {
                    format!("{} (Hôm nay)", state.report_rt.viewing_date)
                } else {
                    state.report_rt.viewing_date.clone()
                };
                egui::ComboBox::from_id_salt("rep_date_sel")
                    .selected_text(cur_date_lbl)
                    .width(165.0)
                    .show_ui(ui, |ui| {
                        for d in &state.report_rt.available_dates {
                            let lbl = if *d == today_date {
                                format!("{d} (Hôm nay)")
                            } else {
                                d.clone()
                            };
                            if ui.selectable_label(state.report_rt.viewing_date == *d, lbl).clicked() {
                                picked_new_date = Some(d.clone());
                            }
                        }
                    });
                if ui.small_button("⟳ Quét danh sách ngày").clicked() {
                    let mut avail = list_saved_report_dates();
                    if !avail.contains(&today_date) {
                        avail.insert(0, today_date.clone());
                    }
                    state.report_rt.available_dates = avail;
                }

                // Danh sách máy và lớp có mặt trong báo cáo ngày đang chọn
                let (station_names, class_names) = {
                    let rep = state.report_rt.active_report();
                    let mut st_list: Vec<String> = rep.stations.values().map(|s| s.station_name.clone()).collect();
                    st_list.sort();
                    st_list.dedup();
                    let mut cls_list: Vec<String> = Vec::new();
                    for s in rep.stations.values() {
                        for c in &s.classes_seen {
                            if !c.is_empty() && !cls_list.contains(c) {
                                cls_list.push(c.clone());
                            }
                        }
                    }
                    cls_list.sort();
                    (st_list, cls_list)
                };

                ui.label("🖥 Máy trạm:");
                let st_sel_lbl = if state.report_rt.filter_station == "ALL" {
                    "Tất cả máy trạm".into()
                } else {
                    state.report_rt.filter_station.clone()
                };
                egui::ComboBox::from_id_salt("rep_st_sel")
                    .selected_text(st_sel_lbl)
                    .width(135.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.report_rt.filter_station, "ALL".into(), "Tất cả máy trạm");
                        for sn in station_names {
                            ui.selectable_value(&mut state.report_rt.filter_station, sn.clone(), sn);
                        }
                    });

                ui.label("🏫 Lớp:");
                let cls_sel_lbl = if state.report_rt.filter_class == "ALL" {
                    "Tất cả lớp".into()
                } else {
                    state.report_rt.filter_class.clone()
                };
                egui::ComboBox::from_id_salt("rep_cls_sel")
                    .selected_text(cls_sel_lbl)
                    .width(115.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.report_rt.filter_class, "ALL".into(), "Tất cả lớp");
                        for cn in class_names {
                            ui.selectable_value(&mut state.report_rt.filter_class, cn.clone(), cn);
                        }
                    });

                ui.separator();

                if ui
                    .add(egui::Button::new(RichText::new("📊 Xuất Excel Tổng hợp (.CSV)").strong().color(Color32::WHITE)).fill(OK))
                    .clicked()
                {
                    flush_now(&state.report_cfg, &mut state.report_rt, &state.settings.room_name);
                    let f_st = state.report_rt.filter_station.clone();
                    let res = export_daily_summary_csv(state.report_rt.active_report(), Some(&f_st));
                    match res {
                        Ok(p) => {
                            crate::persistence::open_in_explorer(p.parent().unwrap_or(&p));
                            state.toast(format!("✔ Đã xuất bảng tổng hợp ngày ra Excel CSV: {}", p.display()), false);
                        }
                        Err(e) => state.toast(format!("Lỗi xuất CSV: {e}"), true),
                    }
                }
                if ui
                    .add(egui::Button::new(RichText::new("📋 Xuất Nhật ký (.CSV)").color(Color32::WHITE)).fill(BLUE2))
                    .clicked()
                {
                    flush_now(&state.report_cfg, &mut state.report_rt, &state.settings.room_name);
                    let f_st = state.report_rt.filter_station.clone();
                    let res = export_daily_timeline_csv(state.report_rt.active_report(), Some(&f_st));
                    match res {
                        Ok(p) => {
                            crate::persistence::open_in_explorer(p.parent().unwrap_or(&p));
                            state.toast(format!("✔ Đã xuất nhật ký chi tiết ngày ra Excel CSV: {}", p.display()), false);
                        }
                        Err(e) => state.toast(format!("Lỗi xuất CSV: {e}"), true),
                    }
                }
                if ui
                    .add(egui::Button::new(RichText::new("🖨 Xuất Báo cáo In / PDF (.HTML)").strong().color(Color32::WHITE)).fill(ACCENT))
                    .clicked()
                {
                    flush_now(&state.report_cfg, &mut state.report_rt, &state.settings.room_name);
                    let f_st = state.report_rt.filter_station.clone();
                    let f_cls = state.report_rt.filter_class.clone();
                    let rname = if state.settings.school_name.trim().is_empty() {
                    format!("{} ({})", state.settings.room_name, state.settings.education_level.short_label())
                } else {
                    format!(
                        "{} — {} ({})",
                        state.settings.school_name.trim(),
                        state.settings.room_name,
                        state.settings.education_level.short_label()
                    )
                };
                    let res = export_printable_html(state.report_rt.active_report(), &rname, &f_st, &f_cls);
                    match res {
                        Ok(p) => {
                            let _ = std::process::Command::new("cmd")
                                .args(["/c", "start", "", &p.to_string_lossy()])
                                .spawn();
                            state.toast(format!("🖨 Đã tạo & mở trang báo cáo in ấn: {}", p.display()), false);
                        }
                        Err(e) => state.toast(format!("Lỗi xuất báo cáo HTML: {e}"), true),
                    }
                }
            });

            if let Some(nd) = picked_new_date {
                flush_now(&state.report_cfg, &mut state.report_rt, &state.settings.room_name);
                if nd == today_date {
                    state.report_rt.historical = None;
                } else {
                    state.report_rt.historical = load_report_json(&nd);
                }
                state.report_rt.viewing_date = nd;
            }
        });

        ui.add_space(8.0);

        // CHỤP DỮ LIỆU ĐANG HIỂN THỊ ĐỂ VẼ KPI + BẢNG MÀ KHÔNG XUNG ĐỘT MƯỢN (BORROW)
        let f_st = state.report_rt.filter_station.clone();
        let f_cls = state.report_rt.filter_class.clone();
        let f_cat = state.report_rt.filter_cat.clone();
        let kw_q = state.report_rt.search_query.trim().to_lowercase();

        let (summary_rows, event_rows, kpi_machines, kpi_secs, kpi_subs, kpi_alerts, top_room_app) = {
            let rep = state.report_rt.active_report();
            let mut st_vec: Vec<StationDailySummary> = rep
                .stations
                .values()
                .filter(|s| f_st == "ALL" || s.station_name == f_st)
                .filter(|s| f_cls == "ALL" || s.classes_seen.iter().any(|c| c == &f_cls))
                .filter(|s| {
                    kw_q.is_empty()
                        || s.station_name.to_lowercase().contains(&kw_q)
                        || s.students_seen.iter().any(|st| st.to_lowercase().contains(&kw_q))
                        || s.ip.contains(&kw_q)
                })
                .cloned()
                .collect();
            st_vec.sort_by(|a, b| a.station_name.cmp(&b.station_name));

            let mut room_apps: HashMap<String, u32> = HashMap::new();
            let mut tot_sec = 0u32;
            let mut tot_sub = 0u32;
            let mut tot_al = 0u32;
            for s in &st_vec {
                tot_sec = tot_sec.saturating_add(s.online_secs);
                tot_sub = tot_sub.saturating_add(s.submissions_count);
                tot_al = tot_al.saturating_add(s.violation_count);
                for (app, &sc) in &s.app_secs {
                    if !app.is_empty() && app != "explorer.exe" {
                        *room_apps.entry(app.clone()).or_insert(0) += sc;
                    }
                }
            }
            let top_app = room_apps
                .into_iter()
                .max_by_key(|(_, v)| *v)
                .map(|(k, v)| format!("{k} ({})", fmt_duration_short(v)))
                .unwrap_or_else(|| "Chưa ghi nhận".into());

            let ev_vec: Vec<ActivityLogEvent> = rep
                .events
                .iter()
                .filter(|e| f_st == "ALL" || e.station_name == f_st)
                .filter(|e| f_cls == "ALL" || e.class_name == f_cls)
                .filter(|e| f_cat == "ALL" || e.category == f_cat)
                .filter(|e| {
                    kw_q.is_empty()
                        || e.station_name.to_lowercase().contains(&kw_q)
                        || e.student_name.to_lowercase().contains(&kw_q)
                        || e.summary.to_lowercase().contains(&kw_q)
                        || e.detail.to_lowercase().contains(&kw_q)
                })
                .take(500)
                .cloned()
                .collect();

            (st_vec, ev_vec, rep.stations.len(), tot_sec, tot_sub, tot_al, top_app)
        };

        // DẢI THẺ CHỈ SỐ TỔNG QUAN TRONG NGÀY (KPI CARDS)
        ui.columns(5, |cols| {
            let cards = [
                ("🖥 Máy hoạt động", format!("{} / {kpi_machines} máy", summary_rows.len()), BLUE3),
                ("⏱ Tổng giờ vận hành", fmt_duration_short(kpi_secs), OK),
                ("📂 Bài nộp trong ngày", format!("{kpi_subs} lượt"), ACCENT),
                (
                    "⚠ Cảnh báo yêu cầu",
                    format!("{kpi_alerts} sự kiện"),
                    if kpi_alerts > 0 { DANGER } else { OK },
                ),
                ("🔥 Ứng dụng nhiều nhất", top_room_app, PURPLE),
            ];
            for (i, (title, val, col)) in cards.iter().enumerate() {
                egui::Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(&mut cols[i], |ui| {
                        ui.label(RichText::new(*title).size(11.5).color(MUTED));
                        ui.label(RichText::new(val).size(15.0).strong().color(*col));
                    });
            }
        });

        ui.add_space(8.0);

        // CHUYỂN ĐỔI 2 CHẾ ĐỘ XEM: TỔNG HỢP TỪNG MÁY <-> NHẬT KÝ CHI TIẾT THEO GIỜ
        card_frame().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(
                        state.report_rt.sub_tab == 0,
                        RichText::new(format!("📊 1. Bảng tổng hợp theo từng máy trạm ({})", summary_rows.len()))
                            .size(13.5)
                            .strong(),
                    )
                    .clicked()
                {
                    state.report_rt.sub_tab = 0;
                }
                if ui
                    .selectable_label(
                        state.report_rt.sub_tab == 1,
                        RichText::new(format!("🕒 2. Nhật ký chi tiết quá trình hoạt động ({})", event_rows.len()))
                            .size(13.5)
                            .strong(),
                    )
                    .clicked()
                {
                    state.report_rt.sub_tab = 1;
                }
                ui.separator();

                if state.report_rt.sub_tab == 1 {
                    for (code, lbl) in [
                        ("ALL", "Tất cả"),
                        ("connect", "Kết nối"),
                        ("app", "Ứng dụng & Web"),
                        ("alert", "⚠ Cảnh báo"),
                        ("learn", "Học tập & Nộp bài"),
                        ("hw", "Phần cứng"),
                    ] {
                        if ui.selectable_label(state.report_rt.filter_cat == code, lbl).clicked() {
                            state.report_rt.filter_cat = code.into();
                        }
                    }
                }

                ui.add(
                    egui::TextEdit::singleline(&mut state.report_rt.search_query)
                        .desired_width(210.0)
                        .hint_text("🔍 Tìm máy, học sinh, ứng dụng, từ khóa..."),
                );
                if state.report_rt.filter_station != "ALL" && ui.small_button("✖ Bỏ lọc máy riêng").clicked() {
                    state.report_rt.filter_station = "ALL".into();
                }
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            if state.report_rt.sub_tab == 0 {
                if summary_rows.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(28.0);
                        ui.label(
                            RichText::new("Chưa có dữ liệu hoạt động máy trạm nào trong ngày / bộ lọc đã chọn.")
                                .size(13.5)
                                .color(MUTED),
                        );
                        ui.label(
                            RichText::new("Ngay khi các máy trạm kết nối và làm việc, hệ thống sẽ tự động tổng hợp thời gian bật, ứng dụng mở, bài nộp và cảnh báo cho từng máy tại đây.")
                                .size(12.0)
                                .color(MUTED),
                        );
                        ui.add_space(20.0);
                    });
                } else {
                    let mut jump_to_station: Option<String> = None;
                    let mut print_single_station: Option<String> = None;

                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        egui::Grid::new("daily_station_summary_grid")
                            .striped(true)
                            .num_columns(10)
                            .spacing([14.0, 6.0])
                            .min_col_width(48.0)
                            .show(ui, |ui| {
                                for h in [
                                    "Máy trạm",
                                    "Lớp học",
                                    "Học sinh sử dụng",
                                    "Khung giờ",
                                    "Tổng thời gian",
                                    "Kết nối",
                                    "Phần mềm dùng nhiều nhất",
                                    "Bài nộp",
                                    "Cảnh báo",
                                    "Báo cáo riêng",
                                ] {
                                    ui.label(RichText::new(h).strong().color(BLUE3));
                                }
                                ui.end_row();

                                for s in &summary_rows {
                                    ui.label(RichText::new(format!("{} ({})", s.station_name, s.ip)).strong());
                                    ui.label(if s.classes_seen.is_empty() {
                                        "-".into()
                                    } else {
                                        s.classes_seen.join(", ")
                                    });
                                    let stu_txt = if s.students_seen.is_empty() {
                                        "-".into()
                                    } else {
                                        s.students_seen.join(", ")
                                    };
                                    ui.label(stu_txt);
                                    ui.label(format!("{} – {}", s.first_seen, s.last_seen));
                                    ui.label(RichText::new(fmt_duration_short(s.online_secs)).strong().color(OK));
                                    ui.label(format!("{} lần", s.connect_count));
                                    ui.label(s.top_apps_str(3));
                                    ui.label(format!("{}", s.submissions_count));
                                    if s.violation_count > 0 {
                                        ui.label(RichText::new(format!("⚠ {}", s.violation_count)).strong().color(DANGER));
                                    } else {
                                        ui.label(RichText::new("0").color(MUTED));
                                    }
                                    ui.horizontal(|ui| {
                                        if ui.small_button("🔍 Nhật ký").clicked() {
                                            jump_to_station = Some(s.station_name.clone());
                                        }
                                        if ui.small_button("🖨 In riêng").clicked() {
                                            print_single_station = Some(s.station_name.clone());
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });

                    if let Some(st_name) = jump_to_station {
                        state.report_rt.filter_station = st_name;
                        state.report_rt.sub_tab = 1;
                    }
                    if let Some(st_name) = print_single_station {
                        flush_now(&state.report_cfg, &mut state.report_rt, &state.settings.room_name);
                        let rname = if state.settings.school_name.trim().is_empty() {
                    format!("{} ({})", state.settings.room_name, state.settings.education_level.short_label())
                } else {
                    format!(
                        "{} — {} ({})",
                        state.settings.school_name.trim(),
                        state.settings.room_name,
                        state.settings.education_level.short_label()
                    )
                };
                        if let Ok(p) = export_printable_html(state.report_rt.active_report(), &rname, &st_name, "ALL") {
                            let _ = std::process::Command::new("cmd")
                                .args(["/c", "start", "", &p.to_string_lossy()])
                                .spawn();
                            state.toast(format!("🖨 Đã xuất báo cáo riêng cho {st_name}: {}", p.display()), false);
                        }
                    }
                }
            } else if event_rows.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(RichText::new("Chưa có sự kiện chi tiết nào khớp với bộ lọc hiện tại.").color(MUTED));
                    ui.add_space(20.0);
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("daily_events_scroll")
                    .max_height(460.0)
                    .show(ui, |ui| {
                        egui::Grid::new("daily_events_grid")
                            .striped(true)
                            .num_columns(6)
                            .spacing([12.0, 5.0])
                            .show(ui, |ui| {
                                for h in ["Giờ", "Lớp", "Máy trạm", "Học sinh", "Phân loại", "Nội dung hoạt động / Cửa sổ chi tiết"] {
                                    ui.label(RichText::new(h).strong().color(BLUE3));
                                }
                                ui.end_row();

                                for e in &event_rows {
                                    ui.label(&e.time);
                                    ui.label(if e.class_name.is_empty() { "-" } else { &e.class_name });
                                    ui.label(RichText::new(&e.station_name).strong());
                                    ui.label(if e.student_name.is_empty() { "-" } else { &e.student_name });
                                    let (cat_lbl, cat_col) = match e.category.as_str() {
                                        "alert" => ("⚠ Cảnh báo", DANGER),
                                        "learn" => ("✔ Học tập", OK),
                                        "connect" => ("🔌 Kết nối", BLUE2),
                                        "hw" => ("⚙ Phần cứng", AMBER),
                                        _ => ("💻 Ứng dụng", INK),
                                    };
                                    ui.label(RichText::new(cat_lbl).color(cat_col).strong());
                                    ui.label(format!("{} — {}", e.summary, e.detail));
                                    ui.end_row();
                                }
                            });
                    });
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "📁 Thư mục tự động lưu báo cáo Excel hàng ngày: {}",
                    reports_export_dir().display()
                ))
                .size(11.5)
                .color(MUTED),
            );
            let _ = Vec2::ZERO;
        });
    });
}
