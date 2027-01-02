use crate::model::{
    ActiveGame, AppState, ClassRoster, CustomGame, GoldenBellSurvivor, LiveQuizState, MainTab,
    PuzzleTile, QuizPlayerScore, QuizQuestion, QuizSet, RacerState, StudentRecord,
};
use crate::persistence;
use crate::theme::{ACCENT, AMBER, BLUE, BLUE2, BLUE3, DANGER, INK, LINE, MUTED, OK, PANEL, PURPLE, QUIZ_OPT_COLORS, SHIRTS};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Stroke, StrokeKind, Ui, Vec2};
use qlpm_common::proto::{GameQuestionItem, ToAgent};

pub fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(6.0)
        .inner_margin(14.0)
}

/// ================= TAB GIẢNG DẠY =================
pub fn draw_teach_tab(ui: &mut Ui, state: &mut AppState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(10.0);
        ui.columns(2, |cols| {
            // Card 1: Broadcast
            card_frame().show(&mut cols[0], |ui| {
                ui.label(RichText::new("Trình chiếu màn hình").size(15.5).strong().color(BLUE3));
                ui.label(
                    RichText::new("Phát màn hình của giáo viên (hoặc của một máy học sinh) tới tất cả các máy trạm.")
                        .color(MUTED)
                        .size(12.5),
                );
                ui.add_space(8.0);
                egui::Grid::new("bc_grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Nguồn phát:");
                    egui::ComboBox::from_id_salt("bc_src")
                        .selected_text(&state.broadcast_source)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(state.broadcast_student_id.is_none(), "Màn hình giáo viên")
                                .clicked()
                            {
                                state.broadcast_source = "Màn hình giáo viên".into();
                                state.broadcast_student_id = None;
                            }
                            for st in &state.stations {
                                if st.online && (!state.lan_only_mode || st.is_real_lan) {
                                    let label = format!("{} ({})", st.name, st.student_name);
                                    let is_cur = state.broadcast_student_id.as_deref() == Some(st.id.as_str());
                                    if ui.selectable_label(is_cur, &label).clicked() {
                                        state.broadcast_source = label;
                                        state.broadcast_student_id = Some(st.id.clone());
                                    }
                                }
                            }
                        });
                    ui.end_row();

                    ui.label("Màn hình chiếu:");
                    let mons = ["Màn hình chính (1920x1080)", "Màn hình phụ (nếu có)"];
                    egui::ComboBox::from_id_salt("bc_mon")
                        .selected_text(mons[state.broadcast_monitor])
                        .show_ui(ui, |ui| {
                            for (i, m) in mons.iter().enumerate() {
                                ui.selectable_value(&mut state.broadcast_monitor, i, *m);
                            }
                        });
                    ui.end_row();

                    ui.label("Chất lượng:");
                    let quals = ["Tự động (theo số máy & tốc độ LAN)", "Cao (1080p)", "Trung bình (720p)", "Thấp (tiết kiệm băng thông)"];
                    egui::ComboBox::from_id_salt("bc_qual")
                        .selected_text(quals[state.broadcast_quality])
                        .show_ui(ui, |ui| {
                            for (i, q) in quals.iter().enumerate() {
                                ui.selectable_value(&mut state.broadcast_quality, i, *q);
                            }
                        });
                    ui.end_row();
                });

                ui.add_space(6.0);
                ui.checkbox(&mut state.broadcast_lock_input, "Khóa chuột & bàn phím học sinh khi trình chiếu");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("▶ Bắt đầu trình chiếu").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        state.broadcasting = true;
                        let src_id = state.broadcast_student_id.clone();
                        let targets: Vec<String> = state
                            .stations
                            .iter()
                            .filter(|s| s.online && Some(&s.id) != src_id.as_ref())
                            .map(|s| s.id.clone())
                            .collect();
                        if state.broadcast_lock_input {
                            for st in &mut state.stations {
                                if st.online && Some(&st.id) != src_id.as_ref() {
                                    st.input_locked = true;
                                }
                            }
                            state.dispatch_cmd(targets, ToAgent::InputLock { on: true });
                        }
                        state.toast(format!("Đang trình chiếu ({}) tới các máy trong phòng!", state.broadcast_source), false);
                    }
                    if ui.add(egui::Button::new(RichText::new("■ Dừng").color(DANGER))).clicked() {
                        state.broadcasting = false;
                        let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();
                        state.dispatch_cmd(all_online.clone(), ToAgent::BroadcastStop);
                        state.dispatch_cmd(all_online, ToAgent::InputLock { on: false });
                        for st in &mut state.stations {
                            st.input_locked = false;
                        }
                        state.toast("Đã dừng trình chiếu màn hình.", false);
                    }
                });
                ui.add_space(6.0);
                if state.broadcasting {
                    ui.label(
                        RichText::new(format!("ĐANG TRÌNH CHIẾU: {} -> {} máy trực tuyến", state.broadcast_source, state.online_count()))
                            .strong()
                            .color(OK),
                    );
                    if let Some(src_id) = &state.broadcast_student_id {
                        if let Some(tex) = state.remote_screens.get(src_id).or_else(|| state.live_screens.get(src_id)) {
                            ui.add_space(6.0);
                            let pw = ui.available_width().min(360.0);
                            let ph = pw * 9.0 / 16.0;
                            let (r, _) = ui.allocate_exact_size(Vec2::new(pw, ph), egui::Sense::hover());
                            ui.painter().image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                            ui.painter().rect_stroke(r, 3.0, Stroke::new(1.5_f32, OK), StrokeKind::Inside);
                        }
                    }
                } else {
                    ui.label(RichText::new("Trạng thái: Chưa trình chiếu").color(MUTED));
                }
            });

            // Card 2: Send Notification
            card_frame().show(&mut cols[1], |ui| {
                ui.label(RichText::new("Gửi thông báo tới học sinh").size(15.5).strong().color(BLUE3));
                ui.label(RichText::new("Gửi hộp thoại hoặc hiển thị chữ lớn nổi bật giữa màn hình các máy đã chọn (hoặc tất cả).").color(MUTED).size(12.5));
                ui.add_space(8.0);
                ui.add(egui::TextEdit::singleline(&mut state.msg_title).desired_width(f32::INFINITY).hint_text("Tiêu đề (không bắt buộc)"));
                ui.add_space(6.0);
                ui.add(egui::TextEdit::multiline(&mut state.msg_text).desired_rows(5).desired_width(f32::INFINITY).hint_text("Nội dung thông báo gửi đến học sinh..."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Gửi thông báo").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        let cnt = state.target_station_indices().len();
                        let txt = state.msg_text.trim().to_string();
                        if txt.is_empty() {
                            state.toast("Vui lòng nhập nội dung thông báo.", true);
                        } else {
                            let title = state.msg_title.trim().to_string();
                            state.dispatch_to_targets(ToAgent::Message { title, text: txt, big: false });
                            state.toast(format!("Đã gửi thông báo tới {cnt} máy trạm."), false);
                            state.msg_text.clear();
                        }
                    }
                    if ui.button("Hiện chữ lớn giữa màn hình").clicked() {
                        let cnt = state.target_station_indices().len();
                        let txt = state.msg_text.trim().to_string();
                        if txt.is_empty() {
                            state.toast("Vui lòng nhập nội dung chữ lớn.", true);
                        } else {
                            let title = state.msg_title.trim().to_string();
                            state.dispatch_to_targets(ToAgent::Message { title, text: txt, big: true });
                            state.toast(format!("Đã hiển thị thông báo chữ lớn trên {cnt} máy trạm."), false);
                        }
                    }
                });
            });
        });
    });
}

/// ================= TAB TRẮC NGHIỆM & BÌNH CHỌN =================
fn open_local_browser_url(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ps = format!("Start-Process -FilePath '{}'", url.replace('\'', "''"));
        let _ = std::process::Command::new("powershell")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .spawn();
    }
}

/// ================= PHÒNG THI AI NỘI BỘ (GIÁO VIÊN THỜI ĐẠI AI · LAN) =================
fn draw_lan_exam_portal(ui: &mut Ui, state: &mut AppState) {
    let exams = state.exam_web.exam_summaries();
    if state.lan_exam_selected_id.is_empty() || !exams.iter().any(|e| e.id == state.lan_exam_selected_id) {
        if let Some(first) = exams.first() {
            state.lan_exam_selected_id = first.id.clone();
        } else {
            state.lan_exam_selected_id.clear();
        }
    }

    let teacher_display = if state.settings.teacher_account.trim().is_empty()
        || state.settings.teacher_account.eq_ignore_ascii_case("giaovien")
    {
        "Giáo viên Phòng máy".to_string()
    } else {
        state.settings.teacher_account.clone()
    };
    let school_display = state.settings.school_name.clone();
    let active_class_name = state
        .classes
        .get(state.active_class_idx)
        .map(|c| c.name.clone())
        .unwrap_or_default();

    ui.add_space(6.0);
    // Thanh điều khiển nhanh cho Giáo viên
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("📂 Nạp đề trực tiếp từ tệp (Word .docx / .txt / .json)")
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(OK),
                )
                .clicked()
            {
                if let Some(path) = crate::exam_server::pick_exam_file_dialog() {
                    let def_grade = state.settings.education_level.default_grade();
                    match state.exam_web.import_exam_file(
                        &path,
                        &teacher_display,
                        def_grade,
                        state.lan_exam_import_dur,
                    ) {
                        Ok((eid, code, title, mc, es)) => {
                            state.lan_exam_selected_id = eid.clone();
                            state.lan_exam_right_tab = 1; // Mở ngay Xem trước đề & Đáp án để giáo viên kiểm tra trước khi phát
                            let mut also_note = String::new();
                            if state.lan_exam_also_quiz_bank && mc > 0 {
                                if let Some(qz) = state.exam_web.exam_to_quiz_set(&eid) {
                                    if !state.quizzes.iter().any(|x| x.title.eq_ignore_ascii_case(&qz.title)) {
                                        state.quizzes.push(qz);
                                        state.selected_quiz_idx = state.quizzes.len() - 1;
                                        state.mark_dirty();
                                        also_note = " (+ đã lưu vào Ngân hàng trắc nghiệm)".into();
                                    }
                                }
                            }
                            let detail = if es > 0 {
                                format!("{mc} TN + {es} TL")
                            } else {
                                format!("{mc} câu trắc nghiệm")
                            };
                            state.toast(
                                format!("✔ Đã nạp đề '{title}' ({detail}, Mã phòng: {code}){also_note}!"),
                                false,
                            );
                        }
                        Err(e) => state.toast(e, true),
                    }
                }
            }

            if ui
                .add(
                    egui::Button::new(RichText::new("📝 Trình soạn đề Web (PDF / Ảnh / Sửa đề)").strong().color(Color32::WHITE))
                        .fill(ACCENT),
                )
                .clicked()
            {
                let u = state.exam_web.teacher_url("create_exam", &teacher_display, &school_display);
                open_local_browser_url(&u);
                state.toast("Đã mở trình soạn đề 'Giáo viên thời đại AI' trên trình duyệt!", false);
            }

            if ui
                .add(
                    egui::Button::new(RichText::new("📊 Quản lí đề, Chấm tự luận & Xuất Excel").strong().color(Color32::WHITE))
                        .fill(BLUE2),
                )
                .clicked()
            {
                let u = state.exam_web.teacher_url("manage_exams", &teacher_display, &school_display);
                open_local_browser_url(&u);
                state.toast("Đã mở trang Quản lí đề & Bảng điểm trên trình duyệt!", false);
            }

            if ui
                .add(
                    egui::Button::new(RichText::new("🌐 Mở Cổng vào thi trên máy học sinh").strong().color(Color32::WHITE))
                        .fill(AMBER),
                )
                .clicked()
            {
                let targets = state.target_station_indices();
                if targets.is_empty() {
                    state.toast("Chưa có máy học sinh nào đang trực tuyến để phát cổng thi!", true);
                } else {
                    let host_ip = state.local_ip.clone();
                    let period = state.lan_exam_period.clone();
                    let block_usb = state.lan_exam_block_usb;
                    let mut pushed = 0usize;
                    let mut target_ids: Vec<String> = Vec::new();
                    for idx in targets {
                        let sid = state.stations[idx].id.clone();
                        let sname = state.stations[idx].name.clone();
                        let stu = state.stations[idx].student_name.clone();
                        let url = state.exam_web.make_launch_url(
                            &host_ip,
                            None,
                            &sname,
                            &stu,
                            &active_class_name,
                            &period,
                        );
                        state.dispatch_cmd(
                            vec![sid.clone()],
                            ToAgent::Run {
                                program: url,
                                args: String::new(),
                            },
                        );
                        target_ids.push(sid);
                        pushed += 1;
                    }
                    if block_usb && !target_ids.is_empty() {
                        state.dispatch_cmd(target_ids, ToAgent::SetUsbLock { locked: true });
                    }
                    state.toast(
                        format!("🌐 Đã mở Cổng vào thi LAN (http://{}:{}) trên {} máy học sinh!", state.local_ip, state.exam_web.port, pushed),
                        false,
                    );
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Tiết học:").strong().size(12.0));
            egui::ComboBox::from_id_salt("lan_exam_period")
                .selected_text(&state.lan_exam_period)
                .width(80.0)
                .show_ui(ui, |ui| {
                    for p in ["Tiết 1", "Tiết 2", "Tiết 3", "Tiết 4", "Tiết 5", "Tiết 6", "Tiết 7", "Tiết 8"] {
                        ui.selectable_value(&mut state.lan_exam_period, p.to_string(), p);
                    }
                });
            ui.checkbox(&mut state.lan_exam_block_usb, "Tự khóa USB khi phát đề");
            ui.separator();
            if ui
                .checkbox(&mut state.lan_exam_auto_tx, "✔ Tự điền điểm vào cột TX")
                .on_hover_text("Ngay khi học sinh bấm Nộp bài kiểm tra, hệ thống tự chấm và tự ghi điểm vào cột Thường xuyên (TX) trong Danh sách & Sổ điểm")
                .changed()
            {
                state.mark_dirty();
            }
            let tx_lbl = match state.lan_exam_tx_col {
                0 => "Tự động TX trống".to_string(),
                n => format!("TX {n}"),
            };
            egui::ComboBox::from_id_salt("lan_exam_tx_col_cb")
                .selected_text(tx_lbl)
                .width(122.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut state.lan_exam_tx_col, 0, "Tự động TX trống")
                        .changed()
                    {
                        state.mark_dirty();
                    }
                    for n in 1..=4usize {
                        if ui
                            .selectable_value(&mut state.lan_exam_tx_col, n, format!("Ghi vào TX {n}"))
                            .changed()
                        {
                            state.mark_dirty();
                        }
                    }
                });
            ui.separator();

            // Chuyển nhanh 1 bộ câu hỏi từ Ngân hàng câu hỏi sẵn có sang Phòng thi LAN
            if !state.quizzes.is_empty() {
                let q_idx = state.selected_quiz_idx.min(state.quizzes.len() - 1);
                let q_title = state.quizzes[q_idx].title.clone();
                ui.label(RichText::new("Chuyển nhanh từ Ngân hàng:").size(12.0).color(MUTED));
                egui::ComboBox::from_id_salt("lan_import_qz")
                    .selected_text(q_title.chars().take(28).collect::<String>())
                    .width(190.0)
                    .show_ui(ui, |ui| {
                        for (i, qz) in state.quizzes.iter().enumerate() {
                            ui.selectable_value(&mut state.selected_quiz_idx, i, &qz.title);
                        }
                    });
                ui.add(
                    egui::DragValue::new(&mut state.lan_exam_import_dur)
                        .range(5..=120)
                        .suffix(" phút"),
                );
                if ui.button("📥 Đưa vào Phòng thi LAN").clicked() {
                    let qz = state.quizzes[state.selected_quiz_idx.min(state.quizzes.len() - 1)].clone();
                    let code = state
                        .exam_web
                        .import_quiz_set(&qz, &teacher_display, state.lan_exam_import_dur);
                    state.toast(
                        format!("✔ Đã chuyển '{}' vào Phòng thi LAN (Mã phòng: {code})!", qz.title),
                        false,
                    );
                }
            }
        });
    });

    ui.add_space(6.0);
    let mut push_exam: Option<(String, String)> = None; // (title, access_code)
    let mut delete_exam_id: Option<String> = None;

    egui::SidePanel::left("lan_exam_list_panel")
        .resizable(true)
        .default_width(430.0)
        .frame(card_frame())
        .show_inside(ui, |ui| {
            ui.label(
                RichText::new(format!("Danh sách Đề kiểm tra trên Máy Giáo viên ({})", exams.len()))
                    .strong()
                    .size(14.0)
                    .color(BLUE3),
            );
            ui.label(
                RichText::new("Mỗi đề bấm 'Phát xuống máy học sinh' sẽ tự mở đúng đề + điền sẵn Họ tên, Lớp, Số máy.")
                    .size(11.5)
                    .color(MUTED),
            );
            ui.add_space(6.0);

            if exams.is_empty() {
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xF8, 0xFA, 0xFC))
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(6.0)
                    .inner_margin(14.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Chưa có đề kiểm tra nào trong Phòng thi LAN.").strong().color(INK));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "1) Bấm nút xanh '📂 Nạp đề trực tiếp từ tệp (Word .docx / .txt / .json)' phía trên để chọn tệp đề nạp thẳng vào đây.\n\
                                 2) Hoặc bấm '📝 Trình soạn đề Web' để nạp đề từ PDF / ảnh chụp hoặc chỉnh sửa chi tiết.\n\
                                 3) Hoặc bấm '📥 Đưa vào Phòng thi LAN' để chuyển nhanh đề từ Ngân hàng câu hỏi sẵn có!",
                            )
                            .size(12.0)
                            .color(MUTED),
                        );
                    });
            } else {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for ex in &exams {
                        let sel = state.lan_exam_selected_id == ex.id;
                        egui::Frame::NONE
                            .fill(if sel { Color32::from_rgb(0xEE, 0xF4, 0xFC) } else { PANEL })
                            .stroke(Stroke::new(if sel { 1.5_f32 } else { 1.0_f32 }, if sel { BLUE2 } else { LINE }))
                            .corner_radius(6.0)
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.label(RichText::new(&ex.title).strong().size(13.5).color(INK));
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {} · Mã: {} · {} phút · {} TN{} · Đã nộp: {} bài",
                                        ex.subject,
                                        ex.grade,
                                        ex.access_code,
                                        ex.duration_min,
                                        ex.mc_count,
                                        if ex.essay_count > 0 {
                                            format!(" + {} TL", ex.essay_count)
                                        } else {
                                            String::new()
                                        },
                                        ex.submission_count
                                    ))
                                    .size(11.5)
                                    .color(MUTED),
                                );
                                ui.add_space(5.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("🚀 Phát đề xuống máy học sinh")
                                                    .strong()
                                                    .size(12.0)
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(OK),
                                        )
                                        .clicked()
                                    {
                                        state.lan_exam_selected_id = ex.id.clone();
                                        state.lan_exam_right_tab = 0;
                                        push_exam = Some((ex.title.clone(), ex.access_code.clone()));
                                    }
                                    if ui.small_button("👁 Xem đề").clicked() {
                                        state.lan_exam_selected_id = ex.id.clone();
                                        state.lan_exam_right_tab = 1;
                                    }
                                    if ui.small_button("📊 Bài nộp").clicked() {
                                        state.lan_exam_selected_id = ex.id.clone();
                                        state.lan_exam_right_tab = 0;
                                    }
                                    if ui.small_button(RichText::new("Xóa").color(DANGER)).clicked() {
                                        delete_exam_id = Some(ex.id.clone());
                                    }
                                });
                            });
                        ui.add_space(6.0);
                    }
                });
            }
        });

    egui::CentralPanel::default().frame(card_frame()).show_inside(ui, |ui| {
        let sel_exam = exams.iter().find(|e| e.id == state.lan_exam_selected_id);
        if let Some(ex) = sel_exam {
            let subs = state.exam_web.submission_summaries(Some(&ex.id));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(
                        state.lan_exam_right_tab == 0,
                        RichText::new(format!("📊 Bài nộp trực tiếp ({})", subs.len())).strong(),
                    )
                    .clicked()
                {
                    state.lan_exam_right_tab = 0;
                }
                if ui
                    .selectable_label(
                        state.lan_exam_right_tab == 1,
                        RichText::new(format!(
                            "👁 Xem trước đề & Đáp án ({} TN · {} TL)",
                            ex.mc_count, ex.essay_count
                        ))
                        .strong(),
                    )
                    .clicked()
                {
                    state.lan_exam_right_tab = 1;
                }
                ui.separator();
                if ui
                    .add(
                        egui::Button::new(RichText::new("📥 Ghi điểm vào Sổ điểm (cột TX)").strong().size(11.5).color(Color32::WHITE))
                            .fill(OK),
                    )
                    .on_hover_text("Đồng bộ ngay toàn bộ điểm các bài nộp của đề này vào cột Thường xuyên (TX) trong Danh sách & Sổ điểm")
                    .clicked()
                {
                    let eid_c = ex.id.clone();
                    let (stu_n, sub_n) = state.sync_lan_submissions_to_gradebook(Some(&eid_c), true);
                    if stu_n > 0 {
                        let col_desc = if state.lan_exam_tx_col == 0 {
                            "cột TX trống".to_string()
                        } else {
                            format!("TX {}", state.lan_exam_tx_col)
                        };
                        state.toast(
                            format!("✔ Đã tự động ghi điểm ({sub_n} bài nộp → {stu_n} học sinh) vào {col_desc} trong Sổ điểm!"),
                            false,
                        );
                    } else {
                        state.toast(
                            "Chưa khớp được học sinh nào với Danh sách lớp (hãy kiểm tra tên lớp / xếp chỗ trên Sơ đồ).",
                            true,
                        );
                    }
                }
                if ui.small_button("📂 Thư mục tệp Tự luận").on_hover_text("Mở thư mục chứa các tệp Word, Excel, PowerPoint... học sinh nộp trong phần Tự luận / Thực hành").clicked() {
                    let dir = crate::exam_server::essay_uploads_dir();
                    persistence::open_in_explorer(&dir);
                }
                if ui.small_button("Mở chấm tự luận / Xuất Excel").clicked() {
                    let u = state.exam_web.teacher_url("manage_exams", &teacher_display, &school_display);
                    open_local_browser_url(&u);
                }
            });
            ui.label(
                RichText::new(format!(
                    "{} · {} · Mã phòng: {} · Địa chỉ thi LAN: http://{}:{}/?code={}",
                    ex.title, ex.grade, ex.access_code, state.local_ip, state.exam_web.port, ex.access_code
                ))
                .size(11.5)
                .color(OK),
            );
            ui.separator();

            if state.lan_exam_right_tab == 1 {
                let q_list = state.exam_web.exam_questions_preview(&ex.id);
                egui::ScrollArea::vertical().id_salt("lan_exam_preview_sc").show(ui, |ui| {
                    for q in &q_list {
                        egui::Frame::NONE
                            .fill(if q.is_essay {
                                Color32::from_rgb(0xFF, 0xFB, 0xEB)
                            } else {
                                Color32::from_rgb(0xF8, 0xFA, 0xFC)
                            })
                            .stroke(Stroke::new(1.0_f32, LINE))
                            .corner_radius(6.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                let badge = if q.is_essay { "Tự luận" } else { "Trắc nghiệm" };
                                ui.label(
                                    RichText::new(format!("Câu {} [{}]: {}", q.order, badge, q.text))
                                        .strong()
                                        .size(12.5)
                                        .color(INK),
                                );
                                if q.is_essay {
                                    if !q.sample_answer.is_empty() {
                                        ui.label(
                                            RichText::new(format!("Hướng dẫn chấm: {}", q.sample_answer))
                                                .size(11.5)
                                                .color(OK),
                                        );
                                    }
                                } else {
                                    for (oid, otxt) in &q.options {
                                        let is_corr = oid.eq_ignore_ascii_case(&q.correct_id);
                                        if is_corr {
                                            ui.label(
                                                RichText::new(format!("  ✔ {oid}. {otxt}"))
                                                    .strong()
                                                    .size(12.0)
                                                    .color(OK),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new(format!("    {oid}. {otxt}"))
                                                    .size(12.0)
                                                    .color(MUTED),
                                            );
                                        }
                                    }
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
            } else if subs.is_empty() {
                ui.add_space(16.0);
                ui.label(
                    RichText::new("Chưa có học sinh nào nộp bài cho đề này. Bấm '🚀 Phát đề xuống máy học sinh' bên trái để bắt đầu — điểm sẽ tự động hiện lên tại đây ngay khi học sinh bấm Nộp bài!")
                        .color(MUTED)
                        .size(12.5),
                );
            } else {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("lan_subs_grid")
                        .striped(true)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("STT").strong());
                            ui.label(RichText::new("Họ và tên").strong());
                            ui.label(RichText::new("Lớp").strong());
                            ui.label(RichText::new("Máy").strong());
                            ui.label(RichText::new("TN").strong());
                            ui.label(RichText::new("TL").strong());
                            ui.label(RichText::new("Tổng điểm").strong());
                            ui.label(RichText::new("Tệp nộp").strong());
                            ui.label(RichText::new("Rời tab").strong());
                            ui.label(RichText::new("Sổ điểm").strong());
                            ui.end_row();

                            for (i, s) in subs.iter().enumerate() {
                                ui.label(format!("{}", i + 1));
                                ui.label(RichText::new(&s.student_name).strong().color(INK));
                                ui.label(&s.student_class);
                                ui.label(&s.computer_number);
                                ui.label(format!("{:.2}", s.mc_score));
                                ui.label(format!("{:.2}", s.essay_score));
                                let sc_col = if s.score >= 8.0 {
                                    OK
                                } else if s.score >= 5.0 {
                                    BLUE3
                                } else {
                                    DANGER
                                };
                                ui.label(RichText::new(format!("{:.2}", s.score)).strong().color(sc_col));
                                if s.attached_files.is_empty() {
                                    ui.label(RichText::new("—").color(MUTED));
                                } else {
                                    let f_lbl = format!("📎 {} tệp", s.attached_files.len());
                                    if ui
                                        .small_button(RichText::new(f_lbl).color(BLUE3))
                                        .on_hover_text(s.attached_files.join("\n"))
                                        .clicked()
                                    {
                                        let dir = crate::exam_server::essay_uploads_dir();
                                        persistence::open_in_explorer(&dir);
                                    }
                                }
                                let v_col = if s.violations > 0 { DANGER } else { MUTED };
                                ui.label(RichText::new(format!("{} lần", s.violations)).color(v_col));
                                if state.synced_lan_sub_ids.contains(&s.id) {
                                    ui.label(RichText::new("✔ Đã ghi TX").size(11.5).strong().color(OK));
                                } else {
                                    ui.label(RichText::new("Chưa ghi").size(11.0).color(MUTED));
                                }
                                ui.end_row();
                            }
                        });
                });
            }
        } else {
            ui.label(
                RichText::new("Chọn một đề kiểm tra bên trái (hoặc tạo đề mới) để phát xuống phòng máy và theo dõi điểm trực tiếp.")
                    .color(MUTED)
                    .size(13.0),
            );
        }
    });

    if let Some(del_id) = delete_exam_id {
        state.exam_web.delete_exam(&del_id);
        state.toast("Đã xóa đề thi khỏi Phòng thi LAN.", false);
    }

    if let Some((title, access_code)) = push_exam {
        let targets = state.target_station_indices();
        if targets.is_empty() {
            state.toast("Chưa có máy học sinh nào đang trực tuyến để phát đề!", true);
        } else {
            let host_ip = state.local_ip.clone();
            let period = state.lan_exam_period.clone();
            let block_usb = state.lan_exam_block_usb;
            let mut pushed = 0usize;
            let mut target_ids: Vec<String> = Vec::new();
            for idx in targets {
                let sid = state.stations[idx].id.clone();
                let sname = state.stations[idx].name.clone();
                let stu = state.stations[idx].student_name.clone();
                let url = state.exam_web.make_launch_url(
                    &host_ip,
                    Some(&access_code),
                    &sname,
                    &stu,
                    &active_class_name,
                    &period,
                );
                state.dispatch_cmd(
                    vec![sid.clone()],
                    ToAgent::Run {
                        program: url,
                        args: String::new(),
                    },
                );
                target_ids.push(sid);
                pushed += 1;
            }
            if block_usb && !target_ids.is_empty() {
                state.dispatch_cmd(target_ids, ToAgent::SetUsbLock { locked: true });
            }
            state.toast(
                format!(
                    "🚀 Đã phát đề '{}' (Mã: {}) xuống {} máy học sinh (tự điền tên & số máy)!",
                    title, access_code, pushed
                ),
                false,
            );
        }
    }
}

pub fn draw_quiz_tab(ui: &mut Ui, state: &mut AppState) {
    if state.live_quiz.active {
        draw_live_quiz(ui, state);
        return;
    }

    ui.add_space(6.0);
    // Thanh chuyển đổi giữa Phòng thi trực tuyến LAN (Giáo viên thời đại AI) và Trắc nghiệm nhanh
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let exam_cnt = state.exam_web.exam_summaries().len();
            let sub_cnt = state.exam_web.submission_summaries(None).len();
            let is_lan_exam = state.quiz_sub_mode == 0;
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!(
                            "🎓 Phòng thi AI nội bộ LAN ({exam_cnt} đề · {sub_cnt} bài nộp)"
                        ))
                        .strong()
                        .color(if is_lan_exam { Color32::WHITE } else { BLUE3 }),
                    )
                    .fill(if is_lan_exam { ACCENT } else { Color32::from_rgb(0xEE, 0xF4, 0xFC) }),
                )
                .clicked()
            {
                state.quiz_sub_mode = 0;
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("⚡ Trắc nghiệm nhanh ({} bộ câu hỏi)", state.quizzes.len()))
                            .strong()
                            .color(if !is_lan_exam { Color32::WHITE } else { INK }),
                    )
                    .fill(if !is_lan_exam { BLUE2 } else { Color32::from_rgb(0xF1, 0xF5, 0xF9) }),
                )
                .clicked()
            {
                state.quiz_sub_mode = 1;
            }
            ui.separator();
            if state.exam_web.listening {
                ui.label(
                    RichText::new(format!(
                        "🟢 Máy chủ thi LAN: http://{}:{} (Không cần đăng nhập Google)",
                        state.local_ip, state.exam_web.port
                    ))
                    .size(12.0)
                    .color(OK),
                );
            } else {
                ui.label(
                    RichText::new(format!("🔴 Cổng thi {} đang bận", state.exam_web.port))
                        .size(12.0)
                        .color(DANGER),
                );
            }
        });
    });

    if state.quiz_sub_mode == 0 {
        draw_lan_exam_portal(ui, state);
        return;
    }

    ui.add_space(6.0);
    egui::SidePanel::left("quiz_lib_panel")
        .resizable(true)
        .default_width(330.0)
        .frame(card_frame())
        .show_inside(ui, |ui| {
            ui.label(RichText::new("Ngân hàng câu hỏi (Môn -> Khối -> Bài)").strong().size(14.5).color(BLUE3));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::Button::new(RichText::new("Tạo bằng AI").color(Color32::WHITE)).fill(PURPLE)).clicked() {
                    state.show_ai_quiz_modal = true;
                }
                if ui.button("+ Tạo thủ công").clicked() {
                    let n = state.quizzes.len() + 1;
                    let def_g = state.settings.education_level.default_grade().to_string();
                    state.quizzes.push(QuizSet {
                        id: format!("q{n}"),
                        subject: "Tin học".into(),
                        grade: def_g,
                        lesson: format!("Bài mới {n}"),
                        title: format!("Bộ câu hỏi mới #{n}"),
                        questions: vec![QuizQuestion {
                            text: "Nhập nội dung câu hỏi...".into(),
                            options: ["Phương án A".into(), "Phương án B".into(), "Phương án C".into(), "Phương án D".into()],
                            correct: 0,
                        }],
                    });
                    state.selected_quiz_idx = state.quizzes.len() - 1;
                }
                if ui.button("Bình chọn nhanh").clicked() {
                    state.show_poll_modal = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.quiz_import_path)
                        .desired_width(155.0)
                        .hint_text("Đường dẫn .docx / .txt / .json"),
                );
                if ui.small_button("📂 Chọn tệp").clicked() {
                    if let Some(p) = crate::exam_server::pick_exam_file_dialog() {
                        state.quiz_import_path = p.display().to_string();
                        import_quiz_file(state);
                    }
                }
                if ui.small_button("📥 Nhập").clicked() {
                    import_quiz_file(state);
                }
            });
            ui.add_space(6.0);
            ui.add(egui::TextEdit::singleline(&mut state.quiz_search).desired_width(f32::INFINITY).hint_text("Tìm theo môn, khối, tên bài..."));
            ui.add_space(6.0);

            let q_search = state.quiz_search.to_lowercase();
            let mut start_idx: Option<usize> = None;
            let mut delete_quiz_idx: Option<usize> = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (i, qz) in state.quizzes.iter().enumerate() {
                    let hay = format!("{} {} {} {}", qz.subject, qz.grade, qz.lesson, qz.title).to_lowercase();
                    if !q_search.is_empty() && !hay.contains(&q_search) {
                        continue;
                    }
                    let sel = state.selected_quiz_idx == i;
                    egui::Frame::NONE
                        .fill(if sel { Color32::from_rgb(0xEE, 0xF4, 0xFC) } else { PANEL })
                        .stroke(Stroke::new(if sel { 1.5_f32 } else { 1.0_f32 }, if sel { BLUE2 } else { LINE }))
                        .corner_radius(5.0)
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(&qz.title).strong().color(INK));
                            ui.label(RichText::new(format!("{} · {} · {} ({} câu)", qz.subject, qz.grade, qz.lesson, qz.questions.len())).size(11.5).color(MUTED));
                            ui.horizontal(|ui| {
                                if ui.small_button("Chỉnh sửa").clicked() {
                                    state.selected_quiz_idx = i;
                                }
                                if ui.add(egui::Button::new(RichText::new("▶ Chơi ngay").color(Color32::WHITE).size(11.5)).fill(OK)).clicked() {
                                    start_idx = Some(i);
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .small_button(RichText::new("🗑 Xóa").color(DANGER).size(11.5))
                                        .on_hover_text("Xóa chủ đề / bộ câu hỏi này khỏi Ngân hàng")
                                        .clicked()
                                    {
                                        delete_quiz_idx = Some(i);
                                    }
                                });
                            });
                        });
                    ui.add_space(5.0);
                }
            });
            if let Some(del_i) = delete_quiz_idx {
                if del_i < state.quizzes.len() {
                    let removed_title = state.quizzes.remove(del_i).title;
                    if state.quizzes.is_empty() {
                        state.selected_quiz_idx = 0;
                    } else if state.selected_quiz_idx >= state.quizzes.len() {
                        state.selected_quiz_idx = state.quizzes.len() - 1;
                    } else if del_i < state.selected_quiz_idx {
                        state.selected_quiz_idx = state.selected_quiz_idx.saturating_sub(1);
                    }
                    state.mark_dirty();
                    state.toast(format!("🗑 Đã xóa chủ đề trắc nghiệm '{removed_title}'."), false);
                }
            } else if let Some(i) = start_idx {
                start_live_quiz(state, i);
            }
        });

    egui::CentralPanel::default()
        .frame(card_frame())
        .show_inside(ui, |ui| {
            let idx = state.selected_quiz_idx;
            if idx >= state.quizzes.len() {
                ui.label("Chọn một bộ câu hỏi ở cột bên trái.");
                return;
            }
            let mut del_current_quiz = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Biên tập bộ câu hỏi").strong().size(15.0).color(BLUE3));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("▶ BẮT ĐẦU CHƠI").color(Color32::WHITE).strong()).fill(OK)).clicked() {
                        start_live_quiz(state, idx);
                    }
                    if ui.button("📤 Xuất đề (.json & Word .txt)").clicked() {
                        export_quiz_files(state, idx);
                    }
                    if ui.button(RichText::new("🗑 Xóa chủ đề này").color(DANGER)).clicked() {
                        del_current_quiz = true;
                    }
                });
            });
            if del_current_quiz && idx < state.quizzes.len() {
                let removed_title = state.quizzes.remove(idx).title;
                if state.selected_quiz_idx >= state.quizzes.len() {
                    state.selected_quiz_idx = state.quizzes.len().saturating_sub(1);
                }
                state.mark_dirty();
                state.toast(format!("🗑 Đã xóa chủ đề trắc nghiệm '{removed_title}'."), false);
                return;
            }
            ui.label(
                RichText::new("Luật điểm Ver 16: Đúng +10đ · Chuỗi 3 câu +10đ · Chuỗi 6 câu +20đ · Chuỗi 10 câu tặng +1 lượt làm lại câu sai · Bằng điểm xét tốc độ.")
                    .size(11.5)
                    .color(PURPLE),
            );
            ui.separator();

            if let Some(qz) = state.quizzes.get_mut(idx) {
                egui::Grid::new("qz_meta").num_columns(4).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label("Tên đề:");
                    ui.add(egui::TextEdit::singleline(&mut qz.title).desired_width(300.0));
                    ui.label("Môn:");
                    ui.add(egui::TextEdit::singleline(&mut qz.subject).desired_width(130.0));
                    ui.end_row();
                    ui.label("Khối:");
                    ui.add(egui::TextEdit::singleline(&mut qz.grade).desired_width(130.0));
                    ui.label("Bài học:");
                    ui.add(egui::TextEdit::singleline(&mut qz.lesson).desired_width(300.0));
                    ui.end_row();
                });
                ui.add_space(6.0);

                let mut del_q: Option<usize> = None;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (qi, q) in qz.questions.iter_mut().enumerate() {
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(0xFB, 0xFC, 0xFE))
                            .stroke(Stroke::new(1.0_f32, LINE))
                            .corner_radius(5.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("Câu {}", qi + 1)).strong().color(BLUE3));
                                    ui.add(egui::TextEdit::singleline(&mut q.text).desired_width(ui.available_width() - 56.0));
                                    if ui.small_button("Xóa").clicked() {
                                        del_q = Some(qi);
                                    }
                                });
                                ui.add_space(4.0);
                                let letters = ["A", "B", "C", "D"];
                                ui.columns(2, |cols| {
                                    for opt_i in 0..4 {
                                        let col = &mut cols[opt_i % 2];
                                        col.horizontal(|ui| {
                                            let is_c = q.correct == opt_i;
                                            let btn = egui::Button::new(RichText::new(letters[opt_i]).strong().color(Color32::WHITE))
                                                .fill(QUIZ_OPT_COLORS[opt_i]);
                                            if ui.add(btn).clicked() {
                                                q.correct = opt_i;
                                            }
                                            ui.radio_value(&mut q.correct, opt_i, "");
                                            let reserve = if is_c { 48.0 } else { 10.0 };
                                            ui.add(egui::TextEdit::singleline(&mut q.options[opt_i]).desired_width((ui.available_width() - reserve).max(80.0)));
                                            if is_c {
                                                ui.label(RichText::new("Đúng").size(11.0).strong().color(OK));
                                            }
                                        });
                                    }
                                });
                            });
                        ui.add_space(6.0);
                    }
                    if ui.button("+ Thêm câu hỏi").clicked() {
                        qz.questions.push(QuizQuestion {
                            text: "Câu hỏi mới...".into(),
                            options: ["A".into(), "B".into(), "C".into(), "D".into()],
                            correct: 0,
                        });
                    }
                });
                if let Some(qi) = del_q {
                    if qz.questions.len() > 1 {
                        qz.questions.remove(qi);
                    }
                }
            }
        });
}

fn real_online_station_ids(state: &AppState) -> Vec<String> {
    state
        .stations
        .iter()
        .filter(|s| s.online && s.is_real_lan)
        .map(|s| s.id.clone())
        .collect()
}

fn start_live_quiz(state: &mut AppState, quiz_idx: usize) {
    let real_stations: Vec<(String, String, String)> = state
        .stations
        .iter()
        .filter(|s| s.online && s.is_real_lan)
        .map(|s| {
            let stu = if s.student_name.trim().is_empty() {
                s.name.clone()
            } else {
                s.student_name.clone()
            };
            (s.id.clone(), s.name.clone(), stu)
        })
        .collect();
    if real_stations.is_empty() {
        state.toast(
            "Chưa có máy học sinh thật nào trực tuyến trong mạng LAN để bắt đầu thi!",
            true,
        );
        return;
    }
    let players: Vec<QuizPlayerScore> = real_stations
        .iter()
        .map(|(_, st_name, stu_name)| QuizPlayerScore {
            station_name: st_name.clone(),
            student_name: stu_name.clone(),
            points: 0,
            correct_count: 0,
            answered_count: 0,
            streak: 0,
            retries_earned: 0,
            total_time_s: 0.0,
            last_answer: None,
        })
        .collect();
    state.live_quiz = LiveQuizState {
        active: true,
        finished: false,
        quiz_idx,
        current_q: 0,
        time_left: 20.0,
        revealed: false,
        players,
    };
    if let Some(q) = state.quizzes.get(quiz_idx).and_then(|qz| qz.questions.first()).cloned() {
        let target_ids: Vec<String> = real_stations.into_iter().map(|(id, _, _)| id).collect();
        let cnt = target_ids.len();
        state.dispatch_cmd(
            target_ids,
            ToAgent::QuizQuestion {
                question_idx: 0,
                text: q.text,
                options: q.options,
                time_limit_s: 20,
            },
        );
        state.toast(
            format!("Đã hiển thị câu hỏi trực tiếp trên màn hình {cnt} máy học sinh thật!"),
            false,
        );
    }
}

fn draw_live_quiz(ui: &mut Ui, state: &mut AppState) {
    let qz = match state.quizzes.get(state.live_quiz.quiz_idx) {
        Some(q) => q.clone(),
        None => {
            state.live_quiz.active = false;
            return;
        }
    };

    egui::Frame::NONE
        .fill(PURPLE)
        .corner_radius(6.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("TRẮC NGHIỆM TRỰC TIẾP TRÊN MÁY HỌC SINH: {}", qz.title))
                        .size(17.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Đóng & Quay lại").color(Color32::WHITE)).fill(DANGER))
                        .clicked()
                    {
                        state.live_quiz.active = false;
                        let all_online = real_online_station_ids(state);
                        if !all_online.is_empty() {
                            state.dispatch_cmd(all_online, ToAgent::QuizEnd);
                        }
                    }
                    if !state.live_quiz.finished {
                        ui.label(
                            RichText::new(format!("{:.0}s", state.live_quiz.time_left.max(0.0)))
                                .size(24.0)
                                .strong()
                                .color(Color32::from_rgb(0xFA, 0xCC, 0x15)),
                        );
                    }
                });
            });
        });
    ui.add_space(10.0);

    if state.live_quiz.finished {
        let mut ranked = state.live_quiz.players.clone();
        ranked.sort_by(|a, b| {
            b.points
                .cmp(&a.points)
                .then_with(|| a.total_time_s.partial_cmp(&b.total_time_s).unwrap_or(std::cmp::Ordering::Equal))
        });
        card_frame().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("BỤC VINH DANH TOP 3 HỌC SINH").size(22.0).strong().color(PURPLE));
                ui.add_space(12.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(620.0, 210.0), egui::Sense::hover());
                let p = ui.painter();
                let order = [
                    (1usize, 130.0, Color32::from_rgb(0x94, 0xA3, 0xB8), "#2"),
                    (0usize, 175.0, Color32::from_rgb(0xF5, 0x9E, 0x0B), "#1"),
                    (2usize, 100.0, Color32::from_rgb(0xEA, 0x58, 0x0C), "#3"),
                ];
                for (slot_i, (r_idx, h, col, label)) in order.iter().enumerate() {
                    let x = rect.min.x + 30.0 + slot_i as f32 * 195.0;
                    let bar = Rect::from_min_max(Pos2::new(x, rect.max.y - *h), Pos2::new(x + 160.0, rect.max.y));
                    p.rect_filled(bar, 8.0, *col);
                    p.text(bar.center(), Align2::CENTER_CENTER, *label, FontId::proportional(32.0), Color32::WHITE);
                    if let Some(pl) = ranked.get(*r_idx) {
                        p.text(
                            Pos2::new(bar.center().x, bar.min.y - 26.0),
                            Align2::CENTER_CENTER,
                            format!("{} ({})", pl.student_name, pl.station_name),
                            FontId::proportional(13.5),
                            INK,
                        );
                        p.text(
                            Pos2::new(bar.center().x, bar.min.y - 10.0),
                            Align2::CENTER_CENTER,
                            format!("{} điểm ({:.1}s)", pl.points, pl.total_time_s),
                            FontId::proportional(12.0),
                            PURPLE,
                        );
                    }
                }
            });
            ui.add_space(10.0);
            if ui.button("📤 Xuất bảng điểm CSV").clicked() {
                let rows: Vec<Vec<String>> = ranked
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        vec![
                            format!("{}", i + 1),
                            p.station_name.clone(),
                            p.student_name.clone(),
                            format!("{}", p.correct_count),
                            format!("{}", p.points),
                            format!("{:.1}s", p.total_time_s),
                        ]
                    })
                    .collect();
                match persistence::export_csv(
                    "ket_qua_trac_nghiem.csv",
                    &["Hạng", "Máy", "Học sinh", "Số câu đúng", "Điểm", "Thời gian"],
                    &rows,
                ) {
                    Ok(p) => {
                        persistence::open_in_explorer(p.parent().unwrap_or(&p));
                        state.toast(format!("Đã xuất ra: {}", p.display()), false);
                    }
                    Err(e) => state.toast(format!("Lỗi xuất CSV: {e}"), true),
                }
            }
        });
        return;
    }

    let q = &qz.questions[state.live_quiz.current_q];
    let answered_now = state.live_quiz.players.iter().filter(|p| p.last_answer.is_some()).count();
    let total_players = state.live_quiz.players.len();
    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Câu {} / {}", state.live_quiz.current_q + 1, qz.questions.len()))
                        .strong()
                        .color(PURPLE),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("Học sinh đã bấm chọn trên máy trạm: {answered_now} / {total_players}"))
                        .strong()
                        .color(OK),
                );
            });
            ui.label(RichText::new(&q.text).size(18.0).strong());
            ui.add_space(10.0);
            let letters = ["A", "B", "C", "D"];
            for i in 0..4 {
                let votes = state.live_quiz.players.iter().filter(|p| p.last_answer == Some(i)).count();
                let is_correct = state.live_quiz.revealed && i == q.correct;
                egui::Frame::NONE
                    .fill(if is_correct {
                        Color32::from_rgb(0xDC, 0xFC, 0xE7)
                    } else {
                        Color32::from_rgb(0xF8, 0xFA, 0xFC)
                    })
                    .stroke(Stroke::new(
                        if is_correct { 2.5_f32 } else { 1.0_f32 },
                        if is_correct { OK } else { LINE },
                    ))
                    .corner_radius(5.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            egui::Frame::NONE
                                .fill(QUIZ_OPT_COLORS[i])
                                .corner_radius(4.0)
                                .inner_margin(egui::Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(letters[i]).strong().color(Color32::WHITE));
                                });
                            ui.label(RichText::new(&q.options[i]).size(14.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if state.live_quiz.revealed {
                                    ui.label(RichText::new(format!("{votes} máy chọn")).color(MUTED));
                                } else {
                                    ui.label(RichText::new("Đang chờ HS chọn...").size(11.5).color(MUTED));
                                }
                            });
                        });
                    });
                ui.add_space(5.0);
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if !state.live_quiz.revealed {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("🔒 Chốt câu trả lời & Hiện đáp án đúng").color(Color32::WHITE))
                                .fill(ACCENT),
                        )
                        .clicked()
                    {
                        state.live_quiz.revealed = true;
                        let all_online = real_online_station_ids(state);
                        if !all_online.is_empty() {
                            state.dispatch_cmd(all_online, ToAgent::QuizEnd);
                        }
                    }
                    if ui.button("📡 Gửi lại câu hỏi này xuống máy HS").clicked() {
                        let all_online = real_online_station_ids(state);
                        if !all_online.is_empty() {
                            state.dispatch_cmd(
                                all_online,
                                ToAgent::QuizQuestion {
                                    question_idx: state.live_quiz.current_q,
                                    text: q.text.clone(),
                                    options: q.options.clone(),
                                    time_limit_s: state.live_quiz.time_left.max(10.0) as u32,
                                },
                            );
                        }
                    }
                } else if state.live_quiz.current_q + 1 < qz.questions.len() {
                    if ui
                        .add(egui::Button::new(RichText::new("Câu tiếp theo ▶").color(Color32::WHITE)).fill(OK))
                        .clicked()
                    {
                        state.live_quiz.current_q += 1;
                        state.live_quiz.revealed = false;
                        state.live_quiz.time_left = 20.0;
                        for pl in &mut state.live_quiz.players {
                            pl.last_answer = None;
                        }
                        if let Some(nq) = qz.questions.get(state.live_quiz.current_q).cloned() {
                            let all_online = real_online_station_ids(state);
                            if !all_online.is_empty() {
                                state.dispatch_cmd(
                                    all_online,
                                    ToAgent::QuizQuestion {
                                        question_idx: state.live_quiz.current_q,
                                        text: nq.text,
                                        options: nq.options,
                                        time_limit_s: 20,
                                    },
                                );
                            }
                        }
                    }
                } else if ui
                    .add(egui::Button::new(RichText::new("🏆 Kết thúc & Vinh danh Top 3").color(Color32::WHITE)).fill(AMBER))
                    .clicked()
                {
                    state.live_quiz.finished = true;
                    let all_online = real_online_station_ids(state);
                    if !all_online.is_empty() {
                        state.dispatch_cmd(all_online, ToAgent::QuizEnd);
                    }
                }
            });
        });

        card_frame().show(&mut cols[1], |ui| {
            ui.label(RichText::new("Bảng xếp hạng máy học sinh thật").strong().size(15.0).color(BLUE3));
            let mut sorted = state.live_quiz.players.clone();
            sorted.sort_by(|a, b| {
                b.points
                    .cmp(&a.points)
                    .then_with(|| a.total_time_s.partial_cmp(&b.total_time_s).unwrap_or(std::cmp::Ordering::Equal))
            });
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (rank, pl) in sorted.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("#{}", rank + 1)).strong().color(if rank < 3 { AMBER } else { MUTED }));
                        ui.label(RichText::new(format!("{} ({})", pl.student_name, pl.station_name)).strong());
                        if pl.last_answer.is_some() && !state.live_quiz.revealed {
                            ui.label(RichText::new("✔ Đã chọn").size(11.0).color(OK));
                        }
                        if pl.streak >= 3 {
                            ui.label(
                                RichText::new(format!("🔥 Chuỗi {}", pl.streak))
                                    .size(11.0)
                                    .color(Color32::from_rgb(0xEA, 0x58, 0x0C)),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{}đ · {:.1}s", pl.points, pl.total_time_s)).strong().color(PURPLE));
                        });
                    });
                    ui.separator();
                }
            });
        });
    });
}

/// ================= TAB TRÒ CHƠI HỌC TẬP (TRÊN MÀN HÌNH MÁY HỌC SINH THẬT) =================

fn draw_legacy_game_agent_banner(ui: &mut Ui, state: &mut AppState) {
    let legacy_ids: Vec<String> = state
        .stations
        .iter()
        .filter(|s| s.online && s.is_real_lan)
        .filter(|s| state.agent_proto_revs.get(&s.id).copied().unwrap_or(0) < 5)
        .map(|s| s.id.clone())
        .collect();
    if legacy_ids.is_empty() {
        return;
    }
    egui::Frame::NONE
        .fill(Color32::from_rgb(0xFF, 0xFB, 0xEB))
        .stroke(Stroke::new(1.5_f32, AMBER))
        .corner_radius(8.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "⚠ Phát hiện {} máy học sinh đang chạy MayTram bản cũ (chưa có Bộ 6 Game 3D Toàn màn hình theo chặng).",
                        legacy_ids.len()
                    ))
                    .strong()
                    .color(Color32::from_rgb(0x92, 0x40, 0x0E)),
                );
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!(
                                "⚡ Nâng cấp tự động MayTram 3D Toàn màn hình (bản {}) cho {} máy",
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
                    crate::views_admin::deploy_installer_upgrade_to_stations(state, legacy_ids);
                }
            });
        });
    ui.add_space(6.0);
}

fn parse_bulk_game_questions(raw: &str) -> Vec<QuizQuestion> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = if trimmed.contains('|') {
            trimmed.split('|').map(|s| s.trim()).collect()
        } else if trimmed.contains('\t') {
            trimmed.split('\t').map(|s| s.trim()).collect()
        } else {
            continue;
        };
        if parts.len() >= 6 {
            let q_txt = parts[0].to_string();
            let opts = [
                parts[1].to_string(),
                parts[2].to_string(),
                parts[3].to_string(),
                parts[4].to_string(),
            ];
            let ans_raw = parts[5].trim().to_uppercase();
            let correct = match ans_raw.as_str() {
                "A" | "1" => 0,
                "B" | "2" => 1,
                "C" | "3" => 2,
                "D" | "4" => 3,
                _ => 0,
            };
            if !q_txt.is_empty() {
                out.push(QuizQuestion {
                    text: q_txt,
                    options: opts,
                    correct,
                });
            }
        }
    }
    out
}

/// Thanh chọn Cấp học, Lớp học đang dạy & Phân hóa Bộ câu hỏi Trò chơi theo Khối (mọi cấp học hoặc riêng từng lớp).
fn draw_game_class_and_grade_bar(ui: &mut Ui, state: &mut AppState) {
    let cur_lvl = state.settings.education_level;
    let lshort = cur_lvl.learner_short();
    let lfull = cur_lvl.learner_label().to_lowercase();
    let class_items: Vec<(usize, String, usize)> = state
        .classes
        .iter()
        .enumerate()
        .map(|(i, c)| (i, c.name.clone(), c.students.len()))
        .collect();
    let cur_cls_name = state
        .classes
        .get(state.active_class_idx)
        .map(|c| format!("{} ({} {lshort})", c.name, c.students.len()))
        .unwrap_or_else(|| "(Chưa tạo lớp)".to_string());
    let raw_cls_only = state
        .classes
        .get(state.active_class_idx)
        .map(|c| c.name.trim().to_string())
        .unwrap_or_default();

    egui::Frame::NONE
        .fill(Color32::from_rgb(0xF0, 0xFD, 0xF4))
        .stroke(Stroke::new(1.3_f32, Color32::from_rgb(0x86, 0xEF, 0xAC)))
        .corner_radius(8.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            // Dòng 1: Chọn Cấp học + Lớp đang chơi trong phòng máy + Tự động đồng bộ theo Khối
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("🎓 Cấp học:").strong().size(13.0).color(BLUE3));
                let mut picked_lvl: Option<crate::model::EducationLevel> = None;
                egui::ComboBox::from_id_salt("game_edu_level_combo")
                    .selected_text(RichText::new(cur_lvl.short_label()).strong().color(BLUE3))
                    .width(125.0)
                    .show_ui(ui, |ui| {
                        for &lv in crate::model::EducationLevel::all() {
                            if ui.selectable_label(cur_lvl == lv, lv.full_label()).clicked() {
                                picked_lvl = Some(lv);
                            }
                        }
                    });
                if let Some(lv) = picked_lvl {
                    if lv != cur_lvl {
                        state.apply_education_level(lv);
                        state.toast(format!("Đã chuyển sang cấp học: {}", lv.full_label()), false);
                    }
                }

                ui.separator();
                ui.label(RichText::new("🏫 Lớp đang chơi:").strong().size(13.0).color(Color32::from_rgb(0x16, 0x65, 0x34)));
                let mut picked_cls: Option<usize> = None;
                egui::ComboBox::from_id_salt("game_active_class_combo")
                    .selected_text(RichText::new(&cur_cls_name).strong())
                    .width(165.0)
                    .show_ui(ui, |ui| {
                        for (ci, cname, cnt) in &class_items {
                            if ui
                                .selectable_label(state.active_class_idx == *ci, format!("{cname} ({cnt} {lfull})"))
                                .clicked()
                            {
                                picked_cls = Some(*ci);
                            }
                        }
                        if !class_items.is_empty() {
                            ui.separator();
                        }
                        if ui.button("➕ Quản lí / Nhập danh sách lớp...").clicked() {
                            state.active_tab = MainTab::Students;
                        }
                    });
                if let Some(ci) = picked_cls {
                    state.switch_active_class(ci);
                }

                if ui
                    .checkbox(
                        &mut state.auto_grade_by_class,
                        RichText::new("Tự chuyển câu hỏi theo Khối khi đổi Lớp").size(12.0).strong(),
                    )
                    .changed()
                {
                    if state.auto_grade_by_class {
                        state.sync_game_grade_for_active_class();
                    }
                    state.dirty_save = true;
                }

                if !raw_cls_only.is_empty() {
                    let custom_key = format!("Riêng {raw_cls_only}");
                    let already_has_cls_bank = state.game_grade_banks.iter().any(|b| b.grade_key == custom_key);
                    let btn_txt = if already_has_cls_bank {
                        format!("📌 Mở bộ riêng của {raw_cls_only}")
                    } else {
                        format!("📌 Tạo bộ câu hỏi riêng cho {raw_cls_only}")
                    };
                    if ui
                        .button(btn_txt)
                        .on_hover_text("Tạo/chọn bộ câu hỏi phân hóa riêng biệt cho riêng lớp này (khác với các lớp cùng khối)")
                        .clicked()
                    {
                        if !already_has_cls_bank {
                            let cloned_q = state.game_questions.clone();
                            let cloned_tiles = state.puzzle.tiles.clone();
                            let p_topic = format!("{} ({raw_cls_only})", state.puzzle.topic);
                            let p_kw = state.puzzle.keyword.clone();
                            state.save_working_game_to_active_bank();
                            state.game_grade_banks.push(crate::model::GradeGameBank {
                                grade_key: custom_key.clone(),
                                title: format!("Trò chơi Tin học — {raw_cls_only}"),
                                questions: cloned_q,
                                puzzle_topic: p_topic,
                                puzzle_keyword: p_kw,
                                puzzle_tiles: cloned_tiles,
                            });
                        }
                        state.switch_game_grade(&custom_key);
                        state.toast(format!("Đang dùng bộ câu hỏi phân hóa riêng cho {raw_cls_only}!"), false);
                    }
                }
            });

            ui.add_space(6.0);

            // Dòng 2: Các thẻ Khối lớp phân hóa câu hỏi theo Cấp học hiện tại (và các bộ riêng/tùy chỉnh)
            let cur_lvl = state.settings.education_level;
            let active_g = state.active_game_grade.clone();
            let show_all_lv = state.show_all_level_grades;
            let bank_pills: Vec<(String, usize)> = state
                .game_grade_banks
                .iter()
                .filter(|b| show_all_lv || b.grade_key == active_g || cur_lvl.matches_grade_filter(&b.grade_key))
                .map(|b| {
                    let q_cnt = if b.grade_key == active_g {
                        state.game_questions.len()
                    } else {
                        b.questions.len()
                    };
                    (b.grade_key.clone(), q_cnt)
                })
                .collect();

            let mut switch_to: Option<String> = None;
            let mut delete_bank: Option<String> = None;

            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("🎯 Bộ câu hỏi theo Khối:").strong().size(12.8).color(BLUE3));
                for (gkey, q_cnt) in &bank_pills {
                    let is_cur = *gkey == active_g;
                    let fill_c = if is_cur {
                        PURPLE
                    } else {
                        Color32::WHITE
                    };
                    let fg_c = if is_cur { Color32::WHITE } else { BLUE3 };
                    let bdr_c = if is_cur { PURPLE } else { Color32::from_rgb(0x93, 0xC5, 0xFD) };
                    let btn = egui::Button::new(
                        RichText::new(format!("📚 {gkey} ({q_cnt} câu)"))
                            .size(12.2)
                            .strong()
                            .color(fg_c),
                    )
                    .fill(fill_c)
                    .stroke(Stroke::new(1.2_f32, bdr_c));
                    if ui.add(btn).clicked() && !is_cur {
                        switch_to = Some(gkey.clone());
                    }
                    let is_standard = cur_lvl.standard_grades().contains(&gkey.as_str());
                    if !is_standard
                        && bank_pills.len() > 1
                        && ui
                            .small_button("✕")
                            .on_hover_text(format!("Xóa bộ phân hóa '{gkey}'"))
                            .clicked()
                    {
                        delete_bank = Some(gkey.clone());
                    }
                }

                ui.separator();
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_game_grade_input)
                        .desired_width(135.0)
                        .hint_text(cur_lvl.grade_hint()),
                );
                if ui
                    .add(egui::Button::new(RichText::new("➕ Thêm khối").color(Color32::WHITE)).fill(OK))
                    .clicked()
                {
                    let nk = state.new_game_grade_input.trim().to_string();
                    if nk.is_empty() {
                        state.toast(format!("Hãy nhập tên Khối hoặc Nhóm phân hóa ({})!", cur_lvl.grade_hint()), true);
                    } else {
                        state.new_game_grade_input.clear();
                        state.switch_game_grade(&nk);
                        state.toast(format!("Đã tạo và chuyển sang bộ câu hỏi '{nk}'!"), false);
                    }
                }
                if cur_lvl != crate::model::EducationLevel::LienCap {
                    ui.checkbox(&mut state.show_all_level_grades, RichText::new("Hiện mọi cấp").size(11.5).color(MUTED));
                }
            });

            if let Some(target_g) = switch_to {
                state.switch_game_grade(&target_g);
                state.toast(
                    format!(
                        "Đã chuyển sang bộ câu hỏi {} ({} câu hỏi trắc nghiệm)!",
                        target_g,
                        state.game_questions.len()
                    ),
                    false,
                );
            }
            if let Some(del_k) = delete_bank {
                state.game_grade_banks.retain(|b| b.grade_key != del_k);
                if state.active_game_grade == del_k {
                    let fallback = state
                        .game_grade_banks
                        .first()
                        .map(|b| b.grade_key.clone())
                        .unwrap_or_else(|| state.settings.education_level.default_grade().to_string());
                    if let Some(b) = state.game_grade_banks.iter().find(|b| b.grade_key == fallback).cloned() {
                        state.active_game_grade = fallback;
                        state.game_title_input = b.title;
                        state.game_questions = b.questions;
                        if !b.puzzle_tiles.is_empty() {
                            state.puzzle.topic = b.puzzle_topic;
                            state.puzzle.keyword = b.puzzle_keyword;
                            state.puzzle.tiles = b.puzzle_tiles;
                        }
                    }
                }
                state.mark_dirty();
            }
        });
    ui.add_space(6.0);
}

fn draw_game_question_editor(ui: &mut Ui, state: &mut AppState) {
    draw_game_class_and_grade_bar(ui, state);

    egui::Frame::NONE
        .fill(Color32::from_rgb(0xEF, 0xF6, 0xFF))
        .stroke(Stroke::new(1.2_f32, Color32::from_rgb(0xBF, 0xDB, 0xFE)))
        .corner_radius(8.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            let cur_grade = state.active_game_grade.clone();
            ui.horizontal_wrapped(|ui| {
                let toggle_lbl = if state.show_game_q_editor {
                    format!(
                        "🔼 Thu gọn Bộ câu hỏi [{cur_grade}] (Đang có {} câu)",
                        state.game_questions.len()
                    )
                } else {
                    format!(
                        "📝 Quản lí / Thêm câu hỏi & đáp án cho [{cur_grade}] (Đang có {} câu)",
                        state.game_questions.len()
                    )
                };
                if ui
                    .add(egui::Button::new(RichText::new(toggle_lbl).strong().color(Color32::WHITE)).fill(BLUE2))
                    .clicked()
                {
                    state.show_game_q_editor = !state.show_game_q_editor;
                }
                ui.label(RichText::new("Tiêu đề chặng chơi:").size(12.0).color(BLUE3).strong());
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut state.game_title_input)
                            .desired_width(250.0)
                            .hint_text("VD: Trò chơi Tin học 6"),
                    )
                    .changed()
                {
                    state.save_working_game_to_active_bank();
                    state.dirty_save = true;
                }
            });

            if !state.show_game_q_editor {
                return;
            }

            ui.add_space(8.0);
            ui.separator();

            // 1. Nạp nhanh từ Ngân hàng câu hỏi (có hiển thị nhãn Khối) / AI / Dán hàng loạt
            let quiz_titles: Vec<String> = state
                .quizzes
                .iter()
                .map(|q| format!("[{}] {} ({} câu)", q.grade, q.title, q.questions.len()))
                .collect();
            if state.copy_from_quiz_idx >= quiz_titles.len() {
                state.copy_from_quiz_idx = 0;
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Nạp từ Ngân hàng đề:").strong().size(12.0));
                if !quiz_titles.is_empty() {
                    egui::ComboBox::from_id_salt("copy_quiz_to_game")
                        .selected_text(&quiz_titles[state.copy_from_quiz_idx])
                        .width(255.0)
                        .show_ui(ui, |ui| {
                            for (qi, qt) in quiz_titles.iter().enumerate() {
                                ui.selectable_value(&mut state.copy_from_quiz_idx, qi, qt);
                            }
                        });
                    if ui.button("📥 Nối thêm đề này").clicked() {
                        if let Some(src) = state.quizzes.get(state.copy_from_quiz_idx) {
                            let added = src.questions.clone();
                            let n = added.len();
                            state.game_questions.extend(added);
                            state.save_working_game_to_active_bank();
                            state.mark_dirty();
                            state.toast(format!("Đã nối thêm {n} câu hỏi vào [{cur_grade}]!"), false);
                        }
                    }
                    if ui.button("🔄 Thay bằng đề này").clicked() {
                        if let Some((qs, src_title)) = state
                            .quizzes
                            .get(state.copy_from_quiz_idx)
                            .map(|src| (src.questions.clone(), src.title.clone()))
                        {
                            let n = qs.len();
                            state.game_questions = qs;
                            state.game_title_input = src_title.clone();
                            state.save_working_game_to_active_bank();
                            state.mark_dirty();
                            state.toast(
                                format!("Đã nạp {n} câu hỏi từ '{src_title}' cho [{cur_grade}]!"),
                                false,
                            );
                        }
                    }
                    if ui
                        .button(format!("🎯 Nạp mọi đề thuộc {cur_grade}"))
                        .on_hover_text("Tự động lọc tất cả đề trong Ngân hàng câu hỏi có cùng Khối để nạp vào bộ trò chơi này")
                        .clicked()
                    {
                        let matched: Vec<QuizQuestion> = state
                            .quizzes
                            .iter()
                            .filter(|qz| qz.grade.trim().eq_ignore_ascii_case(cur_grade.trim()))
                            .flat_map(|qz| qz.questions.clone())
                            .collect();
                        if matched.is_empty() {
                            state.toast(
                                format!("Trong Ngân hàng đề chưa có đề nào gắn nhãn '{cur_grade}'."),
                                true,
                            );
                        } else {
                            let n = matched.len();
                            state.game_questions = matched;
                            state.save_working_game_to_active_bank();
                            state.mark_dirty();
                            state.toast(format!("Đã nạp {n} câu hỏi thuộc {cur_grade} từ Ngân hàng đề!"), false);
                        }
                    }
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("📋 Dán nhanh nhiều câu").color(Color32::WHITE))
                            .fill(PURPLE),
                    )
                    .clicked()
                {
                    state.show_bulk_gq_box = !state.show_bulk_gq_box;
                }
                if ui.button(format!("✨ Soạn bằng AI cho {cur_grade}")).clicked() {
                    state.ai_grade = cur_grade.clone();
                    state.show_ai_quiz_modal = true;
                }
                if !state.game_questions.is_empty()
                    && ui
                        .add(egui::Button::new(RichText::new("🗑 Xóa trắng khối này").color(DANGER)))
                        .clicked()
                {
                    state.game_questions.clear();
                    state.save_working_game_to_active_bank();
                    state.mark_dirty();
                    state.toast(format!("Đã xóa danh sách câu hỏi của [{cur_grade}]."), false);
                }
            });

            if state.show_bulk_gq_box {
                ui.add_space(6.0);
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.0_f32, PURPLE))
                    .corner_radius(6.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(
                                "Dán mỗi câu trên 1 dòng theo mẫu (ngăn cách bởi dấu | hoặc Tab Excel):  Câu hỏi | Đáp án A | Đáp án B | Đáp án C | Đáp án D | Đáp án đúng (A/B/C/D)",
                            )
                            .size(11.5)
                            .color(PURPLE)
                            .strong(),
                        );
                        egui::ScrollArea::vertical()
                            .id_salt("bulk_gq_scroll")
                            .max_height(110.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut state.bulk_gq_text)
                                        .desired_rows(4)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("VD: Thiết bị nào dùng để nhập văn bản? | Chuột | Bàn phím | Màn hình | Loa | B"),
                                );
                            });
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("➕ Nạp các câu vừa dán vào Trò chơi").color(Color32::WHITE))
                                        .fill(OK),
                                )
                                .clicked()
                            {
                                let parsed = parse_bulk_game_questions(&state.bulk_gq_text);
                                if parsed.is_empty() {
                                    state.toast(
                                        "Chưa đọc được câu hỏi nào! Hãy kiểm tra đủ 6 cột ngăn cách bằng dấu | hoặc Tab.",
                                        true,
                                    );
                                } else {
                                    let cnt = parsed.len();
                                    state.game_questions.extend(parsed);
                                    state.bulk_gq_text.clear();
                                    state.show_bulk_gq_box = false;
                                    state.save_working_game_to_active_bank();
                                    state.mark_dirty();
                                    state.toast(format!("Đã nạp thành công {cnt} câu hỏi vào [{}]!", state.active_game_grade), false);
                                }
                            }
                            if ui.button("Đóng khung dán").clicked() {
                                state.show_bulk_gq_box = false;
                            }
                        });
                    });
            }

            ui.add_space(6.0);

            // 2. Thêm từng câu hỏi + 4 đáp án mới trực tiếp
            egui::Frame::NONE
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0_f32, LINE))
                .corner_radius(6.0)
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("➕ Thêm câu hỏi & câu trả lời mới vào trò chơi:").strong().color(BLUE3));
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_gq_text)
                            .desired_width(f32::INFINITY)
                            .hint_text("Nhập nội dung câu hỏi..."),
                    );
                    ui.add_space(4.0);
                    let letters = ["A", "B", "C", "D"];
                    ui.columns(2, |cols| {
                        for oi in 0..4 {
                            let col_i = oi % 2;
                            cols[col_i].horizontal(|ui| {
                                ui.radio_value(
                                    &mut state.new_gq_correct,
                                    oi,
                                    RichText::new(format!("Đúng {}", letters[oi])).strong().color(QUIZ_OPT_COLORS[oi]),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.new_gq_opts[oi])
                                        .desired_width(f32::INFINITY)
                                        .hint_text(format!("Nội dung đáp án {}...", letters[oi])),
                                );
                            });
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("💾 Lưu câu hỏi này vào Trò chơi").strong().color(Color32::WHITE),
                                )
                                .fill(OK),
                            )
                            .clicked()
                        {
                            let q_txt = state.new_gq_text.trim().to_string();
                            if q_txt.is_empty() || state.new_gq_opts.iter().any(|o| o.trim().is_empty()) {
                                state.toast("Vui lòng nhập nội dung câu hỏi và đủ 4 phương án A, B, C, D!", true);
                            } else {
                                state.game_questions.push(QuizQuestion {
                                    text: q_txt,
                                    options: [
                                        state.new_gq_opts[0].trim().to_string(),
                                        state.new_gq_opts[1].trim().to_string(),
                                        state.new_gq_opts[2].trim().to_string(),
                                        state.new_gq_opts[3].trim().to_string(),
                                    ],
                                    correct: state.new_gq_correct.min(3),
                                });
                                state.new_gq_text.clear();
                                for o in &mut state.new_gq_opts {
                                    o.clear();
                                }
                                state.new_gq_correct = 0;
                                state.save_working_game_to_active_bank();
                                state.mark_dirty();
                                state.toast(
                                    format!(
                                        "Đã thêm câu hỏi #{} vào [{}]!",
                                        state.game_questions.len(),
                                        state.active_game_grade
                                    ),
                                    false,
                                );
                            }
                        }
                        ui.label(
                            RichText::new("(Chọn nút tròn 'Đúng A/B/C/D' bên cạnh phương án chính xác trước khi bấm Lưu)")
                                .size(11.5)
                                .color(MUTED),
                        );
                    });
                });

            ui.add_space(6.0);

            // 3. Danh sách câu hỏi hiện có — cho phép sửa trực tiếp câu hỏi, đáp án, đáp án đúng hoặc xóa
            ui.label(
                RichText::new(format!(
                    "Danh sách {} câu hỏi trong trò chơi (sửa trực tiếp bên dưới — tự động lưu):",
                    state.game_questions.len()
                ))
                .strong()
                .size(12.5)
                .color(INK),
            );
            let mut remove_q: Option<usize> = None;
            let mut move_up: Option<usize> = None;
            let mut edited = false;
            egui::ScrollArea::vertical()
                .id_salt("game_questions_list_scroll")
                .max_height(250.0)
                .show(ui, |ui| {
                    let letters = ["A", "B", "C", "D"];
                    for (qi, q) in state.game_questions.iter_mut().enumerate() {
                        egui::Frame::NONE
                            .fill(Color32::WHITE)
                            .stroke(Stroke::new(1.0_f32, LINE))
                            .corner_radius(6.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("Cổng #{}:", qi + 1)).strong().color(PURPLE));
                                    if ui
                                        .add(egui::TextEdit::singleline(&mut q.text).desired_width(ui.available_width() - 115.0))
                                        .changed()
                                    {
                                        edited = true;
                                    }
                                    if qi > 0 && ui.small_button("↑").on_hover_text("Đẩy câu này lên trên").clicked() {
                                        move_up = Some(qi);
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("🗑 Xóa").size(11.5).color(DANGER)))
                                        .clicked()
                                    {
                                        remove_q = Some(qi);
                                    }
                                });
                                ui.columns(4, |cols| {
                                    for oi in 0..4 {
                                        cols[oi].horizontal(|ui| {
                                            if ui
                                                .radio_value(
                                                    &mut q.correct,
                                                    oi,
                                                    RichText::new(letters[oi]).strong().color(QUIZ_OPT_COLORS[oi]),
                                                )
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                            if ui
                                                .add(egui::TextEdit::singleline(&mut q.options[oi]).desired_width(f32::INFINITY))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        });
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
            if let Some(qi) = move_up {
                state.game_questions.swap(qi - 1, qi);
                edited = true;
            }
            if let Some(qi) = remove_q {
                state.game_questions.remove(qi);
                edited = true;
            }
            if edited {
                state.save_working_game_to_active_bank();
                state.dirty_save = true;
            }
        });
    ui.add_space(8.0);
}

fn build_proto_game_questions(state: &AppState) -> Vec<GameQuestionItem> {
    state
        .game_questions
        .iter()
        .map(|q| GameQuestionItem {
            text: q.text.clone(),
            options: q.options.clone(),
            correct: q.correct.min(3),
        })
        .collect()
}

fn start_interactive_game_on_stations(state: &mut AppState, mode: &str) {
    if state.game_questions.is_empty() {
        state.show_game_q_editor = true;
        state.toast(
            format!(
                "Bộ câu hỏi của [{}] đang trống! Hãy thêm ít nhất 1 câu hỏi trước khi phát xuống máy học sinh.",
                state.active_game_grade
            ),
            true,
        );
        return;
    }
    let real_stations: Vec<(String, String, String)> = state
        .stations
        .iter()
        .filter(|s| s.online && s.is_real_lan)
        .map(|s| {
            let stu = if s.student_name.trim().is_empty() {
                s.name.clone()
            } else {
                s.student_name.clone()
            };
            (s.id.clone(), s.name.clone(), stu)
        })
        .collect();

    if real_stations.is_empty() {
        state.toast(
            "Chưa có máy học sinh thật nào đang kết nối mạng LAN! Hãy kiểm tra các máy trạm trực tuyến.",
            true,
        );
        return;
    }

    let proto_qs = build_proto_game_questions(state);
    let total_q = proto_qs.len();
    let base_title = if state.game_title_input.trim().is_empty() {
        match mode {
            "fansipan" => "Chinh phục đỉnh Fansipan 3.143m".to_string(),
            "space" => "Phi thuyền Không gian 3D — Du hành Ngân hà".to_string(),
            "ocean" => "Hải trình Đại dương 3D — Vượt Biển Đảo".to_string(),
            "jungle" => "Thám hiểm Rừng xanh 3D — Cổng Đá Cổ Đại".to_string(),
            "dragon" => "Hiệp sĩ Cưỡi Rồng 3D — Giải cứu Vương quốc".to_string(),
            _ => "Đua Siêu Xe Cao Tốc 3D".to_string(),
        }
    } else {
        state.game_title_input.trim().to_string()
    };
    let cls_tag = state
        .classes
        .get(state.active_class_idx)
        .map(|c| format!("{} · {}", c.name, state.active_game_grade))
        .unwrap_or_else(|| state.active_game_grade.clone());
    let title = format!("[{cls_tag}] {base_title}");

    let racers: Vec<RacerState> = real_stations
        .iter()
        .enumerate()
        .map(|(idx, (sid, st_name, stu_name))| {
            let label = if stu_name == st_name {
                st_name.clone()
            } else {
                format!("{stu_name} ({st_name})")
            };
            RacerState {
                station_id: sid.clone(),
                name: label,
                color_idx: idx,
                progress: 0.0,
                correct: 0,
                wrong_attempts: 0,
                elapsed_s: 0.0,
                fuel: 100.0,
                nitro: 1,
                finished_rank: None,
                status: format!("Đang tiến tới Chặng 1/{total_q}"),
            }
        })
        .collect();

    match mode {
        "fansipan" => {
            state.fansipan.running = true;
            state.fansipan.finished = false;
            state.fansipan.elapsed = 0.0;
            state.fansipan.total_stages = total_q;
            state.fansipan.climbers = racers;
        }
        "space" => {
            state.space_race.running = true;
            state.space_race.finished = false;
            state.space_race.elapsed = 0.0;
            state.space_race.gates = total_q;
            state.space_race.racers = racers;
        }
        "ocean" => {
            state.ocean_race.running = true;
            state.ocean_race.finished = false;
            state.ocean_race.elapsed = 0.0;
            state.ocean_race.gates = total_q;
            state.ocean_race.racers = racers;
        }
        "jungle" => {
            state.jungle_race.running = true;
            state.jungle_race.finished = false;
            state.jungle_race.elapsed = 0.0;
            state.jungle_race.gates = total_q;
            state.jungle_race.racers = racers;
        }
        "dragon" => {
            state.dragon_race.running = true;
            state.dragon_race.finished = false;
            state.dragon_race.elapsed = 0.0;
            state.dragon_race.gates = total_q;
            state.dragon_race.racers = racers;
        }
        _ => {
            state.race.running = true;
            state.race.finished = false;
            state.race.elapsed = 0.0;
            state.race.gates = total_q;
            state.race.racers = racers;
        }
    }

    let station_cnt = real_stations.len();
    for (sid, st_name, stu_name) in real_stations {
        let player_label = if stu_name == st_name {
            st_name
        } else {
            format!("{stu_name} — {st_name}")
        };
        state.dispatch_cmd(
            vec![sid],
            ToAgent::GameStart {
                mode: mode.to_string(),
                title: title.clone(),
                player_label,
                questions: proto_qs.clone(),
            },
        );
    }

    state.toast(
        format!(
            "🚀 Đã bật Trò chơi 3D TOÀN MÀN HÌNH trên {station_cnt} máy học sinh ({total_q} chặng — đến mỗi chặng tự bật câu hỏi trắc nghiệm)!"
        ),
        false,
    );
}

fn stop_all_student_games(state: &mut AppState) {
    state.race.running = false;
    state.space_race.running = false;
    state.ocean_race.running = false;
    state.jungle_race.running = false;
    state.dragon_race.running = false;
    state.fansipan.running = false;
    state.golden_bell.question_active = false;
    let online_ids = real_online_station_ids(state);
    let cnt = online_ids.len();
    if !online_ids.is_empty() {
        state.dispatch_cmd(online_ids, ToAgent::GameStop);
    }
    state.toast(
        format!("Đã đóng trò chơi toàn màn hình trên {cnt} máy học sinh trực tuyến."),
        false,
    );
}

fn sync_golden_bell_from_real_stations(state: &mut AppState) {
    state.golden_bell.survivors = state
        .stations
        .iter()
        .filter(|s| s.online && s.is_real_lan)
        .map(|s| GoldenBellSurvivor {
            station_id: s.id.clone(),
            station_name: s.name.clone(),
            student_name: if s.student_name.trim().is_empty() {
                s.name.clone()
            } else {
                s.student_name.clone()
            },
            alive: true,
            last_answer: None,
            correct_count: 0,
        })
        .collect();
    state.golden_bell.running = !state.golden_bell.survivors.is_empty();
    state.golden_bell.question_active = false;
    state.golden_bell.revealed = false;
}

pub fn grade_golden_bell_round(state: &mut AppState) {
    if !state.golden_bell.question_active && state.golden_bell.revealed {
        return;
    }
    state.golden_bell.question_active = false;
    state.golden_bell.revealed = true;

    let online_ids = real_online_station_ids(state);
    if !online_ids.is_empty() {
        state.dispatch_cmd(online_ids, ToAgent::QuizEnd);
    }

    let Some(correct_opt) = state
        .game_questions
        .get(state.golden_bell.question_idx)
        .map(|q| q.correct)
    else {
        return;
    };

    let mut eliminated_ids = Vec::new();
    let mut kept = 0usize;
    for sv in &mut state.golden_bell.survivors {
        if !sv.alive {
            continue;
        }
        if sv.last_answer == Some(correct_opt) {
            sv.correct_count += 1;
            kept += 1;
        } else {
            sv.alive = false;
            eliminated_ids.push(sv.station_id.clone());
        }
    }

    let elim_cnt = eliminated_ids.len();
    if !eliminated_ids.is_empty() {
        let letter = ["A", "B", "C", "D"][correct_opt.min(3)];
        state.dispatch_cmd(
            eliminated_ids,
            ToAgent::Message {
                title: "Rung chuông vàng".into(),
                text: format!(
                    "Tiếc quá! Đáp án đúng là {letter}. Em tạm rời sàn đấu và chờ quyền Cứu trợ từ thầy/cô nhé!"
                ),
                big: false,
            },
        );
    }
    state.toast(
        format!("Đã chốt câu hỏi Rung chuông vàng: {kept} thí sinh trả lời đúng đi tiếp, {elim_cnt} thí sinh bị loại."),
        false,
    );
}

pub fn draw_games_tab(ui: &mut Ui, state: &mut AppState) {
    match state.active_game {
        ActiveGame::Catalog => draw_games_catalog(ui, state),
        ActiveGame::Puzzle => draw_puzzle_game(ui, state),
        ActiveGame::Race => draw_race_game(ui, state),
        ActiveGame::GoldenBell => draw_golden_bell(ui, state),
        ActiveGame::Fansipan => draw_fansipan_game(ui, state),
        ActiveGame::Space => draw_themed_checkpoint_3d_game(ui, state, "space"),
        ActiveGame::Ocean => draw_themed_checkpoint_3d_game(ui, state, "ocean"),
        ActiveGame::Jungle => draw_themed_checkpoint_3d_game(ui, state, "jungle"),
        ActiveGame::Dragon => draw_themed_checkpoint_3d_game(ui, state, "dragon"),
    }
}

fn draw_games_catalog(ui: &mut Ui, state: &mut AppState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(6.0);
        draw_legacy_game_agent_banner(ui, state);
        draw_game_question_editor(ui, state);

        let real_online_cnt = state.stations.iter().filter(|s| s.online && s.is_real_lan).count();
        card_frame().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Kho Trò Chơi 3D Toàn Màn Hình — Đến Chặng Tự Bật Câu Hỏi Trắc Nghiệm")
                        .size(15.5)
                        .strong()
                        .color(BLUE3),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("■ Đóng mọi trò chơi trên máy HS").color(DANGER)))
                        .clicked()
                    {
                        stop_all_student_games(state);
                    }
                    ui.label(
                        RichText::new(format!(
                            "🟢 Đang có {real_online_cnt} máy học sinh thật trực tuyến · {} chặng câu hỏi sẵn sàng",
                            state.game_questions.len()
                        ))
                        .size(12.5)
                        .strong()
                        .color(if real_online_cnt > 0 { OK } else { DANGER }),
                    );
                });
            });
            ui.add_space(8.0);
            let items: Vec<(&str, &str, &str, Option<ActiveGame>, Option<MainTab>)> = vec![
                (
                    "🏎 Đua Siêu Xe Cao Tốc 3D",
                    "Lái siêu xe 3D toàn màn hình ăn Sao Vàng; cứ đến Cổng Laser tự động bật câu hỏi trắc nghiệm — trả lời đúng xịt Nitro vượt chặng!",
                    "Toàn màn hình 3D",
                    Some(ActiveGame::Race),
                    None,
                ),
                (
                    "🚀 Phi Thuyền Không Gian 3D",
                    "Điều khiển phi thuyền bay xuyên dải ngân hà toàn màn hình; cứ đến Vòng Cổng Tinh Vân tự bật câu hỏi trắc nghiệm để nhảy Hyperdrive!",
                    "Toàn màn hình 3D · Mới",
                    Some(ActiveGame::Space),
                    None,
                ),
                (
                    "⛵ Hải Trình Đại Dương 3D",
                    "Căng buồm chiến hạm vượt sóng biển 3D toàn màn hình; cập mỗi Đảo Hải Đăng sẽ bật bảng câu hỏi trắc nghiệm mở hải đồ kho báu!",
                    "Toàn màn hình 3D · Mới",
                    Some(ActiveGame::Ocean),
                    None,
                ),
                (
                    "🏛 Thám Hiểm Rừng Xanh 3D",
                    "Nhập vai nhà thám hiểm chạy xuyên rừng cổ thụ 3D toàn màn hình; chạm mỗi Cổng Đá Cổ Đại sẽ bật câu hỏi trắc nghiệm giải mật mã!",
                    "Toàn màn hình 3D · Mới",
                    Some(ActiveGame::Jungle),
                    None,
                ),
                (
                    "🐉 Hiệp Sĩ Cưỡi Rồng 3D",
                    "Cưỡi rồng thần đập cánh bay giữa quần đảo lơ lửng toàn màn hình; tới mỗi Tháp Phép Thuật bật câu hỏi trắc nghiệm phun lửa phá ấn!",
                    "Toàn màn hình 3D · Mới",
                    Some(ActiveGame::Dragon),
                    None,
                ),
                (
                    "⛰ Chinh Phục Đỉnh Fansipan 3D",
                    "Leo núi 3D toàn màn hình xuyên mây tuyết Hoàng Liên Sơn; đến mỗi Trạm độ cao tự bật câu hỏi trắc nghiệm tiến lên đỉnh 3.143m!",
                    "Toàn màn hình 3D",
                    Some(ActiveGame::Fansipan),
                    None,
                ),
                (
                    "🔔 Rung Chuông Vàng 3D",
                    "Sàn đấu truyền hình 3D loại trực tiếp trên máy thật; học sinh chọn sai hoặc hết giờ tự động rời sàn chờ cứu trợ.",
                    "Sàn đấu 3D",
                    Some(ActiveGame::GoldenBell),
                    None,
                ),
                (
                    "🧩 Lật Mảnh Ghép Khối Nổi 3D",
                    "Bấm khối 3D phát câu hỏi xuống toàn phòng; máy học sinh trả lời đúng nhanh nhất tự động lật mở kho báu từ khóa (+10đ).",
                    "Khối nổi 3D",
                    Some(ActiveGame::Puzzle),
                    None,
                ),
                (
                    "⚡ Trắc Nghiệm Tốc Độ & Vòng Quay",
                    "Đấu trường trắc nghiệm tính điểm chuỗi đúng liên tiếp và vinh danh Top 3 học sinh xuất sắc.",
                    "Đấu trường 3D",
                    None,
                    Some(MainTab::Quiz),
                ),
            ];
            let cols = 3;
            for chunk in items.chunks(cols) {
                ui.columns(cols, |c| {
                    for (ci, (title, desc, badge_txt, game_opt, tab_opt)) in chunk.iter().enumerate() {
                        let is_new = badge_txt.contains("Mới");
                        let bg = if is_new {
                            Color32::from_rgb(0xEC, 0xFD, 0xF5)
                        } else {
                            Color32::from_rgb(0xEE, 0xF2, 0xFF)
                        };
                        let border_c = if is_new {
                            Color32::from_rgb(0x6E, 0xE7, 0xB7)
                        } else {
                            Color32::from_rgb(0xC7, 0xD2, 0xFE)
                        };
                        egui::Frame::NONE
                            .fill(bg)
                            .stroke(Stroke::new(1.2_f32, border_c))
                            .corner_radius(10.0)
                            .inner_margin(12.0)
                            .show(&mut c[ci], |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(*title).strong().size(14.0).color(BLUE3));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(*badge_txt)
                                                .size(10.5)
                                                .strong()
                                                .color(if is_new { PURPLE } else { OK }),
                                        );
                                    });
                                });
                                ui.label(RichText::new(*desc).size(12.0).color(MUTED));
                                ui.add_space(6.0);
                                let fs_mode = match game_opt {
                                    Some(ActiveGame::Race) => Some("race"),
                                    Some(ActiveGame::Space) => Some("space"),
                                    Some(ActiveGame::Ocean) => Some("ocean"),
                                    Some(ActiveGame::Jungle) => Some("jungle"),
                                    Some(ActiveGame::Dragon) => Some("dragon"),
                                    Some(ActiveGame::Fansipan) => Some("fansipan"),
                                    _ => None,
                                };
                                ui.horizontal_wrapped(|ui| {
                                    if let Some(m) = fs_mode {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("🚀 Gửi toàn màn hình HS")
                                                        .color(Color32::WHITE)
                                                        .strong(),
                                                )
                                                .fill(OK),
                                            )
                                            .on_hover_text("Mở bảng theo dõi và phát ngay trò chơi 3D toàn màn hình vượt chướng ngại vật lên máy học sinh")
                                            .clicked()
                                        {
                                            if let Some(g) = game_opt {
                                                state.active_game = *g;
                                            }
                                            start_interactive_game_on_stations(state, m);
                                        }
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("▶ Mở trò chơi 3D").color(Color32::WHITE)).fill(ACCENT))
                                        .clicked()
                                    {
                                        if let Some(g) = game_opt {
                                            state.active_game = *g;
                                            if *g == ActiveGame::GoldenBell && state.golden_bell.survivors.is_empty() {
                                                sync_golden_bell_from_real_stations(state);
                                            }
                                        } else if let Some(t) = tab_opt {
                                            state.active_tab = *t;
                                        }
                                    }
                                });
                            });
                    }
                });
                ui.add_space(8.0);
            }
        });

        ui.add_space(10.0);
        ui.columns(2, |cols| {
            card_frame().show(&mut cols[0], |ui| {
                ui.label(RichText::new("Trò chơi học tập Web / HTML5 mở trên máy học sinh").strong().color(BLUE3));
                ui.add_space(6.0);
                let mut del_idx = None;
                let mut play_game: Option<(String, String)> = None;
                for (i, g) in state.custom_games.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&g.name).strong());
                        ui.label(RichText::new(format!("({})", g.note)).color(MUTED).size(11.5));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Xóa").clicked() {
                                del_idx = Some(i);
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("▶ Mở trên máy HS").color(Color32::WHITE).size(11.5)).fill(OK))
                                .clicked()
                            {
                                play_game = Some((g.name.clone(), g.url.clone()));
                            }
                        });
                    });
                    ui.separator();
                }
                if let Some(i) = del_idx {
                    state.custom_games.remove(i);
                    state.mark_dirty();
                }
                if let Some((name, url)) = play_game {
                    let online_ids = real_online_station_ids(state);
                    if online_ids.is_empty() {
                        state.toast("Chưa có máy học sinh thật nào trực tuyến!", true);
                    } else if !url.trim().is_empty() {
                        let cnt = online_ids.len();
                        state.dispatch_cmd(
                            online_ids,
                            ToAgent::Run {
                                program: url,
                                args: String::new(),
                            },
                        );
                        state.toast(format!("Đã mở trò chơi '{name}' trên {cnt} máy học sinh thật."), false);
                    }
                }
            });

            card_frame().show(&mut cols[1], |ui| {
                ui.label(RichText::new("+ Thêm đường dẫn trò chơi Web / HTML5").strong().color(BLUE3));
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_game_name)
                        .desired_width(f32::INFINITY)
                        .hint_text("Tên trò chơi (VD: Wordwall Ôn tập Bài 5)"),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_game_note)
                        .desired_width(f32::INFINITY)
                        .hint_text("Môn / lớp / ghi chú"),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_game_url)
                        .desired_width(f32::INFINITY)
                        .hint_text("Địa chỉ web https://..."),
                );
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Thêm trò chơi").color(Color32::WHITE)).fill(ACCENT))
                        .clicked()
                        && !state.new_game_name.trim().is_empty()
                    {
                        state.custom_games.push(CustomGame {
                            icon: "G".into(),
                            name: state.new_game_name.trim().into(),
                            note: state.new_game_note.trim().into(),
                            url: state.new_game_url.trim().into(),
                        });
                        state.new_game_name.clear();
                        state.new_game_note.clear();
                        state.new_game_url.clear();
                        state.mark_dirty();
                        state.toast("Đã lưu trò chơi vào thư viện.", false);
                    }
                    if ui
                        .add(egui::Button::new(RichText::new("■ Đóng trò chơi trên máy HS").color(DANGER)))
                        .clicked()
                    {
                        stop_all_student_games(state);
                    }
                });
            });
        });
    });
}

/// Vẽ một khối núi 3D Low-Poly (mặt trái đón nắng + mặt phải đổ bóng + chóp tuyết 3D).
fn paint_3d_mountain_peak(
    p: &egui::Painter,
    peak: Pos2,
    left_base: Pos2,
    mid_base: Pos2,
    right_base: Pos2,
    lit_col: Color32,
    dark_col: Color32,
    with_snow: bool,
) {
    p.add(egui::Shape::convex_polygon(
        vec![peak, mid_base, left_base],
        lit_col,
        Stroke::NONE,
    ));
    p.add(egui::Shape::convex_polygon(
        vec![peak, right_base, mid_base],
        dark_col,
        Stroke::NONE,
    ));
    if with_snow {
        let lerp_pt = |a: Pos2, b: Pos2, t: f32| Pos2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let s_left = lerp_pt(peak, left_base, 0.28);
        let s_mid = lerp_pt(peak, mid_base, 0.32);
        let s_right = lerp_pt(peak, right_base, 0.27);
        p.add(egui::Shape::convex_polygon(
            vec![peak, s_mid, s_left],
            Color32::from_rgb(0xF8, 0xFA, 0xFC),
            Stroke::NONE,
        ));
        p.add(egui::Shape::convex_polygon(
            vec![peak, s_right, s_mid],
            Color32::from_rgb(0xCB, 0xD5, 0xE1),
            Stroke::NONE,
        ));
    }
}

/// Vẽ mô hình Siêu xe đua 3D phối cảnh Isometric trên đường đua của Giáo viên.
fn paint_3d_isometric_car(
    p: &egui::Painter,
    center: Pos2,
    col: Color32,
    moving: bool,
    clock: f64,
) {
    let dark_side = Color32::from_rgb(
        (col.r() as u16 * 62 / 100) as u8,
        (col.g() as u16 * 62 / 100) as u8,
        (col.b() as u16 * 62 / 100) as u8,
    );
    let bob = if moving { ((clock * 18.0).sin() as f32) * 1.2 } else { 0.0 };
    let c = Pos2::new(center.x, center.y + bob);

    // Bóng đổ gầm xe 3D
    p.rect_filled(
        Rect::from_center_size(Pos2::new(c.x + 2.0, c.y + 8.0), Vec2::new(48.0, 11.0)),
        5.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 125),
    );

    // Lửa Nitro 3D phía đuôi xe khi đang bứt tốc
    if moving {
        let fl = 12.0 + ((clock * 32.0).sin().abs() as f32) * 9.0;
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(c.x - 23.0, c.y - 2.0),
                Pos2::new(c.x - 23.0, c.y + 5.0),
                Pos2::new(c.x - 23.0 - fl, c.y + 1.5),
            ],
            Color32::from_rgb(0x38, 0xBD, 0xF8),
            Stroke::NONE,
        ));
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(c.x - 23.0, c.y - 0.5),
                Pos2::new(c.x - 23.0, c.y + 3.5),
                Pos2::new(c.x - 23.0 - fl * 0.55, c.y + 1.5),
            ],
            Color32::from_rgb(0xFE, 0xF0, 0x8A),
            Stroke::NONE,
        ));
    }

    // Thành hông xe 3D (chiều dày khối hộp)
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 22.0, c.y - 1.0),
            Pos2::new(c.x + 22.0, c.y - 1.0),
            Pos2::new(c.x + 24.0, c.y + 6.5),
            Pos2::new(c.x - 22.0, c.y + 6.5),
        ],
        dark_side,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
    ));

    // Nắp ca-pô & mui xe 3D nghiêng phối cảnh
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 19.0, c.y - 8.5),
            Pos2::new(c.x + 17.0, c.y - 8.5),
            Pos2::new(c.x + 22.0, c.y - 1.0),
            Pos2::new(c.x - 22.0, c.y - 1.0),
        ],
        col,
        Stroke::new(1.0_f32, Color32::WHITE),
    ));

    // Cabin kính chắn gió 3D
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(c.x - 8.0, c.y - 13.5),
            Pos2::new(c.x + 7.0, c.y - 13.5),
            Pos2::new(c.x + 13.0, c.y - 7.5),
            Pos2::new(c.x - 11.0, c.y - 7.5),
        ],
        Color32::from_rgb(0x7D, 0xD3, 0xFC),
        Stroke::new(1.0_f32, Color32::WHITE),
    ));

    // Cánh gió sau Carbon 3D
    p.rect_filled(
        Rect::from_min_size(Pos2::new(c.x - 23.0, c.y - 13.0), Vec2::new(6.0, 5.0)),
        1.0,
        Color32::from_rgb(0x1E, 0x29, 0x3B),
    );

    // Bánh xe 3D trước & sau
    p.circle_filled(Pos2::new(c.x - 13.0, c.y + 6.5), 4.8, Color32::from_rgb(0x0F, 0x17, 0x2A));
    p.circle_filled(Pos2::new(c.x - 13.0, c.y + 6.5), 2.0, Color32::from_rgb(0xCB, 0xD5, 0xE1));
    p.circle_filled(Pos2::new(c.x + 13.0, c.y + 6.5), 4.8, Color32::from_rgb(0x0F, 0x17, 0x2A));
    p.circle_filled(Pos2::new(c.x + 13.0, c.y + 6.5), 2.0, Color32::from_rgb(0xCB, 0xD5, 0xE1));
}

fn draw_puzzle_game(ui: &mut Ui, state: &mut AppState) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    let real_online_cnt = state.stations.iter().filter(|s| s.online && s.is_real_lan).count();
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button("← Quay lại Kho trò chơi").clicked() {
                state.active_game = ActiveGame::Catalog;
            }
            ui.label(
                RichText::new(format!("🧩 LẬT MẢNH GHÉP KHỐI NỔI 3D — {}", state.puzzle.topic))
                    .size(16.0)
                    .strong()
                    .color(PURPLE),
            );
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(if state.show_puzzle_editor {
                            "🔼 Thu gọn Sửa mảnh ghép & Từ khóa"
                        } else {
                            "📝 Sửa câu hỏi mảnh ghép & Từ khóa bí mật"
                        })
                        .color(Color32::WHITE),
                    )
                    .fill(BLUE2),
                )
                .clicked()
            {
                state.show_puzzle_editor = !state.show_puzzle_editor;
            }
            if ui.button("🔄 Đặt lại ván mới").clicked() {
                for t in &mut state.puzzle.tiles {
                    t.opened = false;
                    t.wrong = false;
                }
                state.puzzle.teams.clear();
                state.puzzle.solved = false;
                state.puzzle.active_tile = None;
                state.puzzle.last_feedback =
                    "Đã đặt lại bảng mảnh ghép 3D! Bấm vào một khối 3D để phát câu hỏi xuống toàn bộ máy học sinh.".into();
                let online_ids = real_online_station_ids(state);
                if !online_ids.is_empty() {
                    state.dispatch_cmd(online_ids, ToAgent::QuizEnd);
                }
            }
            ui.label(
                RichText::new(format!("🟢 {real_online_cnt} máy học sinh trực tuyến"))
                    .strong()
                    .color(if real_online_cnt > 0 { OK } else { DANGER }),
            );
        });
        ui.add_space(6.0);

        draw_legacy_game_agent_banner(ui, state);
        draw_game_class_and_grade_bar(ui, state);

        if state.show_puzzle_editor {
            card_frame().show(ui, |ui| {
                let mut dirty = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Chủ đề:").strong());
                    if ui.add(egui::TextEdit::singleline(&mut state.puzzle.topic).desired_width(240.0)).changed() {
                        dirty = true;
                    }
                    ui.label(RichText::new("Từ khóa bí mật:").strong().color(PURPLE));
                    if ui.add(egui::TextEdit::singleline(&mut state.puzzle.keyword).desired_width(220.0)).changed() {
                        state.puzzle.keyword = state.puzzle.keyword.to_uppercase();
                        dirty = true;
                    }
                    if ui
                        .add(egui::Button::new(RichText::new("➕ Thêm mảnh ghép").color(Color32::WHITE)).fill(OK))
                        .clicked()
                    {
                        state.puzzle.tiles.push(PuzzleTile {
                            question: format!("Câu hỏi mảnh ghép #{}", state.puzzle.tiles.len() + 1),
                            options: [
                                "Phương án A".into(),
                                "Phương án B".into(),
                                "Phương án C".into(),
                                "Phương án D".into(),
                            ],
                            correct: 0,
                            opened: false,
                            wrong: false,
                        });
                        dirty = true;
                    }
                });
                ui.add_space(6.0);
                let mut del_tile = None;
                let can_delete_tile = state.puzzle.tiles.len() > 1;
                let letters = ["A", "B", "C", "D"];
                egui::ScrollArea::vertical()
                    .id_salt("puzzle_editor_scroll")
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for (ti, tile) in state.puzzle.tiles.iter_mut().enumerate() {
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(0xF8, 0xFA, 0xFC))
                                .stroke(Stroke::new(1.0_f32, LINE))
                                .corner_radius(6.0)
                                .inner_margin(8.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(format!("Mảnh #{}:", ti + 1)).strong().color(BLUE3));
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut tile.question)
                                                    .desired_width(ui.available_width() - 75.0),
                                            )
                                            .changed()
                                        {
                                            dirty = true;
                                        }
                                        if can_delete_tile
                                            && ui.add(egui::Button::new(RichText::new("🗑 Xóa").color(DANGER))).clicked()
                                        {
                                            del_tile = Some(ti);
                                        }
                                    });
                                    ui.columns(4, |cols| {
                                        for oi in 0..4 {
                                            cols[oi].horizontal(|ui| {
                                                if ui
                                                    .radio_value(
                                                        &mut tile.correct,
                                                        oi,
                                                        RichText::new(letters[oi]).strong().color(QUIZ_OPT_COLORS[oi]),
                                                    )
                                                    .changed()
                                                {
                                                    dirty = true;
                                                }
                                                if ui
                                                    .add(
                                                        egui::TextEdit::singleline(&mut tile.options[oi])
                                                            .desired_width(f32::INFINITY),
                                                    )
                                                    .changed()
                                                {
                                                    dirty = true;
                                                }
                                            });
                                        }
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
                if let Some(idx) = del_tile {
                    state.puzzle.tiles.remove(idx);
                    dirty = true;
                }
                if dirty {
                    state.save_working_game_to_active_bank();
                    state.dirty_save = true;
                }
            });
            ui.add_space(8.0);
        }

        ui.columns(2, |cols| {
            // Left: 3D Extruded Cube Vault Board
            egui::Frame::NONE
                .fill(Color32::from_rgb(0x0F, 0x17, 0x2A))
                .stroke(Stroke::new(1.5_f32, Color32::from_rgb(0x38, 0xBD, 0xF8)))
                .corner_radius(12.0)
                .inner_margin(16.0)
                .show(&mut cols[0], |ui| {
                    if state.puzzle.solved {
                        let (vault_rc, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 250.0), egui::Sense::hover());
                        let p = ui.painter_at(vault_rc);
                        p.rect_filled(vault_rc, 10.0, Color32::from_rgb(0x1E, 0x1B, 0x4B));
                        // Các tia sáng sân khấu 3D xoay nhẹ
                        for r in 0..8 {
                            let ang = state.sim_clock * 0.7 + (r as f64) * std::f64::consts::PI / 4.0;
                            let dx = (ang.cos() as f32) * 240.0;
                            let dy = (ang.sin() as f32) * 140.0;
                            p.line_segment(
                                [vault_rc.center(), Pos2::new(vault_rc.center().x + dx, vault_rc.center().y + dy)],
                                Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(250, 204, 21, 55)),
                            );
                        }
                        let box3d = Rect::from_center_size(vault_rc.center(), Vec2::new(vault_rc.width() - 56.0, 110.0));
                        p.rect_filled(box3d.translate(Vec2::new(6.0, 8.0)), 10.0, Color32::from_rgb(0x78, 0x35, 0x0F));
                        p.rect_filled(box3d, 10.0, Color32::from_rgb(0xD9, 0x77, 0x06));
                        p.rect_stroke(box3d, 10.0, Stroke::new(2.5_f32, Color32::WHITE), StrokeKind::Inside);
                        p.text(
                            Pos2::new(box3d.center().x, box3d.min.y + 26.0),
                            Align2::CENTER_CENTER,
                            "🏆 KHO BÁU TỪ KHÓA 3D ĐÃ MỞ!",
                            FontId::proportional(14.5),
                            Color32::from_rgb(0xFE, 0xF0, 0x8A),
                        );
                        p.text(
                            Pos2::new(box3d.center().x, box3d.center().y + 16.0),
                            Align2::CENTER_CENTER,
                            &state.puzzle.keyword,
                            FontId::proportional(30.0),
                            Color32::WHITE,
                        );
                    } else {
                        let mut clicked_tile: Option<usize> = None;
                        let n_tiles = state.puzzle.tiles.len();
                        let grid_cols = 3usize;
                        let rows = (n_tiles + grid_cols - 1) / grid_cols;
                        let avail_w = ui.available_width();
                        let cell_w = ((avail_w - 36.0) / 3.0).max(105.0);
                        let cell_h = 98.0;
                        let board_h = (rows.max(1) as f32) * (cell_h + 14.0) + 12.0;
                        let (board_rc, _) = ui.allocate_exact_size(Vec2::new(avail_w, board_h), egui::Sense::hover());
                        let p = ui.painter_at(board_rc);

                        // Nền khoang bí mật 3D ẩn phía sau các mảnh ghép
                        p.rect_filled(board_rc, 8.0, Color32::from_rgb(0x17, 0x25, 0x54));

                        for i in 0..n_tiles {
                            let r = i / grid_cols;
                            let c = i % grid_cols;
                            let x = board_rc.min.x + 8.0 + (c as f32) * (cell_w + 10.0);
                            let y = board_rc.min.y + 8.0 + (r as f32) * (cell_h + 12.0);
                            let slot_rc = Rect::from_min_size(Pos2::new(x, y), Vec2::new(cell_w, cell_h));
                            let resp = ui.interact(slot_rc, egui::Id::new(("pz3d_tile", i)), egui::Sense::click());

                            let t = &state.puzzle.tiles[i];
                            let is_active = state.puzzle.active_tile == Some(i);

                            if t.opened {
                                // Ô đã lật mở: Lộ khoang pha lê 3D phát sáng bên dưới
                                p.rect_filled(slot_rc, 6.0, Color32::from_rgb(0x06, 0x4E, 0x3B));
                                p.rect_stroke(slot_rc, 6.0, Stroke::new(2.0_f32, OK), StrokeKind::Inside);
                                p.text(
                                    slot_rc.center() - Vec2::new(0.0, 10.0),
                                    Align2::CENTER_CENTER,
                                    format!("✔ MẢNH #{}", i + 1),
                                    FontId::proportional(13.5),
                                    Color32::from_rgb(0xA7, 0xF3, 0xD0),
                                );
                                let hint_ch = state
                                    .puzzle
                                    .keyword
                                    .chars()
                                    .nth(i % state.puzzle.keyword.chars().count().max(1))
                                    .unwrap_or('★');
                                p.text(
                                    slot_rc.center() + Vec2::new(0.0, 14.0),
                                    Align2::CENTER_CENTER,
                                    format!("Gợi ý: '{hint_ch}'"),
                                    FontId::proportional(14.0),
                                    AMBER,
                                );
                            } else {
                                // Khối hộp 3D nổi có vách nghiêng phải + vách đáy + độ nẩy khi rê chuột
                                let lift = if resp.hovered() { -4.0 } else { 0.0 };
                                let depth = 8.0;
                                let face = Rect::from_min_size(
                                    Pos2::new(slot_rc.min.x, slot_rc.min.y + lift),
                                    Vec2::new(cell_w - depth, cell_h - depth),
                                );
                                let (top_col, right_col, bot_col) = if is_active {
                                    (
                                        Color32::from_rgb(0xF5, 0x9E, 0x0B),
                                        Color32::from_rgb(0xB4, 0x53, 0x09),
                                        Color32::from_rgb(0x78, 0x35, 0x0F),
                                    )
                                } else {
                                    let palette = [
                                        (Color32::from_rgb(0x25, 0x63, 0xEB), Color32::from_rgb(0x1D, 0x4E, 0xD8), Color32::from_rgb(0x1E, 0x3A, 0x8A)),
                                        (Color32::from_rgb(0x7C, 0x3A, 0xED), Color32::from_rgb(0x6D, 0x28, 0xD9), Color32::from_rgb(0x4C, 0x1D, 0x95)),
                                        (Color32::from_rgb(0x08, 0x91, 0xB2), Color32::from_rgb(0x0E, 0x74, 0x90), Color32::from_rgb(0x16, 0x4E, 0x63)),
                                    ];
                                    palette[i % palette.len()]
                                };

                                // Vách hông phải 3D
                                p.add(egui::Shape::convex_polygon(
                                    vec![
                                        Pos2::new(face.max.x, face.min.y),
                                        Pos2::new(face.max.x + depth, face.min.y + depth),
                                        Pos2::new(face.max.x + depth, face.max.y + depth),
                                        Pos2::new(face.max.x, face.max.y),
                                    ],
                                    right_col,
                                    Stroke::NONE,
                                ));
                                // Vách đáy 3D
                                p.add(egui::Shape::convex_polygon(
                                    vec![
                                        Pos2::new(face.min.x, face.max.y),
                                        Pos2::new(face.max.x, face.max.y),
                                        Pos2::new(face.max.x + depth, face.max.y + depth),
                                        Pos2::new(face.min.x + depth, face.max.y + depth),
                                    ],
                                    bot_col,
                                    Stroke::NONE,
                                ));
                                // Mặt đỉnh khối 3D
                                p.rect_filled(face, 4.0, top_col);
                                p.rect_filled(
                                    Rect::from_min_size(face.min + Vec2::new(3.0, 3.0), Vec2::new(face.width() - 6.0, 16.0)),
                                    3.0,
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 42),
                                );
                                p.rect_stroke(
                                    face,
                                    4.0,
                                    Stroke::new(if resp.hovered() || is_active { 2.2_f32 } else { 1.0_f32 }, Color32::WHITE),
                                    StrokeKind::Inside,
                                );

                                if is_active {
                                    p.text(
                                        face.center(),
                                        Align2::CENTER_CENTER,
                                        format!("MẢNH #{}\n📡 ĐANG PHÁT", i + 1),
                                        FontId::proportional(13.5),
                                        Color32::WHITE,
                                    );
                                } else {
                                    p.text(
                                        face.center(),
                                        Align2::CENTER_CENTER,
                                        format!("{}", i + 1),
                                        FontId::proportional(28.0),
                                        Color32::WHITE,
                                    );
                                }

                                if resp.clicked() {
                                    clicked_tile = Some(i);
                                }
                            }
                        }

                        if let Some(ti) = clicked_tile {
                            state.puzzle.active_tile = Some(ti);
                            let q = state.puzzle.tiles[ti].clone();
                            let online_ids = real_online_station_ids(state);
                            if online_ids.is_empty() {
                                state.puzzle.last_feedback = format!(
                                    "Đã chọn Khối 3D #{} (chưa có máy HS trực tuyến — GV có thể bấm mở bên phải).",
                                    ti + 1
                                );
                            } else {
                                let cnt = online_ids.len();
                                state.dispatch_cmd(
                                    online_ids,
                                    ToAgent::QuizQuestion {
                                        question_idx: 30_000 + ti,
                                        text: format!("[Lật mảnh ghép 3D #{}] {}", ti + 1, q.question),
                                        options: q.options,
                                        time_limit_s: 30,
                                    },
                                );
                                state.puzzle.last_feedback = format!(
                                    "📡 Đã phát hộp câu hỏi 3D Mảnh #{} xuống {cnt} máy học sinh! Máy trả lời ĐÚNG nhanh nhất sẽ tự động lật mảnh (+10đ)!",
                                    ti + 1
                                );
                            }
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new(&state.puzzle.last_feedback).color(Color32::from_rgb(0xFD, 0xE0, 0x47)));
                });

            // Right: Active question + Real student scores + Keyword guess
            card_frame().show(&mut cols[1], |ui| {
                ui.label(RichText::new("Bảng điểm học sinh thật (tự động cộng +10đ khi lật mảnh)").strong().color(BLUE3));
                if state.puzzle.teams.is_empty() {
                    ui.label(
                        RichText::new("Chưa có máy học sinh nào ghi điểm — bấm một khối 3D bên trái để phát câu hỏi xuống máy trạm!")
                            .size(12.0)
                            .color(MUTED),
                    );
                } else {
                    let mut sorted_scores = state.puzzle.teams.clone();
                    sorted_scores.sort_by(|a, b| b.1.cmp(&a.1));
                    for (rank, (name, sc)) in sorted_scores.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("#{} {name}", rank + 1)).strong().color(if rank == 0 { PURPLE } else { INK }));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(format!("{sc} điểm")).strong().color(OK));
                            });
                        });
                    }
                }
                ui.separator();

                if let Some(ti) = state.puzzle.active_tile {
                    if let Some(q) = state.puzzle.tiles.get(ti).cloned() {
                        ui.label(RichText::new(format!("Đang chiếu 3D trên máy HS — Mảnh #{}: {}", ti + 1, q.question)).strong().size(14.5));
                        ui.add_space(6.0);
                        for (oi, opt) in q.options.iter().enumerate() {
                            egui::Frame::NONE
                                .fill(QUIZ_OPT_COLORS[oi])
                                .corner_radius(5.0)
                                .inner_margin(8.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("{}. {}", ["A", "B", "C", "D"][oi], opt))
                                            .strong()
                                            .color(Color32::WHITE),
                                    );
                                });
                            ui.add_space(4.0);
                        }
                        ui.horizontal(|ui| {
                            if ui.button("✔ Lật mở khối 3D này (GV xác nhận)").clicked() {
                                if let Some(tile) = state.puzzle.tiles.get_mut(ti) {
                                    tile.opened = true;
                                }
                                state.puzzle.active_tile = None;
                                let online_ids = real_online_station_ids(state);
                                if !online_ids.is_empty() {
                                    state.dispatch_cmd(online_ids, ToAgent::QuizEnd);
                                }
                            }
                            if ui.button("Đóng câu hỏi trên máy HS").clicked() {
                                state.puzzle.active_tile = None;
                                let online_ids = real_online_station_ids(state);
                                if !online_ids.is_empty() {
                                    state.dispatch_cmd(online_ids, ToAgent::QuizEnd);
                                }
                            }
                        });
                    }
                } else {
                    ui.label(RichText::new("👉 Bấm vào một khối số 3D bên trái để mở hộp câu hỏi 3D trên tất cả máy học sinh.").color(MUTED));
                }

                ui.separator();
                ui.label(RichText::new("Kiểm tra đoán Từ khóa bí mật (+10 × số mảnh còn úp, tối thiểu +20đ):").size(12.0).strong());
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut state.puzzle.keyword_input).hint_text("Nhập từ khóa học sinh đoán..."));
                    if ui.add(egui::Button::new(RichText::new("Giải mã kho báu 3D").color(Color32::WHITE)).fill(OK)).clicked() {
                        let guess = state.puzzle.keyword_input.trim().to_uppercase();
                        let closed = state.puzzle.tiles.iter().filter(|t| !t.opened).count() as i32;
                        if !guess.is_empty() && guess == state.puzzle.keyword.trim().to_uppercase() {
                            let bonus = (closed * 10).max(20);
                            state.puzzle.solved = true;
                            for t in &mut state.puzzle.tiles {
                                t.opened = true;
                            }
                            state.puzzle.last_feedback = format!("🎉 CHÍNH XÁC! Từ khóa là '{}' (+{bonus} điểm thưởng)!", state.puzzle.keyword);
                        } else {
                            state.puzzle.last_feedback = "Chưa đúng từ khóa bí mật! Hãy lật thêm mảnh ghép gợi ý.".into();
                        }
                        state.puzzle.keyword_input.clear();
                    }
                });
            });
        });
    });
}

fn draw_race_game(ui: &mut Ui, state: &mut AppState) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    let real_online_cnt = state.stations.iter().filter(|s| s.online && s.is_real_lan).count();
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button("← Quay lại Kho trò chơi").clicked() {
                state.active_game = ActiveGame::Catalog;
            }
            ui.label(
                RichText::new("🏎 ĐUA XE KIẾN THỨC 3D — TRỰC TIẾP TRÊN MÀN HÌNH HỌC SINH")
                    .size(16.0)
                    .strong()
                    .color(PURPLE),
            );
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!(
                            "🏁 PHÁT ĐƯỜNG ĐUA 3D LÊN {real_online_cnt} MÁY HỌC SINH & XUẤT PHÁT"
                        ))
                        .strong()
                        .color(Color32::WHITE),
                    )
                    .fill(OK),
                )
                .clicked()
            {
                start_interactive_game_on_stations(state, "race");
            }
            if state.race.running
                && ui
                    .add(egui::Button::new(RichText::new("■ Kết thúc & Đóng trên máy HS").color(Color32::WHITE)).fill(DANGER))
                    .clicked()
            {
                stop_all_student_games(state);
            }
        });
        ui.label(
            RichText::new(
                "Đồ họa 3D thời gian thực: Trên máy học sinh hiển thị góc nhìn 3D sau đuôi xe đua với cổng Laser & lửa Nitro; học sinh PHẢI trả lời ĐÚNG câu hỏi tại cổng thì xe mới mở cổng vượt lên!",
            )
            .size(12.0)
            .color(MUTED),
        );
        ui.add_space(6.0);

        draw_legacy_game_agent_banner(ui, state);
        draw_game_question_editor(ui, state);

        if state.race.racers.is_empty() {
            card_frame().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(format!(
                            "Đang có {real_online_cnt} máy học sinh thật trực tuyến và {} cổng câu hỏi 3D.",
                            state.game_questions.len()
                        ))
                        .size(15.0)
                        .strong()
                        .color(BLUE3),
                    );
                    ui.label(
                        RichText::new(
                            "Bấm nút '🏁 PHÁT ĐƯỜNG ĐUA 3D LÊN MÁY HỌC SINH & XUẤT PHÁT' để mở đường đua 3D 60 FPS đồng loạt trên màn hình các máy học sinh.",
                        )
                        .color(MUTED),
                    );
                    ui.add_space(18.0);
                });
            });
            return;
        }

        // Thanh thống kê chặng đua & Xuất điểm
        let finished_cnt = state.race.racers.iter().filter(|r| r.finished_rank.is_some()).count();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "⏱ Thời gian đua: {:.1}s  |  Tay đua thật: {} máy  |  Đã cán đích: {finished_cnt}/{}",
                    state.race.elapsed,
                    state.race.racers.len(),
                    state.race.racers.len()
                ))
                .strong()
                .color(BLUE3),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("📤 Xuất bảng xếp hạng CSV").clicked() {
                    let mut sorted = state.race.racers.clone();
                    sorted.sort_by(|a, b| {
                        a.finished_rank
                            .unwrap_or(9999)
                            .cmp(&b.finished_rank.unwrap_or(9999))
                            .then_with(|| b.correct.cmp(&a.correct))
                            .then_with(|| a.wrong_attempts.cmp(&b.wrong_attempts))
                    });
                    let rows: Vec<Vec<String>> = sorted
                        .iter()
                        .enumerate()
                        .map(|(idx, r)| {
                            vec![
                                r.finished_rank.map(|rk| format!("Hạng {rk}")).unwrap_or_else(|| format!("#{}", idx + 1)),
                                r.name.clone(),
                                format!("{}/{}", r.correct, state.race.gates),
                                format!("{}", r.wrong_attempts),
                                format!("{:.1}s", r.elapsed_s),
                                r.status.clone(),
                            ]
                        })
                        .collect();
                    match persistence::export_csv(
                        "ket_qua_dua_xe_3d.csv",
                        &["Xếp hạng", "Học sinh / Máy", "Số cổng vượt", "Số lần chọn sai", "Thời gian", "Trạng thái"],
                        &rows,
                    ) {
                        Ok(p) => {
                            persistence::open_in_explorer(p.parent().unwrap_or(&p));
                            state.toast(format!("Đã xuất kết quả đua xe 3D ra: {}", p.display()), false);
                        }
                        Err(e) => state.toast(format!("Lỗi xuất CSV: {e}"), true),
                    }
                }
                if ui
                    .button("💾 Ghi điểm quy đổi (thang 10) vào Sổ điểm lớp")
                    .clicked()
                {
                    let gates = state.race.gates.max(1) as f32;
                    let mut recorded = 0usize;
                    let racers_snap = state.race.racers.clone();
                    if let Some(cls) = state.classes.get_mut(state.active_class_idx) {
                        for r in &racers_snap {
                            let stu_opt = cls
                                .students
                                .iter()
                                .position(|st| r.name.to_lowercase().contains(&st.name.to_lowercase()));
                            if let Some(si) = stu_opt {
                                let raw_10 = ((r.correct as f32 / gates) * 10.0 * 10.0).round() / 10.0;
                                cls.record_quick_score(si, raw_10);
                                recorded += 1;
                            }
                        }
                    }
                    if recorded > 0 {
                        state.mark_dirty();
                        state.toast(format!("Đã ghi điểm đua xe 3D vào Sổ điểm cho {recorded} học sinh!"), false);
                    } else {
                        state.toast("Không tìm thấy tên học sinh trùng khớp trong Sổ điểm lớp hiện tại.", true);
                    }
                }
            });
        });
        ui.add_space(6.0);

        // ================= SÂN VẬN ĐỘNG ĐƯỜNG ĐUA 3D PHỐI CẢNH TOÀN PHÒNG =================
        let n_lanes = state.race.racers.len().max(1);
        let sky_h = 92.0;
        let lane_h_near = 34.0;
        let scene_h = (sky_h + (n_lanes as f32) * lane_h_near + 52.0).max(290.0);
        let avail_w = ui.available_width().max(640.0);
        let (scene_rc, _) = ui.allocate_exact_size(Vec2::new(avail_w, scene_h), egui::Sense::hover());
        let p = ui.painter_at(scene_rc);

        // 1. Bầu trời hoàng hôn 3D + Núi Low-Poly 3D + Mặt trời
        let horizon_y = scene_rc.min.y + sky_h;
        p.rect_filled(
            Rect::from_min_max(scene_rc.min, Pos2::new(scene_rc.max.x, horizon_y)),
            8.0,
            Color32::from_rgb(0x0F, 0x17, 0x2A),
        );
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(scene_rc.min.x, horizon_y - 34.0),
                Pos2::new(scene_rc.max.x, horizon_y),
            ),
            0.0,
            Color32::from_rgb(0x7C, 0x2D, 0x12),
        );
        p.circle_filled(
            Pos2::new(scene_rc.max.x - 130.0, horizon_y - 26.0),
            26.0,
            Color32::from_rgb(0xFD, 0xE0, 0x47),
        );
        for m in 0..5 {
            let mx = scene_rc.min.x + 80.0 + (m as f32) * (avail_w / 5.0);
            paint_3d_mountain_peak(
                &p,
                Pos2::new(mx, horizon_y - 44.0 - ((m % 2) as f32) * 16.0),
                Pos2::new(mx - 95.0, horizon_y),
                Pos2::new(mx + 10.0, horizon_y),
                Pos2::new(mx + 105.0, horizon_y),
                Color32::from_rgb(0x33, 0x41, 0x55),
                Color32::from_rgb(0x1E, 0x29, 0x3B),
                false,
            );
        }

        // Thảm cỏ sân vận động 3D
        p.rect_filled(
            Rect::from_min_max(Pos2::new(scene_rc.min.x, horizon_y), scene_rc.max),
            4.0,
            Color32::from_rgb(0x14, 0x53, 0x2D),
        );

        // 2. Mặt đường đua hình thang nghiêng phối cảnh 3D (Isometric Perspective Track)
        let slant = 56.0; // Độ nghiêng chiều sâu 3D từ làn xa (trên) xuống làn gần (dưới)
        let track_top_left = Pos2::new(scene_rc.min.x + 195.0 + slant, horizon_y + 18.0);
        let track_top_right = Pos2::new(scene_rc.max.x - 28.0, horizon_y + 18.0);
        let track_bot_left = Pos2::new(scene_rc.min.x + 195.0, scene_rc.max.y - 18.0);
        let track_bot_right = Pos2::new(scene_rc.max.x - 28.0 - slant * 0.45, scene_rc.max.y - 18.0);

        // Thành dày 3D dưới đáy mặt đường nhựa
        p.add(egui::Shape::convex_polygon(
            vec![
                track_bot_left,
                track_bot_right,
                track_bot_right + Vec2::new(0.0, 9.0),
                track_bot_left + Vec2::new(0.0, 9.0),
            ],
            Color32::from_rgb(0x0F, 0x17, 0x2A),
            Stroke::NONE,
        ));

        // Mặt nhựa đường 3D
        p.add(egui::Shape::convex_polygon(
            vec![track_top_left, track_top_right, track_bot_right, track_bot_left],
            Color32::from_rgb(0x33, 0x41, 0x55),
            Stroke::new(2.5_f32, Color32::from_rgb(0x22, 0xC5, 0x5E)),
        ));

        let lerp2 = |a: Pos2, b: Pos2, t: f32| Pos2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);

        // Các đường phân làn 3D
        for li in 1..n_lanes {
            let v = li as f32 / n_lanes as f32;
            let l_pt = lerp2(track_top_left, track_bot_left, v);
            let r_pt = lerp2(track_top_right, track_bot_right, v);
            p.line_segment(
                [l_pt, r_pt],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
            );
        }

        // Cổng câu hỏi 3D dựng đứng bắc ngang đường đua
        let gates = state.race.gates.max(1);
        for g in 1..=gates {
            let u = 0.08 + 0.82 * (g as f32 / (gates + 1) as f32);
            let top_g = lerp2(track_top_left, track_top_right, u);
            let bot_g = lerp2(track_bot_left, track_bot_right, u);
            p.line_segment(
                [top_g, bot_g],
                Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(192, 132, 252, 165)),
            );
            // Trụ & bảng cổng 3D nhô cao phía trên làn đầu
            let arch_top = Pos2::new(top_g.x, top_g.y - 20.0);
            p.line_segment([top_g, arch_top], Stroke::new(3.0_f32, PURPLE));
            let tag_rc = Rect::from_center_size(Pos2::new(arch_top.x, arch_top.y - 6.0), Vec2::new(36.0, 15.0));
            p.rect_filled(tag_rc, 3.0, PURPLE);
            p.text(tag_rc.center(), Align2::CENTER_CENTER, format!("C{g}"), FontId::proportional(10.0), Color32::WHITE);
        }

        // Dải cờ đích Caro 3D nghiêng theo chiều sâu
        let fin_top = lerp2(track_top_left, track_top_right, 0.96);
        let fin_bot = lerp2(track_bot_left, track_bot_right, 0.96);
        p.line_segment([fin_top, fin_bot], Stroke::new(6.0_f32, Color32::WHITE));
        p.line_segment([fin_top + Vec2::new(5.0, 0.0), fin_bot + Vec2::new(5.0, 0.0)], Stroke::new(4.0_f32, INK));

        // 3. Vẽ từng Siêu xe 3D của máy học sinh thật từ làn xa (trên) tới làn gần (dưới)
        for (i, r) in state.race.racers.iter().enumerate() {
            let v = (i as f32 + 0.5) / (n_lanes as f32);
            let lane_start = lerp2(track_top_left, track_bot_left, v);
            let lane_end = lerp2(track_top_right, track_bot_right, v);

            // Thẻ tên máy học sinh bên trái làn đua
            let label_rc = Rect::from_min_size(
                Pos2::new(scene_rc.min.x + 8.0, lane_start.y - 13.0),
                Vec2::new(lane_start.x - scene_rc.min.x - 16.0, 26.0),
            );
            p.rect_filled(label_rc, 5.0, Color32::from_rgba_unmultiplied(15, 23, 42, 215));
            let short_nm: String = r.name.chars().take(24).collect();
            let badge_txt = if let Some(rk) = r.finished_rank {
                format!("🏆#{rk} {short_nm}")
            } else {
                format!("{short_nm} ({}/{gates})", r.correct)
            };
            p.text(
                Pos2::new(label_rc.min.x + 8.0, label_rc.center().y),
                Align2::LEFT_CENTER,
                badge_txt,
                FontId::proportional(11.5),
                if r.finished_rank.is_some() { AMBER } else { Color32::WHITE },
            );

            // Vệt sáng đường chạy 3D
            let u_car = 0.04 + 0.92 * (r.progress.clamp(0.0, 100.0) / 100.0);
            let car_pos = lerp2(lane_start, lane_end, u_car);
            let car_col = SHIRTS[(r.color_idx + i) % SHIRTS.len()];
            p.line_segment(
                [lane_start, car_pos],
                Stroke::new(5.0_f32, Color32::from_rgba_unmultiplied(car_col.r(), car_col.g(), car_col.b(), 120)),
            );

            let is_moving = state.race.running && r.finished_rank.is_none();
            paint_3d_isometric_car(&p, car_pos, car_col, is_moving, state.sim_clock + i as f64);
        }
    });
}

fn draw_golden_bell(ui: &mut Ui, state: &mut AppState) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(40));
    let modes = [("20 giây / câu", 20.0), ("30 giây / câu", 30.0), ("45 giây / câu", 45.0), ("60 giây / câu", 60.0)];
    let real_online_cnt = state.stations.iter().filter(|s| s.online && s.is_real_lan).count();
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button("← Quay lại Kho trò chơi").clicked() {
                state.active_game = ActiveGame::Catalog;
            }
            ui.label(RichText::new("🔔 SÀN ĐẤU RUNG CHUÔNG VÀNG 3D — MÁY HỌC SINH THẬT").size(16.0).strong().color(AMBER));
            for (mi, (label, secs)) in modes.iter().enumerate() {
                if ui.selectable_label(state.golden_bell.mode == mi, *label).clicked() {
                    state.golden_bell.mode = mi;
                    if !state.golden_bell.question_active {
                        state.golden_bell.time_left = *secs;
                    }
                }
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("⟳ Nạp sàn đấu từ {real_online_cnt} máy thật trực tuyến"))
                            .color(Color32::WHITE),
                    )
                    .fill(BLUE2),
                )
                .clicked()
            {
                sync_golden_bell_from_real_stations(state);
                state.toast(
                    format!("Đã khởi tạo sàn đấu 3D Rung chuông vàng với {} máy học sinh thật!", state.golden_bell.survivors.len()),
                    false,
                );
            }
        });
        ui.add_space(6.0);

        draw_legacy_game_agent_banner(ui, state);
        draw_game_question_editor(ui, state);

        if state.golden_bell.survivors.is_empty() && real_online_cnt > 0 {
            sync_golden_bell_from_real_stations(state);
        }

        card_frame().show(ui, |ui| {
            let alive_cnt = state.golden_bell.survivors.iter().filter(|s| s.alive).count();
            let answered_cnt = state
                .golden_bell
                .survivors
                .iter()
                .filter(|s| s.alive && s.last_answer.is_some())
                .count();
            let total_q = state.game_questions.len();
            if state.golden_bell.question_idx >= total_q && total_q > 0 {
                state.golden_bell.question_idx = 0;
            }

            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Trên sàn đấu 3D: {alive_cnt} / {} thí sinh  |  Đã chọn đáp án: {answered_cnt}/{alive_cnt}",
                        state.golden_bell.survivors.len()
                    ))
                    .size(15.0)
                    .strong()
                    .color(BLUE3),
                );
                if state.golden_bell.question_active {
                    ui.label(
                        RichText::new(format!("⏱ Còn {:.0}s", state.golden_bell.time_left.max(0.0)))
                            .size(18.0)
                            .strong()
                            .color(DANGER),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("🛟 Cứu trợ tất cả trở lại sàn").clicked() {
                        for s in &mut state.golden_bell.survivors {
                            s.alive = true;
                        }
                        state.toast("Đã cứu trợ toàn bộ thí sinh trở lại sàn đấu 3D!", false);
                    }
                    if state.golden_bell.question_active {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("✔ Chốt đáp án & Loại thí sinh sai").strong().color(Color32::WHITE),
                                )
                                .fill(DANGER),
                            )
                            .clicked()
                        {
                            grade_golden_bell_round(state);
                        }
                    } else if total_q > 0 {
                        if state.golden_bell.revealed && state.golden_bell.question_idx + 1 < total_q {
                            if ui.button("Chuyển sang câu kế tiếp ▶").clicked() {
                                state.golden_bell.question_idx += 1;
                                state.golden_bell.revealed = false;
                            }
                        }
                        let q_num = state.golden_bell.question_idx + 1;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!("🔔 Phát Câu #{q_num}/{total_q} (Hộp 3D) xuống {alive_cnt} máy"))
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(OK),
                            )
                            .clicked()
                        {
                            let secs = modes[state.golden_bell.mode.min(3)].1;
                            let alive_ids: Vec<String> = state
                                .golden_bell
                                .survivors
                                .iter()
                                .filter(|s| s.alive)
                                .map(|s| s.station_id.clone())
                                .collect();
                            if alive_ids.is_empty() {
                                state.toast("Không còn thí sinh nào trên sàn đấu! Hãy bấm 'Cứu trợ tất cả' hoặc nạp lại sàn đấu.", true);
                            } else if let Some(q) = state.game_questions.get(state.golden_bell.question_idx).cloned() {
                                for s in &mut state.golden_bell.survivors {
                                    s.last_answer = None;
                                }
                                state.golden_bell.time_left = secs;
                                state.golden_bell.question_active = true;
                                state.golden_bell.revealed = false;
                                let cnt = alive_ids.len();
                                state.dispatch_cmd(
                                    alive_ids,
                                    ToAgent::QuizQuestion {
                                        question_idx: 20_000 + state.golden_bell.question_idx,
                                        text: format!("[Rung chuông vàng - Câu #{q_num}] {}", q.text),
                                        options: q.options,
                                        time_limit_s: secs as u32,
                                    },
                                );
                                state.toast(format!("Đã phát hộp câu hỏi 3D Câu #{q_num} xuống {cnt} máy thí sinh!"), false);
                            }
                        }
                    }
                });
            });

            if let Some(cur_q) = state.game_questions.get(state.golden_bell.question_idx) {
                ui.add_space(6.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xFF, 0xFB, 0xEB))
                    .stroke(Stroke::new(1.0_f32, AMBER))
                    .corner_radius(6.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Câu #{}: {}",
                                    state.golden_bell.question_idx + 1,
                                    cur_q.text
                                ))
                                .strong(),
                            );
                            if state.golden_bell.revealed {
                                let ans_l = ["A", "B", "C", "D"][cur_q.correct.min(3)];
                                ui.label(
                                    RichText::new(format!(
                                        "  👉 Đáp án đúng: {ans_l}. {}",
                                        cur_q.options[cur_q.correct.min(3)]
                                    ))
                                    .strong()
                                    .color(OK),
                                );
                            }
                        });
                    });
            }

            ui.add_space(8.0);
            if state.golden_bell.survivors.is_empty() {
                ui.label(
                    RichText::new("Chưa có máy học sinh thật nào trực tuyến. Khi máy học sinh kết nối, Sàn đấu 3D sẽ hiện tại đây.")
                        .color(MUTED),
                );
            } else {
                // ================= SÀN ĐẤU TRUYỀN HÌNH 3D RUNG CHUÔNG VÀNG =================
                let total_sv = state.golden_bell.survivors.len();
                let cols_n = 6usize;
                let rows_n = ((total_sv + cols_n - 1) / cols_n).max(1);
                let stage_h = (110.0 + (rows_n as f32) * 62.0).max(270.0);
                let stage_w = ui.available_width().max(620.0);
                let (stage_rc, _) = ui.allocate_exact_size(Vec2::new(stage_w, stage_h), egui::Sense::hover());
                let p = ui.painter_at(stage_rc);

                p.rect_filled(stage_rc, 10.0, Color32::from_rgb(0x0B, 0x11, 0x24));

                // Đèn chiếu sân khấu 3D & Chiếc Chuông Vàng 3D đung đưa ở chính giữa
                let bell_cx = stage_rc.center().x;
                let bell_top = stage_rc.min.y + 14.0;
                let swing = ((state.sim_clock * 3.0).sin() as f32) * 8.0;
                p.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(bell_cx - 18.0, bell_top),
                        Pos2::new(bell_cx + 18.0, bell_top),
                        Pos2::new(stage_rc.max.x - 90.0, stage_rc.max.y),
                        Pos2::new(stage_rc.min.x + 90.0, stage_rc.max.y),
                    ],
                    Color32::from_rgba_unmultiplied(250, 204, 21, 22),
                    Stroke::NONE,
                ));
                // Giá treo chuông & quả chuông vàng 3D
                p.line_segment(
                    [Pos2::new(bell_cx - 38.0, bell_top + 6.0), Pos2::new(bell_cx + 38.0, bell_top + 6.0)],
                    Stroke::new(4.0_f32, AMBER),
                );
                p.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(bell_cx - 12.0 + swing * 0.4, bell_top + 10.0),
                        Pos2::new(bell_cx + 12.0 + swing * 0.4, bell_top + 10.0),
                        Pos2::new(bell_cx + 24.0 + swing, bell_top + 42.0),
                        Pos2::new(bell_cx - 24.0 + swing, bell_top + 42.0),
                    ],
                    Color32::from_rgb(0xFA, 0xCC, 0x15),
                    Stroke::new(1.5_f32, Color32::WHITE),
                ));
                p.circle_filled(Pos2::new(bell_cx + swing * 1.1, bell_top + 45.0), 5.5, Color32::from_rgb(0xFB, 0xBF, 0x24));

                let mut toggle_idx: Option<usize> = None;
                let letters = ["A", "B", "C", "D"];

                for (idx, sv) in state.golden_bell.survivors.iter().enumerate() {
                    let r = idx / cols_n;
                    let c = idx % cols_n;
                    let depth_t0 = r as f32 / (rows_n as f32 + 0.6);
                    let depth_t1 = (r as f32 + 0.78) / (rows_n as f32 + 0.6);

                    // Hệ tọa độ sàn gạch 3D phối cảnh nở rộng dần về phía khán giả
                    let y0 = stage_rc.min.y + 78.0 + depth_t0 * (stage_h - 96.0);
                    let y1 = stage_rc.min.y + 78.0 + depth_t1 * (stage_h - 96.0);
                    let half_w0 = (stage_w * 0.34) + depth_t0 * (stage_w * 0.14);
                    let half_w1 = (stage_w * 0.34) + depth_t1 * (stage_w * 0.14);

                    let u0 = (c as f32 + 0.07) / (cols_n as f32);
                    let u1 = (c as f32 + 0.93) / (cols_n as f32);

                    let p_tl = Pos2::new(bell_cx - half_w0 + (half_w0 * 2.0) * u0, y0);
                    let p_tr = Pos2::new(bell_cx - half_w0 + (half_w0 * 2.0) * u1, y0);
                    let p_br = Pos2::new(bell_cx - half_w1 + (half_w1 * 2.0) * u1, y1);
                    let p_bl = Pos2::new(bell_cx - half_w1 + (half_w1 * 2.0) * u0, y1);

                    let hit_rc = Rect::from_min_max(
                        Pos2::new(p_tl.x.min(p_bl.x), p_tl.y),
                        Pos2::new(p_tr.x.max(p_br.x), p_bl.y + 8.0),
                    );
                    if ui
                        .interact(hit_rc, egui::Id::new(("gb3d_tile", idx)), egui::Sense::click())
                        .on_hover_text("Bấm vào bục 3D để Loại / Cứu trợ thí sinh này")
                        .clicked()
                    {
                        toggle_idx = Some(idx);
                    }

                    let (top_c, lip_c, stroke_c) = if sv.alive {
                        if sv.last_answer.is_some() {
                            (
                                Color32::from_rgb(0x0E, 0x74, 0x90),
                                Color32::from_rgb(0x16, 0x4E, 0x63),
                                Color32::from_rgb(0xFD, 0xE0, 0x47),
                            )
                        } else {
                            (
                                Color32::from_rgb(0x15, 0x80, 0x3D),
                                Color32::from_rgb(0x14, 0x53, 0x2D),
                                Color32::from_rgb(0x86, 0xEF, 0xAC),
                            )
                        }
                    } else {
                        (
                            Color32::from_rgb(0x45, 0x1A, 0x1A),
                            Color32::from_rgb(0x28, 0x0E, 0x0E),
                            Color32::from_rgb(0x99, 0x1B, 0x1B),
                        )
                    };

                    // Thành trước 3D của bục đứng thí sinh
                    p.add(egui::Shape::convex_polygon(
                        vec![p_bl, p_br, p_br + Vec2::new(0.0, 7.0), p_bl + Vec2::new(0.0, 7.0)],
                        lip_c,
                        Stroke::NONE,
                    ));
                    // Mặt trên bục 3D hình thang phối cảnh
                    p.add(egui::Shape::convex_polygon(
                        vec![p_tl, p_tr, p_br, p_bl],
                        top_c,
                        Stroke::new(1.5_f32, stroke_c),
                    ));

                    let tile_center = Pos2::new((p_tl.x + p_br.x) * 0.5, (p_tl.y + p_br.y) * 0.5);

                    // Nhân vật học sinh 3D đứng trên bục (nếu còn thi đấu)
                    if sv.alive {
                        let shirt = SHIRTS[idx % SHIRTS.len()];
                        p.rect_filled(
                            Rect::from_center_size(tile_center - Vec2::new(0.0, 12.0), Vec2::new(12.0, 13.0)),
                            3.0,
                            shirt,
                        );
                        p.circle_filled(tile_center - Vec2::new(0.0, 23.0), 5.5, Color32::from_rgb(0xFD, 0xE6, 0x8A));
                        if let Some(ai) = sv.last_answer {
                            let badge_s = if state.golden_bell.revealed {
                                letters[ai.min(3)]
                            } else {
                                "✔"
                            };
                            p.circle_filled(tile_center + Vec2::new(13.0, -22.0), 7.5, AMBER);
                            p.text(
                                tile_center + Vec2::new(13.0, -22.0),
                                Align2::CENTER_CENTER,
                                badge_s,
                                FontId::proportional(9.5),
                                INK,
                            );
                        }
                    }

                    let short_stu: String = sv.student_name.chars().take(12).collect();
                    p.text(
                        Pos2::new(tile_center.x, p_bl.y - 7.0),
                        Align2::CENTER_CENTER,
                        short_stu,
                        FontId::proportional(10.5),
                        Color32::WHITE,
                    );
                }

                if let Some(ti) = toggle_idx {
                    if let Some(sv) = state.golden_bell.survivors.get_mut(ti) {
                        sv.alive = !sv.alive;
                    }
                }
            }
        });
    });
}

fn draw_fansipan_game(ui: &mut Ui, state: &mut AppState) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    let real_online_cnt = state.stations.iter().filter(|s| s.online && s.is_real_lan).count();
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button("← Quay lại Kho trò chơi").clicked() {
                state.active_game = ActiveGame::Catalog;
            }
            ui.label(
                RichText::new("⛰ CHINH PHỤC ĐỈNH FANSIPAN 3D (3.143M) — TRÊN MÀN HÌNH HỌC SINH")
                    .size(16.0)
                    .strong()
                    .color(BLUE3),
            );
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!(
                            "⛰ PHÁT NÚI FANSIPAN 3D LÊN {real_online_cnt} MÁY HỌC SINH"
                        ))
                        .strong()
                        .color(Color32::WHITE),
                    )
                    .fill(OK),
                )
                .clicked()
            {
                start_interactive_game_on_stations(state, "fansipan");
            }
            if state.fansipan.running
                && ui
                    .add(egui::Button::new(RichText::new("■ Kết thúc & Đóng trên máy HS").color(Color32::WHITE)).fill(DANGER))
                    .clicked()
            {
                stop_all_student_games(state);
            }
        });
        ui.label(
            RichText::new(
                "Đồ họa 3D đa diện có tuyết rơi & cờ đỉnh 3.143m trực tiếp trên máy trạm học sinh — bắt buộc trả lời đúng mới leo lên trạm độ cao tiếp theo.",
            )
            .size(12.0)
            .color(MUTED),
        );
        ui.add_space(6.0);

        draw_legacy_game_agent_banner(ui, state);
        draw_game_question_editor(ui, state);

        // ================= TOÀN CẢNH ĐỈNH FANSIPAN 3D TRÊN MÁY GIÁO VIÊN =================
        let mt_w = ui.available_width().max(640.0);
        let mt_h = 330.0;
        let (mt_rc, _) = ui.allocate_exact_size(Vec2::new(mt_w, mt_h), egui::Sense::hover());
        let p = ui.painter_at(mt_rc);

        // Bầu trời vùng cao Tây Bắc 3D
        p.rect_filled(mt_rc, 10.0, Color32::from_rgb(0x0C, 0x4A, 0x6E));
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(mt_rc.min.x, mt_rc.center().y),
                mt_rc.max,
            ),
            10.0,
            Color32::from_rgb(0x02, 0x84, 0xC7),
        );

        // Dãy Hoàng Liên Sơn 3D lớp xa
        paint_3d_mountain_peak(
            &p,
            Pos2::new(mt_rc.min.x + mt_w * 0.22, mt_rc.min.y + 115.0),
            Pos2::new(mt_rc.min.x + 10.0, mt_rc.max.y),
            Pos2::new(mt_rc.min.x + mt_w * 0.25, mt_rc.max.y),
            Pos2::new(mt_rc.min.x + mt_w * 0.48, mt_rc.max.y),
            Color32::from_rgb(0x33, 0x41, 0x55),
            Color32::from_rgb(0x1E, 0x29, 0x3B),
            true,
        );
        paint_3d_mountain_peak(
            &p,
            Pos2::new(mt_rc.min.x + mt_w * 0.84, mt_rc.min.y + 130.0),
            Pos2::new(mt_rc.min.x + mt_w * 0.62, mt_rc.max.y),
            Pos2::new(mt_rc.min.x + mt_w * 0.85, mt_rc.max.y),
            Pos2::new(mt_rc.max.x - 10.0, mt_rc.max.y),
            Color32::from_rgb(0x33, 0x41, 0x55),
            Color32::from_rgb(0x1E, 0x29, 0x3B),
            false,
        );

        // Đỉnh chính Fansipan 3.143m 3D (Đa diện sáng/tối + mũ băng tuyết)
        let summit = Pos2::new(mt_rc.min.x + mt_w * 0.58, mt_rc.min.y + 46.0);
        paint_3d_mountain_peak(
            &p,
            summit,
            Pos2::new(mt_rc.min.x + mt_w * 0.12, mt_rc.max.y),
            Pos2::new(mt_rc.min.x + mt_w * 0.54, mt_rc.max.y),
            Pos2::new(mt_rc.min.x + mt_w * 0.93, mt_rc.max.y),
            Color32::from_rgb(0x47, 0x55, 0x69),
            Color32::from_rgb(0x0F, 0x17, 0x2A),
            true,
        );

        // Chóp tháp Inox 3D + Cờ đỏ sao vàng tung bay trên đỉnh
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(summit.x, summit.y - 20.0),
                Pos2::new(summit.x, summit.y + 4.0),
                Pos2::new(summit.x - 12.0, summit.y + 2.0),
            ],
            Color32::WHITE,
            Stroke::NONE,
        ));
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(summit.x, summit.y - 20.0),
                Pos2::new(summit.x + 12.0, summit.y + 2.0),
                Pos2::new(summit.x, summit.y + 4.0),
            ],
            Color32::from_rgb(0x94, 0xA3, 0xB8),
            Stroke::NONE,
        ));
        let wave = ((state.sim_clock * 5.0).sin() as f32) * 2.5;
        p.line_segment(
            [Pos2::new(summit.x + 14.0, summit.y + 2.0), Pos2::new(summit.x + 14.0, summit.y - 28.0)],
            Stroke::new(2.0_f32, AMBER),
        );
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(summit.x + 14.0, summit.y - 28.0),
                Pos2::new(summit.x + 38.0, summit.y - 25.0 + wave),
                Pos2::new(summit.x + 38.0, summit.y - 13.0 + wave),
                Pos2::new(summit.x + 14.0, summit.y - 16.0),
            ],
            DANGER,
            Stroke::NONE,
        ));
        p.circle_filled(Pos2::new(summit.x + 26.0, summit.y - 20.0 + wave * 0.5), 3.0, Color32::YELLOW);

        // Đường leo núi zíc-zắc 3D & các nhà leo núi học sinh thật
        let stages = state.fansipan.total_stages.max(state.game_questions.len()).max(1);
        let base_pt = Pos2::new(mt_rc.min.x + mt_w * 0.22, mt_rc.max.y - 20.0);
        let mut camp_pts = Vec::with_capacity(stages + 1);
        camp_pts.push(base_pt);
        for k in 1..=stages {
            let t = k as f32 / stages as f32;
            let bx = base_pt.x + (summit.x - base_pt.x) * t;
            let zig = if k == stages {
                0.0
            } else if k % 2 == 1 {
                -58.0 * (1.0 - t)
            } else {
                58.0 * (1.0 - t)
            };
            let by = base_pt.y - (base_pt.y - (summit.y + 8.0)) * t;
            camp_pts.push(Pos2::new(bx + zig, by));
        }
        for seg in camp_pts.windows(2) {
            p.line_segment([seg[0], seg[1]], Stroke::new(3.0_f32, Color32::from_rgb(0xFD, 0xE0, 0x47)));
        }
        for (k, cp) in camp_pts.iter().enumerate().skip(1) {
            p.circle_filled(*cp, 5.0, OK);
            p.circle_stroke(*cp, 5.0, Stroke::new(1.5_f32, Color32::WHITE));
            let alt = ((k as f32 / stages as f32) * 3143.0).round() as i32;
            p.text(
                *cp + Vec2::new(9.0, -1.0),
                Align2::LEFT_CENTER,
                format!("{alt}m"),
                FontId::proportional(10.0),
                Color32::WHITE,
            );
        }

        // Hạt tuyết rơi 3D trên màn hình Giáo viên
        for s in 0..38 {
            let sx = mt_rc.min.x + (((s as f64 * 97.3 + state.sim_clock * 18.0) % (mt_w as f64)) as f32);
            let sy = mt_rc.min.y + (((s as f64 * 53.1 + state.sim_clock * (28.0 + (s % 5) as f64 * 6.0)) % (mt_h as f64)) as f32);
            p.circle_filled(Pos2::new(sx, sy), 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, 175));
        }

        // Vẽ từng Nhà leo núi 3D của máy học sinh thật
        for (ci, cl) in state.fansipan.climbers.iter().enumerate() {
            let t01 = (cl.progress / 100.0).clamp(0.0, 1.0);
            let seg_f = t01 * (stages as f32);
            let seg_i = (seg_f.floor() as usize).min(stages - 1);
            let frac = seg_f - (seg_i as f32);
            let a = camp_pts[seg_i];
            let b = camp_pts[seg_i + 1];
            let offset_x = ((ci % 3) as f32 - 1.0) * 10.0;
            let pos = Pos2::new(a.x + (b.x - a.x) * frac + offset_x, a.y + (b.y - a.y) * frac);
            let col = SHIRTS[ci % SHIRTS.len()];

            p.circle_filled(pos - Vec2::new(0.0, 9.0), 11.0, Color32::from_rgba_unmultiplied(250, 204, 21, 70));
            p.rect_filled(Rect::from_center_size(pos - Vec2::new(0.0, 8.0), Vec2::new(10.0, 12.0)), 2.5, col);
            p.circle_filled(pos - Vec2::new(0.0, 17.0), 4.8, AMBER);
            let short_n: String = cl.name.chars().take(14).collect();
            p.text(
                pos - Vec2::new(0.0, 26.0),
                Align2::CENTER_CENTER,
                short_n,
                FontId::proportional(10.5),
                Color32::WHITE,
            );
        }

        ui.add_space(8.0);
        card_frame().show(ui, |ui| {
            if state.fansipan.climbers.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "Đang có {real_online_cnt} máy học sinh thật trực tuyến. Bấm nút '⛰ PHÁT NÚI FANSIPAN 3D LÊN MÁY HỌC SINH' để bắt đầu leo núi 3D!"
                    ))
                    .color(MUTED),
                );
            } else {
                for cl in &state.fansipan.climbers {
                    let elev = ((cl.progress / 100.0) * 3143.0).round() as i32;
                    ui.horizontal(|ui| {
                        ui.allocate_ui(Vec2::new(220.0, 26.0), |ui| {
                            ui.label(RichText::new(&cl.name).strong().color(BLUE3));
                        });
                        ui.add(
                            egui::ProgressBar::new((cl.progress / 100.0).clamp(0.0, 1.0)).text(format!(
                                "Trạm {}/{stages} — Độ cao {elev} / 3.143 m · Sai: {} · {}",
                                cl.correct, cl.wrong_attempts, cl.status
                            )),
                        );
                    });
                    ui.add_space(4.0);
                }
            }
        });
    });
}

/// Giao diện Bản đồ 3D Toàn cảnh trên máy Giáo viên cho 4 Trò chơi 3D Toàn màn hình mới:
/// - `space`: 🚀 Phi Thuyền Không Gian 3D
/// - `ocean`: ⛵ Hải Trình Đại Dương 3D
/// - `jungle`: 🏛 Thám Hiểm Rừng Xanh 3D
/// - `dragon`: 🐉 Hiệp Sĩ Cưỡi Rồng 3D
fn draw_themed_checkpoint_3d_game(ui: &mut Ui, state: &mut AppState, mode: &str) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    let real_online_cnt = state.stations.iter().filter(|s| s.online && s.is_real_lan).count();

    let (header_title, launch_lbl, desc_txt, csv_file, gate_tag) = match mode {
        "space" => (
            "🚀 PHI THUYỀN KHÔNG GIAN 3D (TOÀN MÀN HÌNH) — DU HÀNH NGÂN HÀ",
            format!("🚀 PHÁT GAME VŨ TRỤ 3D TOÀN MÀN HÌNH LÊN {real_online_cnt} MÁY HỌC SINH"),
            "Toàn màn hình 3D 60 FPS: Học sinh điều khiển phi thuyền (◀ ▶) thu thập Sao Năng Lượng giữa dải ngân hà; cứ bay đến Vòng Cổng Tinh Vân tự động bật hộp câu hỏi trắc nghiệm để nhảy Hyperdrive!",
            "ket_qua_phi_thuyen_3d.csv",
            "CTV",
        ),
        "ocean" => (
            "⛵ HẢI TRÌNH ĐẠI DƯƠNG 3D (TOÀN MÀN HÌNH) — VƯỢT BIỂN ĐẢO",
            format!("⛵ PHÁT HẢI TRÌNH 3D TOÀN MÀN HÌNH LÊN {real_online_cnt} MÁY HỌC SINH"),
            "Toàn màn hình 3D 60 FPS: Học sinh lái tàu buồm vượt sóng biển 3D; cứ cập bến Đảo Hải Đăng sẽ tự động bật câu hỏi trắc nghiệm mở hải đồ đi tiếp!",
            "ket_qua_hai_trinh_3d.csv",
            "Đảo",
        ),
        "jungle" => (
            "🏛 THÁM HIỂM RỪNG XANH 3D (TOÀN MÀN HÌNH) — BÍ MẬT CỔ ĐẠI",
            format!("🏛 PHÁT THÁM HIỂM 3D TOÀN MÀN HÌNH LÊN {real_online_cnt} MÁY HỌC SINH"),
            "Toàn màn hình 3D 60 FPS: Học sinh chạy xuyên rừng cổ thụ 3D thu thập sao vàng; cứ chạm Cổng Đá Cổ Đại sẽ tự bật câu hỏi trắc nghiệm giải mã mở cổng!",
            "ket_qua_tham_hiem_rung_xanh_3d.csv",
            "Đền",
        ),
        _ => (
            "🐉 HIỆP SĨ CƯỠI RỒNG 3D (TOÀN MÀN HÌNH) — GIẢI CỨU VƯƠNG QUỐC",
            format!("🐉 PHÁT GAME CƯỠI RỒNG 3D TOÀN MÀN HÌNH LÊN {real_online_cnt} MÁY HỌC SINH"),
            "Toàn màn hình 3D 60 FPS: Học sinh cưỡi rồng thần đập cánh giữa các hòn đảo bay; cứ bay tới Tháp Phép Thuật tự bật câu hỏi trắc nghiệm phun lửa phá ấn!",
            "ket_qua_cuoi_rong_3d.csv",
            "Tháp",
        ),
    };

    let is_running = match mode {
        "space" => state.space_race.running,
        "ocean" => state.ocean_race.running,
        "jungle" => state.jungle_race.running,
        _ => state.dragon_race.running,
    };

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button("← Quay lại Kho trò chơi").clicked() {
                state.active_game = ActiveGame::Catalog;
            }
            ui.label(RichText::new(header_title).size(15.8).strong().color(PURPLE));
            if ui
                .add(egui::Button::new(RichText::new(launch_lbl).strong().color(Color32::WHITE)).fill(OK))
                .clicked()
            {
                start_interactive_game_on_stations(state, mode);
            }
            if is_running
                && ui
                    .add(egui::Button::new(RichText::new("■ Kết thúc & Đóng trên máy HS").color(Color32::WHITE)).fill(DANGER))
                    .clicked()
            {
                stop_all_student_games(state);
            }
        });
        ui.label(RichText::new(desc_txt).size(12.0).color(MUTED));
        ui.add_space(6.0);

        draw_legacy_game_agent_banner(ui, state);
        draw_game_question_editor(ui, state);

        let rs_snap = match mode {
            "space" => state.space_race.clone(),
            "ocean" => state.ocean_race.clone(),
            "jungle" => state.jungle_race.clone(),
            _ => state.dragon_race.clone(),
        };

        if rs_snap.racers.is_empty() {
            card_frame().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(format!(
                            "Đang có {real_online_cnt} máy học sinh thật trực tuyến · Bộ câu hỏi có {} chặng trắc nghiệm.",
                            state.game_questions.len()
                        ))
                        .size(15.0)
                        .strong()
                        .color(BLUE3),
                    );
                    ui.label(
                        RichText::new(
                            "Bấm nút phát màu xanh phía trên để bật Trò chơi 3D Toàn màn hình đồng loạt trên toàn bộ máy học sinh!",
                        )
                        .color(MUTED),
                    );
                    ui.add_space(18.0);
                });
            });
            return;
        }

        let finished_cnt = rs_snap.racers.iter().filter(|r| r.finished_rank.is_some()).count();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "⏱ Thời gian: {:.1}s  |  Người chơi thật: {} máy  |  Đã hoàn thành: {finished_cnt}/{}",
                    rs_snap.elapsed,
                    rs_snap.racers.len(),
                    rs_snap.racers.len()
                ))
                .strong()
                .color(BLUE3),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("📤 Xuất bảng xếp hạng CSV").clicked() {
                    let mut sorted = rs_snap.racers.clone();
                    sorted.sort_by(|a, b| {
                        a.finished_rank
                            .unwrap_or(9999)
                            .cmp(&b.finished_rank.unwrap_or(9999))
                            .then_with(|| b.correct.cmp(&a.correct))
                            .then_with(|| a.wrong_attempts.cmp(&b.wrong_attempts))
                    });
                    let rows: Vec<Vec<String>> = sorted
                        .iter()
                        .enumerate()
                        .map(|(idx, r)| {
                            vec![
                                r.finished_rank.map(|rk| format!("Hạng {rk}")).unwrap_or_else(|| format!("#{}", idx + 1)),
                                r.name.clone(),
                                format!("{}/{}", r.correct, rs_snap.gates),
                                format!("{}", r.wrong_attempts),
                                format!("{:.1}s", r.elapsed_s),
                                r.status.clone(),
                            ]
                        })
                        .collect();
                    match persistence::export_csv(
                        csv_file,
                        &["Xếp hạng", "Học sinh / Máy", "Chặng vượt", "Số lần chọn sai", "Thời gian", "Trạng thái"],
                        &rows,
                    ) {
                        Ok(p) => {
                            persistence::open_in_explorer(p.parent().unwrap_or(&p));
                            state.toast(format!("Đã xuất kết quả ra: {}", p.display()), false);
                        }
                        Err(e) => state.toast(format!("Lỗi xuất CSV: {e}"), true),
                    }
                }
                if ui.button("💾 Ghi điểm quy đổi (thang 10) vào Sổ điểm lớp").clicked() {
                    let gates = rs_snap.gates.max(1) as f32;
                    let mut recorded = 0usize;
                    if let Some(cls) = state.classes.get_mut(state.active_class_idx) {
                        for r in &rs_snap.racers {
                            if let Some(si) = cls
                                .students
                                .iter()
                                .position(|st| r.name.to_lowercase().contains(&st.name.to_lowercase()))
                            {
                                let raw_10 = ((r.correct as f32 / gates) * 10.0 * 10.0).round() / 10.0;
                                cls.record_quick_score(si, raw_10);
                                recorded += 1;
                            }
                        }
                    }
                    if recorded > 0 {
                        state.mark_dirty();
                        state.toast(format!("Đã ghi điểm vào Sổ điểm cho {recorded} học sinh!"), false);
                    } else {
                        state.toast("Không tìm thấy tên học sinh trùng khớp trong Sổ điểm lớp hiện tại.", true);
                    }
                }
            });
        });
        ui.add_space(6.0);

        // ================= BẢN ĐỒ 3D PHỐI CẢNH THEO CHỦ ĐỀ TRÊN MÁY GIÁO VIÊN =================
        let n_lanes = rs_snap.racers.len().max(1);
        let sky_h = 88.0;
        let scene_h = (sky_h + (n_lanes as f32) * 34.0 + 48.0).max(290.0);
        let avail_w = ui.available_width().max(640.0);
        let (scene_rc, _) = ui.allocate_exact_size(Vec2::new(avail_w, scene_h), egui::Sense::hover());
        let p = ui.painter_at(scene_rc);
        let horizon_y = scene_rc.min.y + sky_h;

        let (sky_col, ground_col, track_col, border_col) = match mode {
            "space" => (
                Color32::from_rgb(0x03, 0x07, 0x1E),
                Color32::from_rgb(0x0B, 0x09, 0x2B),
                Color32::from_rgb(0x17, 0x25, 0x54),
                Color32::from_rgb(0x38, 0xBD, 0xF8),
            ),
            "ocean" => (
                Color32::from_rgb(0x02, 0x84, 0xC7),
                Color32::from_rgb(0x03, 0x69, 0xA1),
                Color32::from_rgb(0x0E, 0xA5, 0xE9),
                Color32::from_rgb(0xBA, 0xE6, 0xFD),
            ),
            "jungle" => (
                Color32::from_rgb(0x06, 0x5F, 0x46),
                Color32::from_rgb(0x14, 0x53, 0x2D),
                Color32::from_rgb(0x57, 0x53, 0x4E),
                Color32::from_rgb(0xFB, 0xBF, 0x24),
            ),
            _ => (
                Color32::from_rgb(0x3B, 0x07, 0x64),
                Color32::from_rgb(0x2E, 0x10, 0x65),
                Color32::from_rgb(0x58, 0x1C, 0x87),
                Color32::from_rgb(0xF4, 0x72, 0xB6),
            ),
        };

        p.rect_filled(Rect::from_min_max(scene_rc.min, Pos2::new(scene_rc.max.x, horizon_y)), 8.0, sky_col);
        p.rect_filled(Rect::from_min_max(Pos2::new(scene_rc.min.x, horizon_y), scene_rc.max), 8.0, ground_col);

        // Trang trí chân trời 3D theo từng thế giới
        if mode == "space" {
            for s in 0..42 {
                let sx = scene_rc.min.x + (((s as f64 * 137.0 + state.sim_clock * 22.0) % (avail_w as f64)) as f32);
                let sy = scene_rc.min.y + ((s as f32 * 29.0) % (scene_h - 16.0));
                p.circle_filled(Pos2::new(sx, sy), 1.6, Color32::WHITE);
            }
            let sat_c = Pos2::new(scene_rc.max.x - 110.0, scene_rc.min.y + 42.0);
            p.circle_stroke(sat_c, 28.0, Stroke::new(3.0_f32, AMBER));
            p.circle_filled(sat_c, 16.0, Color32::from_rgb(0xF9, 0x73, 0x16));
        } else {
            for m in 0..5 {
                let mx = scene_rc.min.x + 90.0 + (m as f32) * (avail_w / 5.0);
                paint_3d_mountain_peak(
                    &p,
                    Pos2::new(mx, horizon_y - 42.0 - ((m % 2) as f32) * 14.0),
                    Pos2::new(mx - 85.0, horizon_y),
                    Pos2::new(mx + 8.0, horizon_y),
                    Pos2::new(mx + 95.0, horizon_y),
                    border_col,
                    track_col,
                    mode == "dragon",
                );
            }
        }

        let slant = 52.0;
        let t_tl = Pos2::new(scene_rc.min.x + 195.0 + slant, horizon_y + 16.0);
        let t_tr = Pos2::new(scene_rc.max.x - 28.0, horizon_y + 16.0);
        let t_bl = Pos2::new(scene_rc.min.x + 195.0, scene_rc.max.y - 16.0);
        let t_br = Pos2::new(scene_rc.max.x - 28.0 - slant * 0.45, scene_rc.max.y - 16.0);

        p.add(egui::Shape::convex_polygon(
            vec![t_tl, t_tr, t_br, t_bl],
            track_col,
            Stroke::new(2.2_f32, border_col),
        ));

        let lerp2 = |a: Pos2, b: Pos2, t: f32| Pos2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let gates = rs_snap.gates.max(1);
        for g in 1..=gates {
            let u = 0.08 + 0.82 * (g as f32 / (gates + 1) as f32);
            let top_g = lerp2(t_tl, t_tr, u);
            let bot_g = lerp2(t_bl, t_br, u);
            p.line_segment(
                [top_g, bot_g],
                Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(253, 224, 71, 170)),
            );
            let tag_rc = Rect::from_center_size(Pos2::new(top_g.x, top_g.y - 14.0), Vec2::new(46.0, 16.0));
            p.rect_filled(tag_rc, 4.0, border_col);
            p.text(
                tag_rc.center(),
                Align2::CENTER_CENTER,
                format!("{gate_tag}{g}"),
                FontId::proportional(9.5),
                INK,
            );
        }

        for (i, r) in rs_snap.racers.iter().enumerate() {
            let v = (i as f32 + 0.5) / (n_lanes as f32);
            let l_start = lerp2(t_tl, t_bl, v);
            let l_end = lerp2(t_tr, t_br, v);

            let label_rc = Rect::from_min_size(
                Pos2::new(scene_rc.min.x + 8.0, l_start.y - 13.0),
                Vec2::new(l_start.x - scene_rc.min.x - 16.0, 26.0),
            );
            p.rect_filled(label_rc, 5.0, Color32::from_rgba_unmultiplied(15, 23, 42, 220));
            let short_nm: String = r.name.chars().take(24).collect();
            let b_txt = if let Some(rk) = r.finished_rank {
                format!("🏆#{rk} {short_nm}")
            } else {
                format!("{short_nm} ({}/{gates})", r.correct)
            };
            p.text(
                Pos2::new(label_rc.min.x + 8.0, label_rc.center().y),
                Align2::LEFT_CENTER,
                b_txt,
                FontId::proportional(11.5),
                if r.finished_rank.is_some() { AMBER } else { Color32::WHITE },
            );

            let u_pos = 0.04 + 0.92 * (r.progress.clamp(0.0, 100.0) / 100.0);
            let pos = lerp2(l_start, l_end, u_pos);
            let col = SHIRTS[(r.color_idx + i) % SHIRTS.len()];
            p.line_segment(
                [l_start, pos],
                Stroke::new(4.5_f32, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 145)),
            );

            let bob = ((state.sim_clock * 10.0 + i as f64).sin() as f32) * 2.0;
            let c = Pos2::new(pos.x, pos.y + bob);
            match mode {
                "space" => {
                    // Phi thuyền 3D trên bản đồ GV
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(c.x + 18.0, c.y),
                            Pos2::new(c.x - 14.0, c.y - 10.0),
                            Pos2::new(c.x - 8.0, c.y),
                            Pos2::new(c.x - 14.0, c.y + 10.0),
                        ],
                        Color32::WHITE,
                        Stroke::new(1.2_f32, col),
                    ));
                    p.circle_filled(Pos2::new(c.x - 14.0, c.y), 4.0, Color32::from_rgb(0x38, 0xBD, 0xF8));
                }
                "ocean" => {
                    // Tàu buồm 3D trên bản đồ GV
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(c.x - 15.0, c.y + 2.0),
                            Pos2::new(c.x + 15.0, c.y + 2.0),
                            Pos2::new(c.x + 10.0, c.y + 9.0),
                            Pos2::new(c.x - 10.0, c.y + 9.0),
                        ],
                        Color32::from_rgb(0x92, 0x40, 0x0E),
                        Stroke::NONE,
                    ));
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            Pos2::new(c.x, c.y - 14.0),
                            Pos2::new(c.x + 13.0, c.y + 1.0),
                            Pos2::new(c.x - 9.0, c.y + 1.0),
                        ],
                        Color32::WHITE,
                        Stroke::new(1.2_f32, col),
                    ));
                }
                "dragon" => {
                    // Rồng thần 3D vỗ cánh trên bản đồ GV
                    let wy = ((state.sim_clock * 14.0 + i as f64).sin() as f32) * 7.0;
                    p.add(egui::Shape::convex_polygon(
                        vec![Pos2::new(c.x, c.y), Pos2::new(c.x - 14.0, c.y - 11.0 + wy), Pos2::new(c.x + 12.0, c.y - 4.0)],
                        col,
                        Stroke::new(1.0_f32, Color32::WHITE),
                    ));
                    p.circle_filled(Pos2::new(c.x + 10.0, c.y - 2.0), 4.5, AMBER);
                }
                _ => {
                    // Nhà thám hiểm rừng xanh 3D
                    p.rect_filled(Rect::from_center_size(c - Vec2::new(0.0, 2.0), Vec2::new(12.0, 14.0)), 3.0, col);
                    p.circle_filled(c - Vec2::new(0.0, 12.0), 5.5, AMBER);
                }
            }
        }
    });
}

/// ================= TAB LÀM VIỆC NHÓM =================
pub fn draw_task_tab(ui: &mut Ui, state: &mut AppState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(6.0);
        ui.columns(2, |cols| {
            card_frame().show(&mut cols[0], |ui| {
                ui.label(RichText::new("Giao chủ đề làm việc nhóm").size(15.5).strong().color(BLUE3));
                ui.label(RichText::new("Học sinh nhận chủ đề, viết câu trả lời, vẽ hình, kẻ bảng hoặc đính kèm slide rồi nộp bài.").size(12.0).color(MUTED));
                ui.add_space(8.0);
                ui.add(egui::TextEdit::singleline(&mut state.task_title).desired_width(f32::INFINITY).hint_text("Tên chủ đề"));
                ui.add_space(6.0);
                ui.add(egui::TextEdit::multiline(&mut state.task_prompt).desired_rows(5).desired_width(f32::INFINITY).hint_text("Yêu cầu / câu hỏi cho các nhóm..."));
                ui.add_space(6.0);
                ui.add(egui::TextEdit::singleline(&mut state.task_link).desired_width(f32::INFINITY).hint_text("Đường link tài liệu / video (tùy chọn)"));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Giao cho các máy").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        state.task_active = true;
                        state.toast(format!("Đã giao chủ đề '{}' tới {} máy.", state.task_title, state.target_station_indices().len()), false);
                    }
                    if ui.add(egui::Button::new(RichText::new("Kết thúc (đóng màn hình HS)").color(DANGER))).clicked() {
                        state.task_active = false;
                        state.projected_group_idx = None;
                        state.toast("Đã đóng màn hình làm việc nhóm trên máy học sinh.", false);
                    }
                });
                if state.task_active {
                    ui.label(RichText::new("Trạng thái: Đang diễn ra phiên làm việc nhóm").strong().color(OK));
                }
            });

            card_frame().show(&mut cols[1], |ui| {
                ui.label(RichText::new("Bài làm các nhóm").size(15.5).strong().color(BLUE3));
                ui.add_space(6.0);
                let mut proj_click = None;
                for (gi, sub) in state.task_submissions.iter_mut().enumerate() {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0xFB, 0xFC, 0xFE))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE9, 0xD5, 0xFF)))
                        .corner_radius(6.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&sub.group_name).strong().color(PURPLE));
                                ui.label(RichText::new(&sub.stations).size(11.0).color(MUTED));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if let Some(sc) = sub.score {
                                        ui.label(RichText::new(format!("Điểm: {sc:.1}")).strong().color(OK));
                                    }
                                });
                            });
                            ui.label(&sub.answer_text);
                            ui.horizontal(|ui| {
                                if sub.has_drawing {
                                    ui.label(RichText::new("[Có hình vẽ]").size(11.0).color(BLUE));
                                }
                                if sub.has_table {
                                    ui.label(RichText::new("[Có bảng dữ liệu]").size(11.0).color(OK));
                                }
                            });
                            ui.horizontal(|ui| {
                                for sc in [8.0_f32, 9.0, 9.5, 10.0] {
                                    if ui.small_button(format!("{sc:.1}đ")).clicked() {
                                        sub.score = Some(sc);
                                    }
                                }
                                ui.add(egui::TextEdit::singleline(&mut sub.comment).desired_width(150.0).hint_text("Nhận xét..."));
                                if ui.small_button("Chiếu cả lớp").clicked() {
                                    proj_click = Some(gi);
                                }
                            });
                        });
                    ui.add_space(8.0);
                }
                if let Some(gi) = proj_click {
                    state.projected_group_idx = Some(gi);
                    let gname = state.task_submissions[gi].group_name.clone();
                    state.toast(format!("Đang chiếu bài làm của {gname} lên màn hình cả lớp."), false);
                }
            });
        });
    });
}

/// Tách văn bản CSV/TSV thành các bản ghi logic, giữ đúng chuỗi có dấu ngoặc kép `"` xuống dòng (chuẩn xuất sổ điểm vnEdu / SMAS).
fn split_csv_records(input: &str) -> Vec<String> {
    let clean = input.trim_start_matches('\u{feff}');
    let mut records = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = clean.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                cur.push('"');
                if in_quotes && chars.peek() == Some(&'"') {
                    if let Some(esc) = chars.next() {
                        cur.push(esc);
                    }
                } else {
                    in_quotes = !in_quotes;
                }
            }
            '\r' if !in_quotes => {
                if chars.peek() == Some(&'\n') {
                    let _ = chars.next();
                }
                records.push(std::mem::take(&mut cur));
            }
            '\n' if !in_quotes => {
                records.push(std::mem::take(&mut cur));
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        records.push(cur);
    }
    records
}

/// Tách 1 bản ghi thành danh sách các ô (hỗ trợ Tab, dấu phẩy CSV có ngoặc kép, hoặc chấm phẩy).
fn split_record_cells(record: &str) -> Vec<String> {
    let mut has_tab = false;
    let mut has_comma = false;
    let mut has_semi = false;
    let mut in_q = false;
    for ch in record.chars() {
        if ch == '"' {
            in_q = !in_q;
        } else if !in_q {
            match ch {
                '\t' => has_tab = true,
                ',' => has_comma = true,
                ';' => has_semi = true,
                _ => {}
            }
        }
    }
    let delim = if has_tab {
        '\t'
    } else if has_comma {
        ','
    } else if has_semi {
        ';'
    } else {
        return vec![record.trim().trim_matches('"').trim().to_string()];
    };

    let mut out = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut chars = record.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                let _ = chars.next();
                cell.push('"');
            } else {
                in_quotes = !in_quotes;
            }
        } else if ch == delim && !in_quotes {
            out.push(cell.trim().to_string());
            cell.clear();
        } else {
            cell.push(ch);
        }
    }
    out.push(cell.trim().to_string());
    out
}

/// Nhận diện dòng tiêu đề lớp học trong tệp vnEdu / SMAS / Excel (VD: `LỚP: 6E,,,MÔN: TIN HỌC`, `Lớp 7D`, `Tên lớp: 8A1`).
fn detect_class_header(cells: &[String]) -> Option<String> {
    for c in cells.iter().take(4) {
        let s = c.trim();
        if s.is_empty() {
            continue;
        }
        let low = s.to_lowercase();
        for prefix in ["lớp:", "lớp :", "tên lớp:", "tên lớp :", "lop:", "lớp "] {
            if let Some(idx) = low.find(prefix) {
                if idx == 0 {
                    let after = s[prefix.len()..].trim();
                    // Lấy mã lớp trước dấu phẩy / gạch ngang / khoảng trắng thừa (VD: "6E", "7A1")
                    let code: String = after
                        .split([',', ';', '|', '(', '-'])
                        .next()
                        .unwrap_or("")
                        .split_whitespace()
                        .take(2)
                        .collect::<Vec<_>>()
                        .join(" ");
                    let first_ch = code.chars().next();
                    if !code.is_empty()
                        && code.len() <= 14
                        && first_ch.map(|ch| ch.is_ascii_digit()).unwrap_or(false)
                    {
                        return Some(format!("Lớp {code}"));
                    }
                }
            }
        }
    }
    None
}

fn is_noise_or_summary_row(cells: &[String]) -> bool {
    let non_empty: Vec<&str> = cells.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if non_empty.is_empty() {
        return true;
    }
    let joined_low = non_empty.join(" ").to_lowercase();
    let noise_phrases = [
        "số học sinh đạt",
        "số học sinh - tỷ lệ",
        "tỷ lệ %",
        "chưa đạt:",
        "giỏi:",
        "trung bình:",
        "yếu:",
        "kém:",
        "nhận xét sự tiến bộ",
        "họ và tên học sinh",
        "môn: tin học",
        "học kỳ i",
        "học kỳ ii",
        "điểm trung bình",
        "hiệu trưởng",
        "giáo viên bộ môn",
        "thống kê",
    ];
    if noise_phrases.iter().any(|p| joined_low.contains(p)) {
        return true;
    }
    let c0 = non_empty[0].to_lowercase();
    if matches!(
        c0.as_str(),
        "stt" | "số tt" | "tt" | "họ và tên" | "họ tên" | "mã học sinh" | "mã hs"
    ) || c0.starts_with("đạt:")
    {
        return true;
    }
    false
}

fn looks_like_vn_name(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 2 || t.len() > 60 {
        return false;
    }
    if t.contains('/') || t.contains(':') || t.contains('%') || t.contains('|') || t.contains('@') {
        return false;
    }
    let has_alpha = t.chars().any(|c| c.is_alphabetic());
    let has_digit = t.chars().any(|c| c.is_ascii_digit());
    has_alpha && !has_digit
}

/// Phân tích thông minh toàn bộ văn bản dán hoặc tệp CSV / TXT / Excel (vnEdu, SMAS, danh sách 1 lớp hoặc NHIỀU LỚP cùng lúc).
pub fn parse_bulk_rosters(
    raw_text: &str,
    fallback_class_name: &str,
    include_scores: bool,
) -> Vec<ClassRoster> {
    let records = split_csv_records(raw_text);
    let mut out: Vec<ClassRoster> = Vec::new();
    let mut cur_class_name: Option<String> = None;
    let mut cur_students: Vec<StudentRecord> = Vec::new();
    let mut header_name_col: Option<usize> = None;
    let mut header_given_col: Option<usize> = None;
    let mut header_station_col: Option<usize> = None;
    let mut score_cols: Vec<usize> = Vec::new();

    let flush_current = |out: &mut Vec<ClassRoster>, cname: &mut Option<String>, stus: &mut Vec<StudentRecord>| {
        if stus.is_empty() {
            return;
        }
        let final_name = cname.clone().unwrap_or_else(|| {
            let fb = fallback_class_name.trim();
            if fb.is_empty() {
                "Lớp mới".to_string()
            } else {
                fb.to_string()
            }
        });
        let taken = std::mem::take(stus);
        if let Some(existing) = out.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&final_name)) {
            for s in taken {
                if !existing.students.iter().any(|e| e.name.eq_ignore_ascii_case(&s.name)) {
                    existing.students.push(s);
                }
            }
        } else {
            let mut cls = ClassRoster {
                name: final_name,
                seats_per_desk: 2,
                score_columns: crate::model::default_score_columns(),
                students: taken,
                round: 1,
                station_seats: std::collections::HashMap::new(),
                station_positions: std::collections::HashMap::new(),
                seats_cleared_manually: false,
            };
            cls.ensure_score_grid();
            out.push(cls);
        }
    };

    for rec in records {
        let cells = split_record_cells(&rec);
        if cells.iter().all(|c| c.trim().is_empty()) {
            continue;
        }

        // 1. Kiểm tra dòng khai báo lớp mới (VD: "LỚP: 6E,,,MÔN: TIN HỌC...")
        if let Some(new_cls) = detect_class_header(&cells) {
            flush_current(&mut out, &mut cur_class_name, &mut cur_students);
            cur_class_name = Some(new_cls);
            header_name_col = None;
            header_given_col = None;
            header_station_col = None;
            score_cols.clear();
            continue;
        }

        // 2. Kiểm tra dòng tiêu đề cột (VD: "Số TT,Họ và tên học sinh,Mã máy,Ngày sinh,ĐĐG TX,,ĐĐG GK...")
        let low_cells: Vec<String> = cells.iter().map(|c| c.trim().to_lowercase()).collect();
        if low_cells.iter().any(|c| {
            c == "số tt"
                || c == "stt"
                || c.contains("họ và tên")
                || c == "họ tên"
                || c == "họ đệm"
                || c == "họ và chữ lót"
        }) {
            header_name_col = low_cells.iter().position(|c| {
                c.contains("họ và tên") || c == "họ tên" || c == "họ đệm" || c == "họ và chữ lót"
            });
            header_given_col = low_cells.iter().position(|c| c == "tên" || c == "tên học sinh");
            if header_given_col == header_name_col {
                header_given_col = None;
            }
            header_station_col = low_cells.iter().position(|c| {
                c == "mã máy"
                    || c == "ma may"
                    || c == "số máy"
                    || c == "so may"
                    || c == "tên máy"
                    || c == "ten may"
                    || c == "máy"
                    || c == "may"
                    || c == "pc"
                    || c == "vị trí"
                    || c == "vi tri"
                    || c == "chỗ ngồi"
                    || c.contains("mã máy")
                    || c.contains("số máy")
            });
            score_cols.clear();
            for (ci, h) in low_cells.iter().enumerate() {
                if h.contains("đđg tx") || h.starts_with("tx") || h == "điểm" || h.contains("thường xuyên") {
                    score_cols.push(ci);
                    // Trong sổ điểm vnEdu, ĐĐG TX thường gộp 2-4 cột liên tiếp (ô tiêu đề rỗng kế bên)
                    let mut nxt = ci + 1;
                    while nxt < low_cells.len() && low_cells[nxt].is_empty() {
                        score_cols.push(nxt);
                        nxt += 1;
                    }
                }
            }
            continue;
        }

        if is_noise_or_summary_row(&cells) {
            continue;
        }

        // 3. Dòng học sinh trong bảng có cột STT ở đầu (VD: "1,Nguyễn Quỳnh Bảo An,01/7/2015,8.0,,4.3,,,")
        let c0 = cells[0].trim().trim_end_matches('.');
        let is_numbered_row = !c0.is_empty() && c0.len() <= 4 && c0.chars().all(|c| c.is_ascii_digit());

        if cells.len() >= 2 && is_numbered_row {
            let name_opt = if let Some(nc) = header_name_col {
                let p1 = cells.get(nc).map(|s| s.trim()).unwrap_or("");
                let p2 = header_given_col
                    .and_then(|gc| cells.get(gc))
                    .map(|s| s.trim())
                    .unwrap_or("");
                let combined = if !p2.is_empty() {
                    format!("{p1} {p2}")
                } else {
                    p1.to_string()
                };
                if looks_like_vn_name(&combined) {
                    Some(combined)
                } else {
                    None
                }
            } else {
                // Tự động dò cột Họ tên khi không có dòng tiêu đề
                let mut found: Option<String> = None;
                for idx in 1..cells.len().min(4) {
                    let cand = cells[idx].trim();
                    if looks_like_vn_name(cand) {
                        // Kiểm tra trường hợp tách cột Họ đệm (idx) + Tên (idx+1)
                        let next_c = cells.get(idx + 1).map(|s| s.trim()).unwrap_or("");
                        let next_low = next_c.to_lowercase();
                        let cand_words = cand.split_whitespace().count();
                        let next_is_gender = next_low == "nam" || next_low == "nữ" || next_low == "nu";
                        if looks_like_vn_name(next_c)
                            && next_c.split_whitespace().count() == 1
                            && !(cand_words >= 2 && next_is_gender)
                        {
                            found = Some(format!("{cand} {next_c}"));
                        } else {
                            found = Some(cand.to_string());
                        }
                        break;
                    }
                }
                found
            };

            if let Some(full_name) = name_opt {
                let mut assigned_station = String::new();
                if let Some(stc) = header_station_col {
                    if let Some(raw_st) = cells.get(stc) {
                        if let Some((_, code)) = crate::model::normalize_station_code(raw_st) {
                            assigned_station = code;
                        }
                    }
                } else {
                    // Tự động nhận diện ô chứa mã máy rõ ràng (VD: "may01", "Máy 07", "PC12") kể cả khi bảng không có dòng tiêu đề
                    for (ci, cell) in cells.iter().enumerate().skip(1) {
                        if Some(ci) == header_name_col || Some(ci) == header_given_col {
                            continue;
                        }
                        let cl = cell.trim().to_lowercase();
                        if cl.starts_with("may") || cl.starts_with("máy") || cl.starts_with("pc") {
                            if let Some((_, code)) = crate::model::normalize_station_code(cell) {
                                assigned_station = code;
                                break;
                            }
                        }
                    }
                }
                let mut scores = Vec::new();
                if include_scores {
                    let cols_to_read: Vec<usize> = if !score_cols.is_empty() {
                        score_cols.clone()
                    } else {
                        (3..cells.len().min(7))
                            .filter(|&i| Some(i) != header_station_col)
                            .collect()
                    };
                    for sc_i in cols_to_read {
                        if Some(sc_i) == header_station_col {
                            continue;
                        }
                        if let Some(raw_sc) = cells.get(sc_i) {
                            let norm = raw_sc.trim().replace(',', ".");
                            if let Ok(val) = norm.parse::<f32>() {
                                if (0.0..=10.0).contains(&val) {
                                    scores.push(val);
                                }
                            }
                        }
                    }
                }
                let score_cells: Vec<String> = scores
                    .iter()
                    .map(|&v| crate::model::format_score_cell(v))
                    .collect();
                cur_students.push(StudentRecord {
                    name: full_name.split_whitespace().collect::<Vec<_>>().join(" "),
                    present: true,
                    scores,
                    score_cells,
                    assigned_station,
                    note: String::new(),
                    picked_this_round: false,
                });
            }
            continue;
        }

        // 3B. Dòng không có STT nhưng có Tên + Mã máy (VD: "Lê Thiên Ân, may01" hoặc "Lê Thiên Ân\tmay01")
        if cells.len() >= 2 && looks_like_vn_name(cells[0].trim()) && cells[0].trim().split_whitespace().count() >= 2 {
            let mut assigned_station = String::new();
            for cell in cells.iter().skip(1) {
                if let Some((_, code)) = crate::model::normalize_station_code(cell) {
                    assigned_station = code;
                    break;
                }
            }
            if !assigned_station.is_empty() {
                cur_students.push(StudentRecord {
                    name: cells[0].split_whitespace().collect::<Vec<_>>().join(" "),
                    present: true,
                    scores: vec![],
                    score_cells: vec![],
                    assigned_station,
                    note: String::new(),
                    picked_this_round: false,
                });
                continue;
            }
        }

        // 4. Dòng đơn giản chỉ có 1 cột họ tên (dán nhanh danh sách tên học sinh)
        if cells.len() == 1 || !cells.iter().skip(1).any(|x| !x.trim().is_empty()) {
            let stripped = cells[0]
                .trim()
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start_matches(['.', ')', '-', ':', ' '])
                .trim();
            if looks_like_vn_name(stripped) && stripped.split_whitespace().count() >= 2 {
                cur_students.push(StudentRecord {
                    name: stripped.split_whitespace().collect::<Vec<_>>().join(" "),
                    present: true,
                    scores: vec![],
                    score_cells: vec![],
                    assigned_station: String::new(),
                    note: String::new(),
                    picked_this_round: false,
                });
            }
        }
    }

    flush_current(&mut out, &mut cur_class_name, &mut cur_students);
    out
}

/// Làm sạch 1 dòng họ tên đơn lẻ khi nhập nhanh từng học sinh.
fn clean_student_line(raw: &str) -> Option<String> {
    let mut parsed = parse_bulk_rosters(raw, "Tạm", false);
    if let Some(cls) = parsed.pop() {
        if let Some(stu) = cls.students.into_iter().next() {
            return Some(stu.name);
        }
    }
    let trimmed = raw
        .trim()
        .trim_matches('"')
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches(['.', ')', '-', ':', ' '])
        .trim();
    if looks_like_vn_name(trimmed) {
        Some(trimmed.split_whitespace().collect::<Vec<_>>().join(" "))
    } else {
        None
    }
}

/// Mở hộp thoại chọn tệp danh sách học sinh (.xlsx, .xls, .csv, .txt) chuẩn UTF-8 luôn nổi trên màn hình
/// và đọc thành chuỗi UTF-8 (giải nén trực tiếp cả nhiều Sheet trong tệp Excel `.xlsx` không cần cài Office).
pub fn pick_and_read_roster_file() -> Option<(std::path::PathBuf, String)> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let tmp = std::env::temp_dir().join(format!("qlpm_pick_roster_{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let tmp_esc = tmp.display().to_string().replace('\'', "''");
        let pick_ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $f=New-Object System.Windows.Forms.Form; $f.TopMost=$true; $f.StartPosition='CenterScreen'; $f.Opacity=0; $f.ShowInTaskbar=$false; \
             $d=New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Title='Chọn tệp Danh sách học sinh / Sổ điểm kèm mã máy (Excel .xlsx, CSV, TXT)'; \
             $d.Filter='Tệp danh sách (*.xlsx;*.csv;*.txt)|*.xlsx;*.csv;*.txt|Tất cả tệp (*.*)|*.*'; \
             if($d.ShowDialog($f) -eq [System.Windows.Forms.DialogResult]::OK){{ \
                 [System.IO.File]::WriteAllText('{tmp_esc}', $d.FileName, [System.Text.UTF8Encoding]::new($false)) \
             }}; \
             $f.Dispose()"
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &pick_ps])
            .creation_flags(0x0800_0000)
            .status();
        let path_str = std::fs::read_to_string(&tmp).ok().map(|s| s.trim().to_string()).unwrap_or_default();
        let _ = std::fs::remove_file(&tmp);
        if path_str.is_empty() {
            return None;
        }
        let path = std::path::PathBuf::from(&path_str);
        let txt = read_roster_file_any(&path).ok()?;
        Some((path, txt))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Đọc tệp `.csv` / `.txt` trực tiếp hoặc trích xuất toàn bộ các Sheet từ tệp Excel `.xlsx`.
pub fn read_roster_file_any(path: &std::path::Path) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext == "xlsx" {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let esc = path.display().to_string().replace('\'', "''");
            let ps = format!(
                r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8;
Add-Type -AssemblyName System.IO.Compression.FileSystem;
$z=[IO.Compression.ZipFile]::OpenRead('{esc}');
$ss=@();
$se=$z.GetEntry('xl/sharedStrings.xml');
if($se){{
  $sr=New-Object IO.StreamReader($se.Open(),[Text.Encoding]::UTF8);
  [xml]$sx=$sr.ReadToEnd(); $sr.Close();
  foreach($si in $sx.sst.si){{
    $ts=$si.SelectNodes('.//*[local-name()="t"]');
    $v=''; foreach($t in $ts){{ $v+=$t.InnerText }}; $ss+=$v
  }}
}}
$wb=$z.GetEntry('xl/workbook.xml');
$snames=@{{}};
if($wb){{
  $wr=New-Object IO.StreamReader($wb.Open(),[Text.Encoding]::UTF8);
  [xml]$wx=$wr.ReadToEnd(); $wr.Close();
  $idx=1;
  foreach($sh in $wx.SelectNodes('//*[local-name()="sheet"]')){{
    $snames["xl/worksheets/sheet$idx.xml"]=$sh.GetAttribute('name');
    $idx++
  }}
}}
$sheets=$z.Entries | Where-Object {{ $_.FullName -like 'xl/worksheets/sheet*.xml' }} | Sort-Object FullName;
foreach($ent in $sheets){{
  if($snames.ContainsKey($ent.FullName)){{
    $sn=$snames[$ent.FullName];
    Write-Output "LỚP: $sn"
  }}
  $rr=New-Object IO.StreamReader($ent.Open(),[Text.Encoding]::UTF8);
  [xml]$rx=$rr.ReadToEnd(); $rr.Close();
  foreach($row in $rx.SelectNodes('//*[local-name()="sheetData"]/*[local-name()="row"]')){{
    $vals=New-Object 'System.Collections.Generic.List[string]';
    foreach($c in $row.SelectNodes('./*[local-name()="c"]')){{
      $r=$c.GetAttribute('r');
      $col=0; foreach($ch in $r.ToCharArray()){{ if($ch -ge 'A' -and $ch -le 'Z'){{ $col=$col*26+([int][char]$ch-64) }} }};
      while($vals.Count -lt $col){{ $vals.Add('') }};
      $t=$c.GetAttribute('t');
      $vn=$c.SelectSingleNode('./*[local-name()="v"]');
      $cv='';
      if($vn){{
        $raw=$vn.InnerText;
        if($t -eq 's' -and [int]$raw -lt $ss.Count){{ $cv=$ss[[int]$raw] }} else {{ $cv=$raw }}
      }} else {{
        $in=$c.SelectSingleNode('.//*[local-name()="t"]');
        if($in){{ $cv=$in.InnerText }}
      }}
      $cv=($cv -replace "[\r\n\t]+"," ").Trim();
      if($col -gt 0){{ $vals[$col-1]=$cv }}
    }}
    if(($vals | Where-Object {{ $_ -ne '' }}).Count -gt 0){{
      Write-Output ($vals -join "`t")
    }}
  }}
}}
$z.Dispose()"#
            );
            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
                .creation_flags(0x0800_0000)
                .output()
                .map_err(|e| e.to_string())?;
            let txt = String::from_utf8_lossy(&out.stdout).to_string();
            if txt.trim().is_empty() {
                return Err("Không đọc được nội dung bảng tính .xlsx.".into());
            }
            return Ok(txt);
        }
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

/// Hợp nhất danh sách các lớp vừa phân tích vào `state.classes`.
pub fn apply_imported_rosters(
    state: &mut AppState,
    imported: Vec<ClassRoster>,
    replace_all: bool,
) -> (usize, usize) {
    if imported.is_empty() {
        return (0, 0);
    }
    if replace_all {
        state.classes.clear();
    }
    let mut cls_count = 0usize;
    let mut stu_count = 0usize;
    let mut last_idx = 0usize;
    for new_cls in imported {
        if new_cls.students.is_empty() {
            continue;
        }
        cls_count += 1;
        stu_count += new_cls.students.len();
        if let Some(pos) = state
            .classes
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(&new_cls.name))
        {
            let has_station_codes = new_cls.students.iter().any(|s| !s.assigned_station.is_empty());
            // Giữ lại điểm cũ của học sinh trùng tên nếu bản nhập mới không mang điểm
            let old_scores: std::collections::HashMap<String, (Vec<f32>, Vec<String>, String)> = state.classes[pos]
                .students
                .iter()
                .map(|s| (s.name.trim().to_lowercase(), (s.scores.clone(), s.score_cells.clone(), s.note.clone())))
                .collect();
            let mut merged_students = new_cls.students;
            for st in &mut merged_students {
                if st.score_cells.is_empty() && st.scores.is_empty() {
                    if let Some((osc, ocells, onote)) = old_scores.get(&st.name.trim().to_lowercase()) {
                        st.scores = osc.clone();
                        st.score_cells = ocells.clone();
                        if st.note.is_empty() {
                            st.note = onote.clone();
                        }
                    }
                }
            }
            state.classes[pos].students = merged_students;
            if has_station_codes {
                state.classes[pos].station_seats.clear();
                state.classes[pos].seats_cleared_manually = false;
            }
            state.classes[pos].ensure_score_grid();
            last_idx = pos;
        } else {
            let mut nc = new_cls;
            nc.ensure_score_grid();
            state.classes.push(nc);
            last_idx = state.classes.len() - 1;
        }
    }
    state.active_class_idx = if replace_all { 0 } else { last_idx };
    state.picker_picked_idx = None;
    state.picker_display = "?".into();
    state.apply_active_class_to_map(true);
    state.mark_dirty();
    let _ = persistence::save_state(state);
    (cls_count, stu_count)
}

/// ================= TAB DANH SÁCH & SỔ ĐIỂM =================
pub fn draw_students_tab(ui: &mut Ui, state: &mut AppState) {
    ui.add_space(6.0);

    // Hộp thoại Nhập danh sách hàng loạt thông minh (cố định chiều cao khung văn bản để nút NẠP & LƯU luôn hiển thị rõ ràng!)
    if state.show_bulk_import_modal {
        let mut open = true;
        let mut close_after = false;
        let mut trigger_commit = false;
        egui::Window::new("⚡ Nhập danh sách học sinh hàng loạt (Excel / CSV / vnEdu / SMAS)")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size([700.0, 515.0])
            .show(ui.ctx(), |ui| {
                // Tính trước kết quả nhận diện để hiển thị ngay trên thanh nút trên cùng!
                let preview = parse_bulk_rosters(
                    &state.bulk_import_text,
                    &state.bulk_import_default_class,
                    state.bulk_import_with_scores,
                );
                let total_cls = preview.len();
                let total_stu: usize = preview.iter().map(|c| c.students.len()).sum();
                let can_import = total_stu > 0;

                // THANH NÚT THAO TÁC CHÍNH Ở NGAY TRÊN CÙNG (không bao giờ bị trôi khuất!)
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("📂 1. Chọn tệp Excel / CSV / TXT")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(BLUE2)
                            .min_size(Vec2::new(200.0, 36.0)),
                        )
                        .clicked()
                    {
                        if let Some((path, content)) = pick_and_read_roster_file() {
                            if state.bulk_import_default_class.trim().is_empty() {
                                state.bulk_import_default_class = path
                                    .file_stem()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_default();
                            }
                            state.bulk_import_text = content;
                            state.toast(format!("Đã đọc tệp: {} — bấm '💾 NẠP & LƯU NGAY' để lưu!", path.display()), false);
                        }
                    }

                    if ui
                        .add_sized(Vec2::new(150.0, 36.0), egui::Button::new("📋 Dán từ Clipboard"))
                        .clicked()
                    {
                        if let Ok(out) = std::process::Command::new("powershell")
                            .args([
                                "-NoProfile",
                                "-STA",
                                "-Command",
                                "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Clipboard -Raw",
                            ])
                            .output()
                        {
                            let clip = String::from_utf8_lossy(&out.stdout).to_string();
                            if !clip.trim().is_empty() {
                                state.bulk_import_text = clip;
                            }
                        }
                    }

                    let save_lbl = if can_import {
                        format!("💾 NẠP & LƯU NGAY ({total_cls} lớp · {total_stu} HS)")
                    } else {
                        "💾 NẠP & LƯU DANH SÁCH".to_string()
                    };
                    if ui
                        .add_enabled(
                            can_import,
                            egui::Button::new(RichText::new(save_lbl).size(13.5).strong().color(Color32::WHITE))
                                .fill(OK)
                                .min_size(Vec2::new(245.0, 36.0)),
                        )
                        .clicked()
                    {
                        trigger_commit = true;
                    }

                    if !state.bulk_import_text.is_empty() && ui.button("Xóa ô").clicked() {
                        state.bulk_import_text.clear();
                    }
                });

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    let cls_hint = state.settings.education_level.class_hint();
                    ui.label("Tên lớp mặc định (nếu bảng không ghi 'LỚP: ...'):");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.bulk_import_default_class)
                            .desired_width(155.0)
                            .hint_text(cls_hint),
                    );
                    ui.separator();
                    ui.checkbox(
                        &mut state.bulk_import_with_scores,
                        "Lấy kèm điểm ĐĐG TX",
                    );
                    ui.checkbox(
                        &mut state.bulk_import_replace_existing,
                        "Xóa các lớp cũ trước khi nạp",
                    );
                });

                // KHUNG XEM TRƯỚC TRỰC TIẾP NGAY PHÍA TRÊN Ô NHẬP
                ui.add_space(6.0);
                egui::Frame::NONE
                    .fill(if can_import {
                        Color32::from_rgb(0xF0, 0xFD, 0xF4)
                    } else {
                        Color32::from_rgb(0xF8, 0xFA, 0xFC)
                    })
                    .stroke(Stroke::new(1.2_f32, if can_import { OK } else { LINE }))
                    .corner_radius(6.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if !can_import {
                            ui.label(
                                RichText::new("Hướng dẫn: Chọn tệp Excel (.xlsx) / CSV ở trên, hoặc nhấn Ctrl+V dán toàn bộ bảng điểm vnEdu / SMAS vào ô dưới rồi bấm '💾 NẠP & LƯU NGAY'.")
                                    .size(12.0)
                                    .color(MUTED),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "✔ Đã nhận diện: {total_cls} lớp học — Tổng cộng {total_stu} học sinh (Sẵn sàng nạp & lưu!)"
                                ))
                                .strong()
                                .color(OK),
                            );
                            let summary: Vec<String> = preview
                                .iter()
                                .map(|c| format!("{} ({} HS)", c.name, c.students.len()))
                                .collect();
                            egui::ScrollArea::vertical().id_salt("prev_cls_sc").max_height(42.0).show(ui, |ui| {
                                ui.label(RichText::new(summary.join("  ·  ")).size(11.5).color(INK));
                            });
                        }
                    });

                // Ô VĂN BẢN ĐƯỢC ĐẶT TRONG KHUNG CUỘN CỐ ĐỊNH CHIỀU CAO (230px) ĐỂ KHÔNG ĐẨY TRÔI NÚT LƯU!
                ui.add_space(6.0);
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(6.0)
                    .inner_margin(4.0)
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("bulk_import_txt_scroll")
                            .max_height(225.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut state.bulk_import_text)
                                        .desired_rows(10)
                                        .desired_width(f32::INFINITY)
                                        .frame(false)
                                        .hint_text(
                                            "Dán (Ctrl+V) danh sách học sinh hoặc nguyên bảng điểm nhiều lớp từ Excel / vnEdu vào đây...",
                                        ),
                                );
                            });
                    });

                // THANH NÚT DƯỚI CÙNG LUÔN CỐ ĐỊNH TRONG TẦM MẮT
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            can_import,
                            egui::Button::new(
                                RichText::new(format!(
                                    "💾 NẠP & LƯU VÀO PHẦN MỀM ({total_cls} lớp · {total_stu} học sinh)"
                                ))
                                .size(14.5)
                                .strong()
                                .color(Color32::WHITE),
                            )
                            .fill(ACCENT)
                            .min_size(Vec2::new(360.0, 38.0)),
                        )
                        .clicked()
                    {
                        trigger_commit = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_sized(Vec2::new(90.0, 38.0), egui::Button::new("Đóng")).clicked() {
                            close_after = true;
                        }
                    });
                });

                if trigger_commit && can_import {
                    let replace = state.bulk_import_replace_existing;
                    let (c_cnt, s_cnt) = apply_imported_rosters(state, preview, replace);
                    state.bulk_import_text.clear();
                    state.toast(
                        format!("🎉 Đã nạp & lưu thành công {c_cnt} lớp học ({s_cnt} học sinh)!"),
                        false,
                    );
                    close_after = true;
                }
            });
        state.show_bulk_import_modal = open && !close_after;
    }

    egui::SidePanel::left("cls_list_panel")
        .default_width(285.0)
        .frame(card_frame())
        .show_inside(ui, |ui| {
            if ui
                .add_sized(
                    Vec2::new(ui.available_width(), 36.0),
                    egui::Button::new(
                        RichText::new("⚡ Nhập HS hàng loạt (Excel / CSV / vnEdu)")
                            .size(12.5)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(OK),
                )
                .on_hover_text("Nhập 1 lần toàn bộ nhiều lớp từ tệp Sổ điểm vnEdu / SMAS (.xlsx, .csv) hoặc dán từ Excel")
                .clicked()
            {
                state.show_bulk_import_modal = true;
            }
            ui.add_space(8.0);

            let total_all_students: usize = state.classes.iter().map(|c| c.students.len()).sum();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Danh sách lớp ({} lớp · {} HS)",
                        state.classes.len(),
                        total_all_students
                    ))
                    .strong()
                    .size(13.5)
                    .color(BLUE3),
                );
                if !state.classes.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("Xóa hết").color(DANGER).size(11.0)))
                            .on_hover_text("Xóa toàn bộ các lớp hiện có để nhập lại từ đầu")
                            .clicked()
                        {
                            state.classes.clear();
                            state.active_class_idx = 0;
                            state.picker_picked_idx = None;
                            state.picker_display = "?".into();
                            state.mark_dirty();
                            state.toast("Đã xóa toàn bộ danh sách lớp học.", false);
                        }
                    });
                }
            });
            ui.add_space(4.0);

            if state.classes.is_empty() {
                ui.label(RichText::new("(Chưa có lớp học nào)").size(12.0).color(MUTED));
            } else {
                let mut delete_cls_idx: Option<usize> = None;
                let mut switch_to_idx: Option<usize> = None;
                egui::ScrollArea::vertical()
                    .id_salt("cls_scroll")
                    .max_height(340.0)
                    .show(ui, |ui| {
                        for (i, c) in state.classes.iter().enumerate() {
                            let sel = state.active_class_idx == i;
                            ui.horizontal(|ui| {
                                if ui
                                    .selectable_label(sel, format!("{} ({} HS)", c.name, c.students.len()))
                                    .clicked()
                                {
                                    switch_to_idx = Some(i);
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("✕").color(DANGER).size(11.0)))
                                        .on_hover_text("Xóa lớp này")
                                        .clicked()
                                    {
                                        delete_cls_idx = Some(i);
                                    }
                                });
                            });
                        }
                    });
                if let Some(si) = switch_to_idx {
                    state.switch_active_class(si);
                }
                if let Some(di) = delete_cls_idx {
                    let removed = state.classes.remove(di).name;
                    if state.active_class_idx >= state.classes.len() {
                        state.active_class_idx = state.classes.len().saturating_sub(1);
                    }
                    state.picker_picked_idx = None;
                    state.mark_dirty();
                    state.toast(format!("Đã xóa '{removed}'."), false);
                }
            }

            ui.separator();
            ui.label(RichText::new("+ Tạo nhanh 1 lớp lẻ").strong().color(BLUE3));
            ui.horizontal(|ui| {
                let cls_hint = state.settings.education_level.class_hint();
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_class_name)
                        .desired_width(ui.available_width() - 72.0)
                        .hint_text(cls_hint),
                );
                if ui
                    .add(egui::Button::new(RichText::new("+ Tạo").color(Color32::WHITE)).fill(ACCENT))
                    .clicked()
                {
                    let cname = state.new_class_name.trim().to_string();
                    if cname.is_empty() {
                        state.toast(format!("Vui lòng nhập Tên lớp ({cls_hint})."), true);
                    } else {
                        state.save_active_class_map_snapshot();
                        state.classes.push(ClassRoster {
                            name: cname.clone(),
                            seats_per_desk: 2,
                            score_columns: crate::model::default_score_columns(),
                            students: vec![],
                            round: 1,
                            station_seats: std::collections::HashMap::new(),
                            station_positions: std::collections::HashMap::new(),
                            seats_cleared_manually: false,
                        });
                        state.active_class_idx = state.classes.len() - 1;
                        state.apply_active_class_to_map(true);
                        state.new_class_name.clear();
                        state.mark_dirty();
                        state.toast(format!("Đã tạo lớp '{cname}'!"), false);
                    }
                }
            });
        });

    egui::CentralPanel::default().frame(card_frame()).show_inside(ui, |ui| {
        if state.classes.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(50.0);
                ui.label(
                    RichText::new("Danh sách lớp học đang trống")
                        .size(18.0)
                        .strong()
                        .color(BLUE3),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Thầy/cô có thể nhập tự động tất cả các lớp dạy cùng lúc từ tệp Sổ điểm Excel (.xlsx) / CSV của vnEdu, SMAS\n\
                         (tự động nhận diện LỚP: 6E, 6G, 7D, 8E, 9H... và lọc sạch dòng trống, thống kê cuối trang).",
                    )
                    .size(13.0)
                    .color(MUTED),
                );
                ui.add_space(14.0);
                if ui
                    .add_sized(
                        Vec2::new(340.0, 42.0),
                        egui::Button::new(
                            RichText::new("⚡ Mở Nhập học sinh hàng loạt (Excel / CSV / vnEdu)")
                                .size(14.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(OK),
                    )
                    .clicked()
                {
                    state.show_bulk_import_modal = true;
                }
            });
            return;
        }

        if state.active_class_idx >= state.classes.len() {
            state.active_class_idx = 0;
        }

        let mut delete_active_class = false;
        let mut clear_all_students = false;
        let mut toast_msg: Option<(String, bool)> = None;
        let mut go_picker = false;
        let mut dirty = false;

        let active_cls_id = state.active_class_idx;
        let add_single_buf = &mut state.add_student_single;
        let add_bulk_buf = &mut state.add_students_existing_bulk;
        let show_bulk = &mut state.show_bulk_add_existing;
        let new_col_buf = &mut state.new_score_col_name;
        let cls = &mut state.classes[active_cls_id];
        cls.ensure_score_grid();

        ui.horizontal(|ui| {
            ui.label(RichText::new("Lớp:").strong().color(BLUE3));
            if ui.add(egui::TextEdit::singleline(&mut cls.name).desired_width(120.0)).changed() {
                dirty = true;
            }
            ui.label("HS/bàn:");
            if ui.add(egui::DragValue::new(&mut cls.seats_per_desk).range(1..=4)).changed() {
                dirty = true;
            }
            ui.label(RichText::new(format!("({} HS · {} cột điểm)", cls.students.len(), cls.score_columns.len())).size(12.0).color(MUTED));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("🗑 Xóa lớp này").color(DANGER))).clicked() {
                    delete_active_class = true;
                }
                if ui.button("Xuất Excel (CSV)").clicked() {
                    let mut headers: Vec<String> = vec!["STT".into(), "Họ và tên".into(), "Điểm danh".into()];
                    for col_title in &cls.score_columns {
                        headers.push(col_title.clone());
                    }
                    headers.push("Trung bình".into());
                    headers.push("Ghi chú".into());
                    let header_refs: Vec<&str> = headers.iter().map(|s| s.as_str()).collect();

                    let rows: Vec<Vec<String>> = cls
                        .students
                        .iter()
                        .enumerate()
                        .map(|(i, st)| {
                            let mut r = vec![
                                format!("{}", i + 1),
                                st.name.clone(),
                                if st.present { "Có mặt".into() } else { "Vắng".into() },
                            ];
                            for ci in 0..cls.score_columns.len() {
                                r.push(st.score_cells.get(ci).cloned().unwrap_or_default());
                            }
                            r.push(st.avg().map(|v| format!("{v:.2}")).unwrap_or_default());
                            r.push(st.note.clone());
                            r
                        })
                        .collect();
                    let safe_name = format!("so_diem_{}.csv", cls.name.replace(' ', "_"));
                    match persistence::export_csv(&safe_name, &header_refs, &rows) {
                        Ok(p) => {
                            persistence::open_in_explorer(p.parent().unwrap_or(&p));
                            toast_msg = Some((format!("Đã xuất bảng điểm nhiều cột ra: {}", p.display()), false));
                        }
                        Err(e) => toast_msg = Some((format!("Lỗi xuất CSV: {e}"), true)),
                    }
                }
                if ui.add(egui::Button::new(RichText::new("Mở Quay gọi tên").color(Color32::WHITE)).fill(PURPLE)).clicked() {
                    go_picker = true;
                }
                if ui.add(egui::Button::new(RichText::new("💾 Lưu bảng điểm").strong().color(Color32::WHITE)).fill(OK)).clicked() {
                    dirty = true;
                    toast_msg = Some(("✔ Đã lưu toàn bộ danh sách lớp & bảng điểm vào ổ đĩa!".into(), false));
                }
            });
        });

        ui.add_space(6.0);
        // Thanh công cụ thêm học sinh + thêm cột điểm như Excel
        ui.horizontal_wrapped(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(add_single_buf)
                    .desired_width(195.0)
                    .hint_text("Nhập họ và tên HS mới..."),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.add(egui::Button::new(RichText::new("+ Thêm HS").color(Color32::WHITE)).fill(OK)).clicked() || enter)
                && !add_single_buf.trim().is_empty()
            {
                if let Some(clean) = clean_student_line(add_single_buf) {
                    let n_cols = cls.score_columns.len();
                    cls.students.push(StudentRecord {
                        name: clean.clone(),
                        present: true,
                        scores: vec![],
                        score_cells: vec![String::new(); n_cols],
                        assigned_station: String::new(),
                        note: String::new(),
                        picked_this_round: false,
                    });
                    dirty = true;
                    toast_msg = Some((format!("Đã thêm học sinh '{clean}'."), false));
                }
                add_single_buf.clear();
                if enter {
                    resp.request_focus();
                }
            }
            if ui.selectable_label(*show_bulk, "📋 Dán thêm HS").clicked() {
                *show_bulk = !*show_bulk;
            }

            ui.separator();
            ui.add(
                egui::TextEdit::singleline(new_col_buf)
                    .desired_width(145.0)
                    .hint_text("Tên cột (VD: TX 4, TH 1...)"),
            );
            if ui
                .add(egui::Button::new(RichText::new("➕ Thêm cột điểm").strong().color(Color32::WHITE)).fill(ACCENT))
                .on_hover_text("Thêm một cột điểm mới vào bảng điểm của lớp này")
                .clicked()
            {
                let col_title = if new_col_buf.trim().is_empty() {
                    format!("TX {}", cls.score_columns.len() + 1)
                } else {
                    new_col_buf.trim().to_string()
                };
                cls.score_columns.push(col_title.clone());
                let n_cols = cls.score_columns.len();
                for st in &mut cls.students {
                    st.score_cells.resize(n_cols, String::new());
                }
                new_col_buf.clear();
                dirty = true;
                toast_msg = Some((format!("Đã thêm cột điểm '{col_title}'!"), false));
            }

            if !cls.students.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Xóa hết HS lớp này").color(DANGER).size(11.5)))
                        .clicked()
                    {
                        clear_all_students = true;
                    }
                });
            }
        });

        if *show_bulk {
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(Color32::from_rgb(0xF8, 0xFA, 0xFC))
                .stroke(Stroke::new(1.0_f32, LINE))
                .corner_radius(6.0)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("💾 Nạp & Lưu tất cả vào lớp này").strong().color(Color32::WHITE)).fill(OK))
                            .clicked()
                        {
                            let n_cols = cls.score_columns.len();
                            let mut added: Vec<StudentRecord> = parse_bulk_rosters(add_bulk_buf, "Tạm", false)
                                .into_iter()
                                .flat_map(|c| c.students)
                                .collect();
                            for s in &mut added {
                                s.score_cells.resize(n_cols, String::new());
                            }
                            let n = added.len();
                            cls.students.extend(added);
                            add_bulk_buf.clear();
                            *show_bulk = false;
                            dirty = true;
                            toast_msg = Some((format!("✔ Đã nạp & lưu thêm {n} học sinh vào lớp!"), false));
                        }
                        if ui.button("📋 Dán từ Clipboard").clicked() {
                            if let Ok(out) = std::process::Command::new("powershell")
                                .args([
                                    "-NoProfile",
                                    "-STA",
                                    "-Command",
                                    "[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Clipboard -Raw",
                                ])
                                .output()
                            {
                                let clip = String::from_utf8_lossy(&out.stdout).to_string();
                                if !clip.trim().is_empty() {
                                    *add_bulk_buf = clip;
                                }
                            }
                        }
                        if ui.button("Đóng").clicked() {
                            *show_bulk = false;
                        }
                    });
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("single_cls_bulk_sc")
                        .max_height(130.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(add_bulk_buf)
                                    .desired_rows(5)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("Dán danh sách nhiều học sinh (mỗi dòng 1 họ tên hoặc bảng Excel) vào đây rồi bấm '💾 Nạp & Lưu tất cả vào lớp này'..."),
                            );
                        });
                });
        }

        ui.add_space(3.0);
        ui.label(
            RichText::new("💡 Mẹo nhập nhanh như Excel: Bấm vào ô điểm gõ số (VD: 8, 8.5 hoặc 8,5) rồi nhấn Enter / Mũi tên xuống (↓) để nhảy thẳng xuống học sinh tiếp theo cùng cột; nhấn Tab để sang cột kế bên. Bấm vào tiêu đề cột để đổi tên cột.")
                .size(11.3)
                .color(MUTED),
        );
        ui.separator();

        let mut del_stu_idx: Option<usize> = None;
        let mut del_col_idx: Option<usize> = None;
        let mut focus_target: Option<egui::Id> = None;

        let n_cols = cls.score_columns.len();
        let n_students = cls.students.len();

        egui::ScrollArea::both()
            .id_salt("excel_gradebook_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if n_students == 0 {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Lớp này chưa có học sinh nào — hãy nhập họ tên ở ô phía trên hoặc bấm '⚡ Nhập HS hàng loạt'.")
                                .color(MUTED),
                        );
                    });
                    return;
                }

                egui::Grid::new("excel_gradebook_tbl")
                    .striped(true)
                    .num_columns(6 + n_cols + 1)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        // DÒNG TIÊU ĐỀ BẢNG ĐIỂM (sửa trực tiếp tên cột + nút xóa cột)
                        ui.label(RichText::new("STT").strong().color(BLUE3));
                        ui.label(RichText::new("Họ và tên học sinh").strong().color(BLUE3));
                        ui.label(RichText::new("Mã máy").strong().color(BLUE3));
                        ui.label(RichText::new("Có mặt").strong().color(BLUE3));

                        let can_del_col = n_cols > 1;
                        for (ci, col_name) in cls.score_columns.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(col_name)
                                            .desired_width(58.0)
                                            .horizontal_align(egui::Align::Center)
                                            .font(egui::FontId::proportional(12.0)),
                                    )
                                    .on_hover_text("Bấm để sửa tên cột điểm")
                                    .changed()
                                {
                                    dirty = true;
                                }
                                if can_del_col
                                    && ui
                                        .add(egui::Button::new(RichText::new("×").color(DANGER).size(11.0)).frame(false))
                                        .on_hover_text("Xóa cột điểm này")
                                        .clicked()
                                {
                                    del_col_idx = Some(ci);
                                }
                            });
                        }

                        ui.label(RichText::new("ĐTB").strong().color(PURPLE));
                        ui.label(RichText::new("Ghi chú / Nhận xét").strong().color(BLUE3));
                        ui.label(RichText::new("Xóa").strong().color(MUTED));
                        ui.end_row();

                        // CÁC DÒNG HỌC SINH VÀ Ô ĐIỂM NHẬP TAY NHƯ EXCEL
                        for (i, st) in cls.students.iter_mut().enumerate() {
                            ui.label(RichText::new(format!("{}", i + 1)).color(MUTED));

                            if ui
                                .add(egui::TextEdit::singleline(&mut st.name).desired_width(185.0))
                                .changed()
                            {
                                dirty = true;
                            }

                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut st.assigned_station)
                                        .desired_width(58.0)
                                        .hint_text("may01"),
                                )
                                .on_hover_text("Mã máy học sinh ngồi (VD: may01, may07...)")
                                .changed()
                            {
                                dirty = true;
                            }

                            if ui.checkbox(&mut st.present, "").changed() {
                                dirty = true;
                            }

                            let mut row_score_changed = false;
                            for ci in 0..n_cols {
                                let cell_id = egui::Id::new(("xl_sc_cell", active_cls_id, i, ci));
                                let raw_val = &mut st.score_cells[ci];
                                let trimmed = raw_val.trim();
                                let parsed = crate::model::parse_score_cell(trimmed);
                                let invalid = !trimmed.is_empty() && parsed.is_none();

                                let text_col = if invalid {
                                    DANGER
                                } else if let Some(v) = parsed {
                                    if v >= 8.0 {
                                        Color32::from_rgb(0x15, 0x80, 0x3D)
                                    } else if v < 5.0 {
                                        DANGER
                                    } else {
                                        INK
                                    }
                                } else {
                                    INK
                                };

                                let edit = egui::TextEdit::singleline(raw_val)
                                    .id(cell_id)
                                    .desired_width(64.0)
                                    .horizontal_align(egui::Align::Center)
                                    .text_color(text_col);

                                let resp = if invalid {
                                    egui::Frame::NONE
                                        .stroke(Stroke::new(1.5_f32, DANGER))
                                        .corner_radius(3.0)
                                        .show(ui, |ui| ui.add(edit))
                                        .inner
                                } else {
                                    ui.add(edit)
                                };

                                if resp.changed() {
                                    row_score_changed = true;
                                    dirty = true;
                                }

                                // Điều hướng bàn phím kiểu Excel: Enter / ↓ nhảy xuống dòng dưới cùng cột; ↑ nhảy lên dòng trên
                                if resp.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter)) {
                                    // Chuẩn hóa dấu phẩy thành dấu chấm khi nhấn Enter
                                    if raw_val.contains(',') {
                                        *raw_val = raw_val.trim().replace(',', ".");
                                        row_score_changed = true;
                                    }
                                    if i + 1 < n_students {
                                        focus_target = Some(egui::Id::new(("xl_sc_cell", active_cls_id, i + 1, ci)));
                                    }
                                } else if resp.has_focus() {
                                    if ui.input(|inp| inp.key_pressed(egui::Key::ArrowDown)) && i + 1 < n_students {
                                        focus_target = Some(egui::Id::new(("xl_sc_cell", active_cls_id, i + 1, ci)));
                                    } else if ui.input(|inp| inp.key_pressed(egui::Key::ArrowUp)) && i > 0 {
                                        focus_target = Some(egui::Id::new(("xl_sc_cell", active_cls_id, i - 1, ci)));
                                    }
                                }

                                if invalid {
                                    resp.on_hover_text("Điểm hợp lệ nằm trong khoảng 0 đến 10 (VD: 8, 8.5 hoặc 8,5)");
                                }
                            }

                            if row_score_changed {
                                st.sync_scores_from_cells();
                            }

                            let avg_str = st.avg().map(|v| format!("{v:.1}")).unwrap_or_else(|| "—".into());
                            ui.label(RichText::new(avg_str).strong().color(PURPLE));

                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut st.note)
                                        .desired_width(145.0)
                                        .hint_text("Nhận xét..."),
                                )
                                .changed()
                            {
                                dirty = true;
                            }

                            if ui
                                .add(egui::Button::new(RichText::new("✕").color(DANGER).size(11.5)))
                                .on_hover_text("Xóa học sinh này khỏi lớp")
                                .clicked()
                            {
                                del_stu_idx = Some(i);
                            }
                            ui.end_row();
                        }
                    });
            });

        if let Some(target_id) = focus_target {
            ui.memory_mut(|m| m.request_focus(target_id));
        }
        if let Some(ci) = del_col_idx {
            if cls.score_columns.len() > 1 && ci < cls.score_columns.len() {
                let removed_col = cls.score_columns.remove(ci);
                for st in &mut cls.students {
                    if ci < st.score_cells.len() {
                        st.score_cells.remove(ci);
                    }
                    st.sync_scores_from_cells();
                }
                dirty = true;
                toast_msg = Some((format!("Đã xóa cột điểm '{removed_col}'."), false));
            }
        }

        if let Some(si) = del_stu_idx {
            let removed = cls.students.remove(si).name;
            dirty = true;
            toast_msg = Some((format!("Đã xóa học sinh '{removed}'."), false));
        }
        if clear_all_students {
            cls.students.clear();
            dirty = true;
            toast_msg = Some(("Đã xóa trắng danh sách học sinh của lớp này.".into(), false));
        }
        if delete_active_class {
            let removed = state.classes.remove(state.active_class_idx).name;
            state.active_class_idx = state.classes.len().saturating_sub(1);
            state.picker_picked_idx = None;
            dirty = true;
            toast_msg = Some((format!("Đã xóa lớp '{removed}'."), false));
        }
        if dirty {
            state.mark_dirty();
        }
        if let Some((m, err)) = toast_msg {
            state.toast(m, err);
        }
        if go_picker {
            state.active_tab = MainTab::Picker;
        }
    });
}

/// ================= TAB CHỌN NGẪU NHIÊN =================
pub fn draw_picker_tab(ui: &mut Ui, state: &mut AppState) {
    ui.add_space(6.0);
    let cls_idx = state.active_class_idx;
    let round = state.classes.get(cls_idx).map(|c| c.round).unwrap_or(1);
    let total = state.classes.get(cls_idx).map(|c| c.students.len()).unwrap_or(0);
    let remaining = state
        .classes
        .get(cls_idx)
        .map(|c| c.students.iter().filter(|s| !s.picked_this_round).count())
        .unwrap_or(0);

    ui.columns(2, |cols| {
        card_frame().show(&mut cols[0], |ui| {
            ui.horizontal(|ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xFE, 0xF3, 0xC7))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(10, 3))
                    .show(ui, |ui| {
                        ui.label(RichText::new(format!("LẦN {round} · Còn {remaining}/{total} HS")).strong().color(Color32::from_rgb(0x92, 0x40, 0x0E)));
                    });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Đặt lại lượt").clicked() {
                        if let Some(c) = state.classes.get_mut(cls_idx) {
                            for s in &mut c.students {
                                s.picked_this_round = false;
                            }
                            c.round = 1;
                        }
                        state.picker_display = "?".into();
                        state.picker_picked_idx = None;
                    }
                });
            });
            ui.add_space(10.0);

            // Gradient-style Stage Banner (style.css .pick-display)
            egui::Frame::NONE
                .fill(BLUE3)
                .stroke(Stroke::new(2.0_f32, AMBER))
                .corner_radius(10.0)
                .inner_margin(28.0)
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("SẴN SÀNG QUAY GỌI TÊN NGẪU NHIÊN").size(12.5).color(Color32::from_rgb(0xFD, 0xE0, 0x47)));
                        ui.add_space(10.0);
                        ui.label(RichText::new(&state.picker_display).size(34.0).strong().color(Color32::WHITE));
                        ui.add_space(6.0);
                    });
                });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let go_btn = egui::Button::new(RichText::new("▶ QUAY GỌI TÊN NGAY").size(15.0).strong().color(Color32::WHITE))
                    .fill(OK)
                    .min_size(Vec2::new(210.0, 38.0));
                if ui.add(go_btn).clicked() && total > 0 {
                    state.picker_spinning = true;
                    state.picker_spin_timer = 1.4;
                }
                ui.checkbox(&mut state.picker_no_repeat, "Không lặp lại");
                ui.checkbox(&mut state.picker_show_on_stations, "Hiện lên máy HS");
            });

            // Quick 0..10 scoring row for picked student
            let mut graded: Option<(String, f32)> = None;
            if let Some(si) = state.picker_picked_idx {
                if let Some(stu_name) = state
                    .classes
                    .get(cls_idx)
                    .and_then(|c| c.students.get(si))
                    .map(|s| s.name.clone())
                {
                    ui.add_space(10.0);
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0xFA, 0xF5, 0xFF))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xE9, 0xD5, 0xFF)))
                        .corner_radius(8.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(format!("Chấm điểm nhanh cho: {stu_name}")).strong().color(PURPLE));
                            ui.horizontal_wrapped(|ui| {
                                for sc in [5.0_f32, 6.0, 7.0, 7.5, 8.0, 8.5, 9.0, 9.5, 10.0] {
                                    if ui.button(format!("{sc:.1}")).clicked() {
                                        graded = Some((stu_name.clone(), sc));
                                    }
                                }
                            });
                        });
                    if let Some((_, sc)) = &graded {
                        if let Some(cls_mut) = state.classes.get_mut(cls_idx) {
                            cls_mut.record_quick_score(si, *sc);
                        }
                    }
                }
            }
            if let Some((n, sc)) = graded {
                state.mark_dirty();
                state.toast(format!("Đã chấm {sc:.1} điểm cho {n} (lưu vào Sổ điểm)."), false);
            }
        });

        card_frame().show(&mut cols[1], |ui| {
            ui.label(RichText::new("Vinh danh Top điểm & Danh sách lớp").strong().size(15.0).color(BLUE3));
            ui.add(egui::TextEdit::singleline(&mut state.picker_search).desired_width(f32::INFINITY).hint_text("Tìm tên học sinh..."));
            ui.add_space(6.0);
            let q = state.picker_search.to_lowercase();
            let mut manual_pick = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                if let Some(cls) = state.classes.get(cls_idx) {
                    let mut rows: Vec<(usize, &StudentRecord)> = cls.students.iter().enumerate().collect();
                    rows.sort_by(|a, b| {
                        b.1.avg()
                            .unwrap_or(-1.0)
                            .partial_cmp(&a.1.avg().unwrap_or(-1.0))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    for (si, st) in rows {
                        if !q.is_empty() && !st.name.to_lowercase().contains(&q) {
                            continue;
                        }
                        ui.horizontal(|ui| {
                            let label = if st.picked_this_round {
                                RichText::new(&st.name).strikethrough().color(MUTED)
                            } else {
                                RichText::new(&st.name).strong()
                            };
                            ui.label(label);
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Chọn").clicked() {
                                    manual_pick = Some(si);
                                }
                                if let Some(avg) = st.avg() {
                                    ui.label(RichText::new(format!("TB: {avg:.1}")).color(PURPLE).strong());
                                }
                            });
                        });
                        ui.separator();
                    }
                }
            });
            if let Some(si) = manual_pick {
                if let Some(st) = state.classes.get_mut(cls_idx).and_then(|c| c.students.get_mut(si)) {
                    st.picked_this_round = true;
                    state.picker_display = st.name.clone();
                    state.picker_picked_idx = Some(si);
                }
            }
        });
    });
}

fn export_quiz_files(state: &mut AppState, idx: usize) {
    let Some(qz) = state.quizzes.get(idx).cloned() else { return };
    let out_dir = persistence::exports_dir();
    let slug: String = qz
        .title
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .take(36)
        .collect();
    let json_path = out_dir.join(format!("DeTracNghiem_{slug}.json"));
    let txt_path = out_dir.join(format!("DeTracNghiem_{slug}.txt"));

    if let Ok(j) = serde_json::to_string_pretty(&qz) {
        let _ = std::fs::write(&json_path, j);
    }

    let mut txt = format!(
        "ĐỀ TRẮC NGHIỆM: {}\r\nMôn: {}  |  Khối: {}  |  Bài: {}\r\n--------------------------------------------------------\r\n\r\n",
        qz.title, qz.subject, qz.grade, qz.lesson
    );
    let letters = ['A', 'B', 'C', 'D'];
    for (i, q) in qz.questions.iter().enumerate() {
        txt.push_str(&format!("Câu {}: {}\r\n", i + 1, q.text));
        for k in 0..4 {
            txt.push_str(&format!("  {}. {}\r\n", letters[k], q.options[k]));
        }
        txt.push_str(&format!("  Đáp án: {}\r\n\r\n", letters[q.correct.min(3)]));
    }
    match std::fs::write(&txt_path, txt) {
        Ok(()) => {
            persistence::open_in_explorer(&out_dir);
            state.toast(format!("Đã xuất đề ra .json & .txt tại: {}", out_dir.display()), false);
        }
        Err(e) => state.toast(format!("Lỗi xuất đề: {e}"), true),
    }
}

fn import_quiz_file(state: &mut AppState) {
    let raw = state.quiz_import_path.trim().trim_matches('"');
    let path = if raw.is_empty() {
        let Some(p) = crate::exam_server::pick_exam_file_dialog() else {
            return;
        };
        state.quiz_import_path = p.display().to_string();
        p
    } else {
        let p = std::path::PathBuf::from(raw);
        if p.exists() {
            p
        } else {
            persistence::exports_dir().join(raw)
        }
    };
    let def_grade = state.settings.education_level.default_grade();
    match crate::exam_server::parse_file_to_quiz_set(&path, def_grade) {
        Ok(qz) => {
            let cnt = qz.questions.len();
            let title = qz.title.clone();
            state.quizzes.push(qz);
            state.selected_quiz_idx = state.quizzes.len() - 1;
            state.mark_dirty();
            state.toast(format!("✔ Đã nạp '{title}' ({cnt} câu hỏi) từ tệp thành công!"), false);
        }
        Err(e) => state.toast(e, true),
    }
}
