#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod exam_server;
mod lan;
mod model;
mod persistence;
mod reports;
mod theme;
mod views_admin;
mod views_learning;
mod views_room;

use eframe::egui;
use egui::{Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use lan::ServerEvent;
use model::{
    AppHistoryEntry, AppState, HelpEvent, MainTab, RoomView, RunningApp, SortBy, StationFilter,
    SubmissionEntry, Workstation,
};
use qlpm_common::proto::ToAgent;
use std::collections::HashMap;
use std::path::PathBuf;
use theme::{
    paint_ribbon_icon, RibbonIcon, ACCENT, AMBER, BLUE, BLUE3, DANGER, INK, MUTED, OK, PANEL,
    RIBBON_BG,
};

fn parse_screenshot_arg() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--screenshot" {
            if let Some(p) = args.next() {
                return Some(PathBuf::from(p));
            }
        } else if let Some(rest) = arg.strip_prefix("--screenshot=") {
            return Some(PathBuf::from(rest));
        }
    }
    None
}

fn load_app_icon() -> Option<std::sync::Arc<egui::IconData>> {
    let img = image::load_from_memory(include_bytes!("../assets/icon_64.png"))
        .ok()?
        .into_rgba8();
    let (width, height) = img.dimensions();
    Some(std::sync::Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn parse_import_roster_arg() -> Option<(PathBuf, bool)> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut path: Option<PathBuf> = None;
    let mut with_scores = false;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--import-roster" && i + 1 < args.len() {
            path = Some(PathBuf::from(&args[i + 1]));
            i += 1;
        } else if args[i] == "--with-scores" {
            with_scores = true;
        }
        i += 1;
    }
    path.map(|p| (p, with_scores))
}

fn main() -> eframe::Result<()> {
    if let Some((roster_path, with_scores)) = parse_import_roster_arg() {
        let mut state = AppState::new("127.0.0.1".into(), false, String::new());
        let _ = persistence::load_state_into(&mut state);
        match views_learning::read_roster_file_any(&roster_path) {
            Ok(txt) => {
                let fallback = roster_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Lớp mới".into());
                let parsed = views_learning::parse_bulk_rosters(&txt, &fallback, with_scores);
                let (c_cnt, s_cnt) = views_learning::apply_imported_rosters(&mut state, parsed, false);
                let _ = persistence::save_state(&state);
                if c_cnt == 0 || s_cnt == 0 {
                    std::process::exit(2);
                }
                return Ok(());
            }
            Err(_) => std::process::exit(1),
        }
    }

    let screenshot_path = parse_screenshot_arg();
    let is_screenshot = screenshot_path.is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Quản lí phòng máy AI")
        .with_inner_size([1366.0, 820.0])
        .with_min_inner_size([960.0, 620.0]);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    if is_screenshot {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    #[cfg(target_os = "macos")]
    if is_screenshot {
        use eframe::winit::platform::macos::EventLoopBuilderExtMacOS;
        options.event_loop_builder = Some(Box::new(|builder| {
            builder.with_activate_ignoring_other_apps(false);
        }));
    }

    eframe::run_native(
        "Quản lí phòng máy AI",
        options,
        Box::new(move |cc| {
            theme::setup_fonts_and_style(&cc.egui_ctx);
            let mut state = AppState::new(lan::detect_local_ip(), false, "Đang khởi động...".into());
            persistence::load_state_into(&mut state);
            if is_screenshot {
                state.lan_only_mode = false;
            }
            let bks = persistence::list_backups();
            if !bks.is_empty() {
                state.backups = bks;
            }
            let mut identities = HashMap::new();
            for s in state.stations.iter().filter(|s| s.is_real_lan) {
                identities.insert(s.id.clone(), (s.name.clone(), s.student_name.clone()));
            }
            let lan_handle = lan::start_lan_services(
                state.settings.tcp_port,
                state.settings.udp_port,
                state.settings.room_key.clone(),
                state.settings.room_name.clone(),
                identities,
                cc.egui_ctx.clone(),
            );
            state.local_ip = lan_handle.local_ip.clone();
            state.lan_listening = lan_handle.listening;
            state.lan_status = lan_handle.status.clone();
            Ok(Box::new(LabConsoleApp {
                state,
                lan_handle,
                screenshot_path,
                frame_count: 0,
                screenshot_requested: false,
            }))
        }),
    )
}

struct LabConsoleApp {
    state: AppState,
    lan_handle: lan::LanHandle,
    screenshot_path: Option<PathBuf>,
    frame_count: u32,
    screenshot_requested: bool,
}

impl eframe::App for LabConsoleApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_count = self.frame_count.saturating_add(1);
        let dt = ctx.input(|i| i.unstable_dt).min(0.1) as f64;
        self.state.sim_clock += dt;

        // Phiên bản mã nguồn mở (GNU GPLv3) — không khóa Key, mở toàn bộ tính năng.
        let _ = &self.state.last_license_check_clock;

        // Handle --screenshot capture after ~120 frames (nếu có truyền tham số chụp màn hình)
        if let Some(path) = self.screenshot_path.clone() {
            ctx.request_repaint();
            if self.frame_count >= 120 && !self.screenshot_requested {
                self.screenshot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = captured {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                }
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                let _ = image::save_buffer(
                    &path,
                    &rgba,
                    img.width() as u32,
                    img.height() as u32,
                    image::ColorType::Rgba8,
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        // Handle F1 shortcut for Help
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            self.state.show_help_modal = !self.state.show_help_modal;
        }

        // Poll real LAN events from connected MayTram.exe workstations
        self.poll_real_lan(ctx);

        // Tự động đồng bộ điểm bài kiểm tra Phòng thi AI nội bộ LAN vào cột Thường xuyên (TX) trong Sổ điểm
        let exam_ver = self.state.exam_web.store_version();
        if exam_ver != self.state.last_exam_store_ver {
            self.state.last_exam_store_ver = exam_ver;
            if self.state.lan_exam_auto_tx {
                let (stu_n, sub_n) = self.state.sync_lan_submissions_to_gradebook(None, false);
                if stu_n > 0 {
                    let col_desc = if self.state.lan_exam_tx_col == 0 {
                        "cột TX trống".to_string()
                    } else {
                        format!("TX {}", self.state.lan_exam_tx_col)
                    };
                    self.state.toast(
                        format!("✔ Tự động ghi điểm {sub_n} bài nộp mới ({stu_n} HS) vào {col_desc} trong Sổ điểm!"),
                        false,
                    );
                }
            }
        }

        // Tự động loại bỏ máy ngoại tuyến nếu auto_remove_offline đang bật — có thời gian ân hạn 18 giây
        // để máy trạm chỉ chớp mạng hoặc tự nâng cấp/khởi động lại KHÔNG bị văng khỏi sơ đồ phòng máy.
        if self.state.settings.auto_remove_offline {
            const OFFLINE_GRACE_SECS: f64 = 18.0;
            let now_clk = self.state.sim_clock;
            let mut to_prune: Vec<String> = Vec::new();
            for s in &self.state.stations {
                if s.is_real_lan && !s.online {
                    let since = *self.state.offline_since.entry(s.id.clone()).or_insert(now_clk);
                    if now_clk - since >= OFFLINE_GRACE_SECS {
                        let prev_fixed = self
                            .state
                            .known_profiles
                            .get(&s.id)
                            .map(|p| p.fixed_ip.clone())
                            .unwrap_or_default();
                        let fixed_ip = if model::is_valid_lan_ip(&s.ip) {
                            s.ip.clone()
                        } else {
                            prev_fixed
                        };
                        self.state.known_profiles.insert(
                            s.id.clone(),
                            model::SavedStationProfile {
                                name: s.name.clone(),
                                num: s.num,
                                mac: s.mac.clone(),
                                fixed_ip,
                                map_x: s.map_x,
                                map_y: s.map_y,
                            },
                        );
                        to_prune.push(s.id.clone());
                    }
                }
            }
            if !to_prune.is_empty() {
                for id in &to_prune {
                    self.state.offline_since.remove(id);
                    self.state.selected.remove(id);
                }
                self.state.stations.retain(|s| !to_prune.contains(&s.id));
                self.state.mark_dirty();
            }
        }

        // Đảm bảo sơ đồ phòng máy & tên học sinh trên từng máy luôn khớp tự động với lớp đang chọn
        self.state.ensure_map_synced_with_class();

        // Handle live animations (picker spin, quiz countdown, race cars)
        self.tick_simulations(ctx, dt as f32);

        // Expire old toasts (>4s)
        let now = self.state.sim_clock;
        self.state.toasts.retain(|t| now - t.created_at < 4.5);

        // 1. TOP MENU BAR (#menubar, 26px)
        egui::TopBottomPanel::top("menubar")
            .exact_height(26.0)
            .frame(
                egui::Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE3, 0xE8, 0xEF)))
                    .inner_margin(egui::Margin::symmetric(6, 2)),
            )
            .show(ctx, |ui| {
                self.draw_menubar(ui, ctx);
            });

        // 2. GROUPED RIBBON TOOLBAR (#ribbon)
        egui::TopBottomPanel::top("ribbon")
            .frame(
                egui::Frame::NONE
                    .fill(RIBBON_BG)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xCD, 0xD6, 0xE2)))
                    .inner_margin(egui::Margin::symmetric(6, 4)),
            )
            .show(ctx, |ui| {
                self.draw_ribbon(ui);
            });

        // 3. WORKSPACE BLUE TAB BAR (#wsTabs, 32px)
        egui::TopBottomPanel::top("ws_tabs")
            .exact_height(32.0)
            .frame(egui::Frame::NONE.fill(BLUE).inner_margin(egui::Margin::symmetric(8, 0)))
            .show(ctx, |ui| {
                self.draw_ws_tab_bar(ui);
            });

        // 4. BOTTOM STATUS BAR (#statusbar, 34px)
        egui::TopBottomPanel::bottom("statusbar")
            .exact_height(34.0)
            .frame(
                egui::Frame::NONE
                    .fill(PANEL)
                    .stroke(Stroke::new(2.0_f32, BLUE))
                    .inner_margin(egui::Margin::symmetric(8, 3)),
            )
            .show(ctx, |ui| {
                self.draw_statusbar(ui);
            });

        // 5. MAIN WORKSPACE CONTENT
        let central_frame = if self.state.active_tab == MainTab::Room {
            egui::Frame::NONE.fill(theme::LIGHT_BG)
        } else {
            egui::Frame::NONE
                .fill(theme::LIGHT_BG)
                .inner_margin(egui::Margin::symmetric(14, 8))
        };
        egui::CentralPanel::default().frame(central_frame).show(ctx, |ui| {
            match self.state.active_tab {
                MainTab::Room => views_room::draw_room_tab(ui, &mut self.state),
                MainTab::Teach => views_learning::draw_teach_tab(ui, &mut self.state),
                MainTab::Control => views_admin::draw_control_tab(ui, &mut self.state),
                MainTab::Files => views_admin::draw_files_tab(ui, &mut self.state),
                MainTab::Quiz => views_learning::draw_quiz_tab(ui, &mut self.state),
                MainTab::Games => views_learning::draw_games_tab(ui, &mut self.state),
                MainTab::Task => views_learning::draw_task_tab(ui, &mut self.state),
                MainTab::Students => views_learning::draw_students_tab(ui, &mut self.state),
                MainTab::Picker => views_learning::draw_picker_tab(ui, &mut self.state),
                MainTab::Tech => views_admin::draw_tech_tab(ui, &mut self.state),
                MainTab::Settings => views_admin::draw_settings_tab(ui, &mut self.state),
                MainTab::Exam => views_admin::draw_exam_tab(ui, &mut self.state),
                MainTab::Reports => reports::draw_reports_tab(ui, &mut self.state),
            }
        });

        // Floating Broadcast Control Bar (#castBar) when broadcasting
        if self.state.broadcasting {
            egui::Area::new(egui::Id::new("cast_bar"))
                .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -44.0))
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0x0F, 0x17, 0x2A))
                        .corner_radius(20.0)
                        .inner_margin(egui::Margin::symmetric(14, 7))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "ĐANG TRÌNH CHIẾU: {} ({} máy)",
                                        self.state.broadcast_source,
                                        self.state.online_count()
                                    ))
                                    .strong()
                                    .color(Color32::WHITE),
                                );
                                if ui
                                    .selectable_label(
                                        self.state.laser_on,
                                        RichText::new("Tia laser").color(if self.state.laser_on {
                                            AMBER
                                        } else {
                                            Color32::WHITE
                                        }),
                                    )
                                    .clicked()
                                {
                                    self.state.laser_on = !self.state.laser_on;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("■ Dừng").color(Color32::WHITE))
                                            .fill(DANGER),
                                    )
                                    .clicked()
                                {
                                    self.state.broadcasting = false;
                                    let all_online: Vec<String> = self
                                        .state
                                        .stations
                                        .iter()
                                        .filter(|s| s.online)
                                        .map(|s| s.id.clone())
                                        .collect();
                                    self.state.dispatch_cmd(all_online.clone(), ToAgent::BroadcastStop);
                                    self.state.dispatch_cmd(all_online, ToAgent::InputLock { on: false });
                                    for st in &mut self.state.stations {
                                        st.input_locked = false;
                                    }
                                    self.state.toast("Đã dừng trình chiếu màn hình.", false);
                                }
                            });
                        });
                });
        }

        // Floating Toasts (#toasts)
        if !self.state.toasts.is_empty() {
            egui::Area::new(egui::Id::new("toasts_area"))
                .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -44.0))
                .show(ctx, |ui| {
                    for t in &self.state.toasts {
                        egui::Frame::NONE
                            .fill(if t.is_error {
                                Color32::from_rgb(0x99, 0x1B, 0x1B)
                            } else {
                                Color32::from_rgb(0x1B, 0x2A, 0x44)
                            })
                            .corner_radius(5.0)
                            .inner_margin(egui::Margin::symmetric(12, 7))
                            .show(ui, |ui| {
                                ui.label(RichText::new(&t.message).color(Color32::WHITE).size(12.5));
                            });
                        ui.add_space(4.0);
                    }
                });
        }

        // Modals & Overlays
        views_admin::draw_overlays(ctx, &mut self.state);

        // Flush outbound real LAN commands & persist dirty state
        self.flush_real_lan_and_save();
        reports::tick_periodic_autosave(
            &self.state.report_cfg,
            &mut self.state.report_rt,
            &self.state.settings.room_name,
            self.state.sim_clock,
        );
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        reports::flush_now(
            &self.state.report_cfg,
            &mut self.state.report_rt,
            &self.state.settings.room_name,
        );
        let _ = persistence::save_state(&self.state);
    }
}

impl LabConsoleApp {
    fn poll_real_lan(&mut self, ctx: &egui::Context) {
        self.state.real_connected_count = self.lan_handle.connected_count();
        let mut latest_thumbs: std::collections::HashMap<String, Vec<u8>> = std::collections::HashMap::new();
        let mut latest_rc: std::collections::HashMap<String, Vec<u8>> = std::collections::HashMap::new();
        let mut latest_cams: std::collections::HashMap<String, Vec<u8>> = std::collections::HashMap::new();
        let mut drained = 0usize;
        const MAX_EVENTS_PER_TICK: usize = 240;

        while drained < MAX_EVENTS_PER_TICK {
            let Ok(ev) = self.lan_handle.events.try_recv() else {
                break;
            };
            drained += 1;
            match ev {
                ServerEvent::Connected { station_id, info } => {
                    if let Some(max_st) = self
                        .state
                        .license_state
                        .verified()
                        .and_then(|v| if v.max_stations > 0 { Some(v.max_stations as usize) } else { None })
                    {
                        let cur_online_real = self
                            .state
                            .stations
                            .iter()
                            .filter(|s| s.is_real_lan && s.online && s.id != station_id)
                            .count();
                        if cur_online_real >= max_st {
                            self.state.toast(
                                format!(
                                    "Gói bản quyền hiện tại giới hạn tối đa {max_st} máy trạm (từ chối thêm '{}'). Vui lòng nâng cấp Key!",
                                    info.hostname
                                ),
                                true,
                            );
                            continue;
                        }
                    }
                    self.state.offline_since.remove(&station_id);
                    self.state.agent_proto_revs.insert(station_id.clone(), info.proto_rev);
                    self.state.agent_versions.insert(station_id.clone(), info.version.clone());
                    if !info.cameras.is_empty() {
                        self.state.station_cameras.insert(station_id.clone(), info.cameras.clone());
                    }
                    self.state.camera_errors.remove(&station_id);
                    if info.proto_rev >= 2 {
                        let now_t = lan::now_hm_str();
                        for job in &mut self.state.deploy_logs {
                            if job.station_id == station_id
                                && job.app_name.to_lowercase().contains("maytram")
                                && !job.detail.contains(&info.version)
                            {
                                job.time = now_t.clone();
                                job.state = "Hoàn tất".into();
                                job.done = true;
                                job.ok = true;
                                job.detail = format!("✔ Đã nâng cấp lên v{} và kết nối lại thành công!", info.version);
                            }
                        }
                    }
                    let clean_host = info.hostname.trim().to_string();
                    let norm_mac = info.mac.trim().to_uppercase();
                    // Tìm hồ sơ cũ theo station_id hoặc theo MAC (khi máy vừa đổi tên Windows hoặc đổi IP tĩnh)
                    let saved_prof = self.state.known_profiles.get(&station_id).cloned().or_else(|| {
                        if norm_mac.is_empty() {
                            None
                        } else {
                            self.state
                                .known_profiles
                                .values()
                                .find(|p| p.mac.trim().eq_ignore_ascii_case(&norm_mac))
                                .cloned()
                        }
                    });
                    // Tự động đặt tên máy trạm theo đúng tên máy tính (hostname) và tự trích số thứ tự (may01 -> 1)
                    let resolved_name = if !clean_host.is_empty() {
                        clean_host.clone()
                    } else if let Some(p) = &saved_prof {
                        p.name.clone()
                    } else {
                        String::new()
                    };
                    let resolved_fixed_ip = if model::is_valid_lan_ip(&info.ip) {
                        info.ip.clone()
                    } else {
                        saved_prof
                            .as_ref()
                            .map(|p| p.fixed_ip.clone())
                            .unwrap_or_default()
                    };
                    // Dọn các hồ sơ trùng MAC nhưng khác station_id cũ để giữ bảng cố định Tên + IP luôn sạch
                    if !norm_mac.is_empty() {
                        let stale_keys: Vec<String> = self
                            .state
                            .known_profiles
                            .iter()
                            .filter(|(k, p)| *k != &station_id && p.mac.trim().eq_ignore_ascii_case(&norm_mac))
                            .map(|(k, _)| k.clone())
                            .collect();
                        for sk in stale_keys {
                            self.state.known_profiles.remove(&sk);
                        }
                    }

                    let existing_idx = self
                        .state
                        .stations
                        .iter()
                        .position(|s| s.id == station_id)
                        .or_else(|| {
                            if norm_mac.is_empty() {
                                None
                            } else {
                                self.state
                                    .stations
                                    .iter()
                                    .position(|s| s.is_real_lan && s.mac.trim().eq_ignore_ascii_case(&norm_mac))
                            }
                        });

                    if let Some(eidx) = existing_idx {
                        let st = &mut self.state.stations[eidx];
                        st.id = station_id.clone();
                        st.online = true;
                        st.is_real_lan = true;
                        if !resolved_name.is_empty() {
                            st.name = resolved_name.clone();
                        }
                        if let Some(n) = model::extract_station_num_from_name(&st.name) {
                            st.num = n;
                        }
                        st.ip = info.ip.clone();
                        if !info.mac.is_empty() {
                            st.mac = info.mac.clone();
                        }
                        st.os_info = info.os;
                        st.cpu_model = info.cpu;
                        st.ram_gb = info.ram_gb;
                        let prof_name = st.name.clone();
                        let prof_num = st.num;
                        let prof_mac = st.mac.clone();
                        let prof_x = st.map_x;
                        let prof_y = st.map_y;
                        self.state.known_profiles.insert(
                            station_id.clone(),
                            model::SavedStationProfile {
                                name: prof_name,
                                num: prof_num,
                                mac: prof_mac,
                                fixed_ip: resolved_fixed_ip,
                                map_x: prof_x,
                                map_y: prof_y,
                            },
                        );
                        self.state.mark_dirty();
                    } else {
                        let real_cnt = self.state.stations.iter().filter(|s| s.is_real_lan).count();
                        let cols = self.state.view_opts.map_cols.max(2);
                        let (mut mx, mut my) = if let Some(p) = &saved_prof {
                            (p.map_x, p.map_y)
                        } else {
                            AppState::desk_slot_pos(real_cnt, cols)
                        };
                        // Nếu vị trí này vô tình trùng với máy đang trực tuyến khác, tìm ô trống tiếp theo
                        let mut try_slot = real_cnt;
                        while self.state.stations.iter().filter(|s| s.is_real_lan).any(|s| {
                            (s.map_x - mx).abs() < 40.0 && (s.map_y - my).abs() < 40.0
                        }) {
                            try_slot += 1;
                            let p = AppState::desk_slot_pos(try_slot, cols);
                            mx = p.0;
                            my = p.1;
                        }
                        let sname = if !resolved_name.is_empty() {
                            resolved_name
                        } else {
                            format!("MÁY {:02}", real_cnt + 1)
                        };
                        let num = model::extract_station_num_from_name(&sname)
                            .or_else(|| saved_prof.as_ref().map(|p| p.num))
                            .unwrap_or((real_cnt + 1) as u32);
                        self.state.known_profiles.insert(
                            station_id.clone(),
                            model::SavedStationProfile {
                                name: sname.clone(),
                                num,
                                mac: info.mac.clone(),
                                fixed_ip: resolved_fixed_ip,
                                map_x: mx,
                                map_y: my,
                            },
                        );
                        let stuname = info.user.clone();
                        self.state.stations.insert(
                            real_cnt,
                            Workstation {
                                id: station_id.clone(),
                                num,
                                name: sname,
                                mac: info.mac,
                                ip: info.ip,
                                online: true,
                                is_real_lan: true,
                                student_name: stuname.clone(),
                                active_app: "explorer.exe".into(),
                                window_title: "Desktop".into(),
                                locked: false,
                                blanked: false,
                                input_locked: false,
                                raised_hand: false,
                                abnormal_alert: false,
                                muted: false,
                                usb_locked: false,
                                map_x: mx,
                                map_y: my,
                                seats: vec![stuname, String::new()],
                                cpu_pct: 0,
                                ram_pct: 0,
                                disk_pct: 0,
                                temp_c: 45,
                                lan_mbps: 1000,
                                os_info: info.os,
                                cpu_model: info.cpu,
                                ram_gb: info.ram_gb,
                                running_apps: vec![],
                                installed_apps: vec![],
                            },
                        );
                        self.state.mark_dirty();
                    }
                    // Đồng bộ cấu hình chặn ứng dụng, chặn web & chính sách xuống máy trạm vừa kết nối
                    let blk_apps: Vec<String> = self
                        .state
                        .block_apps_text
                        .lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect();
                    if !blk_apps.is_empty() {
                        self.state
                            .dispatch_cmd(vec![station_id.clone()], ToAgent::BlockApps { names: blk_apps });
                    }
                    self.state.dispatch_cmd(
                        vec![station_id.clone()],
                        ToAgent::Policy {
                            block_taskmgr: self.state.policy.block_taskmgr,
                            block_cp: self.state.policy.block_cp,
                            block_wall: self.state.policy.block_wall,
                            no_sleep: self.state.policy.no_sleep,
                        },
                    );
                    let pw = if self.state.settings.admin_password.trim().is_empty() {
                        "123456"
                    } else {
                        self.state.settings.admin_password.trim()
                    };
                    self.state.dispatch_cmd(
                        vec![station_id.clone()],
                        ToAgent::SetAdminHash {
                            hash: qlpm_common::admin_hash(pw),
                        },
                    );
                    if self.state.exam.active && self.state.exam.remaining_s > 1.0 {
                        self.state.dispatch_cmd(
                            vec![station_id.clone()],
                            ToAgent::ExamState {
                                active: true,
                                title: self.state.exam.title.clone(),
                                remaining_s: self.state.exam.remaining_s as u32,
                            },
                        );
                    }
                    if let Some((st_name, st_ip, st_stu)) = self
                        .state
                        .stations
                        .iter()
                        .find(|s| s.id == station_id)
                        .map(|s| (s.name.clone(), s.ip.clone(), s.student_name.clone()))
                    {
                        let cur_cls = self
                            .state
                            .classes
                            .get(self.state.active_class_idx)
                            .map(|c| c.name.clone())
                            .unwrap_or_default();
                        let rname = self.state.settings.room_name.clone();
                        let clk = self.state.sim_clock;
                        reports::on_station_connected(
                            &self.state.report_cfg,
                            &mut self.state.report_rt,
                            &rname,
                            &cur_cls,
                            &station_id,
                            &st_name,
                            &st_ip,
                            &st_stu,
                            clk,
                        );
                    }
                    self.state.mark_dirty();
                    self.state.toast(
                        format!("Máy trạm '{}' đã kết nối vào phòng máy!", info.hostname),
                        false,
                    );
                }
                ServerEvent::Disconnected { station_id } => {
                    if let Some((st_name, st_ip, st_stu)) = self
                        .state
                        .stations
                        .iter()
                        .find(|s| s.id == station_id)
                        .map(|s| (s.name.clone(), s.ip.clone(), s.student_name.clone()))
                    {
                        let cur_cls = self
                            .state
                            .classes
                            .get(self.state.active_class_idx)
                            .map(|c| c.name.clone())
                            .unwrap_or_default();
                        let rname = self.state.settings.room_name.clone();
                        reports::on_station_disconnected(
                            &self.state.report_cfg,
                            &mut self.state.report_rt,
                            &rname,
                            &cur_cls,
                            &station_id,
                            &st_name,
                            &st_ip,
                            &st_stu,
                        );
                    }
                    self.state.remote_screens.remove(&station_id);
                    self.state.live_screens.remove(&station_id);
                    self.state.camera_screens.remove(&station_id);
                    self.state.camera_jpegs.remove(&station_id);
                    self.state.station_cameras.remove(&station_id);
                    self.state.camera_errors.remove(&station_id);
                    self.state.active_cam_streams.remove(&station_id);
                    self.state.agent_proto_revs.remove(&station_id);
                    self.state.agent_versions.remove(&station_id);
                    self.state.remote_dir_entries.remove(&station_id);
                    self.state.selected.remove(&station_id);
                    if self.state.remote_control_station.as_deref() == Some(station_id.as_str()) {
                        self.state.remote_control_station = None;
                    }
                    if self.state.camera_watch_station.as_deref() == Some(station_id.as_str()) {
                        self.state.camera_watch_station = None;
                    }
                    if let Some(st) = self.state.stations.iter_mut().find(|s| s.id == station_id) {
                        st.online = false;
                        let n = st.name.clone();
                        self.state.offline_since.insert(station_id, self.state.sim_clock);
                        if self.state.settings.auto_remove_offline {
                            self.state.toast(format!("{n} tạm mất kết nối (đang chờ tự nối lại trong 18 giây)..."), false);
                        } else {
                            self.state.toast(format!("{n} đã ngắt kết nối."), true);
                        }
                    }
                }
                ServerEvent::AuthRejected { ip, hostname } => {
                    let now_t = lan::now_hm_str();
                    self.state.rejected_auth_logs.retain(|(_, _, old_ip)| *old_ip != ip);
                    self.state.rejected_auth_logs.insert(
                        0,
                        (now_t, hostname.clone(), ip.clone()),
                    );
                    if self.state.rejected_auth_logs.len() > 30 {
                        self.state.rejected_auth_logs.truncate(30);
                    }
                    self.state.toast(
                        format!(
                            "⚠ Máy '{}' ({}) gọi tới nhưng KHÁC MÃ PHÒNG! Hãy đổi Mã phòng trên máy đó về '{}'.",
                            hostname, ip, self.state.settings.room_key
                        ),
                        true,
                    );
                }
                ServerEvent::Status { station_id, status } => {
                    let mut new_hist: Option<AppHistoryEntry> = None;
                    let mut alert_ev: Option<HelpEvent> = None;
                    let mut report_meta: Option<(String, String, String, bool)> = None;
                    let policy = self.state.policy.clone();
                    if let Some(st) = self.state.stations.iter_mut().find(|s| s.id == station_id) {
                        st.online = true;
                        let prev_app = st.active_app.clone();
                        st.cpu_pct = status.cpu_pct;
                        st.ram_pct = status.ram_pct;
                        st.disk_pct = status.disk_pct;
                        st.active_app = status.active_app.clone();
                        st.window_title = status.window_title.clone();
                        st.locked = status.locked;
                        st.blanked = status.blanked;
                        st.input_locked = status.input_locked;
                        st.raised_hand = status.raised_hand;
                        st.muted = status.muted;
                        st.usb_locked = status.usb_locked;

                        let over_clicks = status.clicks_5s >= policy.click_threshold_5s;
                        let over_keys = status.keys_5s >= policy.key_threshold_5s;
                        let was_alert = st.abnormal_alert;
                        st.abnormal_alert = policy.activity_alert_on && (over_clicks || over_keys);
                        report_meta = Some((
                            st.name.clone(),
                            st.ip.clone(),
                            st.student_name.clone(),
                            st.abnormal_alert,
                        ));
                        if st.abnormal_alert && !was_alert {
                            alert_ev = Some(HelpEvent {
                                time: lan::now_hm_str(),
                                station_id: station_id.clone(),
                                station_name: st.name.clone(),
                                student: st.student_name.clone(),
                                kind: "alert".into(),
                                text: format!(
                                    "Cảnh báo thao tác bất thường: {} chuột / {} phím trong 5s",
                                    status.clicks_5s, status.keys_5s
                                ),
                                unread: true,
                            });
                        }

                        if !status.active_app.is_empty()
                            && status.active_app != prev_app
                            && status.active_app != "explorer.exe"
                        {
                            new_hist = Some(AppHistoryEntry {
                                time: lan::now_hm_str(),
                                station: st.name.clone(),
                                student: st.student_name.clone(),
                                exe: status.active_app.clone(),
                                title: status.window_title.clone(),
                                duration_min: 1,
                            });
                        }
                    }
                    if let Some((st_name, st_ip, st_stu, abn)) = report_meta {
                        let cur_cls = self
                            .state
                            .classes
                            .get(self.state.active_class_idx)
                            .map(|c| c.name.clone())
                            .unwrap_or_default();
                        let rname = self.state.settings.room_name.clone();
                        let clk = self.state.sim_clock;
                        reports::on_station_status(
                            &self.state.report_cfg,
                            &mut self.state.report_rt,
                            &rname,
                            &cur_cls,
                            &station_id,
                            &st_name,
                            &st_ip,
                            &st_stu,
                            &status,
                            abn,
                            clk,
                        );
                    }
                    if let Some(h) = new_hist {
                        self.state.app_history.insert(0, h);
                        if self.state.app_history.len() > 200 {
                            self.state.app_history.truncate(200);
                        }
                    }
                    if let Some(ev) = alert_ev {
                        self.state.events.insert(0, ev);
                    }
                }
                ServerEvent::Thumb { station_id, jpeg, .. } => {
                    latest_thumbs.insert(station_id, jpeg);
                }
                ServerEvent::RemoteFrame { station_id, jpeg, .. } => {
                    latest_rc.insert(station_id, jpeg);
                }
                ServerEvent::CamFrame { station_id, jpeg, .. } => {
                    latest_cams.insert(station_id, jpeg);
                }
                ServerEvent::CameraList { station_id, cameras } => {
                    self.state.station_cameras.insert(station_id, cameras);
                }
                ServerEvent::CameraError { station_id, error } => {
                    self.state.camera_errors.insert(station_id, error);
                }
                ServerEvent::Processes { station_id, list } => {
                    if let Some(st) = self.state.stations.iter_mut().find(|s| s.id == station_id) {
                        st.running_apps = list
                            .into_iter()
                            .map(|p| RunningApp {
                                exe: p.name,
                                title: p.title,
                                ram_mb: p.ram_mb,
                            })
                            .collect();
                    }
                }
                ServerEvent::Installed { station_id, list } => {
                    if let Some(st) = self.state.stations.iter_mut().find(|s| s.id == station_id) {
                        st.installed_apps = list
                            .into_iter()
                            .map(|(name, ver)| {
                                let low = name.to_lowercase();
                                let lvl = if ["roblox", "steam", "garena", "valorant", "riot", "utorrent", "cheat"]
                                    .iter()
                                    .any(|k| low.contains(k))
                                {
                                    "warn".into()
                                } else {
                                    "ok".into()
                                };
                                (name, ver, lvl)
                            })
                            .collect();
                    }
                }
                ServerEvent::InstallProgress {
                    station_id,
                    app_name,
                    state,
                    done,
                    ok,
                    detail,
                } => {
                    let sname = self
                        .state
                        .stations
                        .iter()
                        .find(|s| s.id == station_id)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| station_id.clone());
                    let now_t = lan::now_hm_str();
                    if let Some(existing) = self
                        .state
                        .deploy_logs
                        .iter_mut()
                        .find(|j| j.station_id == station_id && j.app_name == app_name && !j.done)
                    {
                        existing.time = now_t;
                        existing.station_name = sname.clone();
                        existing.state = state;
                        existing.done = done;
                        existing.ok = ok;
                        existing.detail = detail.clone();
                    } else {
                        self.state.deploy_logs.insert(
                            0,
                            model::DeployJobStatus {
                                time: now_t,
                                station_id,
                                station_name: sname.clone(),
                                app_name: app_name.clone(),
                                state,
                                done,
                                ok,
                                detail: detail.clone(),
                            },
                        );
                        if self.state.deploy_logs.len() > 300 {
                            self.state.deploy_logs.truncate(300);
                        }
                    }
                    if done {
                        if ok {
                            self.state
                                .toast(format!("✔ {sname}: Đã xử lý xong '{app_name}'"), false);
                        } else {
                            self.state
                                .toast(format!("✖ {sname}: '{app_name}' — {detail}"), true);
                        }
                    }
                }
                ServerEvent::FileSaved {
                    station_id,
                    filename,
                    saved_path,
                    size_kb,
                    source,
                } => {
                    let (sname, stuname, sip) = self
                        .state
                        .stations
                        .iter()
                        .find(|s| s.id == station_id)
                        .map(|s| (s.name.clone(), s.student_name.clone(), s.ip.clone()))
                        .unwrap_or_else(|| (station_id.clone(), String::new(), String::new()));
                    let cur_cls = self
                        .state
                        .classes
                        .get(self.state.active_class_idx)
                        .map(|c| c.name.clone())
                        .unwrap_or_default();
                    let rname = self.state.settings.room_name.clone();
                    reports::on_learning_event(
                        &self.state.report_cfg,
                        &mut self.state.report_rt,
                        &rname,
                        &cur_cls,
                        &station_id,
                        &sname,
                        &sip,
                        &stuname,
                        "submit",
                        format!("Nộp tệp bài làm: {filename}"),
                        format!("Dung lượng {size_kb} KB · Nguồn: {source}"),
                    );
                    self.state.submissions.insert(
                        0,
                        SubmissionEntry {
                            date: lan::now_datetime_str(),
                            station: sname.clone(),
                            student: stuname.clone(),
                            filename: filename.clone(),
                            size_kb,
                        },
                    );
                    if source == "student" {
                        self.state.events.insert(
                            0,
                            HelpEvent {
                                time: lan::now_hm_str(),
                                station_id,
                                station_name: sname.clone(),
                                student: stuname,
                                kind: "submit".into(),
                                text: format!("Đã nộp tệp: {filename} ({size_kb} KB)"),
                                unread: true,
                            },
                        );
                        self.state.toast(format!("{sname} vừa nộp bài: {filename} ({size_kb} KB)!"), false);
                    } else if source == "fetch" {
                        self.state.toast(format!("Đã tải tệp về: {}", saved_path.display()), false);
                    }
                    self.state.mark_dirty();
                }
                ServerEvent::CollectDone {
                    station_id,
                    count,
                    total_bytes,
                } => {
                    let sname = self
                        .state
                        .stations
                        .iter()
                        .find(|s| s.id == station_id)
                        .map(|s| s.name.clone())
                        .unwrap_or(station_id);
                    if count > 0 {
                        self.state.toast(
                            format!("Đã thu {count} tệp ({} KB) từ {sname}.", (total_bytes / 1024).max(1)),
                            false,
                        );
                    } else {
                        self.state.toast(format!("{sname}: Thư mục nộp bài đang trống."), false);
                    }
                }
                ServerEvent::DirList {
                    station_id,
                    subpath,
                    entries,
                } => {
                    if self
                        .state
                        .stations
                        .get(self.state.student_dir_idx)
                        .map(|s| s.id == station_id)
                        .unwrap_or(false)
                    {
                        self.state.student_subpath = subpath;
                    }
                    self.state.remote_dir_entries.insert(station_id, entries);
                }
                ServerEvent::ExecResult {
                    station_id, output, ..
                } => {
                    let sname = self
                        .state
                        .stations
                        .iter()
                        .find(|s| s.id == station_id)
                        .map(|s| s.name.clone())
                        .unwrap_or(station_id);
                    self.state
                        .cmd_output
                        .push_str(&format!("\n[{sname}]\n{}\n", output.trim_end()));
                }
                ServerEvent::RaiseHand { station_id, on } => {
                    if let Some(st) = self.state.stations.iter_mut().find(|s| s.id == station_id) {
                        st.raised_hand = on;
                        let sname = st.name.clone();
                        let stuname = st.student_name.clone();
                        let sip = st.ip.clone();
                        if on {
                            let cur_cls = self
                                .state
                                .classes
                                .get(self.state.active_class_idx)
                                .map(|c| c.name.clone())
                                .unwrap_or_default();
                            let rname = self.state.settings.room_name.clone();
                            reports::on_learning_event(
                                &self.state.report_cfg,
                                &mut self.state.report_rt,
                                &rname,
                                &cur_cls,
                                &station_id,
                                &sname,
                                &sip,
                                &stuname,
                                "hand",
                                "Giơ tay xin trợ giúp".into(),
                                "Học sinh bấm Giơ tay từ máy trạm".into(),
                            );
                            self.state.events.insert(
                                0,
                                HelpEvent {
                                    time: lan::now_hm_str(),
                                    station_id,
                                    station_name: sname.clone(),
                                    student: stuname,
                                    kind: "hand".into(),
                                    text: "Giơ tay xin trợ giúp".into(),
                                    unread: true,
                                },
                            );
                            self.state.toast(format!("{sname} đang giơ tay xin trợ giúp!"), false);
                        }
                    }
                }
                ServerEvent::Chat { station_id, text } => {
                    let (sname, stuname, sip) = self
                        .state
                        .stations
                        .iter()
                        .find(|s| s.id == station_id)
                        .map(|s| (s.name.clone(), s.student_name.clone(), s.ip.clone()))
                        .unwrap_or_else(|| (station_id.clone(), String::new(), String::new()));
                    let cur_cls = self
                        .state
                        .classes
                        .get(self.state.active_class_idx)
                        .map(|c| c.name.clone())
                        .unwrap_or_default();
                    let rname = self.state.settings.room_name.clone();
                    reports::on_learning_event(
                        &self.state.report_cfg,
                        &mut self.state.report_rt,
                        &rname,
                        &cur_cls,
                        &station_id,
                        &sname,
                        &sip,
                        &stuname,
                        "chat",
                        "Gửi tin nhắn trao đổi".into(),
                        text.clone(),
                    );
                    self.state.events.insert(
                        0,
                        HelpEvent {
                            time: lan::now_hm_str(),
                            station_id,
                            station_name: sname.clone(),
                            student: stuname,
                            kind: "chat".into(),
                            text: text.clone(),
                            unread: true,
                        },
                    );
                    self.state.toast(format!("Tin nhắn từ {sname}: {text}"), false);
                }
                ServerEvent::QuizAnswer {
                    station_id,
                    question_idx,
                    option_idx,
                    elapsed_s,
                } => {
                    if question_idx == 9999 && self.state.poll_active && option_idx < 4 {
                        self.state.poll_votes[option_idx] += 1;
                    } else if (20_000..30_000).contains(&question_idx) && self.state.golden_bell.question_active {
                        let q_real = question_idx - 20_000;
                        if q_real == self.state.golden_bell.question_idx && option_idx < 4 {
                            if let Some(sv) = self
                                .state
                                .golden_bell
                                .survivors
                                .iter_mut()
                                .find(|s| s.station_id == station_id && s.alive)
                            {
                                if sv.last_answer.is_none() {
                                    sv.last_answer = Some(option_idx);
                                }
                            }
                        }
                    } else if (30_000..40_000).contains(&question_idx) {
                        let tile_idx = question_idx - 30_000;
                        if self.state.puzzle.active_tile == Some(tile_idx) && option_idx < 4 {
                            let (sname, stuname) = self
                                .state
                                .stations
                                .iter()
                                .find(|s| s.id == station_id)
                                .map(|s| (s.name.clone(), s.student_name.clone()))
                                .unwrap_or_else(|| (station_id.clone(), String::new()));
                            let disp = if stuname.is_empty() {
                                sname.clone()
                            } else {
                                format!("{stuname} ({sname})")
                            };
                            if let Some(tile) = self.state.puzzle.tiles.get_mut(tile_idx) {
                                if option_idx == tile.correct && !tile.opened {
                                    tile.opened = true;
                                    tile.wrong = false;
                                    self.state.puzzle.active_tile = None;
                                    if let Some(entry) = self.state.puzzle.teams.iter_mut().find(|(n, _)| *n == disp) {
                                        entry.1 += 10;
                                    } else {
                                        self.state.puzzle.teams.push((disp.clone(), 10));
                                    }
                                    self.state.puzzle.teams.sort_by(|a, b| b.1.cmp(&a.1));
                                    self.state.puzzle.last_feedback = format!(
                                        "🏆 {disp} trả lời ĐÚNG nhanh nhất ({elapsed_s:.1}s) (+10đ) — Đã lật mở Mảnh #{}!",
                                        tile_idx + 1
                                    );
                                    let online_ids: Vec<String> = self
                                        .state
                                        .stations
                                        .iter()
                                        .filter(|s| s.online && s.is_real_lan)
                                        .map(|s| s.id.clone())
                                        .collect();
                                    self.state.dispatch_cmd(online_ids, ToAgent::QuizEnd);
                                } else if option_idx != tile.correct {
                                    self.state.puzzle.last_feedback =
                                        format!("✖ {disp} vừa chọn chưa đúng cho Mảnh #{} — các máy khác vẫn còn cơ hội!", tile_idx + 1);
                                }
                            }
                        }
                    } else if self.state.live_quiz.active && self.state.live_quiz.current_q == question_idx {
                        let correct_opt = self
                            .state
                            .quizzes
                            .get(self.state.live_quiz.quiz_idx)
                            .and_then(|qz| qz.questions.get(question_idx))
                            .map(|q| q.correct);
                        let sname = self
                            .state
                            .stations
                            .iter()
                            .find(|s| s.id == station_id)
                            .map(|s| s.name.clone())
                            .unwrap_or(station_id);
                        if let (Some(corr), Some(pl)) = (
                            correct_opt,
                            self.state.live_quiz.players.iter_mut().find(|p| p.station_name == sname),
                        ) {
                            if pl.last_answer.is_none() {
                                pl.last_answer = Some(option_idx);
                                pl.answered_count += 1;
                                pl.total_time_s += elapsed_s;
                                if option_idx == corr {
                                    pl.correct_count += 1;
                                    pl.streak += 1;
                                    pl.points += 10;
                                    if pl.streak == 3 {
                                        pl.points += 10;
                                    } else if pl.streak == 6 {
                                        pl.points += 20;
                                    } else if pl.streak == 10 {
                                        pl.retries_earned += 1;
                                    }
                                } else {
                                    pl.streak = 0;
                                }
                            }
                        }
                    }
                }
                ServerEvent::GameProgress {
                    station_id,
                    mode,
                    gate_passed,
                    total_gates,
                    wrong_attempts,
                    elapsed_s,
                    finished,
                } => {
                    let tg = total_gates.max(1);
                    let pct = ((gate_passed as f32 / tg as f32) * 100.0).clamp(0.0, 100.0);
                    if mode == "fansipan" {
                        let cur_finished_cnt = self
                            .state
                            .fansipan
                            .climbers
                            .iter()
                            .filter(|c| c.finished_rank.is_some())
                            .count() as u32;
                        if let Some(cl) = self
                            .state
                            .fansipan
                            .climbers
                            .iter_mut()
                            .find(|c| c.station_id == station_id)
                        {
                            let prev_correct = cl.correct;
                            cl.correct = gate_passed;
                            cl.wrong_attempts = wrong_attempts;
                            cl.elapsed_s = elapsed_s;
                            cl.progress = pct;
                            if finished && cl.finished_rank.is_none() {
                                let rk = cur_finished_cnt + 1;
                                cl.finished_rank = Some(rk);
                                cl.status = format!("🏔 Lên đỉnh #{rk} ({elapsed_s:.1}s)");
                                let nm = cl.name.clone();
                                self.state.toast(format!("🏔 {nm} đã chinh phục đỉnh Fansipan 3.143m (Hạng #{rk})!"), false);
                            } else if gate_passed > prev_correct {
                                let elev = (gate_passed * 3143) / tg;
                                cl.status = format!("Độ cao {elev} m");
                            } else {
                                cl.status = format!("Thử lại trạm #{} (sai {wrong_attempts})", gate_passed + 1);
                            }
                        }
                        if !self.state.fansipan.climbers.is_empty()
                            && self.state.fansipan.climbers.iter().all(|c| c.finished_rank.is_some())
                        {
                            self.state.fansipan.finished = true;
                            self.state.fansipan.running = false;
                        }
                    } else {
                        let (target_race, icon_win, label_all_done) = match mode.as_str() {
                            "space" => (&mut self.state.space_race, "🚀", "🚀 Toàn bộ phi hành đoàn đã hoàn thành Du hành Ngân hà!"),
                            "ocean" => (&mut self.state.ocean_race, "⛵", "⛵ Toàn bộ hạm đội đã cập bến Đảo Kho Báu!"),
                            "jungle" => (&mut self.state.jungle_race, "🏛", "🏛 Toàn bộ nhà thám hiểm đã vượt Rừng Xanh Cổ Đại!"),
                            "dragon" => (&mut self.state.dragon_race, "🐉", "🐉 Toàn bộ Hiệp sĩ Rồng đã giải cứu Vương quốc!"),
                            _ => (&mut self.state.race, "🏁", "🏆 Tất cả tay đua đã hoàn thành chặng Đua xe 3D!"),
                        };
                        let cur_finished_cnt = target_race
                            .racers
                            .iter()
                            .filter(|r| r.finished_rank.is_some())
                            .count() as u32;
                        let mut win_toast: Option<String> = None;
                        if let Some(rc) = target_race
                            .racers
                            .iter_mut()
                            .find(|r| r.station_id == station_id)
                        {
                            let prev_correct = rc.correct;
                            rc.correct = gate_passed;
                            rc.wrong_attempts = wrong_attempts;
                            rc.elapsed_s = elapsed_s;
                            rc.progress = pct;
                            rc.nitro = gate_passed;
                            rc.fuel = 100.0;
                            if finished && rc.finished_rank.is_none() {
                                let rk = cur_finished_cnt + 1;
                                rc.finished_rank = Some(rk);
                                rc.status = format!("{icon_win} Về đích #{rk} ({elapsed_s:.1}s)");
                                win_toast = Some(format!("{icon_win} {} đã VỀ ĐÍCH Hạng #{rk} ({elapsed_s:.1}s)!", rc.name));
                            } else if gate_passed > prev_correct {
                                rc.status = format!("✔ Qua chặng {gate_passed}/{tg}");
                            } else {
                                rc.status = format!("⏳ Trả lời lại chặng #{} (sai {wrong_attempts})", gate_passed + 1);
                            }
                        }
                        let all_done = !target_race.racers.is_empty()
                            && target_race.racers.iter().all(|r| r.finished_rank.is_some());
                        if all_done {
                            target_race.finished = true;
                            target_race.running = false;
                        }
                        if let Some(msg) = win_toast {
                            self.state.toast(msg, false);
                        }
                        if all_done {
                            self.state.toast(label_all_done, false);
                        }
                    }
                }
                ServerEvent::Log {
                    station_id,
                    ok,
                    text,
                } => {
                    // Đồng bộ tiến độ cài đặt cho cả máy trạm bản cũ (chỉ gửi gói Log thay vì InstallProgress)
                    if text.starts_with("Cài đặt ")
                        || text.starts_with("Không chạy được bộ cài")
                        || text.starts_with("Lỗi lưu bộ cài")
                    {
                        let now_t = lan::now_hm_str();
                        if let Some(job) = self
                            .state
                            .deploy_logs
                            .iter_mut()
                            .find(|j| j.station_id == station_id && !j.done)
                        {
                            job.time = now_t;
                            job.done = true;
                            job.ok = ok;
                            job.state = if ok { "Hoàn tất".into() } else { "Thất bại".into() };
                            job.detail = text.clone();
                        }
                    }
                    let sname = self
                        .state
                        .stations
                        .iter()
                        .find(|s| s.id == station_id)
                        .map(|s| s.name.clone())
                        .unwrap_or(station_id);
                    if !ok {
                        self.state.toast(format!("[{sname}] {text}"), true);
                    } else if text.starts_with("Đã tạo thư mục")
                        || text.starts_with("Đã nhận tệp")
                        || text.contains("ổ đĩa yêu cầu không có")
                    {
                        self.state.toast(format!("[{sname}] {text}"), false);
                    }
                }
            }
        }

        // Giải mã tối đa 1 khung hình mới nhất cho mỗi máy trong 1 nhịp vẽ giao diện (chống nghẽn giao diện khi 24-50 máy truyền đồng thời)
        for (station_id, jpeg) in latest_rc {
            if let Some((w, h, rgba)) = qlpm_common::capture::decode_to_rgba(&jpeg) {
                let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                let tex = ctx.load_texture(format!("rc_{station_id}"), img, egui::TextureOptions::LINEAR);
                self.state.remote_screens.insert(station_id, tex);
            }
        }
        for (station_id, jpeg) in latest_cams {
            if let Some((w, h, rgba)) = qlpm_common::capture::decode_to_rgba(&jpeg) {
                let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                let tex = ctx.load_texture(format!("cam_{station_id}"), img, egui::TextureOptions::LINEAR);
                self.state.camera_screens.insert(station_id.clone(), tex);
                self.state.camera_jpegs.insert(station_id.clone(), jpeg);
                self.state.camera_errors.remove(&station_id);
            }
        }
        for (station_id, jpeg) in latest_thumbs {
            if let Some((w, h, rgba)) = qlpm_common::capture::decode_to_rgba(&jpeg) {
                let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                let tex = ctx.load_texture(format!("thumb_{station_id}"), img, egui::TextureOptions::LINEAR);
                self.state.live_screens.insert(station_id, tex);
            }
        }
        if drained >= MAX_EVENTS_PER_TICK {
            ctx.request_repaint();
        }
    }

    fn flush_real_lan_and_save(&mut self) {
        // Đồng bộ cấu hình máy chủ trực tiếp cho luồng UDP Beacon & Trình chiếu màn hình
        if let Ok(mut c) = self.lan_handle.cfg.write() {
            c.room_key = self.state.settings.room_key.clone();
            c.room_name = self.state.settings.room_name.clone();
            c.extra_subnets = self.state.settings.extra_scan_subnets.clone();
            c.thumb_interval_ms = (self.state.settings.thumb_interval_s as u64) * 1000;
            c.broadcasting = self.state.broadcasting;
            c.broadcast_lock_input = self.state.broadcast_lock_input;
            c.broadcast_student_id = self.state.broadcast_student_id.clone();
            let (mw, mq) = match self.state.broadcast_quality {
                1 => (1920, 72),
                2 => (1280, 58),
                3 => (960, 45),
                _ => (1366, 62),
            };
            c.broadcast_max_w = mw;
            c.broadcast_quality = mq;
            for s in self.state.stations.iter().filter(|s| s.is_real_lan) {
                c.identities
                    .insert(s.id.clone(), (s.name.clone(), s.student_name.clone()));
            }
        }

        let cmds: Vec<_> = self.state.pending_lan_cmds.drain(..).collect();
        for (ids, cmd, bin) in cmds {
            self.lan_handle.send_many(&ids, cmd, &bin);
        }

        if self.state.dirty_save {
            self.state.dirty_save = false;
            let _ = persistence::save_state(&self.state);
        }
    }

    fn tick_simulations(&mut self, ctx: &egui::Context, dt: f32) {
        if self.state.picker_spinning {
            ctx.request_repaint();
            self.state.picker_spin_timer -= dt;
            let cls_idx = self.state.active_class_idx;
            if let Some(cls) = self.state.classes.get_mut(cls_idx) {
                let mut pool: Vec<usize> = cls
                    .students
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| !self.state.picker_no_repeat || !s.picked_this_round)
                    .map(|(i, _)| i)
                    .collect();
                if pool.is_empty() {
                    for s in &mut cls.students {
                        s.picked_this_round = false;
                    }
                    cls.round += 1;
                    pool = (0..cls.students.len()).collect();
                }
                if !pool.is_empty() {
                    let pick_pos =
                        ((self.state.sim_clock * 31.0) as usize + self.frame_count as usize) % pool.len();
                    let chosen = pool[pick_pos];
                    self.state.picker_display = cls.students[chosen].name.clone();
                    if self.state.picker_spin_timer <= 0.0 {
                        self.state.picker_spinning = false;
                        cls.students[chosen].picked_this_round = true;
                        self.state.picker_picked_idx = Some(chosen);
                        let name = cls.students[chosen].name.clone();
                        if self.state.picker_show_on_stations {
                            self.state.dispatch_to_targets(ToAgent::Message {
                                title: "Gọi tên ngẫu nhiên".into(),
                                text: format!("Xin mời em: {name}"),
                                big: true,
                            });
                        }
                        self.state.toast(format!("Đã chọn ngẫu nhiên: {name}!"), false);
                    }
                }
            }
        }

        if self.state.live_quiz.active && !self.state.live_quiz.finished && !self.state.live_quiz.revealed {
            ctx.request_repaint();
            self.state.live_quiz.time_left = (self.state.live_quiz.time_left - dt).max(0.0);
        }

        // Đồng hồ thời gian thực cho các Trò chơi 3D Toàn màn hình theo chặng
        for gs in [
            &mut self.state.race,
            &mut self.state.space_race,
            &mut self.state.ocean_race,
            &mut self.state.jungle_race,
            &mut self.state.dragon_race,
        ] {
            if gs.running && !gs.finished {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
                gs.elapsed += dt;
            }
        }
        if self.state.fansipan.running && !self.state.fansipan.finished {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            self.state.fansipan.elapsed += dt;
        }
        if self.state.golden_bell.question_active && !self.state.golden_bell.revealed {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            self.state.golden_bell.time_left = (self.state.golden_bell.time_left - dt).max(0.0);
            if self.state.golden_bell.time_left <= 0.0 {
                views_learning::grade_golden_bell_round(&mut self.state);
            }
        }

        // Đồng hồ đếm ngược Chế độ Thi thực hành
        if self.state.exam.active {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            self.state.exam.remaining_s = (self.state.exam.remaining_s - dt).max(0.0);
            let rem_sec = self.state.exam.remaining_s as u32;
            if self.state.exam.last_sync_sec.saturating_sub(rem_sec) >= 20 {
                self.state.exam.last_sync_sec = rem_sec;
                let all_online: Vec<String> = self
                    .state
                    .stations
                    .iter()
                    .filter(|s| s.online)
                    .map(|s| s.id.clone())
                    .collect();
                self.state.dispatch_cmd(
                    all_online,
                    ToAgent::ExamState {
                        active: true,
                        title: self.state.exam.title.clone(),
                        remaining_s: rem_sec,
                    },
                );
            }
            if self.state.exam.remaining_s <= 0.0 {
                views_admin::finish_exam_session(&mut self.state, true);
            }
        }
    }

    fn draw_menubar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Phòng học", |ui| {
                    if ui.button("Sơ đồ phòng máy").clicked() {
                        self.state.active_tab = MainTab::Room;
                        self.state.room_view = RoomView::Map;
                        ui.close_menu();
                    }
                    if ui.button("Giám sát qua Camera máy trạm").clicked() {
                        self.state.active_tab = MainTab::Room;
                        self.state.room_view = RoomView::Cameras;
                        ui.close_menu();
                    }
                    if ui.button("Quản lí lớp").clicked() {
                        self.state.active_tab = MainTab::Room;
                        self.state.room_view = RoomView::Grid;
                        ui.close_menu();
                    }
                    if ui.button("Cài đặt phòng").clicked() {
                        self.state.active_tab = MainTab::Settings;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Thoát chương trình").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button("Học sinh", |ui| {
                    if ui.button("Khóa máy").clicked() {
                        self.set_flag_on_targets("lock", true);
                        ui.close_menu();
                    }
                    if ui.button("Mở khóa").clicked() {
                        self.set_flag_on_targets("lock", false);
                        ui.close_menu();
                    }
                    if ui.button("Che màn hình").clicked() {
                        self.set_flag_on_targets("blank", true);
                        ui.close_menu();
                    }
                    if ui.button("Khóa chuột phím").clicked() {
                        self.set_flag_on_targets("input", true);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Danh sách & Sổ điểm").clicked() {
                        self.state.active_tab = MainTab::Students;
                        ui.close_menu();
                    }
                    if ui.button("Chọn ngẫu nhiên").clicked() {
                        self.state.active_tab = MainTab::Picker;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Nhóm", |ui| {
                    if ui.button("Chọn tất cả máy").clicked() {
                        self.select_all();
                        ui.close_menu();
                    }
                    if ui.button("Đặt tên tự động (MÁY 01, 02...)").clicked() {
                        let mut updates = Vec::new();
                        let mut idx = 1usize;
                        for s in &mut self.state.stations {
                            if self.state.lan_only_mode && !s.is_real_lan {
                                continue;
                            }
                            s.num = idx as u32;
                            s.name = format!("MÁY {:02}", idx);
                            if s.is_real_lan {
                                updates.push((s.id.clone(), s.name.clone(), s.student_name.clone()));
                            }
                            idx += 1;
                        }
                        for (id, nm, stu) in updates {
                            self.state.dispatch_cmd(
                                vec![id],
                                ToAgent::SetIdentity {
                                    station_name: nm,
                                    student_name: stu,
                                },
                            );
                        }
                        self.state.mark_dirty();
                        self.state.toast("Đã đặt tên tự động MÁY 01, MÁY 02... cho các máy trong phòng.", false);
                        ui.close_menu();
                    }
                    if ui.button("Bỏ chọn").clicked() {
                        self.state.selected.clear();
                        ui.close_menu();
                    }
                });
                ui.menu_button("Xem", |ui| {
                    if ui.button("Màn hình thu nhỏ").clicked() {
                        self.state.active_tab = MainTab::Room;
                        self.state.room_view = RoomView::Grid;
                        ui.close_menu();
                    }
                    if ui.button("Sơ đồ phòng máy").clicked() {
                        self.state.active_tab = MainTab::Room;
                        self.state.room_view = RoomView::Map;
                        ui.close_menu();
                    }
                    if ui.button("Giám sát qua Camera máy trạm").clicked() {
                        self.state.active_tab = MainTab::Room;
                        self.state.room_view = RoomView::Cameras;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .checkbox(&mut self.state.lan_only_mode, "Chỉ hiện máy trạm thật (ẩn máy mẫu)")
                        .clicked()
                    {
                        ui.close_menu();
                    }
                });
                ui.menu_button("Giám sát", |ui| {
                    if ui.button("Ứng dụng đang chạy").clicked() {
                        self.state.active_tab = MainTab::Control;
                        ui.close_menu();
                    }
                    if ui.button("Yêu cầu trợ giúp").clicked() {
                        self.state.active_tab = MainTab::Room;
                        self.state.show_events_panel = !self.state.show_events_panel;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Giảng dạy", |ui| {
                    if ui.button("Trình chiếu màn hình").clicked() {
                        self.state.active_tab = MainTab::Teach;
                        ui.close_menu();
                    }
                    if ui.button("Truyền tệp / Thu bài").clicked() {
                        self.state.active_tab = MainTab::Files;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Trắc nghiệm", |ui| {
                    if ui.button("Ngân hàng câu hỏi").clicked() {
                        self.state.active_tab = MainTab::Quiz;
                        ui.close_menu();
                    }
                    if ui.button("Tạo đề bằng AI").clicked() {
                        self.state.active_tab = MainTab::Quiz;
                        self.state.show_ai_quiz_modal = true;
                        ui.close_menu();
                    }
                    if ui.button("Bình chọn nhanh").clicked() {
                        self.state.show_poll_modal = true;
                        ui.close_menu();
                    }
                });
                ui.menu_button("Trợ giúp", |ui| {
                    if ui.button("Hướng dẫn sử dụng (F1)").clicked() {
                        self.state.show_help_modal = true;
                        ui.close_menu();
                    }
                    if ui.button("Bộ cài đặt Phòng máy").clicked() {
                        self.state.show_update_modal = true;
                        ui.close_menu();
                    }
                    if ui
                        .button(format!("Thông tin phần mềm (Phiên bản {})", qlpm_common::VERSION))
                        .clicked()
                    {
                        self.state.show_about_modal = true;
                        ui.close_menu();
                    }
                });
                ui.add_space(6.0);
                if ui
                    .add(
                        egui::Button::new(RichText::new("Bộ cài đặt").size(11.5).strong().color(Color32::from_rgb(0x16, 0x65, 0x34)))
                            .fill(Color32::from_rgb(0xDC, 0xFC, 0xE7))
                            .stroke(Stroke::new(1.0_f32, OK)),
                    )
                    .on_hover_text("Xem vị trí tệp cài đặt Windows (Máy giáo viên / Máy học sinh) và mở thư mục BanCaiDat")
                    .clicked()
                {
                    self.state.show_update_modal = true;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("🌐 Mã nguồn mở (GNU GPLv3)").size(11.2).strong().color(BLUE3))
                            .fill(Color32::from_rgb(0xEF, 0xF6, 0xFF))
                            .stroke(Stroke::new(1.0_f32, ACCENT)),
                    )
                    .on_hover_text("Phần mềm mã nguồn mở miễn phí theo giấy phép GNU GPLv3 — Bấm để xem thông tin tác giả & phiên bản")
                    .clicked()
                {
                    self.state.show_about_modal = true;
                }
            });

            // Right side: Connection pill
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                let (bg, fg) = if self.state.lan_listening {
                    (Color32::from_rgb(0xDC, 0xFC, 0xE7), Color32::from_rgb(0x16, 0x65, 0x34))
                } else {
                    (Color32::from_rgb(0xFE, 0xE2, 0xE2), DANGER)
                };
                egui::Frame::NONE
                    .fill(bg)
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(8, 1))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&self.state.lan_status).size(11.5).strong().color(fg));
                    });
                ui.label(
                    RichText::new(format!("Mã phòng: {}", self.state.settings.room_key))
                        .size(11.5)
                        .color(MUTED),
                );
            });
        });
    }

    fn draw_ribbon(&mut self, ui: &mut Ui) {
        let all_locked = self.targets_all_flagged(|s| s.locked);
        let all_blanked = self.targets_all_flagged(|s| s.blanked);
        let all_input_locked = self.targets_all_flagged(|s| s.input_locked);
        let all_muted = self.targets_all_flagged(|s| s.muted);
        let all_usb_locked = self.targets_all_flagged(|s| s.usb_locked);
        let unread = self.state.unread_events_count();

        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                // GROUP 1: Quản lí lớp học
                self.ribbon_group(ui, "Quản lí lớp học", |ui, app| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0xEE, 0xF4, 0xFC))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x93, 0xC5, 0xFD)))
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::symmetric(6, 4))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                let cur_lvl = app.state.settings.education_level;
                                let mut picked_lvl: Option<crate::model::EducationLevel> = None;
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Cấp học:").size(10.0).strong().color(BLUE3));
                                    egui::ComboBox::from_id_salt("ribbon_edu_lvl")
                                        .selected_text(RichText::new(cur_lvl.short_label()).size(10.5).strong())
                                        .width(86.0)
                                        .show_ui(ui, |ui| {
                                            for &lv in crate::model::EducationLevel::all() {
                                                if ui
                                                    .selectable_label(cur_lvl == lv, lv.full_label())
                                                    .clicked()
                                                {
                                                    picked_lvl = Some(lv);
                                                }
                                            }
                                        });
                                });
                                if let Some(lv) = picked_lvl {
                                    if lv != cur_lvl {
                                        app.state.apply_education_level(lv);
                                        app.state.toast(
                                            format!("Đã chuyển sang cấp học: {}", lv.full_label()),
                                            false,
                                        );
                                    }
                                }

                                let cname = app
                                    .state
                                    .classes
                                    .get(app.state.active_class_idx)
                                    .map(|c| c.name.clone())
                                    .unwrap_or_else(|| "(Tạo lớp)".into());
                                let lshort = app.state.settings.education_level.learner_short();
                                egui::ComboBox::from_id_salt("ribbon_cls")
                                    .selected_text(&cname)
                                    .width(128.0)
                                    .show_ui(ui, |ui| {
                                        let mut picked_cls: Option<usize> = None;
                                        for (i, c) in app.state.classes.iter().enumerate() {
                                            if ui
                                                .selectable_label(
                                                    app.state.active_class_idx == i,
                                                    format!("{} ({} {lshort})", c.name, c.students.len()),
                                                )
                                                .clicked()
                                            {
                                                picked_cls = Some(i);
                                            }
                                        }
                                        if let Some(ci) = picked_cls {
                                            app.state.switch_active_class(ci);
                                        }
                                        if !app.state.classes.is_empty() {
                                            ui.separator();
                                        }
                                        if ui.button("+ Quản lí / Thêm lớp...").clicked() {
                                            app.state.active_tab = MainTab::Students;
                                        }
                                    });
                            });
                        });

                    if ribbon_btn(
                        ui,
                        RibbonIcon::Map,
                        "Sơ đồ\nphòng máy",
                        app.state.active_tab == MainTab::Room && app.state.room_view == RoomView::Map,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Room;
                        app.state.room_view = RoomView::Map;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Grid,
                        "Quản lí\nlớp",
                        app.state.active_tab == MainTab::Room && app.state.room_view == RoomView::Grid,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Room;
                        app.state.room_view = RoomView::Grid;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Camera,
                        "Giám sát\nCamera",
                        (app.state.active_tab == MainTab::Room && app.state.room_view == RoomView::Cameras)
                            || app.state.camera_watch_station.is_some(),
                        0,
                    ) {
                        app.state.active_tab = MainTab::Room;
                        app.state.room_view = RoomView::Cameras;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Report,
                        "Báo cáo\nhoạt động",
                        app.state.active_tab == MainTab::Reports,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Reports;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Broadcast,
                        if app.state.broadcasting { "Dừng\nchiếu" } else { "Trình\nchiếu" },
                        app.state.broadcasting || app.state.active_tab == MainTab::Teach,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Teach;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Lock,
                        if all_locked { "Mở\nmáy" } else { "Khóa\nmáy" },
                        all_locked,
                        0,
                    ) {
                        app.set_flag_on_targets("lock", !all_locked);
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Blank,
                        if all_blanked { "Mở\nmàn" } else { "Che\nmàn" },
                        all_blanked,
                        0,
                    ) {
                        app.set_flag_on_targets("blank", !all_blanked);
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::InputLock,
                        if all_input_locked {
                            "Mở phím\nchuột"
                        } else {
                            "Khóa phím\nchuột"
                        },
                        all_input_locked,
                        0,
                    ) {
                        app.set_flag_on_targets("input", !all_input_locked);
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Mute,
                        if all_muted { "Mở\ntiếng" } else { "Tắt\ntiếng" },
                        all_muted,
                        0,
                    ) {
                        app.set_flag_on_targets("mute", !all_muted);
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::UsbLock,
                        if all_usb_locked { "Mở\nUSB" } else { "Khóa\nUSB" },
                        all_usb_locked,
                        0,
                    ) {
                        app.set_flag_on_targets("usb", !all_usb_locked);
                    }
                    if ribbon_btn(ui, RibbonIcon::Launch, "Mở\nnhanh", false, 0) {
                        app.state.show_quick_launch_modal = true;
                    }
                    if ribbon_btn(ui, RibbonIcon::Clean, "Dọn dẹp\nứng dụng", false, 0) {
                        let targets = app.state.target_station_indices();
                        for i in &targets {
                            app.state.stations[*i].running_apps.retain(|a| a.exe == "explorer.exe");
                            app.state.stations[*i].active_app = "explorer.exe".into();
                            app.state.stations[*i].window_title = "Desktop".into();
                        }
                        app.state.dispatch_to_targets(ToAgent::CleanApps);
                        app.state
                            .toast(format!("Đã gửi lệnh dọn dẹp ứng dụng tới {} máy trạm.", targets.len()), false);
                    }
                    if ribbon_btn(ui, RibbonIcon::Refresh, "Làm\nmới", false, 0) {
                        lan::send_discovery_burst(
                            app.state.settings.room_key.clone(),
                            app.state.settings.room_name.clone(),
                            app.state.settings.tcp_port,
                            app.state.settings.udp_port,
                            app.state.local_ip.clone(),
                            app.state.settings.extra_scan_subnets.clone(),
                        );
                        app.state.toast(
                            format!(
                                "Đã quét Unicast toàn bộ 254 IP & phát tín hiệu LAN (UDP {}) · {}/{} máy trực tuyến.",
                                app.state.settings.udp_port,
                                app.state.online_count(),
                                app.state.visible_station_count()
                            ),
                            false,
                        );
                    }
                });

                // GROUP 2: Học tập
                self.ribbon_group(ui, "Học tập", |ui, app| {
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Students,
                        "Danh sách\n& Sổ điểm",
                        app.state.active_tab == MainTab::Students || app.state.active_tab == MainTab::Picker,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Students;
                    }
                    if ribbon_btn(ui, RibbonIcon::AiQuiz, "Tạo trắc\nnghiệm AI", false, 0) {
                        app.state.active_tab = MainTab::Quiz;
                        app.state.show_ai_quiz_modal = true;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::QuizBank,
                        "Ngân hàng\ntrắc nghiệm",
                        app.state.active_tab == MainTab::Quiz,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Quiz;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Games,
                        "Trò chơi\nhọc tập",
                        app.state.active_tab == MainTab::Games,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Games;
                        app.state.active_game = model::ActiveGame::Catalog;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::GroupWork,
                        "Làm việc\nnhóm",
                        app.state.active_tab == MainTab::Task,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Task;
                    }
                    if ribbon_btn(ui, RibbonIcon::Poll, "Bình\nchọn", app.state.poll_active, 0) {
                        app.state.show_poll_modal = true;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Exam,
                        "Kiểm tra\n& Thi",
                        app.state.active_tab == MainTab::Exam,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Exam;
                    }
                });

                // GROUP 3: Tệp tin & liên lạc
                self.ribbon_group(ui, "Tệp tin & liên lạc", |ui, app| {
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Files,
                        "Truyền\ntệp",
                        app.state.active_tab == MainTab::Files,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Files;
                    }
                    if ribbon_btn(ui, RibbonIcon::Collect, "Thu\nbài", false, 0) {
                        let cnt = app.state.target_station_indices().len();
                        let sub = app.state.collect_subfolder.clone();
                        app.state.dispatch_to_targets(ToAgent::CollectFiles { subfolder: sub });
                        app.state.toast(format!("Đã gửi lệnh thu bài tới {cnt} máy trạm."), false);
                        app.state.active_tab = MainTab::Files;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::WebApp,
                        "Web &\nỨng dụng",
                        app.state.active_tab == MainTab::Control,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Control;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::HelpReq,
                        "Yêu cầu\ntrợ giúp",
                        app.state.show_events_panel,
                        unread,
                    ) {
                        app.state.active_tab = MainTab::Room;
                        app.state.show_events_panel = !app.state.show_events_panel;
                    }
                });

                // GROUP 4: Hệ thống
                self.ribbon_group(ui, "Hệ thống", |ui, app| {
                    if ribbon_btn(ui, RibbonIcon::PowerOn, "Bật\nmáy", false, 0) {
                        let mut woke = 0;
                        let online_ids: std::collections::HashSet<String> = app
                            .state
                            .stations
                            .iter()
                            .filter(|s| s.online)
                            .map(|s| s.id.clone())
                            .collect();
                        for (id, prof) in &app.state.known_profiles {
                            if !online_ids.contains(id) && !prof.mac.is_empty() && lan::send_wol_packet(&prof.mac).is_ok() {
                                woke += 1;
                            }
                        }
                        for s in &mut app.state.stations {
                            if app.state.lan_only_mode && !s.is_real_lan {
                                continue;
                            }
                            if !s.online && (app.state.selected.is_empty() || app.state.selected.contains(&s.id)) {
                                if lan::send_wol_packet(&s.mac).is_ok() {
                                    if !s.is_real_lan {
                                        s.online = true;
                                    }
                                    woke += 1;
                                }
                            }
                        }
                        app.state
                            .toast(format!("Đã phát gói Wake-on-LAN tới {woke} máy trong phòng."), false);
                    }
                    if ribbon_btn(ui, RibbonIcon::PowerOff, "Tắt\nmáy", false, 0) {
                        let targets = app.state.target_station_indices();
                        app.state
                            .dispatch_to_targets(ToAgent::Power { action: "shutdown".into() });
                        app.state
                            .toast(format!("Đã gửi lệnh tắt máy tới {} máy trạm.", targets.len()), false);
                    }
                    if ribbon_btn(ui, RibbonIcon::Restart, "Khởi động\nlại", false, 0) {
                        let targets = app.state.target_station_indices();
                        app.state
                            .dispatch_to_targets(ToAgent::Power { action: "restart".into() });
                        app.state
                            .toast(format!("Đã gửi lệnh khởi động lại {} máy trạm.", targets.len()), false);
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Update,
                        "Cài ứng\ndụng",
                        app.state.active_tab == MainTab::Tech && app.state.tech_group == model::TechGroup::Apps,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Tech;
                        app.state.tech_group = model::TechGroup::Apps;
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Tech,
                        "Kỹ thuật\nviên AI",
                        app.state.active_tab == MainTab::Tech && app.state.tech_group != model::TechGroup::Apps,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Tech;
                        if app.state.tech_group == model::TechGroup::Apps {
                            app.state.tech_group = model::TechGroup::Diag;
                        }
                    }
                    if ribbon_btn(
                        ui,
                        RibbonIcon::Settings,
                        "Cài\nđặt",
                        app.state.active_tab == MainTab::Settings,
                        0,
                    ) {
                        app.state.active_tab = MainTab::Settings;
                    }
                    if ribbon_btn(ui, RibbonIcon::Update, "Bộ cài\nđặt", false, 0) {
                        app.state.show_update_modal = true;
                    }
                    if ribbon_btn(ui, RibbonIcon::Guide, "Hướng\ndẫn", false, 0) {
                        app.state.show_help_modal = true;
                    }
                    if ribbon_btn(ui, RibbonIcon::About, "Giới\nthiệu", false, 0) {
                        app.state.show_about_modal = true;
                    }
                });
            });
        });
    }

    fn ribbon_group(&mut self, ui: &mut Ui, caption: &str, body: impl FnOnce(&mut Ui, &mut Self)) {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(3, 0))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    let row_resp = ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        body(ui, self);
                    });
                    let w = row_resp.response.rect.width();
                    let (cap_rect, _) = ui.allocate_exact_size(Vec2::new(w, 14.0), Sense::hover());
                    ui.painter().line_segment(
                        [
                            Pos2::new(cap_rect.min.x + 2.0, cap_rect.min.y),
                            Pos2::new(cap_rect.max.x - 2.0, cap_rect.min.y),
                        ],
                        Stroke::new(1.0_f32, Color32::from_rgb(0xE2, 0xE8, 0xF0)),
                    );
                    ui.painter().text(
                        cap_rect.center() + Vec2::new(0.0, 1.0),
                        egui::Align2::CENTER_CENTER,
                        caption,
                        FontId::proportional(10.0),
                        MUTED,
                    );
                });
            });
        let (sep_r, _) = ui.allocate_exact_size(Vec2::new(5.0, 68.0), Sense::hover());
        ui.painter().line_segment(
            [
                Pos2::new(sep_r.center().x, sep_r.min.y + 2.0),
                Pos2::new(sep_r.center().x, sep_r.max.y - 2.0),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(0xD5, 0xDE, 0xEA)),
        );
    }

    fn draw_ws_tab_bar(&mut self, ui: &mut Ui) {
        let on_cnt = self.state.online_count();
        let all_cnt = self.state.visible_station_count();
        let off_cnt = all_cnt.saturating_sub(on_cnt);

        ui.horizontal_centered(|ui| {
            let filters = [
                (StationFilter::All, format!("Tất cả: {all_cnt}")),
                (StationFilter::Online, format!("Trực tuyến: {on_cnt}")),
                (StationFilter::Offline, format!("Ngoại tuyến: {off_cnt}")),
            ];
            for (f, lbl) in filters {
                let active = self.state.active_tab == MainTab::Room && self.state.view_opts.filter == f;
                let btn = egui::Button::new(
                    RichText::new(lbl).size(12.0).color(if active {
                        INK
                    } else {
                        Color32::from_rgb(0xDB, 0xE8, 0xFB)
                    }),
                )
                .fill(if active { Color32::WHITE } else { Color32::TRANSPARENT })
                .stroke(Stroke::NONE);
                if ui.add(btn).clicked() {
                    self.state.active_tab = MainTab::Room;
                    self.state.view_opts.filter = f;
                }
            }

            let mode_lbl = if self.state.lan_only_mode {
                format!("Chế độ: LAN thật ({} máy)", self.state.real_connected_count)
            } else {
                "Chế độ: Kèm 16 máy mẫu".into()
            };
            let lan_btn = egui::Button::new(
                RichText::new(mode_lbl)
                    .size(11.5)
                    .strong()
                    .color(Color32::WHITE),
            )
            .fill(if self.state.lan_only_mode { OK } else { AMBER })
            .stroke(Stroke::NONE);
            if ui
                .add(lan_btn)
                .on_hover_text("Bấm để chuyển đổi giữa Chế độ Phòng máy LAN thật và Chế độ xem thử 16 máy mẫu")
                .clicked()
            {
                self.state.lan_only_mode = !self.state.lan_only_mode;
            }

            let tab_title = match self.state.active_tab {
                MainTab::Room => match self.state.room_view {
                    RoomView::Map => "· Sơ đồ phòng máy",
                    RoomView::Cameras => "· Giám sát qua Camera máy trạm",
                    RoomView::Grid => "",
                },
                MainTab::Teach => "· Giảng dạy & Trình chiếu",
                MainTab::Control => "· Web & Ứng dụng",
                MainTab::Files => "· Tập tin & Bài làm",
                MainTab::Quiz => "· Trắc nghiệm & Bình chọn",
                MainTab::Games => "· Trò chơi học tập",
                MainTab::Task => "· Làm việc nhóm",
                MainTab::Students => "· Danh sách & Sổ điểm",
                MainTab::Picker => "· Chọn ngẫu nhiên",
                MainTab::Tech => "· Kỹ thuật viên AI",
                MainTab::Settings => "· Cài đặt hệ thống",
                MainTab::Exam => "· Kiểm tra & Thi",
                MainTab::Reports => "· Báo cáo hoạt động tự động theo ngày",
            };
            if !tab_title.is_empty() {
                ui.label(RichText::new(tab_title).strong().color(Color32::WHITE));
            }

            if self.state.active_tab == MainTab::Room
                && (self.state.room_view == RoomView::Grid || self.state.room_view == RoomView::Cameras)
            {
                ui.add_space(10.0);
                ui.label(RichText::new("Sắp xếp:").size(12.0).color(Color32::from_rgb(0xDB, 0xE8, 0xFB)));
                let sort_lbl = match self.state.view_opts.sort_by {
                    SortBy::Num => "Theo số thứ tự",
                    SortBy::Name => "Theo tên máy",
                    SortBy::Ip => "Theo địa chỉ IP",
                    SortBy::Student => "Theo tên học sinh",
                    SortBy::MapPos => "Theo sơ đồ phòng",
                };
                egui::ComboBox::from_id_salt("ws_sort")
                    .selected_text(sort_lbl)
                    .width(125.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.state.view_opts.sort_by, SortBy::Num, "Theo số thứ tự");
                        ui.selectable_value(&mut self.state.view_opts.sort_by, SortBy::Name, "Theo tên máy");
                        ui.selectable_value(&mut self.state.view_opts.sort_by, SortBy::Ip, "Theo địa chỉ IP");
                        ui.selectable_value(&mut self.state.view_opts.sort_by, SortBy::Student, "Theo tên học sinh");
                        ui.selectable_value(&mut self.state.view_opts.sort_by, SortBy::MapPos, "Theo sơ đồ phòng");
                    });
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ghost = |ui: &mut Ui, txt: &str| {
                    ui.add(
                        egui::Button::new(RichText::new(txt).color(Color32::WHITE).size(12.5))
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                    )
                };
                if ghost(ui, "Bỏ chọn").clicked() {
                    self.state.selected.clear();
                }
                if ghost(ui, "+ Chọn tất cả").clicked() {
                    self.select_all();
                }
                let sel_txt = if self.state.selected.is_empty() {
                    format!("Áp dụng: tất cả ({on_cnt} máy trực tuyến)")
                } else {
                    format!("Đã chọn: {} máy", self.state.selected.len())
                };
                ui.label(RichText::new(sel_txt).size(12.0).color(Color32::from_rgb(0xE7, 0xF0, 0xFF)));
            });
        });
    }

    fn draw_statusbar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            if self.state.active_tab == MainTab::Room && self.state.room_view == RoomView::Map {
                ui.label(RichText::new("Tỉ lệ sơ đồ:").size(12.0).color(MUTED));
                let mut z_pct = (self.state.view_opts.map_zoom * 100.0).round() as i32;
                if ui.add(egui::Slider::new(&mut z_pct, 35..=150).suffix("%")).changed() {
                    self.state.view_opts.map_zoom = (z_pct as f32 / 100.0).clamp(0.35, 1.5);
                    self.state.view_opts.map_fit_all = false;
                    self.state.mark_dirty();
                }
                if ui
                    .selectable_label(self.state.view_opts.map_fit_all, "🔍 Vừa khít toàn phòng")
                    .clicked()
                {
                    self.state.view_opts.map_fit_all = !self.state.view_opts.map_fit_all;
                    self.state.mark_dirty();
                }
            } else {
                ui.label(RichText::new("Cỡ ảnh:").size(12.0).color(MUTED));
                ui.add(egui::Slider::new(&mut self.state.view_opts.thumb_width, 110.0..=520.0).show_value(false));
                if ui.small_button("Tự động vừa").clicked() {
                    let cnt = self.state.visible_station_count().max(1);
                    self.state.view_opts.thumb_width = if cnt > 32 {
                        150.0
                    } else if cnt > 20 {
                        180.0
                    } else {
                        230.0
                    };
                }
            }
            ui.separator();
            status_toggle(ui, "Ứng dụng", &mut self.state.view_opts.show_apps);
            status_toggle(ui, "Tên học sinh", &mut self.state.view_opts.show_student);
            status_toggle(ui, "Nền tối", &mut self.state.view_opts.dark_grid);
            if ui.small_button("Tùy chỉnh").clicked() {
                self.state.show_view_settings_modal = true;
            }
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Trực tuyến: {}/{} máy",
                    self.state.online_count(),
                    self.state.visible_station_count()
                ))
                .size(12.0)
                .strong()
                .color(OK),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ver_btn = egui::Button::new(
                    RichText::new(format!("Phiên bản: {}", qlpm_common::VERSION))
                        .size(11.0)
                        .strong()
                        .color(BLUE3),
                )
                .fill(Color32::from_rgb(0xEF, 0xF6, 0xFF))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xBF, 0xDB, 0xFE)));
                if ui
                    .add(ver_btn)
                    .on_hover_text(format!(
                        "Phiên bản hiện tại: {} (cập nhật ngày {}). Bấm để xem chi tiết lịch sử cập nhật.",
                        qlpm_common::VERSION,
                        qlpm_common::BUILD_DATE
                    ))
                    .clicked()
                {
                    self.state.show_about_modal = true;
                }
                ui.separator();
                let credit = RichText::new(format!(
                    "© {} · {} · IP {}",
                    qlpm_common::AUTHOR_SHORT,
                    self.state.settings.room_name,
                    self.state.local_ip
                ))
                .size(11.5)
                .color(BLUE3);
                if ui
                    .add(egui::Label::new(credit).sense(Sense::click()))
                    .on_hover_text(qlpm_common::AUTHOR_FULL)
                    .clicked()
                {
                    self.state.show_about_modal = true;
                }
            });
        });
    }

    fn select_all(&mut self) {
        for s in &self.state.stations {
            if s.online && (!self.state.lan_only_mode || s.is_real_lan) {
                self.state.selected.insert(s.id.clone());
            }
        }
    }

    fn targets_all_flagged(&self, f: impl Fn(&model::Workstation) -> bool) -> bool {
        let targets = self.state.target_station_indices();
        !targets.is_empty() && targets.iter().all(|&i| f(&self.state.stations[i]))
    }

    fn set_flag_on_targets(&mut self, which: &str, value: bool) {
        let targets = self.state.target_station_indices();
        for &i in &targets {
            match which {
                "lock" => self.state.stations[i].locked = value,
                "blank" => self.state.stations[i].blanked = value,
                "input" => self.state.stations[i].input_locked = value,
                "mute" => self.state.stations[i].muted = value,
                "usb" => self.state.stations[i].usb_locked = value,
                _ => {}
            }
        }
        match which {
            "lock" => self.state.dispatch_to_targets(ToAgent::Lock {
                on: value,
                message: "Vui lòng chú ý nghe giảng".into(),
            }),
            "blank" => self.state.dispatch_to_targets(ToAgent::Blank { on: value }),
            "input" => self.state.dispatch_to_targets(ToAgent::InputLock { on: value }),
            "mute" => self.state.dispatch_to_targets(ToAgent::SetMute { muted: value }),
            "usb" => self.state.dispatch_to_targets(ToAgent::SetUsbLock { locked: value }),
            _ => {}
        }
        let desc = match (which, value) {
            ("lock", true) => "Đã khóa",
            ("lock", false) => "Đã mở khóa",
            ("blank", true) => "Đã che màn hình",
            ("blank", false) => "Đã mở màn hình",
            ("input", true) => "Đã khóa chuột phím",
            ("input", false) => "Đã mở chuột phím",
            ("mute", true) => "Đã tắt âm thanh",
            ("mute", false) => "Đã mở lại âm thanh",
            ("usb", true) => "Đã khóa cổng USB",
            ("usb", false) => "Đã mở cổng USB",
            _ => "Đã cập nhật",
        };
        self.state
            .toast(format!("{desc} cho {} máy trạm.", targets.len()), false);
    }
}

fn ribbon_btn(ui: &mut Ui, icon: RibbonIcon, label: &str, active: bool, badge: usize) -> bool {
    let size = Vec2::new(49.0, 54.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();

    if active {
        p.rect_filled(rect, 4.0, Color32::from_rgb(0xDB, 0xEA, 0xFE));
        p.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, ACCENT), StrokeKind::Inside);
    } else if resp.hovered() {
        p.rect_filled(rect, 4.0, Color32::from_rgb(0xE3, 0xED, 0xF9));
        p.rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0_f32, Color32::from_rgb(0xB8, 0xCD, 0xE8)),
            StrokeKind::Inside,
        );
    }

    let icon_rect = Rect::from_min_size(Pos2::new(rect.center().x - 12.0, rect.min.y + 3.0), Vec2::new(24.0, 23.0));
    paint_ribbon_icon(p, icon_rect, icon, active);

    p.text(
        Pos2::new(rect.center().x, rect.min.y + 39.5),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.8),
        if active { BLUE3 } else { INK },
    );

    if badge > 0 {
        let br = Rect::from_center_size(Pos2::new(rect.max.x - 9.0, rect.min.y + 8.0), Vec2::new(15.0, 13.0));
        p.rect_filled(br, 6.5, DANGER);
        p.text(
            br.center(),
            egui::Align2::CENTER_CENTER,
            format!("{badge}"),
            FontId::proportional(9.0),
            Color32::WHITE,
        );
    }

    resp.clicked()
}

fn status_toggle(ui: &mut Ui, label: &str, val: &mut bool) {
    let resp = ui.horizontal(|ui| {
        let (dot_r, dresp) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::click());
        let p = ui.painter();
        if *val {
            p.circle_filled(dot_r.center(), 5.5, AMBER);
            p.circle_stroke(dot_r.center(), 5.5, Stroke::new(1.5_f32, Color32::from_rgb(0xC7, 0x7B, 0x00)));
        } else {
            p.circle_filled(dot_r.center(), 5.5, Color32::WHITE);
            p.circle_stroke(dot_r.center(), 5.5, Stroke::new(1.5_f32, MUTED));
        }
        let lresp = ui.add(egui::Label::new(RichText::new(label).size(12.0).color(INK)).sense(Sense::click()));
        dresp.clicked() || lresp.clicked()
    });
    if resp.inner {
        *val = !*val;
    }
}
