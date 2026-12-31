use crate::lan;
use crate::model::{AppState, MainTab, RoomView, SortBy, StationFilter, Workstation};
use crate::theme::{self, ACCENT, AMBER, BLUE, BLUE3, DANGER, HAIRS, INK, LINE, MUTED, OK, ONLINE_DOT, PANEL, ROOM_BG, SHIRTS};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use qlpm_common::proto::ToAgent;

pub fn draw_room_tab(ui: &mut Ui, state: &mut AppState) {
    let available = ui.available_rect_before_wrap();
    // Draw subtle geometric tiled room background (matching style.css .tab.room)
    if state.room_view == RoomView::Grid {
        let bg = if state.view_opts.dark_grid {
            Color32::from_rgb(0x0F, 0x17, 0x2A)
        } else {
            ROOM_BG
        };
        ui.painter().rect_filled(available, 0.0, bg);
        if !state.view_opts.dark_grid {
            let step = 160.0;
            let tri_col = Color32::from_rgba_unmultiplied(255, 255, 255, 55);
            let mut y = available.min.y;
            while y < available.max.y {
                let mut x = available.min.x;
                while x < available.max.x {
                    let pts = vec![
                        Pos2::new(x, y),
                        Pos2::new(x + step * 0.5, y),
                        Pos2::new(x, y + step * 0.5),
                    ];
                    ui.painter().add(egui::Shape::convex_polygon(pts, tri_col, Stroke::NONE));
                    x += step;
                }
                y += step;
            }
        }
    }

    if state.show_events_panel {
        egui::SidePanel::right("events_drawer")
            .resizable(true)
            .default_width(305.0)
            .min_width(250.0)
            .frame(egui::Frame::NONE.fill(PANEL).stroke(Stroke::new(1.0_f32, LINE)))
            .show_inside(ui, |ui| {
                draw_events_drawer(ui, state);
            });
    }

    match state.room_view {
        RoomView::Grid => draw_station_grid(ui, state),
        RoomView::Map => draw_classroom_map(ui, state),
        RoomView::Cameras => draw_camera_wall(ui, state),
    }
}

fn filtered_sorted_indices(state: &AppState) -> Vec<usize> {
    let mut indices: Vec<usize> = state
        .stations
        .iter()
        .enumerate()
        .filter(|(_, s)| !state.lan_only_mode || s.is_real_lan)
        .filter(|(_, s)| match state.view_opts.filter {
            StationFilter::All => true,
            StationFilter::Online => s.online,
            StationFilter::Offline => !s.online,
        })
        .map(|(i, _)| i)
        .collect();

    match state.view_opts.sort_by {
        SortBy::Name => indices.sort_by(|&a, &b| state.stations[a].name.cmp(&state.stations[b].name)),
        SortBy::Num => indices.sort_by_key(|&i| state.stations[i].num),
        SortBy::Ip => indices.sort_by(|&a, &b| state.stations[a].ip.cmp(&state.stations[b].ip)),
        SortBy::Student => indices.sort_by(|&a, &b| state.stations[a].student_name.cmp(&state.stations[b].student_name)),
        SortBy::MapPos => indices.sort_by(|&a, &b| {
            let sa = &state.stations[a];
            let sb = &state.stations[b];
            (sa.map_y as i32, sa.map_x as i32).cmp(&(sb.map_y as i32, sb.map_x as i32))
        }),
    }
    indices
}

pub fn camera_snaps_folder() -> std::path::PathBuf {
    let profile = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(profile)
        .join("Documents")
        .join("QuanLiPhongMay")
        .join("AnhCamera")
}

pub fn save_camera_snapshot(state: &AppState, sid: &str) -> Result<std::path::PathBuf, String> {
    let Some(bytes) = state.camera_jpegs.get(sid) else {
        return Err("Chưa có khung hình Camera trực tiếp từ máy trạm này để lưu.".into());
    };
    let (sname, stuname) = state
        .stations
        .iter()
        .find(|s| s.id == sid)
        .map(|s| (s.name.clone(), s.student_name.clone()))
        .unwrap_or_else(|| (sid.to_string(), String::new()));
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
            .collect::<String>()
            .trim()
            .replace(' ', "_")
    };
    let ts = lan::now_datetime_str().replace(':', "-").replace(' ', "_");
    let fname = if stuname.trim().is_empty() {
        format!("{}_{}.jpg", clean(&sname), ts)
    } else {
        format!("{}_{}_{}.jpg", clean(&sname), clean(&stuname), ts)
    };
    let dir = camera_snaps_folder();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục ảnh Camera: {e}"))?;
    let path = dir.join(fname);
    std::fs::write(&path, bytes).map_err(|e| format!("Lỗi lưu ảnh Camera: {e}"))?;
    Ok(path)
}

fn draw_camera_wall(ui: &mut Ui, state: &mut AppState) {
    let available = ui.available_rect_before_wrap();
    ui.painter().rect_filled(available, 0.0, Color32::from_rgb(0x0B, 0x11, 0x20));

    let indices = filtered_sorted_indices(state);
    let live_cam_cnt = indices
        .iter()
        .filter(|&&i| state.camera_screens.contains_key(&state.stations[i].id))
        .count();
    let known_cam_cnt = indices
        .iter()
        .filter(|&&i| {
            state
                .station_cameras
                .get(&state.stations[i].id)
                .map(|v| !v.is_empty())
                .unwrap_or(false)
        })
        .count();
    let legacy_ids: Vec<String> = indices
        .iter()
        .filter_map(|&i| {
            let s = &state.stations[i];
            if s.online && s.is_real_lan && state.agent_proto_revs.get(&s.id).copied().unwrap_or(0) < 2 {
                Some(s.id.clone())
            } else {
                None
            }
        })
        .collect();

    // Thanh điều khiển trung tâm Giám sát Camera toàn phòng
    egui::Frame::NONE
        .fill(Color32::from_rgb(0x11, 0x18, 0x27))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x1E, 0x29, 0x3B)))
        .inner_margin(egui::Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("📷 GIÁM SÁT CAMERA TRỰC TIẾP")
                        .size(14.0)
                        .strong()
                        .color(Color32::from_rgb(0x38, 0xBD, 0xF8)),
                );
                ui.label(
                    RichText::new(format!(
                        "· Đang lên hình: {live_cam_cnt}/{} máy (Phát hiện có Webcam: {known_cam_cnt})",
                        indices.len()
                    ))
                    .size(12.5)
                    .color(Color32::from_rgb(0xCB, 0xD5, 0xE1)),
                );
                ui.separator();

                let pause_lbl = if state.cam_wall_paused {
                    "▶ Tiếp tục thu hình"
                } else {
                    "⏸ Tạm dừng toàn phòng"
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(pause_lbl).strong().color(Color32::WHITE))
                            .fill(if state.cam_wall_paused { OK } else { Color32::from_rgb(0x47, 0x55, 0x69) }),
                    )
                    .clicked()
                {
                    state.cam_wall_paused = !state.cam_wall_paused;
                }

                ui.label(RichText::new("Chất lượng lưới:").size(12.0).color(Color32::from_rgb(0x94, 0xA3, 0xB8)));
                let wall_qs = [
                    "Tiết kiệm mạng (320p · 2 FPS)",
                    "Rõ nét chuẩn (480p · 4 FPS)",
                    "Sắc nét cao (640p · 6 FPS)",
                ];
                egui::ComboBox::from_id_salt("cam_wall_q")
                    .selected_text(wall_qs[state.cam_wall_quality.min(2)])
                    .show_ui(ui, |ui| {
                        for (qi, ql) in wall_qs.iter().enumerate() {
                            ui.selectable_value(&mut state.cam_wall_quality, qi, *ql);
                        }
                    });

                if ui.button("⟳ Quét lại Webcam").clicked() {
                    let online_ids: Vec<String> = state
                        .stations
                        .iter()
                        .filter(|s| {
                            s.online
                                && s.is_real_lan
                                && state.agent_proto_revs.get(&s.id).copied().unwrap_or(0) >= 2
                        })
                        .map(|s| s.id.clone())
                        .collect();
                    state.camera_errors.clear();
                    if !online_ids.is_empty() {
                        state.dispatch_cmd(online_ids, ToAgent::ListCameras);
                        state.toast("Đang quét lại danh sách thiết bị Camera trên các máy trạm...", false);
                    } else {
                        state.toast("Các máy trạm hiện tại đang chạy bản cũ, vui lòng bấm Cập nhật bộ cài Máy trạm ở thanh thông báo!", true);
                    }
                }

                if ui
                    .add_enabled(
                        live_cam_cnt > 0,
                        egui::Button::new(RichText::new("📸 Chụp lưu tất cả").strong().color(Color32::WHITE)).fill(ACCENT),
                    )
                    .clicked()
                {
                    let sids: Vec<String> = indices.iter().map(|&i| state.stations[i].id.clone()).collect();
                    let mut saved_n = 0usize;
                    for sid in sids {
                        if save_camera_snapshot(state, &sid).is_ok() {
                            saved_n += 1;
                        }
                    }
                    let dir = camera_snaps_folder();
                    state.toast(
                        format!("📸 Đã chụp lưu {saved_n} ảnh Camera vào {}", dir.display()),
                        false,
                    );
                }

                if ui.button("📂 Mở thư mục ảnh").clicked() {
                    let dir = camera_snaps_folder();
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                }
            });
        });

    if !legacy_ids.is_empty() {
        egui::Frame::NONE
            .fill(Color32::from_rgb(0x42, 0x20, 0x06))
            .stroke(Stroke::new(1.0_f32, AMBER))
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "⚠ Phát hiện {} máy trạm đang chạy MayTram bản cũ (chưa có mô-đun Camera). Đã tự động giữ kết nối an toàn để không văng máy!",
                            legacy_ids.len()
                        ))
                        .size(12.5)
                        .strong()
                        .color(Color32::from_rgb(0xFE, 0xF3, 0xC7)),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!(
                                    "⚡ Cập nhật MayTram lên bản {} cho {} máy qua LAN",
                                    qlpm_common::VERSION,
                                    legacy_ids.len()
                                ))
                                .strong()
                                .color(Color32::WHITE),
                            )
                            .fill(OK),
                        )
                        .clicked()
                    {
                        crate::views_admin::deploy_installer_upgrade_to_stations(state, legacy_ids.clone());
                    }
                });
            });
    }

    let tw = state.view_opts.thumb_width.clamp(160.0, 520.0);
    let th = tw * 9.0 / 16.0;
    let gap_x = if state.view_opts.compact_grid { 14.0 } else { 22.0 };
    let gap_y = if state.view_opts.compact_grid { 18.0 } else { 26.0 };
    let pad = 18.0;
    let avail_w = (ui.available_width() - pad * 2.0).max(tw);
    let cols = ((avail_w + gap_x) / (tw + gap_x)).floor().max(1.0) as usize;

    let mut action_zoom_cam: Option<String> = None;
    let mut action_toggle_sel: Option<(String, bool)> = None;
    let mut ctx_action: Option<(String, &'static str)> = None;

    if indices.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.label(
                RichText::new("Chưa có máy trạm trực tuyến trong phòng máy.")
                    .size(15.0)
                    .color(Color32::from_rgb(0x94, 0xA3, 0xB8)),
            );
            ui.label(
                RichText::new("Khi máy học sinh kết nối, hình ảnh Webcam trực tiếp của từng máy sẽ tự động hiện tại đây (nhấp đúp vào ô bất kỳ để phóng to HD).")
                    .size(12.5)
                    .color(MUTED),
            );
        });
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("cam_wall_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(pad);
            for row in indices.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    for &idx in row {
                        let st = &state.stations[idx];
                        let is_sel = state.selected.contains(&st.id);
                        let card_h = th + 34.0;
                        let (card_rect, resp) = ui.allocate_exact_size(Vec2::new(tw, card_h), Sense::click());
                        let screen_rect = Rect::from_min_size(card_rect.min, Vec2::new(tw, th));

                        let p = ui.painter();
                        p.rect_filled(screen_rect, 5.0, Color32::from_rgb(0x02, 0x06, 0x17));

                        let inner = screen_rect.shrink(2.0);
                        if st.online {
                            if let Some(tex) = state.camera_screens.get(&st.id) {
                                p.image(
                                    tex.id(),
                                    inner,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else if !st.is_real_lan {
                                // Mô phỏng minh họa khi bật chế độ máy mẫu
                                paint_simulated_webcam(p, inner, st, state.sim_clock);
                            } else if state.agent_proto_revs.get(&st.id).copied().unwrap_or(0) < 2 {
                                p.text(
                                    inner.center() - Vec2::new(0.0, 8.0),
                                    Align2::CENTER_CENTER,
                                    "🔄 Máy trạm bản cũ",
                                    FontId::proportional(12.5),
                                    AMBER,
                                );
                                p.text(
                                    inner.center() + Vec2::new(0.0, 11.0),
                                    Align2::CENTER_CENTER,
                                    "Bấm nút Cập nhật MayTram phía trên",
                                    FontId::proportional(10.5),
                                    Color32::from_rgb(0xCB, 0xD5, 0xE1),
                                );
                            } else if let Some(err) = state.camera_errors.get(&st.id) {
                                p.text(
                                    inner.center() - Vec2::new(0.0, 8.0),
                                    Align2::CENTER_CENTER,
                                    "📷 Không có tín hiệu Camera",
                                    FontId::proportional(12.5),
                                    AMBER,
                                );
                                let short_err: String = err.chars().take(48).collect();
                                p.text(
                                    inner.center() + Vec2::new(0.0, 11.0),
                                    Align2::CENTER_CENTER,
                                    short_err,
                                    FontId::proportional(10.5),
                                    Color32::from_rgb(0x94, 0xA3, 0xB8),
                                );
                            } else if state.cam_wall_paused {
                                p.text(
                                    inner.center(),
                                    Align2::CENTER_CENTER,
                                    "⏸ Đang tạm dừng thu hình",
                                    FontId::proportional(12.0),
                                    Color32::from_rgb(0x94, 0xA3, 0xB8),
                                );
                            } else {
                                p.text(
                                    inner.center(),
                                    Align2::CENTER_CENTER,
                                    "⏳ Đang mở Webcam máy trạm...",
                                    FontId::proportional(12.0),
                                    Color32::from_rgb(0x38, 0xBD, 0xF8),
                                );
                            }
                        } else {
                            p.text(
                                inner.center(),
                                Align2::CENTER_CENTER,
                                "Máy ngoại tuyến",
                                FontId::proportional(12.0),
                                Color32::from_rgb(0x64, 0x74, 0x8B),
                            );
                        }

                        // Viền ô Camera
                        let outline = if is_sel {
                            Stroke::new(2.8_f32, AMBER)
                        } else if resp.hovered() {
                            Stroke::new(2.0_f32, Color32::from_rgb(0x38, 0xBD, 0xF8))
                        } else {
                            Stroke::new(1.0_f32, Color32::from_rgb(0x33, 0x41, 0x55))
                        };
                        p.rect_stroke(screen_rect, 5.0, outline, StrokeKind::Outside);

                        // Nhãn góc trên: LIVE CAM + tên thiết bị
                        let mut bx = inner.min.x + 5.0;
                        let by = inner.min.y + 5.0;
                        if state.camera_screens.contains_key(&st.id) || (!st.is_real_lan && st.online) {
                            bx = paint_badge(p, Pos2::new(bx, by), "● LIVE CAM", DANGER, Color32::WHITE);
                        }
                        if let Some(cams) = state.station_cameras.get(&st.id) {
                            if let Some(first_cam) = cams.first() {
                                let short_cam: String = first_cam.chars().take(20).collect();
                                let _ = paint_badge(
                                    p,
                                    Pos2::new(bx, by),
                                    &short_cam,
                                    Color32::from_rgba_unmultiplied(15, 23, 42, 210),
                                    Color32::from_rgb(0xE2, 0xE8, 0xF0),
                                );
                            }
                        }

                        // Thanh tên máy + học sinh bên dưới ô Camera
                        let bar_y = screen_rect.max.y + 5.0;
                        p.circle_filled(
                            Pos2::new(card_rect.min.x + 7.0, bar_y + 8.0),
                            3.8,
                            if st.online { ONLINE_DOT } else { Color32::from_rgb(0x64, 0x74, 0x8B) },
                        );
                        let ip_tag = if st.ip.is_empty() {
                            String::new()
                        } else {
                            format!(" ({})", st.ip)
                        };
                        let label_line = if st.student_name.is_empty() {
                            format!("{}{}", st.name, ip_tag)
                        } else {
                            format!("{}{} · {}", st.name, ip_tag, st.student_name)
                        };
                        let clip_lbl: String = label_line.chars().take((tw / 7.0) as usize).collect();
                        p.text(
                            Pos2::new(card_rect.min.x + 15.0, bar_y + 8.0),
                            Align2::LEFT_CENTER,
                            clip_lbl,
                            FontId::proportional(11.8),
                            Color32::from_rgb(0xF1, 0xF5, 0xF9),
                        );

                        if resp.double_clicked() && st.online {
                            action_zoom_cam = Some(st.id.clone());
                        } else if resp.clicked() {
                            let multi = ui.input(|i| i.modifiers.ctrl || i.modifiers.shift);
                            action_toggle_sel = Some((st.id.clone(), multi));
                        }

                        let sid = st.id.clone();
                        let sname = st.name.clone();
                        let sip = st.ip.clone();
                        let has_frame = state.camera_jpegs.contains_key(&st.id);
                        resp.context_menu(|ui| {
                            ui.label(RichText::new(format!("{sname} ({sip})")).strong().color(BLUE3));
                            ui.separator();
                            if ui.button("🔍 Phóng to Camera HD...").clicked() {
                                ctx_action = Some((sid.clone(), "watch_cam"));
                                ui.close_menu();
                            }
                            if ui.add_enabled(has_frame, egui::Button::new("📸 Chụp lưu ảnh Camera máy này")).clicked() {
                                ctx_action = Some((sid.clone(), "snap_cam"));
                                ui.close_menu();
                            }
                            if ui.button("🖥 Xem / Điều khiển màn hình").clicked() {
                                ctx_action = Some((sid.clone(), "rc"));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Khóa / Mở khóa máy").clicked() {
                                ctx_action = Some((sid.clone(), "toggle_lock"));
                                ui.close_menu();
                            }
                            if ui.button("Khóa / Mở phím chuột").clicked() {
                                ctx_action = Some((sid.clone(), "toggle_input"));
                                ui.close_menu();
                            }
                        });

                        ui.add_space(gap_x);
                    }
                });
                ui.add_space(gap_y);
            }
        });

    if let Some(sid) = action_zoom_cam {
        if state.agent_proto_revs.get(&sid).copied().unwrap_or(0) >= 2 {
            state.dispatch_cmd(vec![sid.clone()], ToAgent::ListCameras);
        }
        state.cam_selected_idx = 0;
        state.camera_watch_station = Some(sid);
    }
    if let Some((sid, multi)) = action_toggle_sel {
        if !multi {
            let only = state.selected.len() == 1 && state.selected.contains(&sid);
            state.selected.clear();
            if !only {
                state.selected.insert(sid);
            }
        } else if !state.selected.remove(&sid) {
            state.selected.insert(sid);
        }
    }
    if let Some((sid, act)) = ctx_action {
        apply_station_context_action(state, &sid, act);
    }
}

fn paint_simulated_webcam(p: &Painter, rect: Rect, st: &Workstation, clock: f64) {
    p.rect_filled(rect, 3.0, Color32::from_rgb(0x1E, 0x29, 0x3B));
    let idx = st.num as usize;
    let shirt = SHIRTS[idx % SHIRTS.len()];
    let hair = HAIRS[idx % HAIRS.len()];
    let sway = ((clock * 1.4 + idx as f64).sin() as f32) * 2.5;
    let cx = rect.center().x + sway;
    let cy = rect.center().y + 6.0;
    let scale = (rect.height() / 120.0).clamp(0.6, 2.2);
    // Shoulders
    p.rect_filled(
        Rect::from_center_size(Pos2::new(cx, rect.max.y - 12.0 * scale), Vec2::new(64.0 * scale, 34.0 * scale)),
        12.0 * scale,
        shirt,
    );
    // Face & hair
    p.circle_filled(Pos2::new(cx, cy - 6.0 * scale), 18.0 * scale, Color32::from_rgb(0xFD, 0xE6, 0x8A));
    p.rect_filled(
        Rect::from_center_size(Pos2::new(cx, cy - 19.0 * scale), Vec2::new(34.0 * scale, 12.0 * scale)),
        6.0 * scale,
        hair,
    );
}

fn draw_station_grid(ui: &mut Ui, state: &mut AppState) {
    let indices = filtered_sorted_indices(state);
    let tw = state.view_opts.thumb_width.clamp(110.0, 520.0);
    let th = tw * 9.0 / 16.0;
    let gap_x = if state.view_opts.compact_grid { 14.0 } else { 28.0 };
    let gap_y = if state.view_opts.compact_grid { 14.0 } else { 24.0 };
    let pad = if state.view_opts.compact_grid { 12.0 } else { 20.0 };

    let avail_w = (ui.available_width() - pad * 2.0).max(tw);
    let cols = ((avail_w + gap_x) / (tw + gap_x)).floor().max(1.0) as usize;

    let mut action_open_rc: Option<String> = None;
    let mut action_toggle_sel: Option<(String, bool)> = None;
    let mut ctx_action: Option<(String, &'static str)> = None;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(pad);
            if indices.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(36.0);
                    if state.lan_only_mode && state.visible_station_count() == 0 {
                        egui::Frame::NONE
                            .fill(PANEL)
                            .stroke(Stroke::new(1.5_f32, Color32::from_rgb(0xBF, 0xDB, 0xFE)))
                            .corner_radius(10.0)
                            .inner_margin(24.0)
                            .show(ui, |ui| {
                                ui.set_max_width(660.0);
                                ui.label(
                                    RichText::new("Đang chờ các máy trạm học sinh kết nối qua mạng LAN...")
                                        .size(18.0)
                                        .strong()
                                        .color(BLUE3),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Máy chủ giáo viên đang lắng nghe tại IP: {}  ·  Cổng TCP: {}  ·  UDP khám phá: {}  ·  Mã phòng: {}",
                                        state.local_ip, state.settings.tcp_port, state.settings.udp_port, state.settings.room_key
                                    ))
                                    .strong()
                                    .color(OK),
                                );
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(
                                        "Hướng dẫn triển khai cho phòng máy:\n\
                                         1. Chép thư mục BanCaiDat sang các máy học sinh và chạy CaiDat_QuanLiPhongMay_Ver16.exe (chọn 'Cài đặt Máy học sinh').\n\
                                         2. Nhập cùng Mã phòng (mặc định: phongmay). Phần mềm máy trạm MayTram.exe sẽ tự khởi động cùng Windows và tự tìm máy giáo viên qua mạng LAN.\n\
                                         3. Ngay khi máy học sinh bật lên, màn hình trực tiếp sẽ tự động xuất hiện tại đây và được lưu vào sơ đồ phòng.",
                                    )
                                    .size(13.0)
                                    .color(INK),
                                );
                                ui.add_space(14.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("▶ Kết nối thử Máy trạm ngay trên máy này").color(Color32::WHITE)).fill(ACCENT))
                                        .clicked()
                                    {
                                        if let Some(agent_exe) = find_agent_binary() {
                                            let _ = std::process::Command::new(&agent_exe).spawn();
                                            lan::send_discovery_burst(
                                                state.settings.room_key.clone(),
                                                state.settings.room_name.clone(),
                                                state.settings.tcp_port,
                                                state.settings.udp_port,
                                                state.local_ip.clone(),
                                                state.settings.extra_scan_subnets.clone(),
                                            );
                                            state.toast(format!("Đã khởi chạy Máy trạm ({}) — sẽ kết nối sau vài giây!", agent_exe.display()), false);
                                        } else {
                                            state.toast("Không tìm thấy MayTram.exe — vui lòng mở thư mục BanCaiDat.", true);
                                        }
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("Mở thư mục Bộ cài đặt (BanCaiDat)").color(Color32::WHITE)).fill(OK))
                                        .clicked()
                                    {
                                        let dir = find_installer_folder();
                                        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                                    }
                                    if ui.button("Xem thử 16 máy mẫu").clicked() {
                                        state.lan_only_mode = false;
                                    }
                                });
                                ui.add_space(10.0);
                                ui.separator();
                                ui.label(
                                    RichText::new(format!("© {}", qlpm_common::AUTHOR_FULL))
                                        .size(12.0)
                                        .color(MUTED),
                                );
                            });
                    } else {
                        ui.label(RichText::new("Không có máy trạm nào trong bộ lọc hiện tại.").color(MUTED).size(15.0));
                    }
                });
                return;
            }

            for row in indices.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.add_space(pad);
                    for &idx in row {
                        let st = &state.stations[idx];
                        let is_sel = state.selected.contains(&st.id);
                        let card_h = th + if state.view_opts.show_student { 34.0 } else { 18.0 };
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw, card_h), Sense::click());

                        let screen_rect = Rect::from_min_size(rect.min, Vec2::new(tw, th));
                        let p = ui.painter();

                        // Subtle drop shadow
                        p.rect_filled(
                            screen_rect.translate(Vec2::new(0.0, 3.0)),
                            2.0,
                            Color32::from_rgba_unmultiplied(30, 60, 110, 40),
                        );

                        // Frame border
                        let border_fill = if is_sel {
                            Color32::from_rgb(0xFF, 0xE8, 0xB0)
                        } else if state.view_opts.dark_grid {
                            Color32::from_rgb(0x33, 0x41, 0x55)
                        } else {
                            Color32::WHITE
                        };
                        p.rect_filled(screen_rect, 2.0, border_fill);
                        let inner = screen_rect.shrink(3.0);

                        let is_cast_source = state.broadcasting
                            && state.broadcast_student_id.as_deref() == Some(st.id.as_str());
                        if st.online && !st.locked && !st.blanked && (!state.broadcasting || is_cast_source) {
                            if let Some(tex) = state.remote_screens.get(&st.id).or_else(|| state.live_screens.get(&st.id)) {
                                p.image(
                                    tex.id(),
                                    inner,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                paint_workstation_screen(p, inner, st, false, state.sim_clock, false);
                            }
                        } else {
                            paint_workstation_screen(p, inner, st, state.broadcasting && !is_cast_source, state.sim_clock, false);
                        }

                        // Outline (amber if selected, light steel blue otherwise)
                        let outline = if is_sel {
                            Stroke::new(3.0_f32, AMBER)
                        } else if resp.hovered() {
                            Stroke::new(2.0_f32, BLUE)
                        } else {
                            Stroke::new(1.0_f32, Color32::from_rgb(0x8E, 0xA6, 0xC8))
                        };
                        p.rect_stroke(screen_rect, 2.0, outline, StrokeKind::Outside);

                        // Top-left status badges
                        let mut bx = inner.min.x + 5.0;
                        let by = inner.min.y + 5.0;
                        if st.is_real_lan {
                            bx = paint_badge(p, Pos2::new(bx, by), "LAN THẬT", OK, Color32::WHITE);
                        }
                        if state.broadcasting && state.broadcast_student_id.as_deref() == Some(st.id.as_str()) {
                            bx = paint_badge(p, Pos2::new(bx, by), "ĐANG LÀM MẪU", ACCENT, Color32::WHITE);
                        }
                        if st.locked {
                            bx = paint_badge(p, Pos2::new(bx, by), "KHÓA", Color32::from_rgb(0x1E, 0x29, 0x3B), Color32::WHITE);
                        }
                        if st.blanked {
                            bx = paint_badge(p, Pos2::new(bx, by), "CHE MÀN", Color32::from_rgb(0x33, 0x41, 0x55), Color32::WHITE);
                        }
                        if st.input_locked {
                            bx = paint_badge(p, Pos2::new(bx, by), "KHÓA PHÍM", Color32::from_rgb(0xB4, 0x53, 0x09), Color32::WHITE);
                        }
                        if st.muted {
                            bx = paint_badge(p, Pos2::new(bx, by), "TẮT TIẾNG", Color32::from_rgb(0x7C, 0x2D, 0x12), Color32::WHITE);
                        }
                        if st.usb_locked {
                            bx = paint_badge(p, Pos2::new(bx, by), "KHÓA USB", Color32::from_rgb(0x99, 0x1B, 0x1B), Color32::WHITE);
                        }
                        if st.raised_hand {
                            bx = paint_badge(p, Pos2::new(bx, by), "GIƠ TAY", AMBER, INK);
                        }
                        if st.abnormal_alert {
                            let _ = paint_badge(p, Pos2::new(bx, by), "! BẤT THƯỜNG", DANGER, Color32::WHITE);
                        }

                        // Bottom active-app bar on thumbnail (style.css .appbar)
                        if state.view_opts.show_apps && st.online && !st.active_app.is_empty() && !st.blanked && !st.locked {
                            let bar_rect = Rect::from_min_max(
                                Pos2::new(inner.min.x, inner.max.y - 21.0),
                                inner.max,
                            );
                            p.rect_filled(bar_rect, 0.0, Color32::from_rgba_unmultiplied(8, 15, 35, 215));
                            let icon_r = Rect::from_min_size(bar_rect.min + Vec2::new(4.0, 2.5), Vec2::new(16.0, 16.0));
                            p.rect_filled(icon_r, 3.0, theme::app_color(&st.active_app));
                            p.text(
                                icon_r.center(),
                                Align2::CENTER_CENTER,
                                theme::app_badge_letter(&st.active_app),
                                FontId::proportional(10.0),
                                Color32::WHITE,
                            );
                            let clip_title: String = st.window_title.chars().take((tw / 7.8) as usize).collect();
                            p.text(
                                Pos2::new(icon_r.max.x + 5.0, bar_rect.center().y),
                                Align2::LEFT_CENTER,
                                clip_title,
                                FontId::proportional(10.5),
                                Color32::WHITE,
                            );
                        }

                        // Station name + fixed IP pill overlapping bottom border
                        let pill_label = if !st.ip.is_empty() {
                            if tw >= 190.0 {
                                format!("{} · {}", st.name, st.ip)
                            } else {
                                let tail = st.ip.split('.').next_back().unwrap_or(&st.ip);
                                format!("{} (.{tail})", st.name)
                            }
                        } else {
                            st.name.clone()
                        };
                        let max_pill_w = (tw - 6.0).max(96.0);
                        let est_w = (pill_label.chars().count() as f32 * 6.0 + 26.0).clamp(92.0, max_pill_w);
                        let max_chars = ((est_w - 22.0) / 5.8).max(8.0) as usize;
                        let clip_pill: String = pill_label.chars().take(max_chars).collect();
                        let pill_rect = Rect::from_center_size(
                            Pos2::new(screen_rect.center().x, screen_rect.max.y + 3.0),
                            Vec2::new(est_w, 18.0),
                        );
                        p.rect_filled(
                            pill_rect,
                            2.0,
                            if is_sel { Color32::from_rgb(0xFF, 0xF4, 0xD6) } else { Color32::WHITE },
                        );
                        p.rect_stroke(
                            pill_rect,
                            2.0,
                            Stroke::new(1.0_f32, if is_sel { Color32::from_rgb(0xE0, 0x9A, 0x0B) } else { Color32::from_rgb(0x7F, 0x95, 0xB5) }),
                            StrokeKind::Inside,
                        );
                        p.circle_filled(
                            Pos2::new(pill_rect.min.x + 9.0, pill_rect.center().y),
                            3.5,
                            if st.online { ONLINE_DOT } else { Color32::from_rgb(0x94, 0xA3, 0xB8) },
                        );
                        p.text(
                            Pos2::new(pill_rect.min.x + 17.0, pill_rect.center().y),
                            Align2::LEFT_CENTER,
                            &clip_pill,
                            FontId::proportional(10.5),
                            INK,
                        );

                        // Student name underneath
                        if state.view_opts.show_student && !st.student_name.is_empty() {
                            let st_col = if state.view_opts.dark_grid {
                                Color32::from_rgb(0xCB, 0xD5, 0xE1)
                            } else {
                                Color32::from_rgb(0x2F, 0x43, 0x63)
                            };
                            p.text(
                                Pos2::new(screen_rect.center().x, pill_rect.max.y + 8.5),
                                Align2::CENTER_CENTER,
                                &st.student_name,
                                FontId::proportional(11.0),
                                st_col,
                            );
                        }

                        // Interactions
                        if resp.double_clicked() && st.online {
                            action_open_rc = Some(st.id.clone());
                        } else if resp.clicked() {
                            let multi = ui.input(|i| i.modifiers.ctrl || i.modifiers.shift);
                            action_toggle_sel = Some((st.id.clone(), multi));
                        }

                        // Right-click context menu (matching HUONG_DAN.txt §6)
                        let sid = st.id.clone();
                        let sname = st.name.clone();
                        let is_locked = st.locked;
                        let is_input_locked = st.input_locked;
                        let is_muted = st.muted;
                        let is_usb_locked = st.usb_locked;
                        resp.context_menu(|ui| {
                            ui.label(RichText::new(format!("{} ({})", sname, st.ip)).strong().color(BLUE3));
                            ui.separator();
                            if ui.button("Xem / Điều khiển từ xa").clicked() {
                                ctx_action = Some((sid.clone(), "rc"));
                                ui.close_menu();
                            }
                            if ui.button("📷 Giám sát qua Camera...").clicked() {
                                ctx_action = Some((sid.clone(), "watch_cam"));
                                ui.close_menu();
                            }
                            if ui.button("📊 Báo cáo hoạt động máy này...").clicked() {
                                ctx_action = Some((sid.clone(), "station_report"));
                                ui.close_menu();
                            }
                            if ui.button("Chiếu bài máy này cho cả lớp").clicked() {
                                ctx_action = Some((sid.clone(), "broadcast_student"));
                                ui.close_menu();
                            }
                            if ui.button(if is_locked { "Mở khóa máy" } else { "Khóa máy" }).clicked() {
                                ctx_action = Some((sid.clone(), "toggle_lock"));
                                ui.close_menu();
                            }
                            if ui.button(if is_input_locked { "Mở chuột & bàn phím" } else { "Khóa chuột & bàn phím" }).clicked() {
                                ctx_action = Some((sid.clone(), "toggle_input"));
                                ui.close_menu();
                            }
                            if ui.button("Che / Mở màn hình").clicked() {
                                ctx_action = Some((sid.clone(), "toggle_blank"));
                                ui.close_menu();
                            }
                            if ui.button(if is_muted { "Mở lại âm thanh" } else { "Tắt âm thanh (Mute)" }).clicked() {
                                ctx_action = Some((sid.clone(), "toggle_mute"));
                                ui.close_menu();
                            }
                            if ui.button(if is_usb_locked { "Mở khóa cổng USB" } else { "Khóa cổng USB lưu trữ" }).clicked() {
                                ctx_action = Some((sid.clone(), "toggle_usb"));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Truyền tệp tin...").clicked() {
                                ctx_action = Some((sid.clone(), "files"));
                                ui.close_menu();
                            }
                            if ui.button("Cài đặt ứng dụng từ xa...").clicked() {
                                ctx_action = Some((sid.clone(), "install_app"));
                                ui.close_menu();
                            }
                            if ui.button("Dọn dẹp ứng dụng").clicked() {
                                ctx_action = Some((sid.clone(), "clean"));
                                ui.close_menu();
                            }
                            if ui.button("Đổi tên máy / học sinh...").clicked() {
                                ctx_action = Some((sid.clone(), "rename"));
                                ui.close_menu();
                            }
                            if st.online && crate::model::is_valid_lan_ip(&st.ip) {
                                if ui.button(format!("📌 Khóa cố định IP ({}) cho máy này", st.ip)).clicked() {
                                    ctx_action = Some((sid.clone(), "pin_static_ip"));
                                    ui.close_menu();
                                }
                            }
                            if ui.button("Phần cứng & thông tin máy").clicked() {
                                ctx_action = Some((sid.clone(), "tech"));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button("Bật máy (Wake-on-LAN)").clicked() {
                                ctx_action = Some((sid.clone(), "wol"));
                                ui.close_menu();
                            }
                            if ui.button("Khởi động lại").clicked() {
                                ctx_action = Some((sid.clone(), "restart"));
                                ui.close_menu();
                            }
                            if ui.button(RichText::new("Tắt máy").color(DANGER)).clicked() {
                                ctx_action = Some((sid.clone(), "shutdown"));
                                ui.close_menu();
                            }
                        });

                        ui.add_space(gap_x);
                    }
                });
                ui.add_space(gap_y);
            }
            ui.add_space(20.0);
        });

    if let Some((sid, _multi)) = action_toggle_sel {
        if state.selected.contains(&sid) {
            state.selected.remove(&sid);
        } else {
            state.selected.insert(sid);
        }
    }
    if let Some(sid) = action_open_rc {
        state.remote_control_station = Some(sid);
    }
    if let Some((sid, act)) = ctx_action {
        apply_station_context_action(state, &sid, act);
    }
}

fn apply_station_context_action(state: &mut AppState, sid: &str, act: &str) {
    let Some(idx) = state.stations.iter().position(|s| s.id == sid) else {
        return;
    };
    let name = state.stations[idx].name.clone();
    match act {
        "rc" => {
            if state.stations[idx].online {
                state.remote_control_station = Some(sid.to_string());
            } else {
                state.toast(format!("{name} đang ngoại tuyến."), true);
            }
        }
        "broadcast_student" => {
            if state.stations[idx].online {
                let stu = state.stations[idx].student_name.clone();
                state.broadcast_source = format!("{name} ({stu})");
                state.broadcast_student_id = Some(sid.to_string());
                state.broadcasting = true;
                if state.broadcast_lock_input {
                    let others: Vec<String> = state
                        .stations
                        .iter()
                        .filter(|s| s.online && s.id != sid)
                        .map(|s| s.id.clone())
                        .collect();
                    for s in &mut state.stations {
                        if s.online && s.id != sid {
                            s.input_locked = true;
                        }
                    }
                    state.dispatch_cmd(others, ToAgent::InputLock { on: true });
                }
                state.toast(format!("Đang chiếu bài làm của {name} lên toàn bộ phòng máy!"), false);
            } else {
                state.toast(format!("{name} đang ngoại tuyến."), true);
            }
        }
        "toggle_mute" => {
            state.stations[idx].muted = !state.stations[idx].muted;
            let m = state.stations[idx].muted;
            state.dispatch_cmd(vec![sid.to_string()], ToAgent::SetMute { muted: m });
            state.toast(format!("{} âm thanh {}", if m { "Đã tắt" } else { "Đã mở" }, name), false);
        }
        "toggle_usb" => {
            state.stations[idx].usb_locked = !state.stations[idx].usb_locked;
            let l = state.stations[idx].usb_locked;
            state.dispatch_cmd(vec![sid.to_string()], ToAgent::SetUsbLock { locked: l });
            state.toast(format!("{} cổng USB trên {}", if l { "Đã khóa" } else { "Đã mở" }, name), false);
        }
        "toggle_lock" => {
            state.stations[idx].locked = !state.stations[idx].locked;
            let on = state.stations[idx].locked;
            state.dispatch_cmd(
                vec![sid.to_string()],
                ToAgent::Lock {
                    on,
                    message: "Vui lòng chú ý nghe giảng".into(),
                },
            );
            state.toast(format!("{} {}", if on { "Đã khóa" } else { "Đã mở khóa" }, name), false);
        }
        "toggle_input" => {
            state.stations[idx].input_locked = !state.stations[idx].input_locked;
            let on = state.stations[idx].input_locked;
            state.dispatch_cmd(vec![sid.to_string()], ToAgent::InputLock { on });
            state.toast(format!("{} phím chuột {}", if on { "Đã khóa" } else { "Đã mở" }, name), false);
        }
        "toggle_blank" => {
            state.stations[idx].blanked = !state.stations[idx].blanked;
            let on = state.stations[idx].blanked;
            state.dispatch_cmd(vec![sid.to_string()], ToAgent::Blank { on });
            state.toast(format!("{} màn hình {}", if on { "Đã che" } else { "Đã mở" }, name), false);
        }
        "files" => {
            state.student_dir_idx = idx;
            let id = state.stations[idx].id.clone();
            let sub = state.student_subpath.clone();
            state.dispatch_cmd(vec![id], ToAgent::ListDir { subpath: sub });
            state.active_tab = MainTab::Files;
        }
        "clean" => {
            state.stations[idx].running_apps.retain(|a| a.exe == "explorer.exe");
            state.stations[idx].active_app = "explorer.exe".into();
            state.stations[idx].window_title = "Desktop".into();
            state.dispatch_cmd(vec![sid.to_string()], ToAgent::CleanApps);
            state.toast(format!("Đã đóng các ứng dụng trên {name}."), false);
        }
        "rename" => {
            let stu = state.stations[idx].student_name.clone();
            state.rename_modal = Some((sid.to_string(), name, stu));
        }
        "pin_static_ip" => {
            let ip = state.stations[idx].ip.clone();
            if !crate::model::is_valid_lan_ip(&ip) {
                state.toast(format!("IP '{ip}' của {name} không hợp lệ để khóa tĩnh."), true);
            } else {
                let st_id = state.stations[idx].id.clone();
                let st_num = state.stations[idx].num;
                let st_mac = state.stations[idx].mac.clone();
                let st_x = state.stations[idx].map_x;
                let st_y = state.stations[idx].map_y;
                state.known_profiles.insert(
                    st_id.clone(),
                    crate::model::SavedStationProfile {
                        name: name.clone(),
                        num: st_num,
                        mac: st_mac,
                        fixed_ip: ip.clone(),
                        map_x: st_x,
                        map_y: st_y,
                    },
                );
                state.mark_dirty();
                // Gửi lệnh khóa IP tĩnh trực tiếp xuống máy học sinh (áp dụng ngay nếu MayTram chạy quyền Admin)
                let ps = format!(
                    "powershell -NoProfile -ExecutionPolicy Bypass -Command \"\
                     $nic=Get-NetAdapter -Physical | Where-Object {{ $_.Status -eq 'Up' -and $_.InterfaceDescription -notmatch 'Wi-Fi|Wireless|Virtual|Loopback|Bluetooth' }} | Select-Object -First 1; \
                     if(-not $nic){{ $nic=Get-NetAdapter | Where-Object {{ $_.Status -eq 'Up' }} | Select-Object -First 1 }}; \
                     if(-not $nic){{ Write-Output 'LOI: Khong tim thay card LAN'; exit 2 }}; \
                     $cfg=Get-NetIPConfiguration -InterfaceIndex $nic.ifIndex -ErrorAction SilentlyContinue; \
                     $gw=$cfg.IPv4DefaultGateway.NextHop; if(-not $gw){{ $gw='192.168.1.1' }}; \
                     & netsh interface ipv4 set address ('name='+$nic.Name) source=static address={ip} mask=255.255.255.0 gateway=$gw gwmetric=1; \
                     & netsh interface ipv4 set dnsservers ('name='+$nic.Name) source=static address=116.97.90.124 register=primary validate=no; \
                     & netsh interface ipv4 add dnsservers ('name='+$nic.Name) address=8.8.8.8 index=2 validate=no; \
                     Write-Output 'OK: Da khoa IP tinh {ip}'\""
                );
                let exec_id = state.exec_seq;
                state.exec_seq += 1;
                state.dispatch_cmd(vec![st_id], ToAgent::Exec { id: exec_id, command: ps });
                state.toast(format!("📌 Đã cố định tên '{name}' ↔ IP '{ip}' và gửi lệnh khóa IP tĩnh xuống máy trạm."), false);
            }
        }
        "install_app" => {
            state.selected.clear();
            state.selected.insert(sid.to_string());
            state.tech_station_idx = idx;
            let id = state.stations[idx].id.clone();
            state.dispatch_cmd(vec![id], ToAgent::ListInstalled);
            state.active_tab = MainTab::Tech;
            state.tech_group = crate::model::TechGroup::Apps;
        }
        "watch_cam" => {
            let id = state.stations[idx].id.clone();
            if state.agent_proto_revs.get(&id).copied().unwrap_or(0) >= 2 {
                state.dispatch_cmd(vec![id.clone()], ToAgent::ListCameras);
            }
            state.cam_selected_idx = 0;
            state.camera_watch_station = Some(id);
        }
        "station_report" => {
            state.report_rt.viewing_date = state.report_rt.today.date.clone();
            state.report_rt.historical = None;
            state.report_rt.filter_station = name;
            state.report_rt.sub_tab = 1;
            state.active_tab = MainTab::Reports;
        }
        "snap_cam" => match save_camera_snapshot(state, sid) {
            Ok(p) => state.toast(format!("📸 Đã lưu ảnh Camera tại: {}", p.display()), false),
            Err(e) => state.toast(e, true),
        },
        "tech" => {
            state.tech_station_idx = idx;
            let id = state.stations[idx].id.clone();
            state.dispatch_cmd(vec![id], ToAgent::ListInstalled);
            state.active_tab = MainTab::Tech;
        }
        "wol" => {
            let mac = state.stations[idx].mac.clone();
            match lan::send_wol_packet(&mac) {
                Ok(()) => {
                    if !state.stations[idx].is_real_lan {
                        state.stations[idx].online = true;
                    }
                    state.toast(format!("Đã phát gói Wake-on-LAN tới {name} ({mac})."), false);
                }
                Err(e) => state.toast(e, true),
            }
        }
        "restart" => {
            state.dispatch_cmd(vec![sid.to_string()], ToAgent::Power { action: "restart".into() });
            state.toast(format!("Đã gửi lệnh khởi động lại tới {name}."), false);
        }
        "shutdown" => {
            state.dispatch_cmd(vec![sid.to_string()], ToAgent::Power { action: "shutdown".into() });
            if !state.stations[idx].is_real_lan {
                state.stations[idx].online = false;
            }
            state.toast(format!("Đã gửi lệnh tắt máy tới {name}."), false);
        }
        _ => {}
    }
}

pub fn paint_workstation_screen(
    p: &Painter,
    r: Rect,
    st: &Workstation,
    broadcasting: bool,
    clock: f64,
    large: bool,
) {
    if !st.online {
        p.rect_filled(r, 0.0, Color32::from_rgb(0x0B, 0x12, 0x20));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            "Ngoại tuyến",
            FontId::proportional(if large { 22.0 } else { 12.0 }),
            Color32::from_rgb(0x7B, 0x8A, 0xA0),
        );
        return;
    }

    if st.blanked {
        p.rect_filled(r, 0.0, Color32::from_rgb(0x05, 0x08, 0x10));
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            "Màn hình đang được che bởi giáo viên",
            FontId::proportional(if large { 18.0 } else { 9.5 }),
            Color32::from_rgb(0x64, 0x74, 0x8B),
        );
        return;
    }

    if st.locked {
        p.rect_filled(r, 0.0, Color32::from_rgb(0x1E, 0x3A, 0x8A));
        let card = Rect::from_center_size(r.center(), Vec2::new(r.width() * 0.62, r.height() * 0.44));
        p.rect_filled(card, 6.0, Color32::from_rgba_unmultiplied(15, 23, 42, 210));
        p.rect_stroke(card, 6.0, Stroke::new(1.5_f32, AMBER), StrokeKind::Inside);
        p.text(
            card.center() - Vec2::new(0.0, if large { 14.0 } else { 7.0 }),
            Align2::CENTER_CENTER,
            "MÁY ĐANG BỊ KHÓA",
            FontId::proportional(if large { 20.0 } else { 10.5 }),
            AMBER,
        );
        p.text(
            card.center() + Vec2::new(0.0, if large { 14.0 } else { 7.0 }),
            Align2::CENTER_CENTER,
            "Vui lòng chú ý nghe giảng",
            FontId::proportional(if large { 14.0 } else { 8.5 }),
            Color32::WHITE,
        );
        return;
    }

    if broadcasting {
        p.rect_filled(r, 0.0, Color32::from_rgb(0x0F, 0x17, 0x2A));
        let slide = r.shrink(r.width() * 0.07);
        p.rect_filled(slide, 3.0, Color32::from_rgb(0xF8, 0xFA, 0xFC));
        let hdr = Rect::from_min_size(slide.min, Vec2::new(slide.width(), slide.height() * 0.24));
        p.rect_filled(hdr, 2.0, BLUE);
        p.text(
            hdr.center(),
            Align2::CENTER_CENTER,
            "ĐANG TRÌNH CHIẾU MÀN HÌNH GIÁO VIÊN",
            FontId::proportional(if large { 18.0 } else { 8.5 }),
            Color32::WHITE,
        );
        // Diagram lines on projected slide
        for i in 0..3 {
            let y = hdr.max.y + slide.height() * (0.14 + i as f32 * 0.18);
            let w = slide.width() * (0.72 - i as f32 * 0.12);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(slide.min.x + slide.width() * 0.08, y), Vec2::new(w, slide.height() * 0.08)),
                2.0,
                Color32::from_rgb(0xCB, 0xD5, 0xE1),
            );
        }
        return;
    }

    // Normal live desktop preview tailored by active_app
    // Wallpaper gradient-like bands (Windows 11 calm blue)
    p.rect_filled(r, 0.0, Color32::from_rgb(0x1D, 0x4E, 0x89));
    let wave = Rect::from_min_max(Pos2::new(r.min.x, r.center().y), r.max);
    p.rect_filled(wave, 0.0, Color32::from_rgb(0x15, 0x3B, 0x6B));

    // Taskbar at very bottom
    let tb_h = if large { 24.0 } else { 9.0 };
    let tb = Rect::from_min_max(Pos2::new(r.min.x, r.max.y - tb_h), r.max);
    p.rect_filled(tb, 0.0, Color32::from_rgb(0x0F, 0x17, 0x2A));

    // Active application window inside desktop
    let win = Rect::from_min_max(
        r.min + Vec2::new(r.width() * 0.07, r.height() * 0.07),
        Pos2::new(r.max.x - r.width() * 0.07, tb.min.y - r.height() * 0.06),
    );
    let accent = theme::app_color(&st.active_app);
    p.rect_filled(win, 2.0, Color32::WHITE);
    let title_h = (win.height() * 0.18).max(if large { 22.0 } else { 11.0 });
    let title_bar = Rect::from_min_size(win.min, Vec2::new(win.width(), title_h));
    p.rect_filled(title_bar, 1.5, accent);
    if large {
        p.text(
            title_bar.left_center() + Vec2::new(10.0, 0.0),
            Align2::LEFT_CENTER,
            &st.window_title,
            FontId::proportional(13.0),
            Color32::WHITE,
        );
    }

    let body = Rect::from_min_max(Pos2::new(win.min.x, title_bar.max.y), win.max);
    match st.active_app.as_str() {
        "excel.exe" => {
            // Draw spreadsheet grid cells
            let cols = 5;
            let rows = 5;
            let cw = body.width() / cols as f32;
            let ch = body.height() / rows as f32;
            p.rect_filled(Rect::from_min_size(body.min, Vec2::new(body.width(), ch)), 0.0, Color32::from_rgb(0xDC, 0xFC, 0xE7));
            for c in 1..cols {
                let x = body.min.x + c as f32 * cw;
                p.line_segment([Pos2::new(x, body.min.y), Pos2::new(x, body.max.y)], Stroke::new(0.8_f32, LINE));
            }
            for rw in 1..rows {
                let y = body.min.y + rw as f32 * ch;
                p.line_segment([Pos2::new(body.min.x, y), Pos2::new(body.max.x, y)], Stroke::new(0.8_f32, LINE));
            }
            // Highlight selected cell
            let sel_c = Rect::from_min_size(body.min + Vec2::new(cw, ch), Vec2::new(cw, ch));
            p.rect_stroke(sel_c, 0.0, Stroke::new(1.5_f32, OK), StrokeKind::Inside);
        }
        "powerpnt.exe" => {
            // Slide thumbnail rail + main orange-accented slide
            let rail = Rect::from_min_size(body.min, Vec2::new(body.width() * 0.22, body.height()));
            p.rect_filled(rail, 0.0, Color32::from_rgb(0xF1, 0xF5, 0xF9));
            let slide = Rect::from_min_max(
                Pos2::new(rail.max.x + body.width() * 0.07, body.min.y + body.height() * 0.1),
                Pos2::new(body.max.x - body.width() * 0.07, body.max.y - body.height() * 0.1),
            );
            p.rect_filled(slide, 2.0, Color32::from_rgb(0xFF, 0xF7, 0xED));
            p.rect_stroke(slide, 2.0, Stroke::new(1.0_f32, accent), StrokeKind::Inside);
            p.rect_filled(
                Rect::from_min_size(slide.min + Vec2::new(slide.width() * 0.1, slide.height() * 0.18), Vec2::new(slide.width() * 0.65, slide.height() * 0.16)),
                2.0,
                accent,
            );
            p.rect_filled(
                Rect::from_min_size(slide.min + Vec2::new(slide.width() * 0.1, slide.height() * 0.48), Vec2::new(slide.width() * 0.8, slide.height() * 0.1)),
                1.0,
                Color32::from_rgb(0x94, 0xA3, 0xB8),
            );
        }
        "mspaint.exe" => {
            // Canvas with geometric drawing
            p.rect_filled(body, 0.0, Color32::from_rgb(0xF8, 0xFA, 0xFC));
            let c = body.center();
            p.circle_filled(c - Vec2::new(body.width() * 0.16, 0.0), body.height() * 0.26, Color32::from_rgb(0x38, 0xBD, 0xF8));
            p.rect_filled(
                Rect::from_center_size(c + Vec2::new(body.width() * 0.14, 0.0), Vec2::new(body.width() * 0.24, body.height() * 0.45)),
                3.0,
                AMBER,
            );
        }
        "chrome.exe" | "msedge.exe" => {
            // Browser address bar + content cards
            let addr = Rect::from_min_size(body.min + Vec2::new(4.0, 3.0), Vec2::new(body.width() - 8.0, (body.height() * 0.16).max(6.0)));
            p.rect_filled(addr, 4.0, Color32::from_rgb(0xF1, 0xF5, 0xF9));
            let card1 = Rect::from_min_size(Pos2::new(body.min.x + 6.0, addr.max.y + 5.0), Vec2::new(body.width() * 0.42, body.height() * 0.56));
            let card2 = Rect::from_min_size(Pos2::new(card1.max.x + 6.0, addr.max.y + 5.0), Vec2::new(body.width() * 0.42, body.height() * 0.56));
            p.rect_filled(card1, 3.0, Color32::from_rgb(0xDB, 0xEA, 0xFE));
            p.rect_filled(card2, 3.0, Color32::from_rgb(0xE0, 0xE7, 0xFF));
        }
        _ => {
            // Document lines (Word / Notepad)
            let page = Rect::from_min_max(
                Pos2::new(body.min.x + body.width() * 0.14, body.min.y + 4.0),
                Pos2::new(body.max.x - body.width() * 0.14, body.max.y - 4.0),
            );
            p.rect_filled(page, 1.0, Color32::from_rgb(0xFB, 0xFC, 0xFE));
            p.rect_stroke(page, 1.0, Stroke::new(0.8_f32, LINE), StrokeKind::Inside);
            for i in 0..5 {
                let y = page.min.y + 6.0 + i as f32 * (page.height() / 6.5);
                let w = page.width() * if i == 0 { 0.55 } else if i == 4 { 0.45 } else { 0.78 };
                let col = if i == 0 { BLUE } else { Color32::from_rgb(0x94, 0xA3, 0xB8) };
                p.rect_filled(Rect::from_min_size(Pos2::new(page.min.x + 6.0, y), Vec2::new(w, (page.height() * 0.06).max(2.0))), 1.0, col);
            }
        }
    }

    // Subtle live cursor pulse to make thumbnails feel alive
    if large {
        let cx = win.center().x + (clock as f32 * 0.9).sin() * (win.width() * 0.15);
        let cy = win.center().y + (clock as f32 * 0.6).cos() * (win.height() * 0.12);
        let cursor = vec![
            Pos2::new(cx, cy),
            Pos2::new(cx + 12.0, cy + 9.0),
            Pos2::new(cx + 5.0, cy + 10.0),
            Pos2::new(cx + 2.0, cy + 16.0),
        ];
        p.add(egui::Shape::convex_polygon(cursor, Color32::WHITE, Stroke::new(1.2_f32, INK)));
    }
}

fn paint_badge(p: &Painter, pos: Pos2, text: &str, bg: Color32, fg: Color32) -> f32 {
    let w = (text.chars().count() as f32 * 6.2 + 10.0).max(34.0);
    let r = Rect::from_min_size(pos, Vec2::new(w, 15.0));
    p.rect_filled(r, 7.5, bg);
    p.text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(9.5), fg);
    r.max.x + 4.0
}

/// Interactive Classroom Map View — hiển thị KHÔNG GIỚI HẠN số lượng máy kết nối (tự mở rộng khung vẽ + thu phóng toàn phòng)
fn draw_classroom_map(ui: &mut Ui, state: &mut AppState) {
    let vis_total = state.visible_station_count();
    let vis_online = state.online_count();

    // Top toolbar for Classroom Map
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 235))
        .stroke(Stroke::new(1.0_f32, LINE))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sơ đồ phòng máy:").strong().color(BLUE3));
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xDC, 0xFC, 0xE7))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("Hiển thị: {vis_total} máy ({vis_online} trực tuyến)"))
                                .size(11.5)
                                .strong()
                                .color(Color32::from_rgb(0x16, 0x65, 0x34)),
                        );
                    });

                let active_cls_name = state
                    .classes
                    .get(state.active_class_idx)
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| "(Chưa chọn lớp)".into());
                egui::ComboBox::from_id_salt("map_cls_sel")
                    .selected_text(&active_cls_name)
                    .width(115.0)
                    .show_ui(ui, |ui| {
                        let mut picked_cls: Option<usize> = None;
                        for (i, c) in state.classes.iter().enumerate() {
                            if ui
                                .selectable_label(
                                    state.active_class_idx == i,
                                    format!("{} ({} HS)", c.name, c.students.len()),
                                )
                                .clicked()
                            {
                                picked_cls = Some(i);
                            }
                        }
                        if let Some(ci) = picked_cls {
                            state.switch_active_class(ci);
                        }
                        if ui.button("+ Quản lí lớp...").clicked() {
                            state.active_tab = MainTab::Students;
                        }
                    });

                ui.separator();
                ui.label("Số máy/hàng:");
                for cols in [4usize, 6, 8, 10] {
                    if ui
                        .selectable_label(state.view_opts.map_cols == cols, format!("{cols}"))
                        .on_hover_text(format!("Xếp {cols} máy mỗi hàng ngang (2 dãy × {} máy)", cols / 2))
                        .clicked()
                    {
                        state.view_opts.map_cols = cols;
                        state.auto_layout_map();
                        state.mark_dirty();
                    }
                }

                ui.separator();
                ui.label("HS/máy:");
                let cur_spd = state.classes.get(state.active_class_idx).map(|c| c.seats_per_desk);
                if let Some(spd) = cur_spd {
                    let mut new_spd = None;
                    for n in 1..=4usize {
                        if ui.selectable_label(spd == n, format!("{n}")).clicked() {
                            new_spd = Some(n);
                        }
                    }
                    if let Some(n) = new_spd {
                        if let Some(cls) = state.classes.get_mut(state.active_class_idx) {
                            cls.seats_per_desk = n;
                            cls.station_seats.clear();
                            cls.seats_cleared_manually = false;
                        }
                        state.apply_active_class_to_map(true);
                        state.mark_dirty();
                    }
                } else {
                    ui.label(RichText::new("2").color(MUTED));
                }

                ui.separator();
                if ui.button("Xếp lại dãy bàn").on_hover_text("Tự động căn chỉnh toàn bộ các máy kết nối theo số cột đã chọn").clicked() {
                    state.auto_layout_map();
                    state.mark_dirty();
                    state.toast(
                        format!(
                            "Đã xếp gọn toàn bộ {} máy theo {} máy/hàng!",
                            vis_total, state.view_opts.map_cols
                        ),
                        false,
                    );
                }
                if ui
                    .selectable_label(state.view_opts.map_fit_all, "🔍 Vừa khít toàn phòng")
                    .on_hover_text("Tự động thu phóng để nhìn thấy tất cả các máy trong phòng trên 1 màn hình")
                    .clicked()
                {
                    state.view_opts.map_fit_all = !state.view_opts.map_fit_all;
                    state.mark_dirty();
                }
                if ui.small_button("100%").clicked() {
                    state.view_opts.map_zoom = 1.0;
                    state.view_opts.map_fit_all = false;
                    state.mark_dirty();
                }

                ui.separator();
                if ui.button("Xếp chỗ tự động").clicked() {
                    auto_assign_students_to_map(state);
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("📂 Nạp Excel kèm mã máy").strong().color(Color32::WHITE))
                            .fill(OK),
                    )
                    .on_hover_text("Chọn tệp Excel (.xlsx) / CSV có cột Họ tên + Mã máy (VD: may01, may02...) để nạp lớp và xếp thẳng vào từng máy")
                    .clicked()
                {
                    if let Some((path, content)) = crate::views_learning::pick_and_read_roster_file() {
                        let fallback_cls = state
                            .classes
                            .get(state.active_class_idx)
                            .map(|c| c.name.clone())
                            .filter(|s| !s.is_empty())
                            .or_else(|| path.file_stem().map(|s| s.to_string_lossy().to_string()))
                            .unwrap_or_else(|| "Lớp mới".into());
                        let parsed = crate::views_learning::parse_bulk_rosters(&content, &fallback_cls, false);
                        if parsed.is_empty() {
                            state.toast("Không tìm thấy danh sách học sinh hợp lệ trong tệp Excel/CSV.", true);
                        } else {
                            let with_code: usize = parsed
                                .iter()
                                .flat_map(|c| c.students.iter())
                                .filter(|s| !s.assigned_station.is_empty())
                                .count();
                            let (c_cnt, s_cnt) = crate::views_learning::apply_imported_rosters(state, parsed, false);
                            state.toast(
                                format!(
                                    "✔ Đã nạp {c_cnt} lớp ({s_cnt} HS · {with_code} HS có mã máy) và tự động xếp chỗ lên sơ đồ!"
                                ),
                                false,
                            );
                        }
                    }
                }
                if ui.button("Xóa xếp chỗ").clicked() {
                    let lan_only = state.lan_only_mode;
                    for st in &mut state.stations {
                        if lan_only && !st.is_real_lan {
                            continue;
                        }
                        for s in &mut st.seats {
                            s.clear();
                        }
                        st.student_name.clear();
                    }
                    if let Some(cls) = state.classes.get_mut(state.active_class_idx) {
                        cls.seats_cleared_manually = true;
                    }
                    state.save_active_class_map_snapshot();
                    let all_online: Vec<(String, String)> = state
                        .stations
                        .iter()
                        .filter(|s| s.is_real_lan && s.online)
                        .map(|s| (s.id.clone(), s.name.clone()))
                        .collect();
                    for (id, sname) in all_online {
                        state.dispatch_cmd(
                            vec![id],
                            ToAgent::SetIdentity {
                                station_name: sname,
                                student_name: String::new(),
                            },
                        );
                    }
                    state.mark_dirty();
                    state.toast("Đã xóa chỗ ngồi của lớp hiện tại trên sơ đồ.", false);
                }
                if ui.button("Đưa tên lên máy trạm").clicked() {
                    let mut updates = Vec::new();
                    for st in &mut state.stations {
                        if state.lan_only_mode && !st.is_real_lan {
                            continue;
                        }
                        let names: Vec<&str> = st.seats.iter().map(|s| s.as_str()).filter(|s| !s.is_empty()).collect();
                        st.student_name = names.join(", ");
                        updates.push((st.id.clone(), st.name.clone(), st.student_name.clone()));
                    }
                    for (id, sname, stuname) in updates {
                        state.dispatch_cmd(
                            vec![id],
                            ToAgent::SetIdentity {
                                station_name: sname,
                                student_name: stuname,
                            },
                        );
                    }
                    state.mark_dirty();
                    state.toast("Đã đồng bộ tên học sinh lên tất cả máy trạm!", false);
                }
            });
        });

    // Right side panel: Unseated students in active class (collapsible / compact if no class)
    if !state.classes.is_empty() {
        egui::SidePanel::right("seat_panel")
            .resizable(true)
            .default_width(205.0)
            .min_width(160.0)
            .frame(egui::Frame::NONE.fill(PANEL).stroke(Stroke::new(1.0_f32, LINE)).inner_margin(10.0))
            .show_inside(ui, |ui| {
                let cls_name = state.classes.get(state.active_class_idx).map(|c| c.name.clone()).unwrap_or_default();
                ui.label(RichText::new(format!("{cls_name} — Chỗ ngồi")).strong().color(BLUE3));
                ui.label(RichText::new("Bấm vào ghế trên sơ đồ để gán HS.").size(11.5).color(MUTED));
                if ui
                    .checkbox(&mut state.hide_seated_in_sidebar, "Ẩn HS đã xếp chỗ")
                    .on_hover_text("Chỉ hiển thị những học sinh chưa có chỗ ngồi ở danh sách bên phải")
                    .changed()
                {
                    state.mark_dirty();
                }
                ui.separator();

                let mut seated_station: std::collections::HashMap<String, String> = std::collections::HashMap::new();
                for st in state.stations.iter().filter(|s| !state.lan_only_mode || s.is_real_lan) {
                    for n in &st.seats {
                        if !n.is_empty() {
                            seated_station.entry(n.clone()).or_insert_with(|| st.name.clone());
                        }
                    }
                }

                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(cls) = state.classes.get(state.active_class_idx) {
                        let unseated: Vec<(&str, &str)> = cls
                            .students
                            .iter()
                            .filter(|s| !seated_station.contains_key(&s.name))
                            .map(|s| (s.name.as_str(), s.assigned_station.as_str()))
                            .collect();
                        ui.label(RichText::new(format!("CHƯA CÓ CHỖ ({})", unseated.len())).size(11.0).strong().color(MUTED));
                        for (name, hint) in &unseated {
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(0xEF, 0xF6, 0xFF))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xBF, 0xDB, 0xFE)))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(*name).size(12.0));
                                        if !hint.is_empty() {
                                            ui.label(
                                                RichText::new(format!("[{hint} · trống]"))
                                                    .size(10.5)
                                                    .color(AMBER),
                                            );
                                        }
                                    });
                                });
                        }
                        if !state.hide_seated_in_sidebar {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("ĐÃ XẾP CHỖ ({})", seated_station.len()))
                                    .size(11.0)
                                    .strong()
                                    .color(MUTED),
                            );
                            for s in &cls.students {
                                if let Some(st_name) = seated_station.get(&s.name) {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.label(RichText::new(format!("• {}", s.name)).size(11.5).color(MUTED));
                                        egui::Frame::NONE
                                            .fill(Color32::from_rgb(0xE0, 0xF2, 0xFE))
                                            .corner_radius(4.0)
                                            .inner_margin(egui::Margin::symmetric(4, 1))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(st_name)
                                                        .size(10.5)
                                                        .strong()
                                                        .color(BLUE3),
                                                );
                                            });
                                    });
                                }
                            }
                        }
                    }
                });
            });
    }

    // Hỗ trợ giữ phím Ctrl + Lăn chuột để phóng to / thu nhỏ sơ đồ
    let ctrl_scroll = ui.input(|i| if i.modifiers.ctrl { i.smooth_scroll_delta.y } else { 0.0 });
    if ctrl_scroll.abs() > 0.5 {
        state.view_opts.map_zoom = (state.view_opts.map_zoom + ctrl_scroll * 0.0015).clamp(0.35, 1.5);
        state.view_opts.map_fit_all = false;
        state.mark_dirty();
    }

    // Tính kích thước bao phủ thực tế của TẤT CẢ máy kết nối (không bao giờ cắt bớt máy!)
    let seats_per_desk = state.classes.get(state.active_class_idx).map(|c| c.seats_per_desk).unwrap_or(2);
    let base_desk_w = (128.0_f32).max(seats_per_desk as f32 * 56.0);
    let base_desk_total_h = 56.0 + 52.0; // mặt bàn + ghế ngồi

    let mut max_unscaled_x = (state.furniture.board_pos.x + 440.0)
        .max(state.furniture.teacher_pos.x + 240.0)
        .max(920.0);
    let mut max_unscaled_y = 620.0_f32;
    for st in state.stations.iter().filter(|s| !state.lan_only_mode || s.is_real_lan) {
        max_unscaled_x = max_unscaled_x.max(st.map_x + base_desk_w + 56.0);
        max_unscaled_y = max_unscaled_y.max(st.map_y + base_desk_total_h + 56.0);
    }

    let viewport_size = ui.available_size();
    if state.view_opts.map_fit_all && vis_total > 0 {
        let zx = (viewport_size.x - 20.0).max(200.0) / max_unscaled_x;
        let zy = (viewport_size.y - 20.0).max(200.0) / max_unscaled_y;
        state.view_opts.map_zoom = zx.min(zy).clamp(0.35, 1.15);
    }
    let zoom = state.view_opts.map_zoom.clamp(0.35, 1.5);

    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let canvas_size = Vec2::new(
                (max_unscaled_x * zoom).max(viewport_size.x),
                (max_unscaled_y * zoom).max(viewport_size.y),
            );
            let (canvas_rect, _) = ui.allocate_exact_size(canvas_size, Sense::hover());
            let origin = canvas_rect.min;
            let p = ui.painter();

            // Light grid blueprint
            p.rect_filled(canvas_rect, 0.0, Color32::from_rgb(0xF8, 0xFA, 0xFC));
            let grid_step = (20.0 * zoom).max(10.0);
            let grid_col = Color32::from_rgb(0xE2, 0xE8, 0xF0);
            let mut gx = canvas_rect.min.x;
            while gx < canvas_rect.max.x {
                p.line_segment([Pos2::new(gx, canvas_rect.min.y), Pos2::new(gx, canvas_rect.max.y)], Stroke::new(1.0_f32, grid_col));
                gx += grid_step;
            }
            let mut gy = canvas_rect.min.y;
            while gy < canvas_rect.max.y {
                p.line_segment([Pos2::new(canvas_rect.min.x, gy), Pos2::new(canvas_rect.max.x, gy)], Stroke::new(1.0_f32, grid_col));
                gy += grid_step;
            }

            // Nếu đang ở chế độ LAN thật mà chưa có máy nào kết nối, hiện hướng dẫn trực quan ngay trên sơ đồ
            if vis_total == 0 {
                let msg_r = Rect::from_center_size(
                    Pos2::new(origin.x + viewport_size.x * 0.5, origin.y + (viewport_size.y * 0.5).max(240.0)),
                    Vec2::new(560.0, 110.0),
                );
                p.rect_filled(msg_r, 10.0, Color32::WHITE);
                p.rect_stroke(msg_r, 10.0, Stroke::new(1.5_f32, Color32::from_rgb(0x93, 0xC5, 0xFD)), StrokeKind::Inside);
                p.text(
                    msg_r.center() - Vec2::new(0.0, 16.0),
                    Align2::CENTER_CENTER,
                    format!("Đang chờ các máy học sinh kết nối vào IP {} (Mã phòng: {})...", state.local_ip, state.settings.room_key),
                    FontId::proportional(14.5),
                    BLUE3,
                );
                p.text(
                    msg_r.center() + Vec2::new(0.0, 16.0),
                    Align2::CENTER_CENTER,
                    "Mọi máy trạm kết nối vào máy chủ sẽ tự động xuất hiện đầy đủ trên sơ đồ (không giới hạn số lượng).",
                    FontId::proportional(12.0),
                    MUTED,
                );
            }

            // Draggable Chalkboard (Bảng lớp — hiển thị rõ tên lớp đang học trên sơ đồ)
            let board_rect = Rect::from_min_size(
                origin + state.furniture.board_pos.to_vec2() * zoom,
                Vec2::new(420.0 * zoom, 34.0 * zoom),
            );
            let board_resp = ui.interact(board_rect, ui.id().with("fur_board"), Sense::drag());
            if board_resp.dragged() {
                state.furniture.board_pos += board_resp.drag_delta() / zoom;
            }
            p.rect_filled(board_rect, 4.0 * zoom, Color32::from_rgb(0x14, 0x53, 0x2D));
            p.rect_stroke(board_rect, 4.0 * zoom, Stroke::new((3.5 * zoom).max(1.5), Color32::from_rgb(0xA1, 0x62, 0x07)), StrokeKind::Inside);
            let board_title = if let Some(cls) = state.classes.get(state.active_class_idx) {
                format!("BẢNG LỚP — {} ({} HS)", cls.name.to_uppercase(), cls.students.len())
            } else {
                "B Ả N G   L Ớ P".to_string()
            };
            p.text(board_rect.center(), Align2::CENTER_CENTER, board_title, FontId::proportional((13.0 * zoom).max(8.5)), Color32::WHITE);

            // Draggable Teacher Desk (Bàn giáo viên)
            let t_rect = Rect::from_min_size(
                origin + state.furniture.teacher_pos.to_vec2() * zoom,
                Vec2::new(210.0 * zoom, 52.0 * zoom),
            );
            let t_resp = ui.interact(t_rect, ui.id().with("fur_teacher"), Sense::drag());
            if t_resp.dragged() {
                state.furniture.teacher_pos += t_resp.drag_delta() / zoom;
            }
            p.rect_filled(t_rect, 7.0 * zoom, Color32::from_rgb(0xD6, 0xA7, 0x6B));
            p.rect_stroke(t_rect, 7.0 * zoom, Stroke::new((2.0 * zoom).max(1.0), Color32::from_rgb(0x8A, 0x5A, 0x2B)), StrokeKind::Inside);
            p.text(t_rect.center(), Align2::CENTER_CENTER, "BÀN GIÁO VIÊN (MÁY CHỦ)", FontId::proportional((11.5 * zoom).max(8.0)), Color32::from_rgb(0x3B, 0x24, 0x10));

            // Draggable Door (Cửa lớp)
            let d_rect = Rect::from_min_size(
                origin + state.furniture.door_pos.to_vec2() * zoom,
                Vec2::new(110.0 * zoom, 36.0 * zoom),
            );
            let d_resp = ui.interact(d_rect, ui.id().with("fur_door"), Sense::drag());
            if d_resp.dragged() {
                state.furniture.door_pos += d_resp.drag_delta() / zoom;
            }
            p.rect_filled(d_rect, 6.0 * zoom, Color32::from_rgb(0xE0, 0xE7, 0xFF));
            p.rect_stroke(d_rect, 6.0 * zoom, Stroke::new((1.5 * zoom).max(1.0), Color32::from_rgb(0x63, 0x66, 0xF1)), StrokeKind::Inside);
            p.text(d_rect.center(), Align2::CENTER_CENTER, "CỬA RA VÀO", FontId::proportional((11.0 * zoom).max(7.5)), Color32::from_rgb(0x37, 0x30, 0xA3));

            // Vẽ ô giữ chỗ mờ cho các số máy đang trống / ngoại tuyến (VD: may06 nằm trống ở vị trí số 6)
            {
                let cols = state.view_opts.map_cols.max(2);
                let present_nums: std::collections::HashSet<u32> = state
                    .stations
                    .iter()
                    .filter(|s| (!state.lan_only_mode || s.is_real_lan) && s.num > 0)
                    .map(|s| s.num)
                    .collect();
                let max_num = present_nums.iter().copied().max().unwrap_or(0).min(60);
                let desk_w = base_desk_w * zoom;
                let desk_h = 56.0 * zoom;
                for num in 1..=max_num {
                    if present_nums.contains(&num) {
                        continue;
                    }
                    let (gx, gy) = AppState::desk_slot_pos((num - 1) as usize, cols);
                    let overlaps_any = state
                        .stations
                        .iter()
                        .filter(|s| !state.lan_only_mode || s.is_real_lan)
                        .any(|s| (s.map_x - gx).abs() < 110.0 && (s.map_y - gy).abs() < 80.0);
                    if overlaps_any {
                        continue;
                    }
                    let ghost_top = origin + Vec2::new(gx * zoom, gy * zoom);
                    let ghost_rect = Rect::from_min_size(ghost_top, Vec2::new(desk_w, desk_h));
                    p.rect_filled(ghost_rect, 6.0 * zoom, Color32::from_rgba_unmultiplied(226, 232, 240, 115));
                    p.rect_stroke(
                        ghost_rect,
                        6.0 * zoom,
                        Stroke::new((1.2 * zoom).max(1.0), Color32::from_rgb(0x94, 0xA3, 0xB8)),
                        StrokeKind::Inside,
                    );
                    p.text(
                        ghost_rect.center() - Vec2::new(0.0, 7.0 * zoom),
                        Align2::CENTER_CENTER,
                        format!("may{:02}", num),
                        FontId::proportional((10.5 * zoom).max(7.5)),
                        Color32::from_rgb(0x64, 0x74, 0x8B),
                    );
                    p.text(
                        ghost_rect.center() + Vec2::new(0.0, 8.0 * zoom),
                        Align2::CENTER_CENTER,
                        "(Trống / Ngoại tuyến)",
                        FontId::proportional((8.5 * zoom).max(6.5)),
                        MUTED,
                    );
                }
            }

            // Draggable Desks with Monitors & Chibi Student Seats — KHÔNG GIỚI HẠN SỐ MÁY
            let mut open_seat: Option<(String, usize)> = None;
            let mut toggle_sel: Option<String> = None;
            let mut open_rc: Option<String> = None;
            let mut ctx_action: Option<(String, &'static str)> = None;

            for idx in 0..state.stations.len() {
                if state.lan_only_mode && !state.stations[idx].is_real_lan {
                    continue;
                }
                let st_id = state.stations[idx].id.clone();
                let is_sel = state.selected.contains(&st_id);
                let desk_w = base_desk_w * zoom;
                let desk_h = 56.0 * zoom;
                let desk_top = origin + Vec2::new(state.stations[idx].map_x * zoom, state.stations[idx].map_y * zoom);
                let tbl_rect = Rect::from_min_size(desk_top, Vec2::new(desk_w, desk_h));

                let drag_resp = ui.interact(tbl_rect, ui.id().with(("desk_drag", &st_id)), Sense::click_and_drag());
                if drag_resp.dragged() {
                    let delta = drag_resp.drag_delta() / zoom;
                    let nx = (state.stations[idx].map_x + delta.x).max(8.0);
                    let ny = (state.stations[idx].map_y + delta.y).max(105.0);
                    state.stations[idx].map_x = nx;
                    state.stations[idx].map_y = ny;
                    if let Some(cls) = state.classes.get_mut(state.active_class_idx) {
                        cls.station_positions.insert(st_id.clone(), (nx, ny));
                    }
                    state.view_opts.map_fit_all = false;
                    state.dirty_save = true;
                } else if drag_resp.double_clicked() && state.stations[idx].online {
                    open_rc = Some(st_id.clone());
                } else if drag_resp.clicked() {
                    toggle_sel = Some(st_id.clone());
                }

                // Menu chuột phải trực tiếp trên từng máy trong Sơ đồ phòng máy
                {
                    let st_ref = &state.stations[idx];
                    let sname = st_ref.name.clone();
                    let sip = st_ref.ip.clone();
                    let is_locked = st_ref.locked;
                    let is_input_locked = st_ref.input_locked;
                    let is_muted = st_ref.muted;
                    let is_usb_locked = st_ref.usb_locked;
                    let sid_c = st_id.clone();
                    drag_resp.context_menu(|ui| {
                        ui.label(RichText::new(format!("{sname} ({sip})")).strong().color(BLUE3));
                        ui.separator();
                        if ui.button("Xem / Điều khiển từ xa").clicked() {
                            ctx_action = Some((sid_c.clone(), "rc"));
                            ui.close_menu();
                        }
                        if ui.button("📷 Giám sát qua Camera...").clicked() {
                            ctx_action = Some((sid_c.clone(), "watch_cam"));
                            ui.close_menu();
                        }
                        if ui.button("📊 Báo cáo hoạt động máy này...").clicked() {
                            ctx_action = Some((sid_c.clone(), "station_report"));
                            ui.close_menu();
                        }
                        if ui.button("Chiếu bài máy này cho cả lớp").clicked() {
                            ctx_action = Some((sid_c.clone(), "broadcast_student"));
                            ui.close_menu();
                        }
                        if ui.button(if is_locked { "Mở khóa máy" } else { "Khóa máy" }).clicked() {
                            ctx_action = Some((sid_c.clone(), "toggle_lock"));
                            ui.close_menu();
                        }
                        if ui.button(if is_input_locked { "Mở chuột & bàn phím" } else { "Khóa chuột & bàn phím" }).clicked() {
                            ctx_action = Some((sid_c.clone(), "toggle_input"));
                            ui.close_menu();
                        }
                        if ui.button(if is_muted { "Mở lại âm thanh" } else { "Tắt âm thanh (Mute)" }).clicked() {
                            ctx_action = Some((sid_c.clone(), "toggle_mute"));
                            ui.close_menu();
                        }
                        if ui.button(if is_usb_locked { "Mở khóa cổng USB" } else { "Khóa cổng USB lưu trữ" }).clicked() {
                            ctx_action = Some((sid_c.clone(), "toggle_usb"));
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Truyền tệp tin...").clicked() {
                            ctx_action = Some((sid_c.clone(), "files"));
                            ui.close_menu();
                        }
                        if ui.button("Cài đặt ứng dụng từ xa...").clicked() {
                            ctx_action = Some((sid_c.clone(), "install_app"));
                            ui.close_menu();
                        }
                        if ui.button("Đổi tên máy / học sinh...").clicked() {
                            ctx_action = Some((sid_c.clone(), "rename"));
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Khởi động lại").clicked() {
                            ctx_action = Some((sid_c.clone(), "restart"));
                            ui.close_menu();
                        }
                        if ui.button(RichText::new("Tắt máy").color(DANGER)).clicked() {
                            ctx_action = Some((sid_c.clone(), "shutdown"));
                            ui.close_menu();
                        }
                    });
                }

                let st = &state.stations[idx];
                // Wooden desk surface
                p.rect_filled(tbl_rect.translate(Vec2::new(0.0, 3.0 * zoom)), 7.0 * zoom, Color32::from_rgba_unmultiplied(90, 60, 20, 45));
                p.rect_filled(tbl_rect, 7.0 * zoom, Color32::from_rgb(0xDC, 0xAE, 0x73));
                p.rect_stroke(
                    tbl_rect,
                    7.0 * zoom,
                    Stroke::new(
                        if is_sel { (3.0 * zoom).max(1.8) } else { (1.8 * zoom).max(1.0) },
                        if is_sel { AMBER } else { Color32::from_rgb(0x9A, 0x6A, 0x36) },
                    ),
                    StrokeKind::Inside,
                );

                // Monitor on desk (vẽ cả ảnh màn hình thu nhỏ thật nếu có!)
                let mon_rect = Rect::from_center_size(
                    Pos2::new(tbl_rect.center().x + 12.0 * zoom, tbl_rect.min.y + 22.0 * zoom),
                    Vec2::new(50.0 * zoom, 30.0 * zoom),
                );
                p.rect_filled(mon_rect, 3.0 * zoom, Color32::from_rgb(0x1F, 0x29, 0x37));
                let scr_inner = mon_rect.shrink((2.5 * zoom).max(1.2));
                if st.online && !st.locked && !st.blanked {
                    if let Some(tex) = state.live_screens.get(&st.id) {
                        p.image(
                            tex.id(),
                            scr_inner,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        p.rect_filled(scr_inner, 1.5 * zoom, Color32::from_rgb(0x38, 0xBD, 0xF8));
                    }
                } else {
                    let scr_col = if !st.online {
                        Color32::from_rgb(0x47, 0x55, 0x69)
                    } else if st.locked {
                        DANGER
                    } else {
                        Color32::from_rgb(0x1E, 0x29, 0x3B)
                    };
                    p.rect_filled(scr_inner, 1.5 * zoom, scr_col);
                }

                // Keyboard
                let kb_rect = Rect::from_center_size(
                    Pos2::new(mon_rect.center().x, tbl_rect.max.y - 8.0 * zoom),
                    Vec2::new(40.0 * zoom, 5.5 * zoom),
                );
                p.rect_filled(kb_rect, 1.5 * zoom, Color32::from_rgb(0xE5, 0xE7, 0xEB));

                // Station name tag + Online dot + IP tail
                let tag_w = (58.0 * zoom).min(desk_w * 0.52);
                let tag_r = Rect::from_min_size(
                    Pos2::new(tbl_rect.min.x + 4.0 * zoom, tbl_rect.min.y + 4.0 * zoom),
                    Vec2::new(tag_w, 15.0 * zoom),
                );
                p.rect_filled(tag_r, 3.0 * zoom, Color32::from_rgba_unmultiplied(255, 255, 255, 232));
                p.circle_filled(
                    Pos2::new(tag_r.min.x + 5.5 * zoom, tag_r.center().y),
                    (3.0 * zoom).max(2.0),
                    if st.online { ONLINE_DOT } else { Color32::from_rgb(0x94, 0xA3, 0xB8) },
                );
                let clip_nm: String = st.name.chars().take(15).collect();
                p.text(
                    Pos2::new(tag_r.min.x + 11.0 * zoom, tag_r.center().y),
                    Align2::LEFT_CENTER,
                    clip_nm,
                    FontId::proportional((9.2 * zoom).max(7.0)),
                    Color32::from_rgb(0x3B, 0x24, 0x10),
                );
                if !st.ip.is_empty() && zoom >= 0.65 {
                    p.text(
                        Pos2::new(tbl_rect.min.x + 5.0 * zoom, tbl_rect.max.y - 8.0 * zoom),
                        Align2::LEFT_CENTER,
                        &st.ip,
                        FontId::proportional((8.2 * zoom).max(6.5)),
                        Color32::from_rgb(0x4B, 0x33, 0x1A),
                    );
                }

                // Student seats underneath desk (1..4 chairs)
                let seat_w = desk_w / seats_per_desk as f32;
                for seat_i in 0..seats_per_desk {
                    let s_center_x = tbl_rect.min.x + seat_w * (seat_i as f32 + 0.5);
                    let seat_rect = Rect::from_center_size(
                        Pos2::new(s_center_x, tbl_rect.max.y + 25.0 * zoom),
                        Vec2::new((seat_w - 4.0 * zoom).max(16.0), 44.0 * zoom),
                    );
                    let s_resp = ui.interact(seat_rect, ui.id().with(("seat", &st_id, seat_i)), Sense::click());
                    if s_resp.hovered() {
                        p.rect_filled(seat_rect, 6.0 * zoom, Color32::from_rgba_unmultiplied(59, 130, 246, 35));
                    }
                    let occupant = st.seats.get(seat_i).map(|s| s.as_str()).unwrap_or("");
                    if occupant.is_empty() {
                        p.circle_stroke(
                            Pos2::new(s_center_x, seat_rect.min.y + 13.0 * zoom),
                            8.0 * zoom,
                            Stroke::new((1.5 * zoom).max(1.0), Color32::from_rgb(0x94, 0xA3, 0xB8)),
                        );
                        p.text(
                            Pos2::new(s_center_x, seat_rect.max.y - 8.0 * zoom),
                            Align2::CENTER_CENTER,
                            "Trống",
                            FontId::proportional((9.5 * zoom).max(7.0)),
                            MUTED,
                        );
                    } else {
                        let h = occupant.bytes().fold(0usize, |acc, b| acc.wrapping_add(b as usize));
                        let shirt = SHIRTS[h % SHIRTS.len()];
                        let hair = HAIRS[h % HAIRS.len()];
                        let head_c = Pos2::new(s_center_x, seat_rect.min.y + 11.0 * zoom);
                        p.rect_filled(
                            Rect::from_center_size(head_c + Vec2::new(0.0, 12.0 * zoom), Vec2::new(20.0 * zoom, 11.0 * zoom)),
                            4.0 * zoom,
                            shirt,
                        );
                        p.circle_filled(head_c, 8.0 * zoom, Color32::from_rgb(0xFD, 0xE6, 0xCA));
                        p.circle_filled(head_c - Vec2::new(0.0, 3.0 * zoom), 7.2 * zoom, hair);
                        p.circle_filled(head_c + Vec2::new(0.0, 1.5 * zoom), 6.2 * zoom, Color32::from_rgb(0xFD, 0xE6, 0xCA));
                        let short_name = occupant.split_whitespace().next_back().unwrap_or(occupant);
                        p.text(
                            Pos2::new(s_center_x, seat_rect.max.y - 6.0 * zoom),
                            Align2::CENTER_CENTER,
                            short_name,
                            FontId::proportional((10.0 * zoom).max(7.2)),
                            INK,
                        );
                    }
                    if s_resp.clicked() {
                        open_seat = Some((st_id.clone(), seat_i));
                    }
                }
            }
            if let Some(sid) = toggle_sel {
                if state.selected.contains(&sid) {
                    state.selected.remove(&sid);
                } else {
                    state.selected.insert(sid);
                }
            }
            if let Some(sid) = open_rc {
                state.remote_control_station = Some(sid);
            }
            if let Some((sid, act)) = ctx_action {
                apply_station_context_action(state, &sid, act);
            }
            if let Some(target) = open_seat {
                state.seat_assign_modal = Some(target);
            }
        });
}

fn auto_assign_students_to_map(state: &mut AppState) {
    let Some(cls) = state.classes.get_mut(state.active_class_idx) else {
        state.toast("Vui lòng chọn hoặc tạo lớp học ở tab Học sinh trước khi xếp chỗ.", true);
        return;
    };
    let cname = cls.name.clone();
    cls.station_seats.clear();
    cls.seats_cleared_manually = false;
    state.apply_active_class_to_map(true);
    state.mark_dirty();
    state.toast(
        format!("Đã xếp tự động & lưu sơ đồ chỗ ngồi riêng cho {cname}!"),
        false,
    );
}

fn draw_events_drawer(ui: &mut Ui, state: &mut AppState) {
    // Header
    egui::Frame::NONE
        .fill(Color32::from_rgb(0xF3, 0xF7, 0xFC))
        .stroke(Stroke::new(1.0_f32, LINE))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Yêu cầu & Trao đổi học sinh").strong().color(BLUE3));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("X").clicked() {
                        state.show_events_panel = false;
                    }
                    if ui.small_button("Đã đọc").clicked() {
                        for e in &mut state.events {
                            e.unread = false;
                        }
                        for s in &mut state.stations {
                            s.raised_hand = false;
                            s.abnormal_alert = false;
                        }
                    }
                });
            });
        });

    egui::ScrollArea::vertical()
        .max_height(ui.available_height() - 95.0)
        .show(ui, |ui| {
            ui.add_space(6.0);
            for ev in &state.events {
                let bg = match ev.kind.as_str() {
                    "hand" => Color32::from_rgb(0xFF, 0xFB, 0xEB),
                    "alert" => Color32::from_rgb(0xFE, 0xF2, 0xF2),
                    "submit" => Color32::from_rgb(0xF0, 0xFD, 0xF4),
                    "teacher" => Color32::from_rgb(0xEF, 0xF6, 0xFF),
                    _ => Color32::from_rgb(0xF8, 0xFA, 0xFC),
                };
                egui::Frame::NONE
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE2, 0xE8, 0xF0)))
                    .corner_radius(6.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&ev.station_name).strong().size(12.0).color(BLUE3));
                            if !ev.student.is_empty() {
                                ui.label(RichText::new(&ev.student).size(11.5).color(MUTED));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(&ev.time).size(11.0).color(MUTED));
                            });
                        });
                        ui.label(RichText::new(&ev.text).size(12.0));
                    });
                ui.add_space(4.0);
            }
        });

    ui.separator();
    ui.horizontal(|ui| {
        ui.label("Gửi tới:");
        egui::ComboBox::from_id_salt("chat_target")
            .selected_text(&state.chat_target_station)
            .width(120.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.chat_target_station, "ALL".to_string(), "Tất cả máy");
                for st in &state.stations {
                    if st.online {
                        ui.selectable_value(&mut state.chat_target_station, st.name.clone(), &st.name);
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        let resp = ui.add(
            egui::TextEdit::singleline(&mut state.chat_reply_input)
                .desired_width(ui.available_width() - 56.0)
                .hint_text("Nhắn nhanh cho học sinh..."),
        );
        let send = ui.button("Gửi").clicked() || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
        if send && !state.chat_reply_input.trim().is_empty() {
            let txt = state.chat_reply_input.trim().to_string();
            let tgt = state.chat_target_station.clone();
            let target_ids: Vec<String> = if tgt == "ALL" {
                state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect()
            } else {
                state.stations.iter().filter(|s| s.name == tgt).map(|s| s.id.clone()).collect()
            };
            state.dispatch_cmd(target_ids, ToAgent::Chat { text: txt.clone() });
            state.events.insert(
                0,
                crate::model::HelpEvent {
                    time: lan::now_hm_str(),
                    station_id: tgt.clone(),
                    station_name: format!("GV -> {tgt}"),
                    student: String::new(),
                    kind: "teacher".into(),
                    text: txt,
                    unread: false,
                },
            );
            state.chat_reply_input.clear();
            state.toast("Đã gửi tin nhắn tới máy học sinh.", false);
        }
    });
}

pub fn find_installer_folder() -> std::path::PathBuf {
    let mut candidates = vec![std::path::PathBuf::from("BanCaiDat")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("BanCaiDat"));
            if let Some(p2) = dir.parent().and_then(|d| d.parent()) {
                candidates.push(p2.join("BanCaiDat"));
            }
            candidates.push(dir.to_path_buf());
        }
    }
    candidates
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

pub fn find_agent_binary() -> Option<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("MayTram_Ver16.exe"));
            candidates.push(dir.join("MayTram.exe"));
            candidates.push(dir.join(r"BanCaiDat\MayTram_Ver16.exe"));
            if let Some(root) = dir.parent().and_then(|d| d.parent()) {
                candidates.push(root.join(r"target\release\MayTram.exe"));
                candidates.push(root.join(r"BanCaiDat\MayTram_Ver16.exe"));
            }
        }
    }
    candidates.push(std::path::PathBuf::from(r"BanCaiDat\MayTram_Ver16.exe"));
    candidates.push(std::path::PathBuf::from(r"target\release\MayTram.exe"));
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(std::path::PathBuf::from(&local).join(r"QuanLiPhongMay\MayTram\MayTram.exe"));
        candidates.push(std::path::PathBuf::from(&local).join(r"QuanLiPhongMay\MayTram.exe"));
    }
    if let Ok(pf) = std::env::var("ProgramFiles") {
        candidates.push(std::path::PathBuf::from(pf).join(r"QuanLiPhongMay\MayTram\MayTram.exe"));
    }
    candidates
        .into_iter()
        .filter(|p| p.exists())
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

