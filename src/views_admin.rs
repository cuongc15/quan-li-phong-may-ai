use crate::lan;
use crate::model::{AppState, DeployJobStatus, QuickLaunchItem, RepairLogEntry, SettingsGroup, TechGroup};
use crate::persistence;
use crate::theme::{ACCENT, AMBER, BLUE, BLUE2, BLUE3, DANGER, INK, LINE, MUTED, OK, PANEL, PURPLE};
use crate::views_learning::card_frame;
use crate::views_room::{
    camera_snaps_folder, find_agent_binary, find_installer_folder, paint_workstation_screen, save_camera_snapshot,
};
use egui::{Color32, RichText, Sense, Stroke, Ui, Vec2};
use qlpm_common::proto::ToAgent;

/// Gói nhị phân `MayTram.exe` chuẩn được nhúng trực tiếp vào phần mềm Máy chủ Giáo viên,
/// đảm bảo nâng cấp máy trạm từ máy chủ LUÔN thành công (chỉ ~2 MB, nhanh gấp 8 lần bộ cài đầy đủ và không bao giờ thiếu tệp hoặc lấy nhầm bản cũ).
const EMBEDDED_AGENT_BYTES: &[u8] = include_bytes!("../target/release/MayTram.exe");

/// Nhúng ảnh mã QR VietQR ủng hộ tác giả (hiển thị trong mục Giới thiệu phần mềm).
const DONATE_QR_BYTES: &[u8] = include_bytes!("../assets/donate_qr.jpg");

fn donate_qr_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<egui::TextureHandle>>> =
        std::sync::OnceLock::new();
    let lock = CACHE.get_or_init(|| std::sync::Mutex::new(None));
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tex) = guard.as_ref() {
        return Some(tex.clone());
    }
    let img = image::load_from_memory(DONATE_QR_BYTES).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let tex = ctx.load_texture("donate_qr_vietqr", color_img, egui::TextureOptions::LINEAR);
    *guard = Some(tex.clone());
    Some(tex)
}

pub fn find_setup_exe_binary() -> Option<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("CaiDat_QuanLiPhongMay_Ver16.exe"));
            candidates.push(dir.join(r"BanCaiDat\CaiDat_QuanLiPhongMay_Ver16.exe"));
            if let Some(root) = dir.parent().and_then(|d| d.parent()) {
                candidates.push(root.join(r"BanCaiDat\CaiDat_QuanLiPhongMay_Ver16.exe"));
                candidates.push(root.join(r"target\release\CaiDat_QuanLiPhongMay_Ver16.exe"));
            }
        }
    }
    let inst_dir = find_installer_folder();
    candidates.push(inst_dir.join("CaiDat_QuanLiPhongMay_Ver16.exe"));
    candidates.push(std::path::PathBuf::from(r"BanCaiDat\CaiDat_QuanLiPhongMay_Ver16.exe"));
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(std::path::PathBuf::from(local).join(r"QuanLiPhongMay\CaiDat_QuanLiPhongMay_Ver16.exe"));
    }
    candidates
        .into_iter()
        .filter(|p| p.exists())
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

/// Đẩy gói nâng cấp `MayTram` gọn nhẹ (~2.0 MB, cơ chế `--self-upgrade` nguyên tử trên NTFS) xuống danh sách máy trạm qua mạng LAN.
pub fn deploy_installer_upgrade_to_stations(state: &mut AppState, target_ids: Vec<String>) {
    if target_ids.is_empty() {
        state.toast("Chưa có máy trạm nào trực tuyến để cập nhật.", true);
        return;
    }
    let bytes = EMBEDDED_AGENT_BYTES.to_vec();
    let room_key = state.settings.room_key.trim().replace('"', "");
    let server_ip = state.local_ip.trim().replace('"', "");
    let upgrade_args = if server_ip.is_empty() || server_ip == "127.0.0.1" {
        format!("--self-upgrade --room \"{room_key}\"")
    } else {
        format!("--self-upgrade --room \"{room_key}\" --server \"{server_ip}\"")
    };

    let now_t = lan::now_hm_str();
    let mb = (bytes.len() as f64) / 1048576.0;
    for sid in &target_ids {
        let sname = state
            .stations
            .iter()
            .find(|s| s.id == *sid)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| sid.clone());
        state.deploy_logs.insert(
            0,
            DeployJobStatus {
                time: now_t.clone(),
                station_id: sid.clone(),
                station_name: sname,
                app_name: format!("MayTram v{} (Nâng cấp)", qlpm_common::VERSION),
                state: "Đang nâng cấp qua LAN...".into(),
                done: false,
                ok: true,
                detail: format!(
                    "Đang truyền gói gọn {:.1} MB theo đợt & tự thay thế nóng MayTram...",
                    mb
                ),
            },
        );
    }
    if state.deploy_logs.len() > 300 {
        state.deploy_logs.truncate(300);
    }
    let cnt = target_ids.len();
    state.dispatch_cmd_bin(
        target_ids,
        ToAgent::InstallFile {
            name: "MayTram_Update.exe".into(),
            args: upgrade_args,
        },
        bytes,
    );
    state.toast(
        format!(
            "⚡ Đang nâng cấp tự động MayTram lên bản {} ({:.1} MB) cho {cnt} máy trạm qua LAN — các máy sẽ tự kết nối lại sau vài giây!",
            qlpm_common::VERSION,
            mb
        ),
        false,
    );
}

fn spawn_pick_installer_files(state: &mut AppState, ctx: egui::Context) {
    if state.picking_installers {
        return;
    }
    state.picking_installers = true;
    let slot = std::sync::Arc::clone(&state.pending_picked_installers);
    std::thread::spawn(move || {
        let res = pick_installer_files_dialog();
        if let Ok(mut g) = slot.lock() {
            *g = Some(res);
        }
        ctx.request_repaint();
    });
}
fn pick_installer_files_dialog() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ps = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $f=New-Object System.Windows.Forms.OpenFileDialog; $f.Title='Chọn một hoặc nhiều bộ cài đặt để đẩy xuống máy trạm'; $f.Multiselect=$true; $f.Filter='Bộ cài & Gói phần mềm (*.exe;*.msi;*.zip;*.bat;*.cmd;*.ps1)|*.exe;*.msi;*.zip;*.bat;*.cmd;*.ps1|Tất cả tệp (*.*)|*.*'; if($f.ShowDialog() -eq 'OK'){ $f.FileNames | ForEach-Object { Write-Output $_ } }"#;
        if let Ok(out) = std::process::Command::new("powershell")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-Sta", "-ExecutionPolicy", "Bypass", "-Command", ps])
            .output()
        {
            return String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }
    Vec::new()
}

fn first_visible_idx(state: &AppState, current: usize) -> Option<usize> {
    let vis: Vec<usize> = state
        .stations
        .iter()
        .enumerate()
        .filter(|(_, s)| !state.lan_only_mode || s.is_real_lan)
        .map(|(i, _)| i)
        .collect();
    if vis.contains(&current) {
        Some(current)
    } else {
        vis.first().copied()
    }
}

/// ================= TAB WEB & ỨNG DỤNG (KIỂM SOÁT) =================
pub fn draw_control_tab(ui: &mut Ui, state: &mut AppState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(6.0);
        // Running apps card
        card_frame().show(ui, |ui| {
            ui.label(RichText::new("Ứng dụng đang chạy trên máy trạm").size(15.0).strong().color(BLUE3));
            if let Some(st_idx) = first_visible_idx(state, state.control_station_idx) {
                state.control_station_idx = st_idx;
                let cur_id = state.stations[st_idx].id.clone();
                ui.horizontal(|ui| {
                    ui.label("Chọn máy:");
                    egui::ComboBox::from_id_salt("ctrl_st")
                        .selected_text(&state.stations[st_idx].name)
                        .show_ui(ui, |ui| {
                            for (i, s) in state.stations.iter().enumerate() {
                                if !state.lan_only_mode || s.is_real_lan {
                                    ui.selectable_value(
                                        &mut state.control_station_idx,
                                        i,
                                        format!("{} ({})", s.name, s.student_name),
                                    );
                                }
                            }
                        });
                    if ui.small_button("⟳ Làm mới").clicked() {
                        state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListProcesses);
                    }
                    ui.separator();
                    ui.add(egui::TextEdit::singleline(&mut state.kill_exe_input).hint_text("Tên tiến trình, VD: chrome.exe"));
                    if ui.add(egui::Button::new(RichText::new("Đóng trên máy đã chọn").color(DANGER))).clicked()
                        && !state.kill_exe_input.trim().is_empty()
                    {
                        let target_exe = state.kill_exe_input.trim().to_lowercase();
                        let targets = state.target_station_indices();
                        for idx in &targets {
                            state.stations[*idx]
                                .running_apps
                                .retain(|a| a.exe.to_lowercase() != target_exe);
                        }
                        state.dispatch_to_targets(ToAgent::KillProcess {
                            name: target_exe.clone(),
                        });
                        state.toast(
                            format!("Đã gửi lệnh đóng '{}' tới {} máy trạm.", target_exe, targets.len()),
                            false,
                        );
                        state.kill_exe_input.clear();
                    }
                });
                ui.add_space(6.0);
                let mut kill_row: Option<usize> = None;
                egui::Grid::new("apps_tbl")
                    .striped(true)
                    .num_columns(4)
                    .spacing([14.0, 5.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Ứng dụng").strong().color(MUTED));
                        ui.label(RichText::new("Tiêu đề cửa sổ").strong().color(MUTED));
                        ui.label(RichText::new("RAM").strong().color(MUTED));
                        ui.label("");
                        ui.end_row();
                        for (ri, app) in state.stations[st_idx].running_apps.iter().enumerate() {
                            ui.label(RichText::new(&app.exe).strong());
                            ui.label(&app.title);
                            ui.label(format!("{} MB", app.ram_mb));
                            if ui.add(egui::Button::new(RichText::new("Đóng").color(DANGER).size(11.5))).clicked() {
                                kill_row = Some(ri);
                            }
                            ui.end_row();
                        }
                    });
                if let Some(ri) = kill_row {
                    let exe = state.stations[st_idx].running_apps.remove(ri).exe;
                    let sid = state.stations[st_idx].id.clone();
                    let sname = state.stations[st_idx].name.clone();
                    state.dispatch_cmd(vec![sid], ToAgent::KillProcess { name: exe.clone() });
                    state.toast(format!("Đã gửi lệnh đóng {exe} trên {sname}."), false);
                }
            } else {
                ui.label(RichText::new("Chưa có máy trạm nào kết nối.").color(MUTED));
            }
        });

        ui.add_space(10.0);
        // Blocklist + Quick launch row
        ui.columns(3, |cols| {
            card_frame().show(&mut cols[0], |ui| {
                ui.label(RichText::new("Chặn ứng dụng").strong().color(BLUE3));
                ui.label(RichText::new("Mỗi dòng một tên tệp chạy (tự đóng ngay khi học sinh mở).").size(11.5).color(MUTED));
                ui.add(egui::TextEdit::multiline(&mut state.block_apps_text).desired_rows(6).desired_width(f32::INFINITY));
                if ui.add(egui::Button::new(RichText::new("Lưu & áp dụng").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    let names: Vec<String> = state
                        .block_apps_text
                        .lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect();
                    let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();
                    state.dispatch_cmd(all_online, ToAgent::BlockApps { names });
                    state.mark_dirty();
                    state.toast("Đã lưu & gửi danh sách chặn ứng dụng tới toàn phòng.", false);
                }
            });

            card_frame().show(&mut cols[1], |ui| {
                ui.label(RichText::new("Chặn website").strong().color(BLUE3));
                ui.label(RichText::new("Mỗi dòng một tên miền (áp dụng qua tệp hosts máy trạm).").size(11.5).color(MUTED));
                ui.add(egui::TextEdit::multiline(&mut state.block_sites_text).desired_rows(6).desired_width(f32::INFINITY));
                if ui.add(egui::Button::new(RichText::new("Lưu & áp dụng").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    let domains: Vec<String> = state
                        .block_sites_text
                        .lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect();
                    let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();
                    state.dispatch_cmd(all_online, ToAgent::BlockSites { domains });
                    state.mark_dirty();
                    state.toast("Đã lưu & gửi danh sách chặn website tới toàn phòng.", false);
                }
            });

            card_frame().show(&mut cols[2], |ui| {
                ui.label(RichText::new("Mở ứng dụng từ xa").strong().color(BLUE3));
                ui.add(egui::TextEdit::singleline(&mut state.open_prog_input).desired_width(f32::INFINITY).hint_text("Chương trình / URL"));
                ui.add(egui::TextEdit::singleline(&mut state.open_args_input).desired_width(f32::INFINITY).hint_text("Tham số (tùy chọn)"));
                if ui.add(egui::Button::new(RichText::new("Mở ứng dụng").color(Color32::WHITE)).fill(ACCENT)).clicked()
                    && !state.open_prog_input.trim().is_empty()
                {
                    let program = state.open_prog_input.trim().to_string();
                    let args = state.open_args_input.trim().to_string();
                    let cnt = state.target_station_indices().len();
                    state.dispatch_to_targets(ToAgent::Run {
                        program: program.clone(),
                        args,
                    });
                    state.toast(format!("Đã gửi lệnh mở '{program}' tới {cnt} máy trạm."), false);
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (lbl, cmd) in [
                        ("Word", "winword"),
                        ("Excel", "excel"),
                        ("PowerPoint", "powerpnt"),
                        ("Paint", "mspaint"),
                        ("Notepad", "notepad"),
                        ("Edge", "msedge"),
                        ("Chrome", "chrome"),
                    ] {
                        if ui.small_button(lbl).clicked() {
                            state.open_prog_input = cmd.into();
                            let cnt = state.target_station_indices().len();
                            state.dispatch_to_targets(ToAgent::Run {
                                program: cmd.into(),
                                args: String::new(),
                            });
                            state.toast(format!("Đã gửi lệnh mở {lbl} tới {cnt} máy trạm."), false);
                        }
                    }
                });
            });
        });

        ui.add_space(10.0);
        // App usage history
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Lịch sử mở ứng dụng của học sinh").strong().color(BLUE3));
                ui.add(egui::TextEdit::singleline(&mut state.hist_search).hint_text("Lọc theo ứng dụng / tiêu đề..."));
                if ui.button("Xuất CSV").clicked() {
                    let rows: Vec<Vec<String>> = state
                        .app_history
                        .iter()
                        .map(|h| {
                            vec![
                                h.time.clone(),
                                h.station.clone(),
                                h.student.clone(),
                                h.exe.clone(),
                                h.title.clone(),
                                format!("{} phút", h.duration_min),
                            ]
                        })
                        .collect();
                    match persistence::export_csv(
                        "lich_su_ung_dung.csv",
                        &["Giờ mở", "Máy", "Học sinh", "Ứng dụng", "Tiêu đề cửa sổ", "Thời gian dùng"],
                        &rows,
                    ) {
                        Ok(p) => {
                            persistence::open_in_explorer(p.parent().unwrap_or(&p));
                            state.toast(format!("Đã xuất tệp CSV thật: {}", p.display()), false);
                        }
                        Err(e) => state.toast(format!("Lỗi xuất CSV: {e}"), true),
                    }
                }
            });
            ui.add_space(4.0);
            let q = state.hist_search.to_lowercase();
            egui::Grid::new("hist_tbl").striped(true).num_columns(6).spacing([14.0, 5.0]).show(ui, |ui| {
                for h in ["Giờ mở", "Máy", "Học sinh", "Ứng dụng", "Tiêu đề cửa sổ", "Thời gian dùng"] {
                    ui.label(RichText::new(h).strong().color(MUTED));
                }
                ui.end_row();
                for h in &state.app_history {
                    if !q.is_empty() && !format!("{} {} {}", h.station, h.exe, h.title).to_lowercase().contains(&q) {
                        continue;
                    }
                    ui.label(&h.time);
                    ui.label(RichText::new(&h.station).strong());
                    ui.label(&h.student);
                    ui.label(&h.exe);
                    ui.label(&h.title);
                    ui.label(format!("{} phút", h.duration_min));
                    ui.end_row();
                }
            });
        });
    });
}

/// Mở hộp thoại chọn tệp gốc của Windows để giáo viên chọn nhanh bài tập / đề thi.
/// Dùng Form ẩn `TopMost` làm chủ cửa sổ và ghi kết quả ra tệp UTF-8 để giữ nguyên dấu tiếng Việt & không bị chìm sau cửa sổ chính.
fn pick_local_file_dialog(title: &str) -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out_file = std::env::temp_dir().join(format!("qlpm_pick_file_{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&out_file);
        let esc_title = title.replace('\'', "''");
        let esc_out = out_file.display().to_string().replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $f=New-Object System.Windows.Forms.Form; $f.TopMost=$true; $f.StartPosition='CenterScreen'; \
             $d=New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Title='{esc_title}'; $d.RestoreDirectory=$true; \
             if($d.ShowDialog($f) -eq [System.Windows.Forms.DialogResult]::OK){{ \
               [System.IO.File]::WriteAllText('{esc_out}', $d.FileName, [System.Text.UTF8Encoding]::new($false)) \
             }}; \
             $f.Dispose()"
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .creation_flags(0x0800_0000)
            .status()
            .ok()?;
        let s = std::fs::read_to_string(&out_file).ok().unwrap_or_default();
        let _ = std::fs::remove_file(&out_file);
        let trimmed = s.trim_start_matches('\u{feff}').trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(trimmed))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        None
    }
}

/// Mở hộp thoại chọn thư mục gốc của Windows trên máy giáo viên (giữ chuẩn tiếng Việt UTF-8 & nổi trên cùng).
fn pick_local_folder_dialog(title: &str) -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out_file = std::env::temp_dir().join(format!("qlpm_pick_dir_{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&out_file);
        let esc_title = title.replace('\'', "''");
        let esc_out = out_file.display().to_string().replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $f=New-Object System.Windows.Forms.Form; $f.TopMost=$true; $f.StartPosition='CenterScreen'; \
             $d=New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description='{esc_title}'; \
             if($d.ShowDialog($f) -eq [System.Windows.Forms.DialogResult]::OK){{ \
               [System.IO.File]::WriteAllText('{esc_out}', $d.SelectedPath, [System.Text.UTF8Encoding]::new($false)) \
             }}; \
             $f.Dispose()"
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .creation_flags(0x0800_0000)
            .status()
            .ok()?;
        let s = std::fs::read_to_string(&out_file).ok().unwrap_or_default();
        let _ = std::fs::remove_file(&out_file);
        let trimmed = s.trim_start_matches('\u{feff}').trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(std::path::PathBuf::from(trimmed))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        None
    }
}

/// ================= TAB TẬP TIN & BÀI LÀM =================
pub fn draw_files_tab(ui: &mut Ui, state: &mut AppState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(6.0);
        let cur_dest = state.effective_push_dest();

        // Dual-pane file manager (Máy giáo viên ⇄ Máy học sinh)
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Truyền tệp tin 2 phía: Máy giáo viên ⇄ Máy học sinh").size(15.0).strong().color(BLUE3));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("Đích nhận hiện tại trên máy HS: {cur_dest}"))
                            .size(12.0)
                            .strong()
                            .color(OK),
                    );
                });
            });
            ui.add_space(6.0);
            let st_opt = first_visible_idx(state, state.student_dir_idx);
            if let Some(i) = st_opt {
                state.student_dir_idx = i;
            }
            ui.columns(2, |cols| {
                // Teacher real local directory
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xFB, 0xFC, 0xFE))
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(5.0)
                    .inner_margin(8.0)
                    .show(&mut cols[0], |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Máy giáo viên:").strong().color(BLUE3));
                            if ui.small_button("↑ Lên").clicked() {
                                if let Some(p) = state.teacher_dir.parent() {
                                    state.teacher_dir = p.to_path_buf();
                                }
                            }
                            if ui.small_button("Desktop").clicked() {
                                if let Ok(up) = std::env::var("USERPROFILE") {
                                    let d = std::path::PathBuf::from(up).join("Desktop");
                                    if d.exists() {
                                        state.teacher_dir = d;
                                    }
                                }
                            }
                            if std::path::Path::new(r"D:\").exists() && ui.small_button("Ổ D:\\").clicked() {
                                state.teacher_dir = std::path::PathBuf::from(r"D:\");
                            }
                            if std::path::Path::new(r"E:\").exists() && ui.small_button("Ổ E:\\").clicked() {
                                state.teacher_dir = std::path::PathBuf::from(r"E:\");
                            }
                            if ui.small_button("📁 Chọn thư mục...").clicked() {
                                if let Some(dir) = pick_local_folder_dialog("Chọn thư mục chứa bài tập / tài liệu trên máy giáo viên") {
                                    state.teacher_dir = dir;
                                }
                            }
                        });
                        ui.label(RichText::new(state.teacher_dir.display().to_string()).size(11.5).color(MUTED));
                        ui.separator();
                        let mut nav_to = None;
                        let mut send_file = None;
                        egui::ScrollArea::vertical().id_salt("fm_teacher").max_height(215.0).show(ui, |ui| {
                            if let Ok(entries) = std::fs::read_dir(&state.teacher_dir) {
                                let mut list: Vec<_> = entries.flatten().take(120).collect();
                                list.sort_by_key(|e| (!e.path().is_dir(), e.file_name()));
                                for entry in list {
                                    let p = entry.path();
                                    let name = entry.file_name().to_string_lossy().to_string();
                                    ui.horizontal(|ui| {
                                        if p.is_dir() {
                                            if ui.selectable_label(false, format!("[Thư mục] {name}")).clicked() {
                                                nav_to = Some(p);
                                            }
                                        } else {
                                            let is_chosen = state.push_file_name == p.display().to_string() || state.push_file_name == name;
                                            if ui.selectable_label(is_chosen, &name).clicked() {
                                                state.push_file_name = p.display().to_string();
                                            }
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui
                                                    .small_button("Gửi ▶")
                                                    .on_hover_text(format!("Gửi ngay tệp này sang máy đang chọn (lưu vào {cur_dest})"))
                                                    .clicked()
                                                {
                                                    send_file = Some(name);
                                                }
                                            });
                                        }
                                    });
                                }
                            }
                        });
                        if let Some(p) = nav_to {
                            state.teacher_dir = p;
                        }
                        if let Some(fname) = send_file {
                            if let Some(st_idx) = st_opt {
                                let full_path = state.teacher_dir.join(&fname);
                                let st_id = state.stations[st_idx].id.clone();
                                let st_name = state.stations[st_idx].name.clone();
                                let dest = state.effective_push_dest();
                                match std::fs::read(&full_path) {
                                    Ok(bytes) => {
                                        let kb = (bytes.len() / 1024).max(1);
                                        state.dispatch_cmd_bin(
                                            vec![st_id],
                                            ToAgent::PushFile {
                                                name: fname.clone(),
                                                subfolder: dest.clone(),
                                                open_after: state.push_open_after,
                                            },
                                            bytes,
                                        );
                                        state.toast(
                                            format!("Đã gửi tệp '{fname}' ({kb} KB) vào '{dest}' trên {st_name}."),
                                            false,
                                        );
                                    }
                                    Err(e) => state.toast(format!("Không đọc được tệp: {e}"), true),
                                }
                            } else {
                                state.toast("Chưa có máy học sinh nào trực tuyến để nhận tệp.", true);
                            }
                        }
                    });

                // Student workstation directory (REAL remote listing via ToAgent::ListDir — supports Desktop, D:\, E:\, etc.)
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xFB, 0xFC, 0xFE))
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(5.0)
                    .inner_margin(8.0)
                    .show(&mut cols[1], |ui| {
                        if let Some(st_idx) = st_opt {
                            let cur_id = state.stations[st_idx].id.clone();
                            let cur_name = state.stations[st_idx].name.clone();
                            let prev_idx = state.student_dir_idx;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Máy học sinh:").strong().color(BLUE3));
                                egui::ComboBox::from_id_salt("fm_st_sel")
                                    .selected_text(&cur_name)
                                    .width(95.0)
                                    .show_ui(ui, |ui| {
                                        for (i, s) in state.stations.iter().enumerate() {
                                            if !state.lan_only_mode || s.is_real_lan {
                                                ui.selectable_value(&mut state.student_dir_idx, i, &s.name);
                                            }
                                        }
                                    });
                                if ui.small_button("🖥 Ổ đĩa").on_hover_text("Liệt kê tất cả các ổ đĩa (C:\\, D:\\, E:\\...) trên máy học sinh").clicked() {
                                    state.student_subpath.clear();
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: "DRIVES".into() });
                                }
                                if ui.small_button("Desktop").clicked() {
                                    state.student_subpath = "Desktop".into();
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: "Desktop".into() });
                                }
                                if ui.small_button("Ổ D:\\").clicked() {
                                    state.student_subpath = r"D:\".into();
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: r"D:\".into() });
                                }
                                if ui.small_button("Ổ E:\\").clicked() {
                                    state.student_subpath = r"E:\".into();
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: r"E:\".into() });
                                }
                                if ui.small_button("↑ Lên").clicked() {
                                    let trimmed = state.student_subpath.trim_end_matches('\\');
                                    let next = if trimmed.is_empty() || (trimmed.len() == 2 && trimmed.ends_with(':')) {
                                        String::new()
                                    } else {
                                        std::path::Path::new(trimmed)
                                            .parent()
                                            .map(|x| {
                                                let s = x.to_string_lossy().to_string();
                                                if s.len() == 2 && s.ends_with(':') {
                                                    format!("{s}\\")
                                                } else {
                                                    s
                                                }
                                            })
                                            .unwrap_or_default()
                                    };
                                    state.student_subpath = next.clone();
                                    let q = if next.is_empty() { "DRIVES".into() } else { next };
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: q });
                                }
                                if ui.small_button("⟳ Đọc").clicked() || state.student_dir_idx != prev_idx {
                                    let id = state.stations[state.student_dir_idx].id.clone();
                                    let sub = if state.student_subpath.trim().is_empty() {
                                        "DRIVES".into()
                                    } else {
                                        state.student_subpath.clone()
                                    };
                                    state.dispatch_cmd(vec![id], ToAgent::ListDir { subpath: sub });
                                }
                            });

                            // Editable student path bar + "Set as destination"
                            ui.horizontal(|ui| {
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut state.student_subpath)
                                        .desired_width(ui.available_width() - 125.0)
                                        .hint_text("Nhập đường dẫn máy HS (VD: D:\\BaiTap hoặc Desktop\\Lop7A)..."),
                                );
                                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    let q = if state.student_subpath.trim().is_empty() {
                                        "DRIVES".into()
                                    } else {
                                        state.student_subpath.trim().to_string()
                                    };
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: q });
                                }
                                if ui
                                    .add(egui::Button::new(RichText::new("📌 Đặt làm nơi nhận").size(11.5).color(Color32::WHITE)).fill(OK))
                                    .on_hover_text("Dùng thư mục đang mở trên máy học sinh làm nơi nhận tệp cho cả phòng")
                                    .clicked()
                                    && !state.student_subpath.trim().is_empty()
                                {
                                    state.push_dest_base = 4;
                                    state.push_subfolder = state.student_subpath.trim().to_string();
                                    state.mark_dirty();
                                    state.toast(
                                        format!("Đã chọn '{}' làm thư mục nhận tệp trên máy học sinh!", state.push_subfolder),
                                        false,
                                    );
                                }
                            });

                            // Quick "Create New Folder" row on Student PC(s)
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.new_remote_folder_name)
                                        .desired_width(ui.available_width() - 210.0)
                                        .hint_text("Tên thư mục mới (VD: Lop7A_Bai1 hoặc D:\\TinHoc7)..."),
                                );
                                let build_new_dir = |base_sub: &str, raw_new: &str| -> String {
                                    let rn = raw_new.trim().trim_matches('"').replace('/', "\\");
                                    let rb = rn.as_bytes();
                                    if (rb.len() >= 2 && rb[0].is_ascii_alphabetic() && rb[1] == b':')
                                        || rn.to_lowercase().starts_with("desktop\\")
                                        || rn.to_lowercase().starts_with("documents\\")
                                    {
                                        rn
                                    } else if base_sub.trim().is_empty() {
                                        format!("D:\\{}", rn.trim_matches('\\'))
                                    } else {
                                        format!("{}\\{}", base_sub.trim_end_matches('\\'), rn.trim_matches('\\'))
                                    }
                                };
                                if ui
                                    .small_button("+ Tạo máy này")
                                    .on_hover_text("Tạo thư mục mới bên trong đường dẫn đang mở của máy học sinh này")
                                    .clicked()
                                    && !state.new_remote_folder_name.trim().is_empty()
                                {
                                    let target_dir = build_new_dir(&state.student_subpath, &state.new_remote_folder_name);
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::CreateDir { path: target_dir.clone() });
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: target_dir.clone() });
                                    state.student_subpath = target_dir;
                                    state.new_remote_folder_name.clear();
                                }
                                if ui
                                    .add(egui::Button::new(RichText::new("+ Tạo cả phòng & Chọn").size(11.5).color(Color32::WHITE)).fill(ACCENT))
                                    .on_hover_text("Tạo đồng loạt thư mục mới này trên tất cả máy học sinh và chọn làm nơi gửi bài")
                                    .clicked()
                                    && !state.new_remote_folder_name.trim().is_empty()
                                {
                                    let target_dir = build_new_dir(&state.student_subpath, &state.new_remote_folder_name);
                                    let cnt = state.target_station_indices().len();
                                    state.dispatch_to_targets(ToAgent::CreateDir { path: target_dir.clone() });
                                    state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: target_dir.clone() });
                                    state.student_subpath = target_dir.clone();
                                    state.push_dest_base = 4;
                                    state.push_subfolder = target_dir.clone();
                                    state.new_remote_folder_name.clear();
                                    state.mark_dirty();
                                    state.toast(
                                        format!("Đã gửi lệnh tạo thư mục '{target_dir}' trên {cnt} máy và đặt làm nơi nhận tệp!"),
                                        false,
                                    );
                                }
                            });

                            ui.separator();
                            let mut next_sub: Option<String> = None;
                            let mut fetch_sub: Option<(String, String)> = None;
                            egui::ScrollArea::vertical().id_salt("fm_student").max_height(165.0).show(ui, |ui| {
                                if let Some(entries) = state.remote_dir_entries.get(&cur_id) {
                                    if entries.is_empty() {
                                        ui.label(RichText::new("(Thư mục đang trống)").color(MUTED).size(12.0));
                                    }
                                    for e in entries {
                                        ui.horizontal(|ui| {
                                            if e.is_dir {
                                                let lbl = if e.name.ends_with(":\\") {
                                                    format!("🖴 Ổ đĩa {}", e.name)
                                                } else {
                                                    format!("[Thư mục] {}", e.name)
                                                };
                                                if ui.selectable_label(false, lbl).clicked() {
                                                    let joined = if state.student_subpath.trim().is_empty() || e.name.ends_with(":\\") {
                                                        e.name.clone()
                                                    } else {
                                                        format!("{}\\{}", state.student_subpath.trim_end_matches('\\'), e.name)
                                                    };
                                                    next_sub = Some(joined);
                                                }
                                            } else {
                                                ui.label(&e.name);
                                                ui.label(RichText::new(format!("{} KB", (e.size / 1024).max(1))).size(11.0).color(MUTED));
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    if ui.small_button("◀ Lấy về").clicked() {
                                                        let joined = if state.student_subpath.trim().is_empty() {
                                                            e.name.clone()
                                                        } else {
                                                            format!("{}\\{}", state.student_subpath.trim_end_matches('\\'), e.name)
                                                        };
                                                        fetch_sub = Some((e.name.clone(), joined));
                                                    }
                                                });
                                            }
                                        });
                                    }
                                } else {
                                    ui.label(
                                        RichText::new("Bấm nút 'Ổ D:\\', 'Desktop', '🖥 Ổ đĩa' hoặc '⟳ Đọc' để duyệt thư mục thật trên máy học sinh.")
                                            .size(12.0)
                                            .color(MUTED),
                                    );
                                }
                            });
                            if let Some(ns) = next_sub {
                                state.student_subpath = ns.clone();
                                state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListDir { subpath: ns });
                            }
                            if let Some((fname, fpath)) = fetch_sub {
                                state.dispatch_cmd(vec![cur_id], ToAgent::FetchFile { subpath: fpath });
                                state.toast(format!("Đang tải '{fname}' từ {cur_name} về máy giáo viên..."), false);
                            }
                        } else {
                            ui.label(RichText::new("Chưa có máy học sinh nào kết nối.").color(MUTED));
                        }
                    });
            });
        });

        ui.add_space(10.0);
        ui.columns(2, |cols| {
            // Push single file to all / selected stations with Drive / New Folder picker
            card_frame().show(&mut cols[0], |ui| {
                ui.label(RichText::new("Gửi tệp đồng loạt xuống máy học sinh (Hỗ trợ ổ D: & Tạo thư mục mới)").strong().color(BLUE3));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Tệp cần gửi:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.push_file_name)
                            .desired_width(ui.available_width() - 92.0)
                            .hint_text("Chọn tệp ở bảng trên hoặc bấm Chọn tệp..."),
                    );
                    if ui.button("📂 Chọn tệp...").clicked() {
                        if let Some(p) = pick_local_file_dialog("Chọn tệp bài tập / tài liệu gửi cho học sinh") {
                            if let Some(parent) = p.parent() {
                                state.teacher_dir = parent.to_path_buf();
                            }
                            state.push_file_name = p.display().to_string();
                        }
                    }
                });

                let dest_labels = [
                    "Màn hình nền (Desktop\\...)",
                    "Ổ đĩa D:\\ (Khuyên dùng khi đóng băng ổ C)",
                    "Ổ đĩa E:\\",
                    "Thư mục Tài liệu (Documents\\...)",
                    "Đường dẫn tùy chọn bất kỳ (VD: D:\\Lop7A\\Tiet12)",
                ];
                let prev_base = state.push_dest_base;
                ui.horizontal(|ui| {
                    ui.label("Vị trí lưu trên máy HS:");
                    egui::ComboBox::from_id_salt("push_dest_base_cb")
                        .selected_text(dest_labels[state.push_dest_base.min(4)])
                        .width(ui.available_width().max(160.0))
                        .show_ui(ui, |ui| {
                            for (i, lbl) in dest_labels.iter().enumerate() {
                                ui.selectable_value(&mut state.push_dest_base, i, *lbl);
                            }
                        });
                });
                if state.push_dest_base != prev_base {
                    if state.push_dest_base == 4 && !state.push_subfolder.contains(':') {
                        state.push_subfolder = format!("D:\\{}", state.push_subfolder.trim_matches('\\'));
                    } else if state.push_dest_base != 4 && state.push_subfolder.len() >= 3 && state.push_subfolder.as_bytes()[1] == b':' {
                        state.push_subfolder = state.push_subfolder[2..].trim_start_matches('\\').to_string();
                    }
                    state.mark_dirty();
                }

                ui.horizontal(|ui| {
                    ui.label(if state.push_dest_base == 4 {
                        "Đường dẫn thư mục:"
                    } else {
                        "Thư mục (tự tạo mới):"
                    });
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut state.push_subfolder)
                                .desired_width(ui.available_width() - 125.0)
                                .hint_text(if state.push_dest_base == 4 {
                                    "VD: D:\\HocSinh\\Lop7A\\BaiTap1"
                                } else {
                                    "VD: BaiTap_Tin7 hoặc Lop7A\\Bai1 (để trống = lưu thẳng gốc)"
                                }),
                        )
                        .changed()
                    {
                        state.mark_dirty();
                    }
                    if ui
                        .button("📁 Tạo thư mục")
                        .on_hover_text("Tạo sẵn thư mục mới này trên các máy học sinh ngay lập tức")
                        .clicked()
                    {
                        let dest = state.effective_push_dest();
                        let cnt = state.target_station_indices().len();
                        state.dispatch_to_targets(ToAgent::CreateDir { path: dest.clone() });
                        state.mark_dirty();
                        state.toast(format!("Đã gửi lệnh tạo thư mục mới '{dest}' tới {cnt} máy học sinh."), false);
                    }
                });

                let preview_dest = state.effective_push_dest();
                ui.label(
                    RichText::new(format!(
                        "👉 Nơi lưu trên máy học sinh: {preview_dest} (nếu thư mục chưa có sẽ tự động tạo mới)"
                    ))
                    .size(11.5)
                    .strong()
                    .color(OK),
                );

                ui.horizontal(|ui| {
                    ui.checkbox(&mut state.push_open_after, "Tự mở tệp sau khi nhận");
                    if ui
                        .add(
                            egui::Button::new(RichText::new("🚀 Gửi tệp tới các máy").strong().color(Color32::WHITE))
                                .fill(ACCENT),
                        )
                        .clicked()
                    {
                        let raw_str = state.push_file_name.trim().trim_matches('"');
                        let cnt = state.target_station_indices().len();
                        if raw_str.is_empty() {
                            state.toast("Vui lòng bấm '📂 Chọn tệp...' hoặc chọn 1 tệp ở bảng trên trước khi gửi!", true);
                        } else if cnt == 0 {
                            state.toast("Chưa có máy học sinh nào đang trực tuyến để nhận tệp!", true);
                        } else {
                            let raw = std::path::PathBuf::from(raw_str);
                            let path = if raw.exists() {
                                raw
                            } else {
                                state.teacher_dir.join(raw_str)
                            };
                            if path.is_dir() {
                                state.toast(format!("'{}' là thư mục, vui lòng chọn 1 tệp cụ thể để gửi!", path.display()), true);
                            } else {
                                match std::fs::read(&path) {
                                    Ok(bytes) => {
                                        let kb = (bytes.len() / 1024).max(1);
                                        let fname = path
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_else(|| "BaiTap".into());
                                        let dest = state.effective_push_dest();
                                        state.dispatch_to_targets_bin(
                                            ToAgent::PushFile {
                                                name: fname.clone(),
                                                subfolder: dest.clone(),
                                                open_after: state.push_open_after,
                                            },
                                            bytes,
                                        );
                                        state.mark_dirty();
                                        state.toast(
                                            format!("Đang gửi tệp '{fname}' ({kb} KB) vào '{dest}' tới {cnt} máy học sinh..."),
                                            false,
                                        );
                                    }
                                    Err(e) => state.toast(format!("Không đọc được tệp '{}': {e}", path.display()), true),
                                }
                            }
                        }
                    }
                });
            });

            // Collect submissions (supports Desktop\... and D:\...)
            card_frame().show(&mut cols[1], |ui| {
                ui.label(RichText::new("Thu bài từ máy học sinh (Desktop hoặc ổ đĩa D:)").strong().color(BLUE3));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Chọn nhanh:");
                    for preset in [r"Desktop\NopBai", r"D:\NopBai", r"D:\BaiLam", r"E:\NopBai"] {
                        if ui.small_button(preset).clicked() {
                            state.collect_subfolder = preset.to_string();
                            state.mark_dirty();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Thư mục thu bài:");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut state.collect_subfolder)
                                .desired_width(160.0)
                                .hint_text("VD: D:\\NopBai hoặc NopBai"),
                        )
                        .changed()
                    {
                        state.mark_dirty();
                    }
                    if ui.add(egui::Button::new(RichText::new("📥 Thu bài ngay").color(Color32::WHITE)).fill(OK)).clicked() {
                        let cnt = state.target_station_indices().len();
                        let sub = state.collect_subfolder.trim().to_string();
                        state.dispatch_to_targets(ToAgent::CollectFiles {
                            subfolder: sub.clone(),
                        });
                        state.mark_dirty();
                        state.toast(format!("Đã gửi lệnh thu bài từ '{sub}' tới {cnt} máy trạm."), false);
                    }
                    if ui.button("📂 Mở bài đã thu").clicked() {
                        persistence::open_in_explorer(&lan::submissions_root());
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .small_button("📁 Tạo sẵn thư mục nộp bài này trên máy HS")
                        .on_hover_text("Tạo trước thư mục nộp bài (VD: D:\\NopBai) trên toàn bộ máy học sinh")
                        .clicked()
                        && !state.collect_subfolder.trim().is_empty()
                    {
                        let sub = state.collect_subfolder.trim().to_string();
                        let cnt = state.target_station_indices().len();
                        state.dispatch_to_targets(ToAgent::CreateDir { path: sub.clone() });
                        state.toast(format!("Đã tạo sẵn thư mục nộp bài '{sub}' trên {cnt} máy học sinh!"), false);
                    }
                });
                ui.label(
                    RichText::new(format!("Nơi lưu bài thu về trên máy GV: {}", lan::submissions_root().display()))
                        .size(11.5)
                        .color(MUTED),
                );
            });
        });

        ui.add_space(10.0);
        card_frame().show(ui, |ui| {
            ui.label(RichText::new("Bài đã nộp").strong().color(BLUE3));
            egui::Grid::new("subs_tbl").striped(true).num_columns(4).spacing([16.0, 5.0]).show(ui, |ui| {
                for h in ["Ngày giờ", "Học sinh / Máy", "Tệp bài nộp", "Dung lượng"] {
                    ui.label(RichText::new(h).strong().color(MUTED));
                }
                ui.end_row();
                for sub in &state.submissions {
                    ui.label(&sub.date);
                    ui.label(format!("{} ({})", sub.student, sub.station));
                    ui.label(RichText::new(&sub.filename).strong().color(BLUE3));
                    ui.label(format!("{} KB", sub.size_kb));
                    ui.end_row();
                }
            });
        });
    });
}

/// ================= TAB KỸ THUẬT VIÊN AI =================
pub fn draw_tech_tab(ui: &mut Ui, state: &mut AppState) {
    ui.add_space(6.0);
    egui::SidePanel::left("tech_nav")
        .default_width(250.0)
        .frame(egui::Frame::NONE.inner_margin(4.0))
        .show_inside(ui, |ui| {
            let items = [
                (TechGroup::Diag, "Kiểm tra & thông tin máy", "Kết nối LAN, phần cứng, hiệu năng & chạy lệnh từ xa."),
                (TechGroup::Apps, "Cài & gỡ ứng dụng", "Quét phần mềm đã cài, triển khai cài đặt im lặng (.exe/.msi)."),
                (TechGroup::Log, "Sổ lịch sử sửa chữa", "Ghi chép vận hành, sửa chữa, thay linh kiện phòng tin học."),
            ];
            for (g, title, desc) in items {
                let on = state.tech_group == g;
                let resp = egui::Frame::NONE
                    .fill(if on { ACCENT } else { PANEL })
                    .stroke(Stroke::new(1.0_f32, if on { ACCENT } else { LINE }))
                    .corner_radius(10.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new(title).strong().color(if on { Color32::WHITE } else { INK }));
                        ui.label(RichText::new(desc).size(11.5).color(if on { Color32::from_rgb(0xDB, 0xEA, 0xFE) } else { MUTED }));
                    })
                    .response
                    .interact(egui::Sense::click());
                if resp.clicked() {
                    state.tech_group = g;
                }
                ui.add_space(6.0);
            }
        });

    egui::CentralPanel::default().frame(card_frame()).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| match state.tech_group {
            TechGroup::Diag => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Chẩn đoán phần cứng & hiệu năng phòng máy").size(15.5).strong().color(BLUE3));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Phân tích & Lời khuyên AI").color(Color32::WHITE)).fill(PURPLE)).clicked() {
                            let vis: Vec<_> = state.stations.iter().filter(|s| !state.lan_only_mode || s.is_real_lan).collect();
                            let high_cpu = vis.iter().filter(|s| s.online && s.cpu_pct >= 85).count();
                            let full_disk = vis.iter().filter(|s| s.online && s.disk_pct >= 85).count();
                            let off = vis.iter().filter(|s| !s.online).count();
                            state.tech_ai_advice = format!(
                                "Tổng quan phòng máy: {}/{} máy trực tuyến. Có {} máy tải CPU cao (>=85%), {} máy ổ đĩa C: sắp đầy (>=85%), {} máy đang ngoại tuyến.",
                                state.online_count(),
                                vis.len(),
                                high_cpu,
                                full_disk,
                                off
                            );
                        }
                    });
                });
                if !state.tech_ai_advice.is_empty() {
                    ui.add_space(6.0);
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0xFA, 0xF5, 0xFF))
                        .stroke(Stroke::new(1.5_f32, Color32::from_rgb(0xC4, 0xB5, 0xFD)))
                        .corner_radius(8.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(&state.tech_ai_advice).color(Color32::from_rgb(0x4C, 0x1D, 0x95)));
                        });
                }
                ui.add_space(8.0);
                egui::Grid::new("tech_diag_tbl").striped(true).num_columns(7).spacing([12.0, 5.0]).show(ui, |ui| {
                    for h in ["Máy", "IP / MAC", "Hệ điều hành / CPU", "CPU", "RAM", "Ổ C:", "Trạng thái"] {
                        ui.label(RichText::new(h).strong().color(MUTED));
                    }
                    ui.end_row();
                    for s in state.stations.iter().filter(|s| !state.lan_only_mode || s.is_real_lan) {
                        ui.label(RichText::new(&s.name).strong());
                        ui.label(format!("{} ({})", s.ip, s.mac));
                        ui.label(format!("{} · {}", s.os_info, s.cpu_model));
                        if !s.online {
                            ui.label("—");
                            ui.label("—");
                            ui.label("—");
                            ui.label(RichText::new("Ngoại tuyến").color(DANGER));
                        } else {
                            ui.label(format!("{}%", s.cpu_pct));
                            ui.label(format!("{}% ({}GB)", s.ram_pct, s.ram_gb));
                            ui.label(format!("{}%", s.disk_pct));
                            ui.label(RichText::new("Trực tuyến").color(OK).strong());
                        }
                        ui.end_row();
                    }
                });

                ui.add_space(12.0);
                ui.separator();
                ui.label(RichText::new("Chạy lệnh CMD từ máy chủ xuống các máy trạm").strong().color(BLUE3));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut state.cmd_input).desired_width(340.0).hint_text("VD: ipconfig, hostname, gpupdate /force"));
                    if ui.add(egui::Button::new(RichText::new("Chạy lệnh").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        let cmd = state.cmd_input.trim().to_string();
                        if !cmd.is_empty() {
                            let cnt = state.target_station_indices().len();
                            let id = state.exec_seq;
                            state.exec_seq = state.exec_seq.wrapping_add(1);
                            state.dispatch_to_targets(ToAgent::Exec {
                                id,
                                command: cmd.clone(),
                            });
                            state.cmd_output.push_str(&format!("\n> {cmd} (gửi tới {cnt} máy trạm...)\n"));
                        }
                    }
                    if ui.button("Xóa log").clicked() {
                        state.cmd_output.clear();
                    }
                });
                ui.add(egui::TextEdit::multiline(&mut state.cmd_output).desired_rows(6).desired_width(f32::INFINITY).code_editor());
            }
            TechGroup::Apps => {
                // Thu kết quả hộp thoại chọn tệp chạy trên luồng nền (không bao giờ làm đơ cửa sổ chính)
                if let Ok(mut g) = state.pending_picked_installers.lock() {
                    if let Some(picked) = g.take() {
                        state.picking_installers = false;
                        for p in picked {
                            if !state.inst_queue.contains(&p) {
                                state.inst_queue.push(p);
                            }
                        }
                        if let Some(first) = state.inst_queue.first() {
                            state.inst_file = first.clone();
                        }
                    }
                }

                let targets = state.target_station_indices();
                let target_cnt = targets.len();
                let target_desc = if state.selected.is_empty() {
                    format!("Toàn bộ {target_cnt} máy đang trực tuyến")
                } else {
                    format!("{target_cnt} máy trạm đang được chọn")
                };

                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Trung tâm Tự động Cài đặt & Gỡ ứng dụng từ Máy chủ")
                            .size(16.0)
                            .strong()
                            .color(BLUE3),
                    );
                    ui.add_space(10.0);
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0xEF, 0xF6, 0xFF))
                        .stroke(Stroke::new(1.0_f32, BLUE2))
                        .corner_radius(6.0)
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("🎯 Đích triển khai: {target_desc}"))
                                    .size(12.5)
                                    .strong()
                                    .color(BLUE3),
                            );
                        });
                    if !state.selected.is_empty() && ui.small_button("Bỏ chọn riêng (áp dụng toàn phòng)").clicked() {
                        state.selected.clear();
                    }
                    if ui
                        .add_enabled(
                            target_cnt > 0,
                            egui::Button::new(
                                RichText::new(format!("⚡ Cập nhật MayTram v{} cho {target_cnt} máy", qlpm_common::VERSION))
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(PURPLE),
                        )
                        .on_hover_text("Tự động nâng cấp phần mềm Máy trạm (MayTram.exe) trên các máy học sinh lên phiên bản mới nhất qua mạng LAN")
                        .clicked()
                    {
                        let tids: Vec<String> = targets.iter().map(|&i| state.stations[i].id.clone()).collect();
                        deploy_installer_upgrade_to_stations(state, tids);
                    }
                });
                ui.add_space(8.0);

                // PHẦN 1: ĐẨY BỘ CÀI TỰ ĐỘNG QUA MẠNG LAN (.EXE / .MSI / .ZIP / PORTABLE)
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xF8, 0xFA, 0xFC))
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("1. Đẩy bộ cài từ Máy chủ xuống Máy trạm qua mạng LAN (Không cần Internet ở máy con)")
                                .size(14.0)
                                .strong()
                                .color(BLUE3),
                        );
                        ui.label(
                            RichText::new("Máy trạm tự nhận diện Inno Setup, NSIS, MSI, WiX, Python, VS Code để cài ngầm 100%, hoặc tự giải nén .ZIP / Portable và tạo biểu tượng ngoài Desktop học sinh.")
                                .size(11.5)
                                .color(MUTED),
                        );
                        ui.add_space(6.0);

                        ui.horizontal_wrapped(|ui| {
                            let pick_lbl = if state.picking_installers {
                                "⏳ Đang mở hộp thoại chọn tệp..."
                            } else {
                                "📂 Chọn bộ cài (.exe / .msi / .zip / .bat)..."
                            };
                            if ui
                                .add_enabled(
                                    !state.picking_installers,
                                    egui::Button::new(RichText::new(pick_lbl).strong().color(Color32::WHITE)).fill(BLUE2),
                                )
                                .clicked()
                            {
                                spawn_pick_installer_files(state, ui.ctx().clone());
                            }

                            ui.add(
                                egui::TextEdit::singleline(&mut state.inst_file)
                                    .desired_width(270.0)
                                    .hint_text("Hoặc dán đường dẫn tệp cài đặt, VD: D:\\Setup\\Scratch3.exe"),
                            );
                            if ui.button("+ Thêm vào hàng đợi").clicked() && !state.inst_file.trim().is_empty() {
                                let p = state.inst_file.trim().to_string();
                                if !state.inst_queue.contains(&p) {
                                    state.inst_queue.push(p);
                                }
                            }
                            if !state.inst_queue.is_empty() && ui.button("Xóa danh sách chọn").clicked() {
                                state.inst_queue.clear();
                            }
                        });

                        if !state.inst_queue.is_empty() {
                            ui.add_space(6.0);
                            let mut remove_q_idx: Option<usize> = None;
                            egui::ScrollArea::vertical()
                                .id_salt("inst_queue_scroll")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    for (qi, qpath) in state.inst_queue.iter().enumerate() {
                                        let p = std::path::Path::new(qpath);
                                        let fname = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| qpath.clone());
                                        let sz_txt = std::fs::metadata(p)
                                            .map(|m| format!("{:.1} MB", (m.len() as f64) / 1048576.0))
                                            .unwrap_or_else(|_| "Chưa kiểm tra".into());
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(format!("📦 {}. {}", qi + 1, fname)).strong().color(INK));
                                            ui.label(RichText::new(format!("({sz_txt}) — {qpath}")).size(11.5).color(MUTED));
                                            if ui.small_button(RichText::new("✖ Bỏ").color(DANGER)).clicked() {
                                                remove_q_idx = Some(qi);
                                            }
                                        });
                                    }
                                });
                            if let Some(ri) = remove_q_idx {
                                state.inst_queue.remove(ri);
                            }
                        }

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Chế độ cài đặt:").strong());
                            let mode_labels = [
                                "⚡ Tự động nhận diện & cài ngầm thông minh (Khuyên dùng)",
                                "📦 Phần mềm Portable / Giải nén .ZIP + Tạo icon Desktop",
                                "🖥 Hiện cửa sổ cài đặt trên màn hình máy trạm",
                                "⚙ Tự nhập tham số dòng lệnh (CLI)",
                            ];
                            egui::ComboBox::from_id_salt("inst_mode_combo")
                                .width(360.0)
                                .selected_text(mode_labels[state.inst_mode.min(3)])
                                .show_ui(ui, |ui| {
                                    for (mi, ml) in mode_labels.iter().enumerate() {
                                        ui.selectable_value(&mut state.inst_mode, mi, *ml);
                                    }
                                });

                            if state.inst_mode == 3 {
                                ui.label("Tham số:");
                                ui.add(egui::TextEdit::singleline(&mut state.inst_args).desired_width(210.0));
                            }
                        });

                        ui.add_space(8.0);
                        let pkg_count = if !state.inst_queue.is_empty() {
                            state.inst_queue.len()
                        } else if !state.inst_file.trim().is_empty() {
                            1
                        } else {
                            0
                        };
                        let btn_text = format!(
                            "🚀 BẮT ĐẦU TỰ ĐỘNG CÀI {} GÓI PHẦN MỀM LÊN {} MÁY TRẠM",
                            pkg_count.max(1),
                            target_cnt
                        );
                        if ui
                            .add_enabled(
                                pkg_count > 0 && target_cnt > 0,
                                egui::Button::new(RichText::new(btn_text).size(13.5).strong().color(Color32::WHITE))
                                    .fill(OK)
                                    .min_size(Vec2::new(360.0, 34.0)),
                            )
                            .clicked()
                        {
                            let files_to_push: Vec<String> = if !state.inst_queue.is_empty() {
                                state.inst_queue.clone()
                            } else {
                                vec![state.inst_file.trim().to_string()]
                            };
                            let wire_args = match state.inst_mode {
                                0 => "AUTO".to_string(),
                                1 => "PORTABLE".to_string(),
                                2 => "INTERACTIVE".to_string(),
                                _ => state.inst_args.trim().to_string(),
                            };
                            let target_pairs: Vec<(String, String)> = targets
                                .iter()
                                .map(|&i| (state.stations[i].id.clone(), state.stations[i].name.clone()))
                                .collect();
                            let now_t = lan::now_hm_str();
                            let mut pushed_ok = 0usize;
                            let mut first_err: Option<String> = None;

                            for raw_str in files_to_push {
                                let raw = std::path::PathBuf::from(raw_str.trim());
                                let path = if raw.exists() {
                                    raw
                                } else {
                                    state.teacher_dir.join(raw_str.trim())
                                };
                                let fname_check = path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_lowercase())
                                    .unwrap_or_default();
                                // Nếu giáo viên chọn nhầm tệp MayTram.exe lẻ hoặc chọn bộ cài Quản lí phòng máy -> tự chuyển sang nâng cấp Agent chuẩn!
                                if fname_check.starts_with("maytram")
                                    || fname_check.contains("caidat_quanliphongmay")
                                {
                                    let tids: Vec<String> = target_pairs.iter().map(|(id, _)| id.clone()).collect();
                                    deploy_installer_upgrade_to_stations(state, tids);
                                    continue;
                                }
                                match std::fs::read(&path) {
                                    Ok(bytes) => {
                                        let fname = path
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_else(|| "setup.exe".into());
                                        let mb = (bytes.len() as f64) / 1048576.0;
                                        for (sid, sname) in &target_pairs {
                                            state.deploy_logs.insert(
                                                0,
                                                DeployJobStatus {
                                                    time: now_t.clone(),
                                                    station_id: sid.clone(),
                                                    station_name: sname.clone(),
                                                    app_name: fname.clone(),
                                                    state: "Đang truyền qua LAN...".into(),
                                                    done: false,
                                                    ok: true,
                                                    detail: format!("Đang gửi {:.1} MB xuống máy trạm", mb.max(0.1)),
                                                },
                                            );
                                        }
                                        state.dispatch_to_targets_bin(
                                            ToAgent::InstallFile {
                                                name: fname,
                                                args: wire_args.clone(),
                                            },
                                            bytes,
                                        );
                                        pushed_ok += 1;
                                    }
                                    Err(e) => {
                                        first_err = Some(format!("Không đọc được bộ cài '{}': {e}", path.display()));
                                    }
                                }
                            }
                            if state.deploy_logs.len() > 300 {
                                state.deploy_logs.truncate(300);
                            }
                            if let Some(err) = first_err {
                                state.toast(err, true);
                            } else if pushed_ok > 0 {
                                state.toast(
                                    format!("Đang truyền và tự động cài đặt {pushed_ok} gói phần mềm lên {target_cnt} máy trạm..."),
                                    false,
                                );
                            }
                        }
                    });

                ui.add_space(10.0);

                // PHẦN 2: KHO PHẦN MỀM DẠY TIN HỌC CHUẨN 1 CHẠM (WINGET)
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xF8, 0xFA, 0xFC))
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("2. Kho phần mềm dạy học Tin học 1 chạm (Tự tải & cài ngầm chuẩn Microsoft Winget)")
                                .size(14.0)
                                .strong()
                                .color(BLUE3),
                        );
                        ui.label(
                            RichText::new("Bấm 1 chạm để yêu cầu các máy trạm có Internet tự động tải bản chuẩn mới nhất và cài ngầm không cần bộ cài trên máy chủ:")
                                .size(11.5)
                                .color(MUTED),
                        );
                        ui.add_space(6.0);

                        let catalog: &[(&str, &str)] = &[
                            ("🐱 Scratch 3", "MITMediaLab.Scratch.3"),
                            ("🐍 Python 3.12", "Python.Python.3.12"),
                            ("🐞 Thonny IDE", "AivarAnnamaa.Thonny"),
                            ("💻 VS Code", "Microsoft.VisualStudioCode"),
                            ("⚙ Code::Blocks", "CodeBlocks.CodeBlocks"),
                            ("📐 GeoGebra 6", "GeoGebra.Classic.6"),
                            ("🎨 GIMP", "GIMP.GIMP"),
                            ("✒ Inkscape", "Inkscape.Inkscape"),
                            ("🎧 Audacity", "Audacity.Audacity"),
                            ("🗜 7-Zip", "7zip.7zip"),
                            ("🌐 Google Chrome", "Google.Chrome"),
                            ("🎬 VLC Player", "VideoLAN.VLC"),
                        ];
                        let mut clicked_winget: Option<(&str, &str)> = None;
                        ui.horizontal_wrapped(|ui| {
                            for (label, pkg_id) in catalog {
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new(format!("⬇ {label}")).size(12.5).strong().color(BLUE3))
                                            .fill(Color32::WHITE)
                                            .stroke(Stroke::new(1.0_f32, BLUE2)),
                                    )
                                    .on_hover_text(format!("Tự động cài ngầm gói {pkg_id} lên {target_cnt} máy đích"))
                                    .clicked()
                                {
                                    clicked_winget = Some((*label, *pkg_id));
                                }
                            }
                        });

                        if let Some((label, pkg_id)) = clicked_winget {
                            if target_cnt == 0 {
                                state.toast("Chưa có máy trạm trực tuyến nào để cài đặt.", true);
                            } else {
                                let clean_name = label
                                    .chars()
                                    .skip_while(|c| !c.is_alphanumeric())
                                    .collect::<String>();
                                let target_pairs: Vec<(String, String)> = targets
                                    .iter()
                                    .map(|&i| (state.stations[i].id.clone(), state.stations[i].name.clone()))
                                    .collect();
                                let now_t = lan::now_hm_str();
                                for (sid, sname) in target_pairs {
                                    state.deploy_logs.insert(
                                        0,
                                        DeployJobStatus {
                                            time: now_t.clone(),
                                            station_id: sid,
                                            station_name: sname,
                                            app_name: clean_name.clone(),
                                            state: "Đã gửi lệnh Winget...".into(),
                                            done: false,
                                            ok: true,
                                            detail: format!("Gói cài đặt: {pkg_id}"),
                                        },
                                    );
                                }
                                state.dispatch_to_targets(ToAgent::WingetInstall {
                                    pkg_id: pkg_id.to_string(),
                                    app_name: clean_name.clone(),
                                });
                                state.toast(
                                    format!("Đã gửi lệnh tự tải & cài ngầm '{clean_name}' tới {target_cnt} máy trạm."),
                                    false,
                                );
                            }
                        }
                    });

                ui.add_space(10.0);

                // PHẦN 3: BẢNG THEO DÕI TIẾN ĐỘ TRIỂN KHAI TRỰC TIẾP
                if !state.deploy_logs.is_empty() {
                    egui::Frame::NONE
                        .fill(Color32::WHITE)
                        .stroke(Stroke::new(1.0_f32, LINE))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            let done_ok = state.deploy_logs.iter().filter(|j| j.done && j.ok).count();
                            let running = state.deploy_logs.iter().filter(|j| !j.done).count();
                            let failed = state.deploy_logs.iter().filter(|j| j.done && !j.ok).count();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("3. Tiến độ cài đặt & gỡ phần mềm trực tiếp").size(14.0).strong().color(BLUE3));
                                ui.separator();
                                ui.label(RichText::new(format!("⏳ Đang xử lý: {running}")).color(AMBER).strong());
                                ui.label(RichText::new(format!("✔ Thành công: {done_ok}")).color(OK).strong());
                                if failed > 0 {
                                    ui.label(RichText::new(format!("✖ Lỗi: {failed}")).color(DANGER).strong());
                                }
                                if ui.small_button("Xóa bảng tiến độ").clicked() {
                                    state.deploy_logs.clear();
                                }
                            });
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical()
                                .id_salt("deploy_progress_scroll")
                                .max_height(165.0)
                                .show(ui, |ui| {
                                    egui::Grid::new("deploy_progress_tbl")
                                        .striped(true)
                                        .num_columns(5)
                                        .spacing([14.0, 5.0])
                                        .show(ui, |ui| {
                                            for h in ["Giờ", "Máy trạm", "Phần mềm / Bộ cài", "Trạng thái", "Chi tiết phản hồi"] {
                                                ui.label(RichText::new(h).strong().color(MUTED));
                                            }
                                            ui.end_row();
                                            for j in &state.deploy_logs {
                                                ui.label(&j.time);
                                                ui.label(RichText::new(&j.station_name).strong());
                                                ui.label(&j.app_name);
                                                let (badge, col) = if !j.done {
                                                    (format!("⏳ {}", j.state), AMBER)
                                                } else if j.ok {
                                                    (format!("✔ {}", j.state), OK)
                                                } else {
                                                    (format!("✖ {}", j.state), DANGER)
                                                };
                                                ui.label(RichText::new(badge).color(col).strong());
                                                ui.label(RichText::new(&j.detail).size(11.5).color(MUTED));
                                                ui.end_row();
                                            }
                                        });
                                });
                        });
                    ui.add_space(10.0);
                }

                // PHẦN 4: DANH SÁCH PHẦN MỀM ĐÃ CÀI TRÊN MÁY TRẠM & GỠ TỪ XA
                if let Some(st_idx) = first_visible_idx(state, state.tech_station_idx) {
                    state.tech_station_idx = st_idx;
                    let cur_id = state.stations[st_idx].id.clone();
                    let cur_name = state.stations[st_idx].name.clone();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("4. Phần mềm đã cài trên:").strong().color(BLUE3));
                        egui::ComboBox::from_id_salt("tech_st_sel")
                            .selected_text(&cur_name)
                            .show_ui(ui, |ui| {
                                for (i, s) in state.stations.iter().enumerate() {
                                    if !state.lan_only_mode || s.is_real_lan {
                                        ui.selectable_value(&mut state.tech_station_idx, i, &s.name);
                                    }
                                }
                            });
                        if ui.button("⟳ Quét máy này").clicked() {
                            state.dispatch_cmd(vec![cur_id.clone()], ToAgent::ListInstalled);
                            state.toast(format!("Đang quét danh sách phần mềm trên {cur_name}..."), false);
                        }
                        if ui.button("⟳ Quét tất cả máy").clicked() {
                            state.dispatch_to_targets(ToAgent::ListInstalled);
                            state.toast("Đang quét danh sách phần mềm trên tất cả máy đích...", false);
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut state.inst_filter)
                                .desired_width(170.0)
                                .hint_text("🔍 Tìm nhanh phần mềm..."),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Gỡ hàng loạt theo tên:").size(12.0).color(MUTED));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.uninst_name)
                                .desired_width(210.0)
                                .hint_text("VD: Roblox, Steam, uTorrent..."),
                        );
                        if ui
                            .add_enabled(
                                !state.uninst_name.trim().is_empty() && target_cnt > 0,
                                egui::Button::new(RichText::new(format!("🗑 Gỡ khỏi {target_cnt} máy đích")).color(DANGER)),
                            )
                            .clicked()
                        {
                            let app_to_rm = state.uninst_name.trim().to_string();
                            state.dispatch_to_targets(ToAgent::UninstallApp {
                                app_name: app_to_rm.clone(),
                            });
                            state.toast(format!("Đã gửi lệnh gỡ ngầm '{app_to_rm}' tới {target_cnt} máy trạm."), false);
                        }
                    });

                    ui.add_space(4.0);
                    let kw = state.inst_filter.trim().to_lowercase();
                    let rows: Vec<(String, String, String)> = state.stations[st_idx]
                        .installed_apps
                        .iter()
                        .filter(|(n, _, _)| kw.is_empty() || n.to_lowercase().contains(&kw))
                        .cloned()
                        .collect();
                    let mut single_uninstall: Option<String> = None;

                    egui::ScrollArea::vertical()
                        .id_salt("installed_apps_scroll")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            egui::Grid::new("inst_tbl")
                                .striped(true)
                                .num_columns(4)
                                .spacing([14.0, 5.0])
                                .show(ui, |ui| {
                                    for h in ["Tên phần mềm", "Phiên bản", "Phân loại", "Thao tác"] {
                                        ui.label(RichText::new(h).strong().color(MUTED));
                                    }
                                    ui.end_row();
                                    for (name, ver, lvl) in &rows {
                                        ui.label(RichText::new(name).strong());
                                        ui.label(ver);
                                        let (txt, col) = match lvl.as_str() {
                                            "bad" => ("Nguy hiểm", DANGER),
                                            "warn" => ("Cần chú ý / Game", AMBER),
                                            _ => ("Bình thường", OK),
                                        };
                                        ui.label(RichText::new(txt).color(col).strong());
                                        if ui.small_button(RichText::new("🗑 Gỡ từ xa").color(DANGER)).clicked() {
                                            single_uninstall = Some(name.clone());
                                        }
                                        ui.end_row();
                                    }
                                });
                        });

                    if let Some(rm_name) = single_uninstall {
                        state.deploy_logs.insert(
                            0,
                            DeployJobStatus {
                                time: lan::now_hm_str(),
                                station_id: cur_id.clone(),
                                station_name: cur_name.clone(),
                                app_name: format!("Gỡ: {rm_name}"),
                                state: "Đã gửi lệnh gỡ...".into(),
                                done: false,
                                ok: true,
                                detail: format!("Đang gỡ cài đặt khỏi {cur_name}"),
                            },
                        );
                        state.dispatch_cmd(vec![cur_id], ToAgent::UninstallApp { app_name: rm_name.clone() });
                        state.toast(format!("Đang gỡ cài đặt từ xa '{rm_name}' trên {cur_name}..."), false);
                    }
                } else {
                    ui.label(RichText::new("Chưa có máy trạm nào kết nối. Hãy bật máy trạm để quét danh sách phần mềm hoặc triển khai cài đặt.").color(MUTED));
                }
            }
            TechGroup::Log => {
                ui.label(RichText::new("Sổ lịch sử sửa chữa & bảo trì phòng máy").size(15.5).strong().color(BLUE3));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut state.rep_station).desired_width(90.0).hint_text("MÁY 05"));
                    ui.add(egui::TextEdit::singleline(&mut state.rep_kind).desired_width(140.0).hint_text("Loại công việc"));
                    ui.add(egui::TextEdit::singleline(&mut state.rep_summary).desired_width(240.0).hint_text("Nội dung sửa chữa..."));
                    if ui.add(egui::Button::new(RichText::new("+ Ghi sổ").color(Color32::WHITE)).fill(ACCENT)).clicked()
                        && !state.rep_summary.trim().is_empty()
                    {
                        state.repair_logs.insert(
                            0,
                            RepairLogEntry {
                                date: lan::now_datetime_str(),
                                station: state.rep_station.trim().into(),
                                kind: state.rep_kind.trim().into(),
                                summary: state.rep_summary.trim().into(),
                                status: "Hoàn thành".into(),
                            },
                        );
                        state.rep_summary.clear();
                        state.mark_dirty();
                        state.toast("Đã lưu mục mới vào sổ lịch sử sửa chữa.", false);
                    }
                    if ui.button("Xuất Excel CSV").clicked() {
                        let rows: Vec<Vec<String>> = state
                            .repair_logs
                            .iter()
                            .map(|r| vec![r.date.clone(), r.station.clone(), r.kind.clone(), r.summary.clone(), r.status.clone()])
                            .collect();
                        match persistence::export_csv(
                            "so_lich_su_sua_chua.csv",
                            &["Ngày", "Máy", "Loại", "Nội dung", "Trạng thái"],
                            &rows,
                        ) {
                            Ok(p) => {
                                persistence::open_in_explorer(p.parent().unwrap_or(&p));
                                state.toast(format!("Đã xuất tệp CSV: {}", p.display()), false);
                            }
                            Err(e) => state.toast(format!("Lỗi xuất CSV: {e}"), true),
                        }
                    }
                });
                ui.add_space(8.0);
                egui::Grid::new("rep_tbl").striped(true).num_columns(5).spacing([14.0, 5.0]).show(ui, |ui| {
                    for h in ["Ngày", "Máy", "Loại", "Nội dung", "Trạng thái"] {
                        ui.label(RichText::new(h).strong().color(MUTED));
                    }
                    ui.end_row();
                    for r in &state.repair_logs {
                        ui.label(&r.date);
                        ui.label(RichText::new(&r.station).strong());
                        ui.label(&r.kind);
                        ui.label(&r.summary);
                        ui.label(RichText::new(&r.status).color(if r.status == "Hoàn thành" { OK } else { AMBER }));
                        ui.end_row();
                    }
                });
            }
        });
    });
}

/// ================= TAB CÀI ĐẶT =================
pub fn draw_settings_tab(ui: &mut Ui, state: &mut AppState) {
    ui.add_space(6.0);
    egui::SidePanel::left("set_nav")
        .default_width(250.0)
        .frame(egui::Frame::NONE.inner_margin(4.0))
        .show_inside(ui, |ui| {
            let items = [
                (SettingsGroup::Accounts, "Tài khoản & phân quyền", "Tài khoản giáo viên, mật khẩu và quyền quản lí."),
                (SettingsGroup::Room, "Cài đặt phòng & Mạng LAN", "Tên phòng, mã phòng, cổng 8686/45454, ảnh thu nhỏ."),
                (SettingsGroup::Ai, "Trí tuệ nhân tạo (AI)", "Cấu hình Google Gemini / Claude API để tạo đề & phân tích."),
                (SettingsGroup::Workstation, "Quản lí & Khóa máy trạm", "Chính sách khóa Windows thật và ngưỡng cảnh báo bất thường."),
                (SettingsGroup::Backup, "Sao lưu & đồng bộ", "Tự sao lưu mỗi ngày (giữ 20 bản gần nhất)."),
            ];
            for (g, title, desc) in items {
                let on = state.settings_group == g;
                let resp = egui::Frame::NONE
                    .fill(if on { ACCENT } else { PANEL })
                    .stroke(Stroke::new(1.0_f32, if on { ACCENT } else { LINE }))
                    .corner_radius(10.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new(title).strong().color(if on { Color32::WHITE } else { INK }));
                        ui.label(RichText::new(desc).size(11.5).color(if on { Color32::from_rgb(0xDB, 0xEA, 0xFE) } else { MUTED }));
                    })
                    .response
                    .interact(egui::Sense::click());
                if resp.clicked() {
                    state.settings_group = g;
                }
                ui.add_space(6.0);
            }
        });

    egui::CentralPanel::default().frame(card_frame()).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| match state.settings_group {
            SettingsGroup::Accounts => {
                ui.label(RichText::new("Tài khoản giáo viên & Mật khẩu bảo vệ máy trạm").size(15.5).strong().color(BLUE3));
                ui.add_space(8.0);
                ui.checkbox(&mut state.settings.auth_enabled, "Bật đăng nhập theo tài khoản giáo viên");
                egui::Grid::new("acc_pw_g").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Tài khoản quản trị:");
                    ui.add(egui::TextEdit::singleline(&mut state.settings.teacher_account).desired_width(220.0));
                    ui.end_row();
                    ui.label("Mật khẩu bảo vệ gỡ cài đặt máy trạm:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.settings.admin_password)
                            .password(true)
                            .desired_width(220.0)
                            .hint_text("Mặc định: 123456"),
                    );
                    ui.end_row();
                });
                ui.label(
                    RichText::new("Lưu ý: Học sinh sẽ không thể tự gỡ phần mềm MayTram.exe nếu không có mật khẩu này.")
                        .size(11.5)
                        .color(MUTED),
                );
                ui.add_space(6.0);
                if ui.add(egui::Button::new(RichText::new("Lưu & đồng bộ mật khẩu xuống máy trạm").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    let pw = if state.settings.admin_password.trim().is_empty() {
                        "123456"
                    } else {
                        state.settings.admin_password.trim()
                    };
                    let hash = qlpm_common::admin_hash(pw);
                    let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();
                    state.dispatch_cmd(all_online, ToAgent::SetAdminHash { hash });
                    state.mark_dirty();
                    state.toast("Đã lưu & đồng bộ mật khẩu bảo vệ máy trạm tới toàn phòng!", false);
                }
            }
            SettingsGroup::Room => {
                ui.label(RichText::new("Cài đặt phòng & Thông tin mạng LAN").size(15.5).strong().color(BLUE3));
                ui.add_space(8.0);
                let cur_lvl = state.settings.education_level;
                let mut picked_lvl: Option<crate::model::EducationLevel> = None;
                egui::Grid::new("room_set_g").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
                    ui.label("Cấp học sử dụng:");
                    egui::ComboBox::from_id_salt("settings_edu_lvl")
                        .selected_text(RichText::new(cur_lvl.full_label()).strong().color(BLUE3))
                        .width(260.0)
                        .show_ui(ui, |ui| {
                            for &lv in crate::model::EducationLevel::all() {
                                if ui.selectable_label(cur_lvl == lv, lv.full_label()).clicked() {
                                    picked_lvl = Some(lv);
                                }
                            }
                        });
                    ui.end_row();
                    ui.label("Tên trường / Đơn vị (hiện trên báo cáo):");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.settings.school_name)
                            .desired_width(260.0)
                            .hint_text("VD: Trường Tiểu học / THCS / THPT / ĐH ..."),
                    );
                    ui.end_row();
                    ui.label("Tên phòng:");
                    ui.add(egui::TextEdit::singleline(&mut state.settings.room_name).desired_width(260.0));
                    ui.end_row();
                    ui.label("Mã phòng (room_key):");
                    ui.add(egui::TextEdit::singleline(&mut state.settings.room_key).desired_width(240.0));
                    ui.end_row();
                    ui.label("Chu kì ảnh thu nhỏ (1-30 giây):");
                    ui.add(egui::Slider::new(&mut state.settings.thumb_interval_s, 1..=30).suffix(" s"));
                    ui.end_row();
                    ui.label("Cổng máy chủ TCP / UDP khám phá:");
                    ui.label(RichText::new(format!("TCP {} · UDP {}", state.settings.tcp_port, state.settings.udp_port)).strong().color(BLUE3));
                    ui.end_row();
                    ui.label("Địa chỉ IP máy giáo viên (LAN):");
                    ui.label(RichText::new(&state.local_ip).strong().color(OK));
                    ui.end_row();
                });
                if let Some(lv) = picked_lvl {
                    if lv != cur_lvl {
                        state.apply_education_level(lv);
                        state.toast(
                            format!("Đã chuyển cấp học sang: {} (đã nạp sẵn bộ câu hỏi chuẩn cho cấp này).", lv.full_label()),
                            false,
                        );
                    }
                }
                ui.add_space(6.0);
                if ui
                    .checkbox(
                        &mut state.settings.auto_remove_offline,
                        "Tự động loại bỏ các máy ngoại tuyến khỏi màn hình quan sát & Sơ đồ phòng máy (vẫn giữ tên máy & chỗ ngồi khi bật lại)",
                    )
                    .changed()
                {
                    if state.settings.auto_remove_offline {
                        state.stations.retain(|s| !s.is_real_lan || s.online);
                    }
                    state.mark_dirty();
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Lưu cài đặt phòng").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        let interval_ms = (state.settings.thumb_interval_s as u64) * 1000;
                        let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();
                        state.dispatch_cmd(all_online, ToAgent::Thumbnail { interval_ms });
                        state.mark_dirty();
                        state.toast("Đã lưu cài đặt phòng máy & đồng bộ chu kì chụp màn hình.", false);
                    }
                    if ui.button("Xóa danh sách máy trạm ngoại tuyến đã lưu").clicked() {
                        state.stations.retain(|s| !s.is_real_lan || s.online);
                        state.mark_dirty();
                        state.toast("Đã xóa các máy ngoại tuyến cũ khỏi danh sách.", false);
                    }
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // KHUNG CHẨN ĐOÁN & GỌI MÁY TRẠM KHÔNG KẾT NỐI ĐƯỢC
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xF8, 0xFA, 0xFC))
                    .stroke(Stroke::new(1.0_f32, LINE))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("📡 Công cụ Quét dải IP & Sửa lỗi một số máy trạm có mạng nhưng không vào được máy chủ")
                                .size(14.5)
                                .strong()
                                .color(BLUE3),
                        );
                        let all_ips: Vec<String> = lan::detect_all_local_ipv4s().into_iter().map(|i| i.to_string()).collect();
                        ui.label(
                            RichText::new(format!(
                                "Các địa chỉ IPv4 đang hoạt động của Máy chủ này: {}",
                                if all_ips.is_empty() { state.local_ip.clone() } else { all_ips.join("  |  ") }
                            ))
                            .size(12.0)
                            .color(OK)
                            .strong(),
                        );
                        ui.add_space(6.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.label("Dải IP phụ cần gọi thêm (nếu phòng có 2 cục Router/Switch khác lớp mạng):");
                            ui.add(
                                egui::TextEdit::singleline(&mut state.settings.extra_scan_subnets)
                                    .desired_width(230.0)
                                    .hint_text("VD: 192.168.0.0/24, 192.168.2.0/24"),
                            );
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("📡 Quét gọi toàn bộ 254 IP ngay").strong().color(Color32::WHITE),
                                    )
                                    .fill(BLUE2),
                                )
                                .clicked()
                            {
                                state.mark_dirty();
                                lan::send_discovery_burst(
                                    state.settings.room_key.clone(),
                                    state.settings.room_name.clone(),
                                    state.settings.tcp_port,
                                    state.settings.udp_port,
                                    state.local_ip.clone(),
                                    state.settings.extra_scan_subnets.clone(),
                                );
                                state.toast(
                                    "Đã bắn gói gọi trực tiếp (Unicast) tới toàn bộ 254 địa chỉ IP trên các dải mạng!",
                                    false,
                                );
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("🛡 Mở thông Tường lửa Máy chủ (Admin)").strong().color(Color32::WHITE),
                                    )
                                    .fill(OK),
                                )
                                .clicked()
                            {
                                if lan::open_teacher_firewall_elevated() {
                                    state.toast(
                                        "✔ Đã mở thông hoàn toàn Tường lửa Windows (TCP 8686 & UDP 45454) trên cả mạng Public & Private!",
                                        false,
                                    );
                                } else {
                                    state.toast("Chưa cấp quyền Quản trị viên (UAC) để mở quy tắc Tường lửa.", true);
                                }
                            }
                        });

                        if !state.rejected_auth_logs.is_empty() {
                            ui.add_space(8.0);
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(0xFE, 0xF2, 0xF2))
                                .stroke(Stroke::new(1.0_f32, DANGER))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::same(8))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("⚠ Phát hiện các máy trạm dưới đây đã gọi tới máy chủ nhưng bị từ chối do KHÁC MÃ PHÒNG:")
                                            .strong()
                                            .color(DANGER),
                                    );
                                    for (t, h, ip) in &state.rejected_auth_logs {
                                        ui.label(
                                            RichText::new(format!(
                                                "• [{t}] Máy '{h}' ({ip}) — hãy nhấp phải biểu tượng khay hệ thống trên máy đó -> 'Đặt IP Máy chủ / Mã phòng...' -> nhập: {}|{}",
                                                state.local_ip, state.settings.room_key
                                            ))
                                            .size(12.0)
                                            .color(INK),
                                        );
                                    }
                                });
                        }

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(
                                "💡 Mẹo xử lý nhanh trên các máy lẻ chưa vào:\n\
                                 1. Bấm '📡 Quét gọi toàn bộ 254 IP ngay' và '🛡 Mở thông Tường lửa Máy chủ' ở trên (xử lý ngay trường hợp Switch chặn gói quảng bá hoặc Tường lửa chặn mạng Public).\n\
                                 2. Trên máy học sinh bị lẻ: kiểm tra góc phải khay hệ thống (cạnh đồng hồ) xem đã có biểu tượng MayTram chạy chưa; nếu cài bản 16.2.1 mới, có thể nhấp phải biểu tượng -> chọn 'Đặt IP Máy chủ / Mã phòng...' rồi gõ trực tiếp IP máy chủ (VD: 192.168.1.23) là vào ngay lập tức kể cả khác lớp mạng Router!"
                            )
                            .size(11.5)
                            .color(MUTED),
                        );
                    });
            }
            SettingsGroup::Ai => {
                ui.label(RichText::new("Trí tuệ nhân tạo cho Trắc nghiệm & Chẩn đoán").size(15.5).strong().color(BLUE3));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Nhà cung cấp AI:");
                    ui.radio_value(&mut state.settings.ai_provider, "gemini".into(), "Google Gemini (mặc định)");
                    ui.radio_value(&mut state.settings.ai_provider, "claude".into(), "Anthropic Claude");
                });
                ui.horizontal(|ui| {
                    ui.label("Mô hình:");
                    ui.add(egui::TextEdit::singleline(&mut state.settings.ai_model).desired_width(260.0));
                });
                ui.horizontal(|ui| {
                    ui.label("API Key:");
                    ui.add(egui::TextEdit::singleline(&mut state.settings.ai_api_key).password(true).desired_width(260.0).hint_text("Nhập Gemini API key..."));
                });
                ui.add_space(6.0);
                if ui.add(egui::Button::new(RichText::new("Lưu cấu hình AI").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    state.mark_dirty();
                    state.toast("Đã lưu cấu hình AI.", false);
                }
            }
            SettingsGroup::Workstation => {
                ui.label(RichText::new("Chính sách khóa máy trạm (áp dụng thật qua Windows Registry)").size(15.5).strong().color(BLUE3));
                ui.add_space(6.0);
                ui.checkbox(&mut state.policy.block_install, "Không cho học sinh tự cài / gỡ phần mềm (.exe, .msi)");
                ui.checkbox(&mut state.policy.block_cp, "Khóa Control Panel và Settings (Cài đặt Windows)");
                ui.checkbox(&mut state.policy.block_wall, "Không cho đổi hình nền máy học sinh");
                ui.checkbox(&mut state.policy.lock_icons, "Giữ nguyên biểu tượng Desktop");
                ui.checkbox(&mut state.policy.block_taskmgr, "Không cho mở Task Manager (Trình quản lí tác vụ)");
                ui.checkbox(&mut state.policy.block_devmgr, "Không cho mở Device Manager (Quản lí thiết bị)");
                ui.checkbox(&mut state.policy.no_sleep, "Không cho máy trạm tự ngủ (Sleep / Hibernate)");
                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new("Cảnh báo thao tác bất thường").strong().color(BLUE3));
                ui.checkbox(&mut state.policy.activity_alert_on, "Báo đỏ khi học sinh bấm chuột / gõ phím liên tục vượt ngưỡng");
                ui.horizontal(|ui| {
                    ui.label("Ngưỡng bấm chuột (/5s):");
                    ui.add(egui::DragValue::new(&mut state.policy.click_threshold_5s).range(5..=200));
                    ui.label("Ngưỡng gõ phím (/5s):");
                    ui.add(egui::DragValue::new(&mut state.policy.key_threshold_5s).range(10..=400));
                });
                ui.add_space(8.0);
                if ui.add(egui::Button::new(RichText::new("Lưu & áp dụng chính sách").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();
                    state.dispatch_cmd(
                        all_online,
                        ToAgent::Policy {
                            block_taskmgr: state.policy.block_taskmgr,
                            block_cp: state.policy.block_cp,
                            block_wall: state.policy.block_wall,
                            no_sleep: state.policy.no_sleep,
                        },
                    );
                    state.mark_dirty();
                    state.toast("Đã gửi và áp dụng chính sách khóa máy trạm tới toàn phòng!", false);
                }
            }
            SettingsGroup::Backup => {
                ui.label(RichText::new("Dữ liệu & Sao lưu tự động (giữ 20 bản gần nhất)").size(15.5).strong().color(BLUE3));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Sao lưu ngay").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        match persistence::create_backup(state) {
                            Ok(fname) => {
                                state.backups = persistence::list_backups();
                                state.toast(format!("Đã tạo bản sao lưu thật: {fname}"), false);
                            }
                            Err(e) => state.toast(format!("Lỗi sao lưu: {e}"), true),
                        }
                    }
                    if ui.button("Mở thư mục sao lưu").clicked() {
                        persistence::open_in_explorer(&persistence::backups_dir());
                    }
                    if ui.button("Mở thư mục dữ liệu").clicked() {
                        persistence::open_in_explorer(&persistence::data_root());
                    }
                });
                ui.add_space(8.0);
                for (dt, fname) in &state.backups {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(dt).strong());
                        ui.label(fname);
                    });
                    ui.separator();
                }
            }
        });
    });
}

/// ================= TAB KIỂM TRA & THI THỰC HÀNH TRÊN MẠNG LAN =================
pub fn draw_exam_tab(ui: &mut Ui, state: &mut AppState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(6.0);

        // Thanh đồng hồ trực tiếp khi đang trong giờ thi
        if state.exam.active {
            let secs = state.exam.remaining_s.max(0.0) as u32;
            let urgent = secs <= 120;
            egui::Frame::NONE
                .fill(if urgent { Color32::from_rgb(0x99, 0x1B, 0x1B) } else { Color32::from_rgb(0x1E, 0x3A, 0x8A) })
                .corner_radius(8.0)
                .inner_margin(14.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("ĐANG TỔ CHỨC THI: {}", state.exam.title))
                                    .size(17.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Đồng hồ đếm ngược đang hiển thị trực tiếp trên {} máy học sinh.",
                                    state.online_count()
                                ))
                                .size(12.0)
                                .color(Color32::from_rgb(0xDB, 0xEA, 0xFE)),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(RichText::new("■ Thu bài & Kết thúc ngay").color(Color32::WHITE).strong()).fill(DANGER))
                                .clicked()
                            {
                                finish_exam_session(state, false);
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("+ Thêm 5 phút").color(INK).strong()).fill(AMBER))
                                .clicked()
                            {
                                state.exam.remaining_s += 300.0;
                                let rem = state.exam.remaining_s as u32;
                                let title = state.exam.title.clone();
                                let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();
                                state.dispatch_cmd(
                                    all_online,
                                    ToAgent::ExamState {
                                        active: true,
                                        title,
                                        remaining_s: rem,
                                    },
                                );
                                state.toast("Đã cộng thêm 5 phút làm bài cho cả phòng!", false);
                            }
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(format!("{:02}:{:02}", secs / 60, secs % 60))
                                    .size(30.0)
                                    .strong()
                                    .color(Color32::from_rgb(0xFA, 0xCC, 0x15)),
                            );
                        });
                    });
                });
            ui.add_space(10.0);
        }

        ui.columns(2, |cols| {
            // Cột 1: Cấu hình giờ thi & khóa môi trường chống gian lận
            card_frame().show(&mut cols[0], |ui| {
                ui.label(RichText::new("1. Thiết lập giờ thi & Chống gian lận").size(15.5).strong().color(BLUE3));
                ui.add_space(6.0);
                egui::Grid::new("exam_cfg_g").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Tên bài kiểm tra:");
                    ui.add(egui::TextEdit::singleline(&mut state.exam.title).desired_width(250.0));
                    ui.end_row();
                    ui.label("Thời gian làm bài:");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut state.exam.duration_min).range(1..=180).suffix(" phút"));
                        for m in [15u32, 45, 60, 90] {
                            if ui.small_button(format!("{m}p")).clicked() {
                                state.exam.duration_min = m;
                            }
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new("Chính sách khóa tự động trong suốt giờ thi:").strong().color(INK));
                ui.checkbox(
                    &mut state.exam.block_browsers,
                    "Tự động đóng & chặn trình duyệt Web (Chrome, Edge, Firefox, Cốc Cốc...)",
                );
                ui.checkbox(&mut state.exam.block_usb, "Khóa cổng USB lưu trữ (chống sao chép tài liệu ngoài)");
                ui.checkbox(&mut state.exam.mute_audio, "Tắt âm thanh (Mute) toàn bộ máy học sinh");
                ui.checkbox(
                    &mut state.exam.auto_collect_and_lock,
                    "Khi hết giờ (00:00): Tự động thu bài & khóa phím chuột học sinh",
                );
            });

            // Cột 2: Phát đề Chẵn / Lẻ & Nơi thu bài
            card_frame().show(&mut cols[1], |ui| {
                ui.label(RichText::new("2. Phát đề tự động Chẵn / Lẻ & Thu bài").size(15.5).strong().color(BLUE3));
                ui.label(
                    RichText::new("Nếu chỉ nhập Đề Lẻ (để trống Đề Chẵn), hệ thống sẽ phát chung 1 đề cho cả phòng.")
                        .size(11.5)
                        .color(MUTED),
                );
                ui.add_space(6.0);
                egui::Grid::new("exam_files_g").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                    ui.label("Tệp Đề Lẻ (MÁY 01, 03...):");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.exam.file_odd)
                                .desired_width(195.0)
                                .hint_text("VD: D:\\DeThi\\De_Le.docx"),
                        );
                        if ui.small_button("📂 Chọn...").clicked() {
                            if let Some(p) = pick_local_file_dialog("Chọn tệp Đề Lẻ") {
                                state.exam.file_odd = p.display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Tệp Đề Chẵn (MÁY 02, 04...):");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.exam.file_even)
                                .desired_width(195.0)
                                .hint_text("VD: D:\\DeThi\\De_Chan.docx"),
                        );
                        if ui.small_button("📂 Chọn...").clicked() {
                            if let Some(p) = pick_local_file_dialog("Chọn tệp Đề Chẵn") {
                                state.exam.file_even = p.display().to_string();
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Thư mục nhận đề (Desktop / D:):");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.exam.dest_subfolder)
                                .desired_width(135.0)
                                .hint_text("VD: D:\\DeThi hoặc DeThi"),
                        );
                        if ui.small_button("Desktop").clicked() {
                            state.exam.dest_subfolder = r"Desktop\DeThi".into();
                        }
                        if ui.small_button("Ổ D:\\").clicked() {
                            state.exam.dest_subfolder = r"D:\DeThi".into();
                        }
                    });
                    ui.end_row();
                    ui.label("Thư mục thu bài (Desktop / D:):");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.exam.collect_subfolder)
                                .desired_width(135.0)
                                .hint_text("VD: D:\\NopBai hoặc NopBai"),
                        );
                        if ui.small_button("Desktop").clicked() {
                            state.exam.collect_subfolder = r"Desktop\NopBai".into();
                        }
                        if ui.small_button("Ổ D:\\").clicked() {
                            state.exam.collect_subfolder = r"D:\NopBai".into();
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.checkbox(&mut state.exam.open_exam_after, "Tự động mở tệp đề trên màn hình học sinh khi bắt đầu");
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if !state.exam.active
                        && ui
                            .add_sized(
                                Vec2::new(260.0, 36.0),
                                egui::Button::new(
                                    RichText::new("▶ BẮT ĐẦU GIỜ THI & PHÁT ĐỀ")
                                        .size(14.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(OK),
                            )
                            .clicked()
                    {
                        start_exam_session(state);
                    }
                    if ui.button("📂 Mở thư mục bài thi đã thu").clicked() {
                        persistence::open_in_explorer(&lan::submissions_root());
                    }
                });
            });
        });

        ui.add_space(10.0);
        card_frame().show(ui, |ui| {
            ui.label(RichText::new("Danh sách bài thi đã thu gần nhất").strong().color(BLUE3));
            egui::Grid::new("exam_subs_tbl").striped(true).num_columns(4).spacing([16.0, 5.0]).show(ui, |ui| {
                for h in ["Thời gian nộp", "Học sinh / Máy", "Tệp bài làm", "Dung lượng"] {
                    ui.label(RichText::new(h).strong().color(MUTED));
                }
                ui.end_row();
                for sub in state.submissions.iter().take(15) {
                    ui.label(&sub.date);
                    ui.label(format!("{} ({})", sub.student, sub.station));
                    ui.label(RichText::new(&sub.filename).strong().color(BLUE3));
                    ui.label(format!("{} KB", sub.size_kb));
                    ui.end_row();
                }
            });
        });
    });
}

fn start_exam_session(state: &mut AppState) {
    let targets = state.target_station_indices();
    let target_ids: Vec<String> = targets.iter().map(|&i| state.stations[i].id.clone()).collect();
    let total_secs = state.exam.duration_min.max(1) * 60;
    state.exam.active = true;
    state.exam.remaining_s = total_secs as f32;
    state.exam.last_sync_sec = total_secs;

    // 1. Mở khóa phím chuột ban đầu để học sinh làm bài
    for &i in &targets {
        state.stations[i].locked = false;
        state.stations[i].blanked = false;
        state.stations[i].input_locked = false;
    }
    state.dispatch_cmd(target_ids.clone(), ToAgent::Lock { on: false, message: String::new() });
    state.dispatch_cmd(target_ids.clone(), ToAgent::Blank { on: false });
    state.dispatch_cmd(target_ids.clone(), ToAgent::InputLock { on: false });

    // 2. Chặn trình duyệt Web nếu bật
    if state.exam.block_browsers {
        let mut names: Vec<String> = state
            .block_apps_text
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        for br in ["chrome.exe", "msedge.exe", "firefox.exe", "coccoc.exe", "browser.exe", "brave.exe", "opera.exe"] {
            if !names.iter().any(|x| x.eq_ignore_ascii_case(br)) {
                names.push(br.to_string());
            }
        }
        state.dispatch_cmd(target_ids.clone(), ToAgent::BlockApps { names });
    }
    if state.exam.block_usb {
        for &i in &targets {
            state.stations[i].usb_locked = true;
        }
        state.dispatch_cmd(target_ids.clone(), ToAgent::SetUsbLock { locked: true });
    }
    if state.exam.mute_audio {
        for &i in &targets {
            state.stations[i].muted = true;
        }
        state.dispatch_cmd(target_ids.clone(), ToAgent::SetMute { muted: true });
    }

    // 3. Phát đề Chẵn / Lẻ nếu có chọn tệp đề
    let read_opt = |raw: &str, base: &std::path::Path| -> Option<(String, Vec<u8>)> {
        let s = raw.trim().trim_matches('"');
        if s.is_empty() {
            return None;
        }
        let p = std::path::PathBuf::from(s);
        let full = if p.exists() { p } else { base.join(s) };
        let bytes = std::fs::read(&full).ok()?;
        let fname = full.file_name()?.to_string_lossy().to_string();
        Some((fname, bytes))
    };
    let odd_pkg = read_opt(&state.exam.file_odd, &state.teacher_dir);
    let even_pkg = read_opt(&state.exam.file_even, &state.teacher_dir);
    if odd_pkg.is_some() || even_pkg.is_some() {
        for (pos, &st_i) in targets.iter().enumerate() {
            let num = if state.stations[st_i].num > 0 {
                state.stations[st_i].num as usize
            } else {
                pos + 1
            };
            let chosen = if num % 2 == 0 {
                even_pkg.as_ref().or(odd_pkg.as_ref())
            } else {
                odd_pkg.as_ref().or(even_pkg.as_ref())
            };
            if let Some((fname, bytes)) = chosen {
                let sid = state.stations[st_i].id.clone();
                state.dispatch_cmd_bin(
                    vec![sid],
                    ToAgent::PushFile {
                        name: fname.clone(),
                        subfolder: state.exam.dest_subfolder.clone(),
                        open_after: state.exam.open_exam_after,
                    },
                    bytes.clone(),
                );
            }
        }
    }

    // 4. Bật đồng hồ đếm ngược trên góc màn hình máy học sinh
    state.dispatch_cmd(
        target_ids,
        ToAgent::ExamState {
            active: true,
            title: state.exam.title.clone(),
            remaining_s: total_secs,
        },
    );
    state.toast(
        format!(
            "Đã bắt đầu giờ thi '{}' ({} phút) cho {} máy trạm!",
            state.exam.title,
            state.exam.duration_min,
            targets.len()
        ),
        false,
    );
}

pub fn finish_exam_session(state: &mut AppState, auto_expired: bool) {
    state.exam.active = false;
    state.exam.remaining_s = 0.0;
    let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();

    // Tắt đồng hồ giờ thi
    state.dispatch_cmd(
        all_online.clone(),
        ToAgent::ExamState {
            active: false,
            title: String::new(),
            remaining_s: 0,
        },
    );

    // Thu bài tự động từ Desktop\<collect_subfolder>
    if !auto_expired || state.exam.auto_collect_and_lock {
        let sub = state.exam.collect_subfolder.clone();
        state.dispatch_cmd(all_online.clone(), ToAgent::CollectFiles { subfolder: sub });
    }

    // Nếu hết giờ tự động và bật khóa phím chuột: khóa ngay để học sinh không sửa thêm bài
    if auto_expired && state.exam.auto_collect_and_lock {
        for s in &mut state.stations {
            if s.online && (!state.lan_only_mode || s.is_real_lan) {
                s.input_locked = true;
            }
        }
        state.dispatch_cmd(all_online.clone(), ToAgent::InputLock { on: true });
        state.dispatch_cmd(
            all_online.clone(),
            ToAgent::Message {
                title: "Hết giờ làm bài".into(),
                text: "ĐÃ HẾT GIỜ LÀM BÀI — HỆ THỐNG ĐÃ TỰ ĐỘNG THU BÀI!".into(),
                big: true,
            },
        );
    }

    // Khôi phục lại danh sách chặn ứng dụng ban đầu của lớp học
    let orig_apps: Vec<String> = state
        .block_apps_text
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    state.dispatch_cmd(all_online, ToAgent::BlockApps { names: orig_apps });

    state.toast(
        if auto_expired {
            "Đã hết giờ thi! Hệ thống đã tự động thu bài và khóa phím chuột học sinh."
        } else {
            "Đã kết thúc kì thi và gửi lệnh thu bài toàn phòng."
        },
        false,
    );
}

/// ================= MODALS & OVERLAYS =================
fn sync_camera_streams(state: &mut AppState) {
    let mut desired: std::collections::HashMap<String, (u8, u32, u8, u8)> = std::collections::HashMap::new();
    let supports_cam = |s_map: &std::collections::HashMap<String, u32>, id: &str| -> bool {
        s_map.get(id).copied().unwrap_or(0) >= 2
    };

    // 1) Lưới giám sát Camera toàn phòng (chỉ gửi lệnh CamStart tới máy trạm bản >= 16.2 để giữ máy cũ không bao giờ văng!)
    if state.active_tab == crate::model::MainTab::Room
        && state.room_view == crate::model::RoomView::Cameras
        && !state.cam_wall_paused
    {
        let capable_cnt = state
            .stations
            .iter()
            .filter(|s| s.online && s.is_real_lan && supports_cam(&state.agent_proto_revs, &s.id))
            .count();
        let (mut mw, mut mq, mut mfps) = match state.cam_wall_quality {
            0 => (320, 48, 2),
            2 => (640, 64, 5),
            _ => (480, 56, 4),
        };
        // Tự động giảm tải băng thông khi giám sát đồng thời trên 10 máy trạm
        if capable_cnt > 10 {
            mw = mw.min(360);
            mq = mq.min(52);
            mfps = mfps.min(2);
        }
        for st in &state.stations {
            if st.online && st.is_real_lan && supports_cam(&state.agent_proto_revs, &st.id) {
                desired.insert(st.id.clone(), (0, mw, mq, mfps));
            }
        }
    }

    // 2) Khung hình Camera góc (PiP) khi đang Điều khiển màn hình từ xa
    if state.rc_show_pip_cam {
        if let Some(rc_id) = &state.remote_control_station {
            if state
                .stations
                .iter()
                .any(|s| s.id == *rc_id && s.online && s.is_real_lan && supports_cam(&state.agent_proto_revs, &s.id))
            {
                desired.insert(rc_id.clone(), (0, 480, 60, 8));
            }
        }
    }

    // 3) Cửa sổ phóng to HD từng máy trạm (ưu tiên cấu hình cao nhất)
    if let Some(cam_id) = &state.camera_watch_station {
        if state
            .stations
            .iter()
            .any(|s| s.id == *cam_id && s.online && s.is_real_lan && supports_cam(&state.agent_proto_revs, &s.id))
        {
            let (hw, hq, hfps) = match state.cam_hd_quality {
                0 => (480, 58, 6),
                2 => (960, 75, 12),
                _ => (720, 68, 10),
            };
            desired.insert(cam_id.clone(), (state.cam_selected_idx, hw, hq, hfps));
        }
    }

    // Gửi CamStop tới các máy trạm không còn nằm trong danh sách giám sát
    let to_stop: Vec<String> = state
        .active_cam_streams
        .keys()
        .filter(|id| !desired.contains_key(*id))
        .cloned()
        .collect();
    if !to_stop.is_empty() {
        for id in &to_stop {
            state.active_cam_streams.remove(id);
        }
        state.dispatch_cmd(to_stop, ToAgent::CamStop);
    }

    // Gửi CamStart tới các máy trạm mới mở xem hoặc vừa đổi chất lượng / đổi ống kính
    for (id, cfg) in desired {
        if state.active_cam_streams.get(&id).copied() != Some(cfg) {
            state.active_cam_streams.insert(id.clone(), cfg);
            state.dispatch_cmd(
                vec![id],
                ToAgent::CamStart {
                    cam_idx: cfg.0,
                    max_w: cfg.1,
                    quality: cfg.2,
                    fps: cfg.3,
                },
            );
        }
    }
}

pub fn draw_overlays(ctx: &egui::Context, state: &mut AppState) {
    // Quản lý bật/tắt tự động luồng thu hình Camera/Webcam
    sync_camera_streams(state);

    // Quản lý bật/tắt luồng StreamStart/StreamStop tự động cho Điều khiển từ xa
    let desired_stream = state.remote_control_station.as_ref().map(|id| (id.clone(), state.rc_quality));
    if desired_stream != state.active_rc_stream {
        if let Some((old_id, _)) = state.active_rc_stream.take() {
            state.dispatch_cmd(vec![old_id], ToAgent::StreamStop);
        }
        if let Some((new_id, q_idx)) = &desired_stream {
            let (max_w, quality, fps) = match q_idx {
                0 => (1024, 45, 6),
                2 => (1920, 75, 10),
                _ => (1366, 60, 8),
            };
            state.dispatch_cmd(
                vec![new_id.clone()],
                ToAgent::StreamStart {
                    max_w,
                    quality,
                    fps,
                },
            );
            state.active_rc_stream = Some((new_id.clone(), *q_idx));
        }
    }

    // 1. Remote Control Full Overlay (Điều khiển chuột + bàn phím thật qua LAN)
    if let Some(rc_id) = state.remote_control_station.clone() {
        if let Some(idx) = state.stations.iter().position(|s| s.id == rc_id) {
            let mut close = false;
            egui::Window::new("Điều khiển từ xa")
                .title_bar(false)
                .collapsible(false)
                .fixed_rect(ctx.screen_rect().shrink(22.0))
                .frame(egui::Frame::NONE.fill(Color32::from_rgb(0x02, 0x06, 0x17)).stroke(Stroke::new(2.0_f32, BLUE)))
                .show(ctx, |ui| {
                    egui::Frame::NONE.fill(BLUE).inner_margin(egui::Margin::symmetric(10, 7)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} — {} ({})",
                                    state.stations[idx].name, state.stations[idx].student_name, state.stations[idx].ip
                                ))
                                .strong()
                                .color(Color32::WHITE),
                            );
                            ui.checkbox(&mut state.rc_allow_control, RichText::new("Cho phép điều khiển chuột/phím").color(Color32::WHITE));
                            let qs = ["Thấp (1024|45|6)", "Vừa (1366|60|8)", "Cao (1920|75|10)"];
                            egui::ComboBox::from_id_salt("rc_q").selected_text(qs[state.rc_quality]).show_ui(ui, |ui| {
                                for (i, q) in qs.iter().enumerate() {
                                    ui.selectable_value(&mut state.rc_quality, i, *q);
                                }
                            });
                            if ui.button("Win").clicked() {
                                send_vk_tap(state, &rc_id, 0x5B);
                            }
                            if ui.button("Ctrl+Esc").clicked() {
                                send_vk_combo(state, &rc_id, 0x11, 0x1B);
                            }
                            if ui.button("Alt+F4").clicked() {
                                send_vk_combo(state, &rc_id, 0x12, 0x73);
                            }
                            ui.menu_button("⌨ Phím tắt", |ui| {
                                if ui.button("Alt+Tab (Chuyển cửa sổ)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x12, 0x09);
                                    ui.close_menu();
                                }
                                if ui.button("Win+D (Hiện Desktop)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x5B, 0x44);
                                    ui.close_menu();
                                }
                                if ui.button("Win+E (Mở File Explorer)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x5B, 0x45);
                                    ui.close_menu();
                                }
                                if ui.button("Win+R (Hộp thoại Run)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x5B, 0x52);
                                    ui.close_menu();
                                }
                                if ui.button("Ctrl+Shift+Esc (Task Manager)").clicked() {
                                    send_vk_multi_combo(state, &rc_id, &[0x11, 0x10], 0x1B);
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Ctrl+A (Chọn tất cả)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x11, 0x41);
                                    ui.close_menu();
                                }
                                if ui.button("Ctrl+C (Sao chép)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x11, 0x43);
                                    ui.close_menu();
                                }
                                if ui.button("Ctrl+V (Dán)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x11, 0x56);
                                    ui.close_menu();
                                }
                                if ui.button("Ctrl+S (Lưu)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x11, 0x53);
                                    ui.close_menu();
                                }
                                if ui.button("Ctrl+Z (Hoàn tác)").clicked() {
                                    send_vk_combo(state, &rc_id, 0x11, 0x5A);
                                    ui.close_menu();
                                }
                            });
                            if ui.button("Khóa/Mở phím chuột").clicked() {
                                state.stations[idx].input_locked = !state.stations[idx].input_locked;
                                let on = state.stations[idx].input_locked;
                                state.dispatch_cmd(vec![rc_id.clone()], ToAgent::InputLock { on });
                            }
                            ui.checkbox(
                                &mut state.rc_show_pip_cam,
                                RichText::new("📷 Camera góc (PiP)").color(Color32::WHITE),
                            );
                            if ui.button("📷 Mở Camera lớn").clicked() {
                                if state.agent_proto_revs.get(&rc_id).copied().unwrap_or(0) >= 2 {
                                    state.dispatch_cmd(vec![rc_id.clone()], ToAgent::ListCameras);
                                }
                                state.cam_selected_idx = 0;
                                state.camera_watch_station = Some(rc_id.clone());
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(egui::Button::new(RichText::new("✕ Đóng").color(Color32::WHITE)).fill(DANGER)).clicked() {
                                    close = true;
                                }
                            });
                        });
                    });
                    let avail = ui.available_rect_before_wrap().shrink(14.0);
                    let target_w = avail.width().min(avail.height() * 16.0 / 9.0);
                    let target_h = target_w * 9.0 / 16.0;
                    let scr = egui::Rect::from_center_size(avail.center(), Vec2::new(target_w, target_h));
                    let resp = ui.allocate_rect(scr, Sense::click_and_drag());

                    if let Some(tex) = state.remote_screens.get(&rc_id).or_else(|| state.live_screens.get(&rc_id)) {
                        ui.painter().image(
                            tex.id(),
                            scr,
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        paint_workstation_screen(ui.painter(), scr, &state.stations[idx], state.broadcasting, state.sim_clock, true);
                    }

                    // Truyền thao tác chuột & bàn phím thật xuống máy trạm
                    if state.rc_allow_control && state.stations[idx].is_real_lan {
                        forward_remote_input(ctx, &resp, scr, state, &rc_id);
                    }

                    // Khung hình Camera góc dưới bên phải (Picture-in-Picture) khi giám sát song song màn hình + khuôn mặt học sinh
                    if state.rc_show_pip_cam {
                        let pip_sz = Vec2::new(250.0, 145.0);
                        let pip_rect = egui::Rect::from_min_size(
                            egui::Pos2::new(scr.max.x - pip_sz.x - 14.0, scr.max.y - pip_sz.y - 14.0),
                            pip_sz,
                        );
                        ui.painter().rect_filled(pip_rect, 6.0, Color32::from_rgb(0x02, 0x06, 0x17));
                        if let Some(ctex) = state.camera_screens.get(&rc_id) {
                            ui.painter().image(
                                ctex.id(),
                                pip_rect.shrink(2.0),
                                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else if let Some(err) = state.camera_errors.get(&rc_id) {
                            let short_e: String = err.chars().take(36).collect();
                            ui.painter().text(
                                pip_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("📷 {short_e}"),
                                egui::FontId::proportional(11.0),
                                AMBER,
                            );
                        } else {
                            ui.painter().text(
                                pip_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "⏳ Đang mở Webcam...",
                                egui::FontId::proportional(11.5),
                                Color32::from_rgb(0x38, 0xBD, 0xF8),
                            );
                        }
                        ui.painter().rect_stroke(
                            pip_rect,
                            6.0,
                            Stroke::new(2.0_f32, Color32::from_rgb(0x38, 0xBD, 0xF8)),
                            egui::StrokeKind::Outside,
                        );
                        ui.painter().text(
                            pip_rect.min + Vec2::new(8.0, 10.0),
                            egui::Align2::LEFT_CENTER,
                            "● LIVE CAM",
                            egui::FontId::proportional(10.5),
                            DANGER,
                        );
                    }
                });
            if close {
                state.remote_control_station = None;
            }
        }
    }

    // 1b. Cửa sổ Giám sát Camera HD chi tiết cho từng máy trạm
    if let Some(cam_id) = state.camera_watch_station.clone() {
        if let Some(idx) = state.stations.iter().position(|s| s.id == cam_id) {
            let mut close_cam = false;
            let mut switch_to_id: Option<String> = None;
            let mut open_rc_from_cam = false;
            let mut upgrade_this_cam = false;

            egui::Window::new("Giám sát qua Camera máy trạm")
                .title_bar(false)
                .collapsible(false)
                .fixed_rect(ctx.screen_rect().shrink(34.0))
                .frame(
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0x02, 0x06, 0x17))
                        .stroke(Stroke::new(2.0_f32, Color32::from_rgb(0x02, 0x84, 0xC7))),
                )
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0x0F, 0x17, 0x2A))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let online_ids: Vec<String> = state
                                    .stations
                                    .iter()
                                    .filter(|s| s.online && (!state.lan_only_mode || s.is_real_lan))
                                    .map(|s| s.id.clone())
                                    .collect();
                                if online_ids.len() > 1 {
                                    let pos = online_ids.iter().position(|x| *x == cam_id).unwrap_or(0);
                                    if ui.button("◀ Máy trước").clicked() {
                                        let prev = if pos == 0 { online_ids.len() - 1 } else { pos - 1 };
                                        switch_to_id = Some(online_ids[prev].clone());
                                    }
                                    if ui.button("Máy tiếp ▶").clicked() {
                                        let next = (pos + 1) % online_ids.len();
                                        switch_to_id = Some(online_ids[next].clone());
                                    }
                                }

                                let st_name = &state.stations[idx].name;
                                let stu_name = &state.stations[idx].student_name;
                                let ip_str = &state.stations[idx].ip;
                                ui.label(
                                    RichText::new(if stu_name.is_empty() {
                                        format!("📷 {st_name} ({ip_str})")
                                    } else {
                                        format!("📷 {st_name} — {stu_name} ({ip_str})")
                                    })
                                    .size(14.0)
                                    .strong()
                                    .color(Color32::WHITE),
                                );

                                // Chọn thiết bị Camera nếu máy có nhiều Webcam
                                let cam_devices = state.station_cameras.get(&cam_id).cloned().unwrap_or_default();
                                if !cam_devices.is_empty() {
                                    let cur_dev_lbl = cam_devices
                                        .get(state.cam_selected_idx as usize)
                                        .cloned()
                                        .unwrap_or_else(|| format!("Camera #{}", state.cam_selected_idx + 1));
                                    egui::ComboBox::from_id_salt("cam_dev_sel")
                                        .selected_text(cur_dev_lbl)
                                        .show_ui(ui, |ui| {
                                            for (ci, cname) in cam_devices.iter().enumerate() {
                                                ui.selectable_value(
                                                    &mut state.cam_selected_idx,
                                                    ci as u8,
                                                    format!("#{} · {cname}", ci + 1),
                                                );
                                            }
                                        });
                                }
                                if ui.small_button("⟳ Quét Camera").clicked() {
                                    state.camera_errors.remove(&cam_id);
                                    state.active_cam_streams.remove(&cam_id);
                                    if state.agent_proto_revs.get(&cam_id).copied().unwrap_or(0) >= 2 {
                                        state.dispatch_cmd(vec![cam_id.clone()], ToAgent::ListCameras);
                                    }
                                }

                                let hd_qs = ["Chuẩn (480p · 6 FPS)", "HD (720p · 10 FPS)", "Sắc nét (960p · 12 FPS)"];
                                egui::ComboBox::from_id_salt("cam_hd_q")
                                    .selected_text(hd_qs[state.cam_hd_quality.min(2)])
                                    .show_ui(ui, |ui| {
                                        for (qi, ql) in hd_qs.iter().enumerate() {
                                            ui.selectable_value(&mut state.cam_hd_quality, qi, *ql);
                                        }
                                    });

                                if ui
                                    .add_enabled(
                                        state.camera_jpegs.contains_key(&cam_id),
                                        egui::Button::new(RichText::new("📸 Chụp lưu ảnh").strong().color(Color32::WHITE))
                                            .fill(ACCENT),
                                    )
                                    .clicked()
                                {
                                    match save_camera_snapshot(state, &cam_id) {
                                        Ok(p) => state.toast(format!("📸 Đã lưu ảnh Camera: {}", p.display()), false),
                                        Err(e) => state.toast(e, true),
                                    }
                                }
                                if ui.button("📂 Thư mục ảnh").clicked() {
                                    let dir = camera_snaps_folder();
                                    let _ = std::fs::create_dir_all(&dir);
                                    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                                }
                                if ui.button("🔒 Khóa/Mở phím chuột").clicked() {
                                    state.stations[idx].input_locked = !state.stations[idx].input_locked;
                                    let on = state.stations[idx].input_locked;
                                    state.dispatch_cmd(vec![cam_id.clone()], ToAgent::InputLock { on });
                                }
                                if ui.button("🖥 Xem màn hình").clicked() {
                                    open_rc_from_cam = true;
                                }

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(egui::Button::new(RichText::new("✕ Đóng").color(Color32::WHITE)).fill(DANGER))
                                        .clicked()
                                    {
                                        close_cam = true;
                                    }
                                });
                            });
                        });

                    let avail = ui.available_rect_before_wrap().shrink(16.0);
                    let aspect = state
                        .camera_screens
                        .get(&cam_id)
                        .map(|t| {
                            let sz = t.size();
                            if sz[1] > 0 {
                                sz[0] as f32 / sz[1] as f32
                            } else {
                                16.0 / 9.0
                            }
                        })
                        .unwrap_or(16.0 / 9.0);
                    let target_w = avail.width().min(avail.height() * aspect);
                    let target_h = (target_w / aspect).max(1.0);
                    let cam_rect = egui::Rect::from_center_size(avail.center(), Vec2::new(target_w, target_h));
                    let _ = ui.allocate_rect(cam_rect, Sense::hover());

                    let is_legacy_agent = state.stations[idx].is_real_lan
                        && state.agent_proto_revs.get(&cam_id).copied().unwrap_or(0) < 2;

                    if let Some(tex) = state.camera_screens.get(&cam_id) {
                        ui.painter().image(
                            tex.id(),
                            cam_rect,
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.painter().rect_stroke(
                            cam_rect,
                            4.0,
                            Stroke::new(1.5_f32, Color32::from_rgb(0x38, 0xBD, 0xF8)),
                            egui::StrokeKind::Outside,
                        );
                        ui.painter().text(
                            cam_rect.min + Vec2::new(12.0, 14.0),
                            egui::Align2::LEFT_CENTER,
                            "● ĐANG GIÁM SÁT CAMERA TRỰC TIẾP",
                            egui::FontId::proportional(12.0),
                            DANGER,
                        );
                    } else if is_legacy_agent {
                        ui.painter().rect_filled(cam_rect, 6.0, Color32::from_rgb(0x0F, 0x17, 0x2A));
                        ui.painter().text(
                            cam_rect.center() - Vec2::new(0.0, 26.0),
                            egui::Align2::CENTER_CENTER,
                            "🔄 Máy trạm này đang chạy MayTram bản cũ (< 16.2)",
                            egui::FontId::proportional(16.5),
                            AMBER,
                        );
                        ui.painter().text(
                            cam_rect.center() + Vec2::new(0.0, 2.0),
                            egui::Align2::CENTER_CENTER,
                            "Bấm nút bên dưới để nâng cấp tự động qua mạng LAN (máy sẽ có tính năng Camera sau ~5 giây):",
                            egui::FontId::proportional(13.0),
                            Color32::from_rgb(0xCB, 0xD5, 0xE1),
                        );
                        let btn_r = egui::Rect::from_center_size(
                            cam_rect.center() + Vec2::new(0.0, 42.0),
                            Vec2::new(340.0, 36.0),
                        );
                        let bresp = ui.put(
                            btn_r,
                            egui::Button::new(
                                RichText::new(format!("⚡ Nâng cấp MayTram lên bản {} ngay", qlpm_common::VERSION))
                                    .size(13.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(OK),
                        );
                        if bresp.clicked() {
                            upgrade_this_cam = true;
                        }
                    } else if let Some(err) = state.camera_errors.get(&cam_id) {
                        ui.painter().rect_filled(cam_rect, 6.0, Color32::from_rgb(0x0F, 0x17, 0x2A));
                        ui.painter().text(
                            cam_rect.center() - Vec2::new(0.0, 14.0),
                            egui::Align2::CENTER_CENTER,
                            "📷 Không nhận được hình ảnh từ Camera máy trạm",
                            egui::FontId::proportional(16.0),
                            AMBER,
                        );
                        ui.painter().text(
                            cam_rect.center() + Vec2::new(0.0, 14.0),
                            egui::Align2::CENTER_CENTER,
                            err,
                            egui::FontId::proportional(13.0),
                            Color32::from_rgb(0xCB, 0xD5, 0xE1),
                        );
                    } else {
                        ui.painter().rect_filled(cam_rect, 6.0, Color32::from_rgb(0x0F, 0x17, 0x2A));
                        ui.painter().text(
                            cam_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "⏳ Đang kết nối tới Webcam của máy trạm...",
                            egui::FontId::proportional(15.0),
                            Color32::from_rgb(0x38, 0xBD, 0xF8),
                        );
                    }
                });

            if upgrade_this_cam {
                deploy_installer_upgrade_to_stations(state, vec![cam_id.clone()]);
            }
            if let Some(next_id) = switch_to_id {
                state.cam_selected_idx = 0;
                if state.agent_proto_revs.get(&next_id).copied().unwrap_or(0) >= 2 {
                    state.dispatch_cmd(vec![next_id.clone()], ToAgent::ListCameras);
                }
                state.camera_watch_station = Some(next_id);
            } else if open_rc_from_cam {
                state.camera_watch_station = None;
                state.rc_show_pip_cam = true;
                state.remote_control_station = Some(cam_id);
            } else if close_cam {
                state.camera_watch_station = None;
            }
        } else {
            state.camera_watch_station = None;
        }
    }

    // 2. Quick Launch Modal
    if state.show_quick_launch_modal {
        let mut open = true;
        egui::Window::new("Mở nhanh trên các máy trạm").open(&mut open).resizable(false).show(ctx, |ui| {
            let mut run_prog: Option<(String, String, String)> = None;
            for item in &state.quick_launch_items {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&item.name).strong());
                    ui.label(RichText::new(&item.prog).size(11.5).color(MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("▶ Mở").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                            run_prog = Some((item.name.clone(), item.prog.clone(), item.args.clone()));
                        }
                    });
                });
                ui.separator();
            }
            if let Some((n, prog, args)) = run_prog {
                let cnt = state.target_station_indices().len();
                state.dispatch_to_targets(ToAgent::Run { program: prog, args });
                state.toast(format!("Đã gửi lệnh mở nhanh '{n}' tới {cnt} máy trạm."), false);
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut state.ql_new_name).desired_width(110.0).hint_text("Tên nút"));
                ui.add(egui::TextEdit::singleline(&mut state.ql_new_prog).desired_width(170.0).hint_text("Ứng dụng / URL"));
                if ui.button("+ Lưu").clicked() && !state.ql_new_name.trim().is_empty() {
                    state.quick_launch_items.push(QuickLaunchItem {
                        name: state.ql_new_name.trim().into(),
                        prog: state.ql_new_prog.trim().into(),
                        args: String::new(),
                    });
                    state.ql_new_name.clear();
                    state.ql_new_prog.clear();
                    state.mark_dirty();
                }
            });
        });
        state.show_quick_launch_modal = open;
    }

    // 3. AI Quiz Generator Modal (hỗ trợ dán nội dung SGK / đọc tệp bài học)
    if state.show_ai_quiz_modal {
        let mut open = true;
        let mut close_now = false;
        egui::Window::new("Tạo bộ câu hỏi Trắc nghiệm bằng AI (Bám sát SGK)")
            .open(&mut open)
            .resizable(false)
            .default_width(540.0)
            .show(ctx, |ui| {
                egui::Grid::new("ai_q_g").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("Môn học:");
                    ui.text_edit_singleline(&mut state.ai_subj);
                    ui.end_row();
                    ui.label("Cấp học / Khối lớp:");
                    ui.horizontal(|ui| {
                        let lvl = state.settings.education_level;
                        egui::ComboBox::from_id_salt("ai_grade_quick_cb")
                            .selected_text(lvl.short_label())
                            .width(108.0)
                            .show_ui(ui, |ui| {
                                for &g in lvl.standard_grades() {
                                    if ui.selectable_label(state.ai_grade == g, g).clicked() {
                                        state.ai_grade = g.to_string();
                                    }
                                }
                            });
                        ui.add(
                            egui::TextEdit::singleline(&mut state.ai_grade)
                                .desired_width(140.0)
                                .hint_text(lvl.grade_hint()),
                        );
                    });
                    ui.end_row();
                    ui.label("Tên bài học:");
                    ui.text_edit_singleline(&mut state.ai_lesson);
                    ui.end_row();
                    ui.label("Số câu hỏi:");
                    ui.add(egui::Slider::new(&mut state.ai_count, 3..=15));
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Nội dung trọng tâm / Đoạn trích SGK (dán vào để tạo câu hỏi bám sát 100% bài học):")
                        .size(12.0)
                        .strong()
                        .color(BLUE3),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.ai_source_file)
                            .desired_width(340.0)
                            .hint_text("Hoặc nhập đường dẫn tệp .txt bài giảng..."),
                    );
                    if ui.small_button("Đọc tệp .txt").clicked() {
                        let p = std::path::PathBuf::from(state.ai_source_file.trim().trim_matches('"'));
                        if let Ok(txt) = std::fs::read_to_string(&p) {
                            state.ai_source_text = txt;
                            state.toast("Đã nạp nội dung bài học từ tệp văn bản!", false);
                        } else {
                            state.toast("Không đọc được tệp văn bản.", true);
                        }
                    }
                });
                ui.add(
                    egui::TextEdit::multiline(&mut state.ai_source_text)
                        .desired_rows(5)
                        .desired_width(f32::INFINITY)
                        .hint_text("Dán đoạn tóm tắt kiến thức hoặc ghi nhớ SGK Tin học vào đây..."),
                );
                ui.add_space(6.0);
                if ui
                    .add(egui::Button::new(RichText::new("✨ Tạo bộ câu hỏi ngay").color(Color32::WHITE)).fill(PURPLE))
                    .clicked()
                {
                    let grade_with_lvl = format!(
                        "{} — cấp {}",
                        state.ai_grade,
                        state.settings.education_level.short_label()
                    );
                    let qs = generate_quiz_questions(
                        &state.settings.ai_api_key,
                        &state.settings.ai_model,
                        &state.ai_subj,
                        &grade_with_lvl,
                        &state.ai_lesson,
                        &state.ai_source_text,
                        state.ai_count,
                    );
                    state.quizzes.push(crate::model::QuizSet {
                        id: format!("ai_{}", state.quizzes.len() + 1),
                        subject: state.ai_subj.clone(),
                        grade: state.ai_grade.clone(),
                        lesson: state.ai_lesson.clone(),
                        title: format!("AI: {}", state.ai_lesson),
                        questions: qs,
                    });
                    state.selected_quiz_idx = state.quizzes.len() - 1;
                    state.mark_dirty();
                    state.toast("Đã tạo và lưu bộ câu hỏi mới vào ngân hàng đề!", false);
                    close_now = true;
                }
            });
        state.show_ai_quiz_modal = open && !close_now;
    }

    // 4. Quick Poll Modal
    if state.show_poll_modal {
        let mut open = true;
        egui::Window::new("Bình chọn nhanh trong lớp").open(&mut open).resizable(false).show(ctx, |ui| {
            ui.add(egui::TextEdit::singleline(&mut state.poll_question).desired_width(380.0));
            ui.add_space(6.0);
            let total_v: u32 = state.poll_votes.iter().sum::<u32>().max(1);
            for i in 0..4 {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut state.poll_options[i]).desired_width(200.0));
                    ui.add(egui::ProgressBar::new(state.poll_votes[i] as f32 / total_v as f32).text(format!("{} phiếu", state.poll_votes[i])).desired_width(140.0));
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Phát bình chọn").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    state.poll_active = true;
                    state.poll_votes = [0, 0, 0, 0];
                    let all_online: Vec<String> = state.stations.iter().filter(|s| s.online).map(|s| s.id.clone()).collect();
                    state.dispatch_cmd(
                        all_online,
                        ToAgent::QuizQuestion {
                            question_idx: 9999,
                            text: state.poll_question.clone(),
                            options: state.poll_options.clone(),
                            time_limit_s: 30,
                        },
                    );
                    state.toast("Đã phát phiếu bình chọn trực tiếp tới các máy trạm.", false);
                }
                if ui.button("Đóng bình chọn").clicked() {
                    state.poll_active = false;
                }
            });
        });
        state.show_poll_modal = open;
    }

    // 5. Rename Station Modal
    if let Some((sid, mut name, mut stu)) = state.rename_modal.clone() {
        let mut save = false;
        let mut close = false;
        egui::Window::new("Đổi tên máy / học sinh").collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Tên máy:");
                ui.text_edit_singleline(&mut name);
            });
            ui.horizontal(|ui| {
                ui.label("Tên học sinh:");
                ui.text_edit_singleline(&mut stu);
            });
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Lưu").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    save = true;
                    close = true;
                }
                if ui.button("Hủy").clicked() {
                    close = true;
                }
            });
        });
        if save {
            if let Some(st) = state.stations.iter_mut().find(|s| s.id == sid) {
                st.name = name.clone();
                st.student_name = stu.clone();
            }
            state.dispatch_cmd(
                vec![sid.clone()],
                ToAgent::SetIdentity {
                    station_name: name.clone(),
                    student_name: stu.clone(),
                },
            );
            state.mark_dirty();
            state.toast("Đã lưu & đồng bộ tên máy / học sinh.", false);
        }
        state.rename_modal = if close { None } else { Some((sid, name, stu)) };
    }

    // 6. Seat Assignment Modal
    if let Some((sid, seat_i)) = state.seat_assign_modal.clone() {
        let mut close = false;
        let mut pick_name: Option<String> = None;
        let target_st_name = state
            .stations
            .iter()
            .find(|s| s.id == sid)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| sid.clone());
        let mut seated_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for s in state.stations.iter().filter(|s| !state.lan_only_mode || s.is_real_lan) {
            for slot in &s.seats {
                if !slot.is_empty() {
                    seated_map.entry(slot.clone()).or_insert_with(|| s.name.clone());
                }
            }
        }
        egui::Window::new(format!("Chọn học sinh cho {} (ghế #{})", target_st_name, seat_i + 1))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Để trống ghế này").clicked() {
                        pick_name = Some(String::new());
                        close = true;
                    }
                    ui.checkbox(&mut state.seat_modal_only_unseated, "Chỉ hiện HS chưa có chỗ");
                });
                ui.separator();
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    if let Some(cls) = state.classes.get(state.active_class_idx) {
                        let mut shown = 0usize;
                        for st in &cls.students {
                            let existing_pc = seated_map.get(&st.name);
                            if state.seat_modal_only_unseated && existing_pc.is_some() {
                                continue;
                            }
                            shown += 1;
                            let lbl = if let Some(pc) = existing_pc {
                                format!("{}   [đang ngồi {pc}]", st.name)
                            } else if !st.assigned_station.is_empty() {
                                format!("{}   [mã máy {}]", st.name, st.assigned_station)
                            } else {
                                st.name.clone()
                            };
                            if ui.selectable_label(false, lbl).clicked() {
                                pick_name = Some(st.name.clone());
                                close = true;
                            }
                        }
                        if shown == 0 {
                            ui.label(
                                RichText::new("Tất cả học sinh trong lớp đã được xếp chỗ (bỏ chọn 'Chỉ hiện HS chưa có chỗ' để đổi máy).")
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        }
                    }
                });
                if ui.button("Đóng").clicked() {
                    close = true;
                }
            });
        if let Some(chosen) = pick_name {
            if !chosen.is_empty() {
                for s in &mut state.stations {
                    for slot in &mut s.seats {
                        if *slot == chosen {
                            slot.clear();
                        }
                    }
                }
            }
            let mut sync_station: Option<(String, String)> = None;
            let mut prev_occupant = String::new();
            let mut st_code_for_record = String::new();
            if let Some(st) = state.stations.iter_mut().find(|s| s.id == sid) {
                if seat_i >= st.seats.len() {
                    st.seats.resize(seat_i + 1, String::new());
                }
                prev_occupant = st.seats[seat_i].clone();
                st.seats[seat_i] = chosen.clone();
                st.student_name = st.seats.iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(", ");
                st_code_for_record = st.name.clone();
                if st.is_real_lan && st.online {
                    sync_station = Some((st.name.clone(), st.student_name.clone()));
                }
            }
            if let Some(cls) = state.classes.get_mut(state.active_class_idx) {
                cls.seats_cleared_manually = false;
                if !prev_occupant.is_empty() && prev_occupant != chosen {
                    if let Some(srec) = cls.students.iter_mut().find(|x| x.name == prev_occupant) {
                        if srec.assigned_station.eq_ignore_ascii_case(&st_code_for_record) {
                            srec.assigned_station.clear();
                        }
                    }
                }
                if !chosen.is_empty() {
                    if let Some(srec) = cls.students.iter_mut().find(|x| x.name == chosen) {
                        srec.assigned_station = st_code_for_record;
                    }
                }
            }
            state.save_active_class_map_snapshot();
            if let Some((sname, stuname)) = sync_station {
                state.dispatch_cmd(
                    vec![sid.clone()],
                    ToAgent::SetIdentity {
                        station_name: sname,
                        student_name: stuname,
                    },
                );
            }
            state.mark_dirty();
        }
        if close {
            state.seat_assign_modal = None;
        }
    }

    // 7. View Settings Modal
    if state.show_view_settings_modal {
        let mut open = true;
        egui::Window::new("Tùy chỉnh hiển thị màn hình quan sát").open(&mut open).resizable(false).show(ctx, |ui| {
            ui.checkbox(&mut state.view_opts.show_apps, "Hiện nhãn ứng dụng đang chạy ở đáy ảnh");
            ui.checkbox(&mut state.view_opts.show_student, "Hiện tên học sinh dưới tên máy");
            ui.checkbox(&mut state.view_opts.compact_grid, "Lưới thu gọn (nhiều máy hơn trên 1 màn hình)");
            ui.checkbox(&mut state.view_opts.dark_grid, "Nền tối vùng lưới quan sát");
            ui.checkbox(&mut state.lan_only_mode, "Chỉ hiện máy trạm thật trong mạng LAN (ẩn 16 máy mẫu)");
            ui.add(egui::Slider::new(&mut state.view_opts.thumb_width, 140.0..=520.0).text("Chiều rộng ảnh (px)"));
        });
        state.show_view_settings_modal = open;
    }

    // 8. Help Modal (F1)
    if state.show_help_modal {
        let mut open = true;
        egui::Window::new("Hướng dẫn sử dụng (F1)").open(&mut open).default_width(640.0).show(ctx, |ui| {
            let topics = [
                ("1. Triển khai cài đặt phòng máy", "Chạy CaiDat_QuanLiPhongMay_Ver16.exe: chọn 'Máy giáo viên' trên máy chủ và 'Máy học sinh' trên các máy con cùng Mã phòng (mặc định: phongmay). Bộ cài tự động mở tường lửa và đăng ký chạy cùng Windows."),
                ("2. Quản lí lớp & Điều khiển từ xa", "Bấm ô máy để chọn, nhấp đúp để xem màn hình độ phân giải cao và điều khiển chuột/bàn phím từ xa. Chuột phải để khóa máy, che màn hình, bật/tắt máy."),
                ("3. Trình chiếu màn hình giáo viên", "Vào tab Giảng dạy -> Bắt đầu trình chiếu: màn hình giáo viên được truyền trực tiếp ( ~8 FPS) phủ kín toàn màn hình học sinh kèm khóa chuột phím."),
                ("4. Truyền tệp 2 chiều & Thu bài", "Gửi bài tập trực tiếp ra Desktop\\BaiTapNhan của cả lớp và thu toàn bộ bài làm từ Desktop\\NopBai về thư mục Documents\\QuanLiPhongMay\\BaiNop."),
                ("5. Kỹ thuật viên & Cài phần mềm từ xa", "Xem % CPU/RAM/Ổ cứng thật, chạy lệnh CMD đồng loạt và đẩy bộ cài .exe/.msi cài đặt im lặng cho cả phòng máy."),
            ];
            for (h, body) in topics {
                ui.label(RichText::new(h).strong().color(BLUE3));
                ui.label(RichText::new(body).size(12.5).color(INK));
                ui.add_space(6.0);
            }
        });
        state.show_help_modal = open;
    }

    // 9. About / Update Modals
    if state.show_about_modal {
        let mut open = true;
        let mut upgrade_outdated: Option<Vec<String>> = None;
        egui::Window::new("Thông tin phần mềm & Phiên bản cập nhật")
            .open(&mut open)
            .resizable(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("QUẢN LÍ PHÒNG MÁY AI").size(19.5).strong().color(BLUE3));
                    ui.label(
                        RichText::new("Hệ thống điều khiển, giám sát & giảng dạy phòng máy qua mạng LAN")
                            .color(MUTED),
                    );
                });
                ui.add_space(8.0);

                // Khung thông tin phiên bản hiện tại (tự động cập nhật theo qlpm_common::VERSION)
                let online_real: Vec<String> = state
                    .stations
                    .iter()
                    .filter(|s| s.online && s.is_real_lan)
                    .map(|s| s.id.clone())
                    .collect();
                let outdated_ids: Vec<String> = online_real
                    .iter()
                    .filter(|sid| {
                        state
                            .agent_versions
                            .get(*sid)
                            .map(|v| v.as_str() != qlpm_common::VERSION)
                            .unwrap_or(true)
                    })
                    .cloned()
                    .collect();

                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xF0, 0xFD, 0xF4))
                    .stroke(Stroke::new(1.5_f32, OK))
                    .corner_radius(8.0)
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("📦 Phiên bản hiện tại: {}", qlpm_common::VERSION))
                                    .size(15.0)
                                    .strong()
                                    .color(Color32::from_rgb(0x16, 0x65, 0x34)),
                            );
                            ui.separator();
                            ui.label(
                                RichText::new(format!("Ngày phát hành: {}", qlpm_common::BUILD_DATE))
                                    .size(12.5)
                                    .color(INK),
                            );
                        });
                        if !online_real.is_empty() {
                            ui.add_space(4.0);
                            let up_to_date = online_real.len().saturating_sub(outdated_ids.len());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Máy trạm đồng bộ bản {}: {up_to_date}/{} máy trực tuyến",
                                        qlpm_common::VERSION,
                                        online_real.len()
                                    ))
                                    .size(12.0)
                                    .color(MUTED),
                                );
                                if !outdated_ids.is_empty()
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(format!(
                                                    "⚡ Đồng bộ lên bản {} cho {} máy",
                                                    qlpm_common::VERSION,
                                                    outdated_ids.len()
                                                ))
                                                .size(11.5)
                                                .color(Color32::WHITE),
                                            )
                                            .fill(OK),
                                        )
                                        .clicked()
                                {
                                    upgrade_outdated = Some(outdated_ids);
                                }
                            });
                        }
                    });

                ui.add_space(8.0);
                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(0xEF, 0xF6, 0xFF))
                            .stroke(Stroke::new(1.5_f32, Color32::from_rgb(0x93, 0xC5, 0xFD)))
                            .corner_radius(8.0)
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("BẢN QUYỀN TÁC GIẢ")
                                        .size(11.5)
                                        .strong()
                                        .color(ACCENT),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(qlpm_common::AUTHOR_NAME)
                                        .size(16.0)
                                        .strong()
                                        .color(BLUE3),
                                );
                                ui.label(
                                    RichText::new(qlpm_common::AUTHOR_ROLE)
                                        .size(12.5)
                                        .strong()
                                        .color(INK),
                                );
                                ui.label(
                                    RichText::new(qlpm_common::AUTHOR_SCHOOL)
                                        .size(12.0)
                                        .color(INK),
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("Giấy phép: Mã nguồn mở GNU GPLv3 — Miễn phí cho mọi trường học & cộng đồng giáo dục.")
                                        .size(11.8)
                                        .strong()
                                        .color(OK),
                                );
                            });
                    });

                    cols[1].vertical(|ui| {
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(0xFF, 0xFB, 0xEB))
                            .stroke(Stroke::new(1.5_f32, Color32::from_rgb(0xFD, 0xBA, 0x74)))
                            .corner_radius(8.0)
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("☕ ỦNG HỘ TÁC GIẢ LY CÀ PHÊ")
                                            .size(11.5)
                                            .strong()
                                            .color(Color32::from_rgb(0xB4, 0x53, 0x09)),
                                    );
                                    ui.add_space(4.0);
                                    if let Some(tex) = donate_qr_texture(ctx) {
                                        let sz = tex.size_vec2();
                                        let h = 155.0_f32;
                                        let w = if sz.y > 0.0 { h * (sz.x / sz.y) } else { 95.0 };
                                        ui.add(egui::Image::new((tex.id(), egui::vec2(w, h))).corner_radius(6.0));
                                    }
                                    ui.add_space(3.0);
                                    ui.label(
                                        RichText::new("Agribank · 4512215002890 · NGUYEN BIEN CUONG")
                                            .size(11.0)
                                            .strong()
                                            .color(INK),
                                    );
                                });
                            });
                    });
                });

                ui.add_space(8.0);
                ui.label(RichText::new("Lịch sử phiên bản cập nhật:").strong().size(13.0).color(BLUE3));
                egui::ScrollArea::vertical()
                    .id_salt("about_changelog_scroll")
                    .max_height(155.0)
                    .show(ui, |ui| {
                        for (ver, note) in qlpm_common::RELEASE_CHANGELOG {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(format!("• Bản {ver}:")).strong().size(12.0).color(PURPLE));
                                ui.label(RichText::new(*note).size(12.0).color(INK));
                            });
                            ui.add_space(3.0);
                        }
                    });
            });
        if let Some(ids) = upgrade_outdated {
            deploy_installer_upgrade_to_stations(state, ids);
        }
        state.show_about_modal = open;
    }

    if state.show_update_modal {
        let mut open = true;
        let installer_dir = find_installer_folder();
        let installer_path_str = installer_dir
            .canonicalize()
            .unwrap_or_else(|_| installer_dir.clone())
            .display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_string();
        let installer_exe = installer_dir.join("CaiDat_QuanLiPhongMay_Ver16.exe");

        egui::Window::new("Bộ cài đặt Phòng máy (Windows 10/11)").open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(
                RichText::new(format!(
                    "Phiên bản hiện tại: {} (cập nhật ngày {})",
                    qlpm_common::VERSION,
                    qlpm_common::BUILD_DATE
                ))
                .strong()
                .color(BLUE3),
            );
            ui.label(RichText::new(qlpm_common::AUTHOR_FULL).size(12.0).strong().color(INK));
            ui.add_space(2.0);
            ui.label(format!(
                "Máy trạm LAN đang kết nối: {} máy trực tuyến / {} máy đã đăng ký.",
                state.real_connected_count,
                state.stations.iter().filter(|s| s.is_real_lan).count()
            ));
            ui.add_space(6.0);
            ui.separator();
            ui.label(RichText::new("Vị trí thư mục bộ cài đặt trên máy tính:").strong().color(BLUE3));
            egui::Frame::NONE
                .fill(Color32::from_rgb(0xEF, 0xF6, 0xFF))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x93, 0xC5, 0xFD)))
                .corner_radius(6.0)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.label(RichText::new(&installer_path_str).strong().monospace().color(INK));
                });
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "• CaiDat_QuanLiPhongMay_Ver16.exe: Trình cài đặt giao diện đồ họa (chọn Máy giáo viên / Máy học sinh / Gỡ cài đặt)\n\
                     • QuanLiPhongMay_Ver16.exe: Phần mềm Máy chủ Giáo viên (chạy ngay)\n\
                     • MayTram_Ver16.exe: Phần mềm Máy trạm Học sinh (chạy ngầm khay hệ thống)",
                )
                .size(12.0)
                .color(MUTED),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.add(egui::Button::new(RichText::new("Mở thư mục Bộ cài đặt").color(Color32::WHITE).strong()).fill(OK)).clicked() {
                    let _ = std::process::Command::new("explorer").arg(&installer_dir).spawn();
                    state.toast(format!("Đã mở thư mục: {installer_path_str}"), false);
                }
                if ui.add(egui::Button::new(RichText::new("Lưu bộ cài ra Desktop").color(Color32::WHITE).strong()).fill(ACCENT)).clicked() {
                    if let Ok(home) = std::env::var("USERPROFILE") {
                        let dst = std::path::PathBuf::from(home).join("Desktop").join("CaiDat_QuanLiPhongMay_Ver16.exe");
                        match std::fs::copy(&installer_exe, &dst) {
                            Ok(_) => state.toast(format!("Đã sao chép bộ cài ra Desktop: {}", dst.display()), false),
                            Err(e) => state.toast(format!("Không sao chép được bộ cài: {e}"), true),
                        }
                    }
                }
                if ui.button("Sao chép đường dẫn").clicked() {
                    ctx.copy_text(installer_path_str.clone());
                    state.toast("Đã sao chép đường dẫn thư mục bộ cài!", false);
                }
                if ui.add(egui::Button::new(RichText::new("▶ Chạy thử Máy trạm ngay").color(Color32::WHITE)).fill(BLUE2)).clicked() {
                    if let Some(exe) = find_agent_binary() {
                        let _ = std::process::Command::new(&exe).spawn();
                        state.toast("Đã khởi chạy Máy trạm học sinh trên máy này!", false);
                    } else {
                        state.toast("Không tìm thấy MayTram_Ver16.exe.", true);
                    }
                }
            });
        });
        state.show_update_modal = open;
    }

    // 10. License Management / Renewal Modal (khi phần mềm đã được kích hoạt)
    if state.show_license_modal {
        let mut open = true;
        let mut close_now = false;
        let hw_code = qlpm_common::license::machine_code().to_string();
        egui::Window::new("🔑 Thông tin & Quản lí Bản quyền Thương mại")
            .open(&mut open)
            .resizable(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                if let Some(lic) = state.license_state.verified().cloned() {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(0xF0, 0xFD, 0xF4))
                        .stroke(Stroke::new(1.5_f32, OK))
                        .corner_radius(8.0)
                        .inner_margin(12.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new("✔ BẢN QUYỀN ĐANG HOẠT ĐỘNG HỢP LỆ").size(14.5).strong().color(OK));
                            ui.add_space(4.0);
                            egui::Grid::new("lic_info_g").num_columns(2).spacing([14.0, 5.0]).show(ui, |ui| {
                                ui.label("Đơn vị / Người đăng ký:");
                                ui.label(RichText::new(&lic.customer_name).strong().color(BLUE3));
                                ui.end_row();
                                ui.label("Mã thiết bị máy chủ:");
                                ui.label(RichText::new(&hw_code).monospace().strong());
                                ui.end_row();
                                ui.label("Ngày phát hành Key:");
                                ui.label(&lic.issued_date_str);
                                ui.end_row();
                                ui.label("Thời hạn sử dụng:");
                                if lic.is_lifetime {
                                    ui.label(RichText::new("♾ VĨNH VIỄN (Không giới hạn thời gian)").strong().color(OK));
                                } else {
                                    let rem = lic.days_remaining.unwrap_or(0);
                                    ui.label(
                                        RichText::new(format!("Đến hết ngày {} (Còn {} ngày)", lic.expiry_date_str, rem))
                                            .strong()
                                            .color(if rem <= 7 { AMBER } else { BLUE3 }),
                                    );
                                }
                                ui.end_row();
                                ui.label("Số máy học sinh tối đa:");
                                ui.label(if lic.max_stations == 0 {
                                    "Không giới hạn số lượng máy".to_string()
                                } else {
                                    format!("Tối đa {} máy trạm", lic.max_stations)
                                });
                                ui.end_row();
                            });
                        });
                }

                ui.add_space(8.0);
                ui.label(RichText::new("Nhập Key mới để Gia hạn hoặc Nâng cấp lên Vĩnh viễn:").strong().color(BLUE3));
                ui.add(
                    egui::TextEdit::multiline(&mut state.license_key_input)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("Dán mã Key mới dạng QLPM1-... do tác giả Nguyễn Biên Cương cung cấp"),
                );
                if let Some((msg, is_err)) = &state.license_feedback {
                    ui.label(RichText::new(msg).color(if *is_err { DANGER } else { OK }).strong());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("✅ Cập nhật Key mới").strong().color(Color32::WHITE)).fill(ACCENT))
                        .clicked()
                    {
                        match qlpm_common::license::activate_and_save_key(&state.license_key_input) {
                            Ok(v) => {
                                let exp = v.expiry_date_str.clone();
                                state.license_state = qlpm_common::license::LicenseState::Valid(v);
                                state.license_key_input.clear();
                                state.license_feedback = None;
                                state.toast(format!("Đã cập nhật bản quyền thành công (Thời hạn: {exp})!"), false);
                                close_now = true;
                            }
                            Err(e) => {
                                state.license_feedback = Some((e, true));
                            }
                        }
                    }
                    if ui.button("📋 Sao chép Mã thiết bị").clicked() {
                        ctx.copy_text(hw_code.clone());
                        state.toast(format!("Đã sao chép Mã thiết bị: {hw_code}"), false);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("🔒 Gỡ Key khỏi máy này").color(DANGER).size(11.5)))
                            .on_hover_text("Xóa Key hiện tại trên máy để khóa lại màn hình kích hoạt")
                            .clicked()
                        {
                            qlpm_common::license::clear_saved_license();
                            state.license_state = qlpm_common::license::LicenseState::Missing;
                            state.license_feedback = None;
                            close_now = true;
                        }
                    });
                });
            });
        state.show_license_modal = open && !close_now;
    }
}

/// Màn hình Khóa Kích hoạt Bản quyền Thương mại bắt buộc khi chưa nhập Key hoặc Key đã hết hạn.
pub fn draw_activation_gate(ctx: &egui::Context, state: &mut AppState) {
    use qlpm_common::license::LicenseState;
    let hw_code = qlpm_common::license::machine_code().to_string();

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(Color32::from_rgb(0x0F, 0x17, 0x2A)).inner_margin(24.0))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                let avail_h = ui.available_height();
                ui.add_space(((avail_h - 540.0) * 0.45).max(12.0));

                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(2.0_f32, ACCENT))
                    .corner_radius(12.0)
                    .inner_margin(26.0)
                    .show(ui, |ui| {
                        ui.set_max_width(640.0);

                        // Tiêu đề thương mại
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("🔑 KÍCH HOẠT BẢN QUYỀN PHẦN MỀM QUẢN LÍ PHÒNG MÁY AI")
                                    .size(19.5)
                                    .strong()
                                    .color(BLUE3),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!(
                                    "Phiên bản thương mại {} · Hệ thống điều khiển, giảng dạy & kiểm tra phòng máy qua mạng LAN",
                                    qlpm_common::VERSION
                                ))
                                .size(12.5)
                                .color(MUTED),
                            );
                        });

                        ui.add_space(12.0);

                        // Hộp thông tin bản quyền tác giả
                        egui::Frame::NONE
                            .fill(Color32::from_rgb(0xEF, 0xF6, 0xFF))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x93, 0xC5, 0xFD)))
                            .corner_radius(8.0)
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    RichText::new("TÁC GIẢ & ĐƠN VỊ CẤP PHÉP BẢN QUYỀN ĐỘC QUYỀN:")
                                        .size(11.0)
                                        .strong()
                                        .color(ACCENT),
                                );
                                ui.label(
                                    RichText::new(format!("{} — {}", qlpm_common::AUTHOR_NAME, qlpm_common::AUTHOR_ROLE))
                                        .size(14.5)
                                        .strong()
                                        .color(BLUE3),
                                );
                                ui.label(RichText::new(qlpm_common::AUTHOR_SCHOOL).size(12.5).color(INK));
                            });

                        // Thông báo lý do đang bị khóa (Hết hạn / Sai máy / Chỉnh lùi giờ)
                        match &state.license_state {
                            LicenseState::Expired {
                                customer_name,
                                expired_on,
                            } => {
                                ui.add_space(10.0);
                                egui::Frame::NONE
                                    .fill(Color32::from_rgb(0xFE, 0xF2, 0xF2))
                                    .stroke(Stroke::new(1.5_f32, DANGER))
                                    .corner_radius(8.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new(format!(
                                                "⏰ BẢN QUYỀN ĐÃ HẾT HẠN SỬ DỤNG VÀO NGÀY {expired_on}"
                                            ))
                                            .strong()
                                            .color(DANGER),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "Đơn vị đăng ký: {customer_name}. Vui lòng liên hệ tác giả Nguyễn Biên Cương để nhận Key gia hạn hoặc nâng cấp lên bản Vĩnh viễn."
                                            ))
                                            .size(12.0)
                                            .color(INK),
                                        );
                                    });
                            }
                            LicenseState::ClockTampered(reason) => {
                                ui.add_space(10.0);
                                egui::Frame::NONE
                                    .fill(Color32::from_rgb(0xFE, 0xF2, 0xF2))
                                    .stroke(Stroke::new(1.5_f32, DANGER))
                                    .corner_radius(8.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(RichText::new(format!("⚠ {reason}")).strong().color(DANGER));
                                    });
                            }
                            LicenseState::WrongMachine { key_machine, .. } => {
                                ui.add_space(10.0);
                                egui::Frame::NONE
                                    .fill(Color32::from_rgb(0xFE, 0xF2, 0xF2))
                                    .stroke(Stroke::new(1.5_f32, DANGER))
                                    .corner_radius(8.0)
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.label(
                                            RichText::new(format!(
                                                "⚠ Mã Key đang lưu được cấp riêng cho thiết bị {key_machine}, không hợp lệ trên máy này!"
                                            ))
                                            .strong()
                                            .color(DANGER),
                                        );
                                    });
                            }
                            _ => {}
                        }

                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Bước 1: Sao chép Mã thiết bị dưới đây gửi cho tác giả Nguyễn Biên Cương:")
                                .size(13.0)
                                .strong()
                                .color(INK),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(0xF8, 0xFA, 0xFC))
                                .stroke(Stroke::new(1.5_f32, Color32::from_rgb(0x94, 0xA3, 0xB8)))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(14, 8))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(&hw_code)
                                            .size(16.5)
                                            .strong()
                                            .monospace()
                                            .color(BLUE3),
                                    );
                                });
                            if ui
                                .add_sized(
                                    Vec2::new(175.0, 38.0),
                                    egui::Button::new(RichText::new("📋 Sao chép Mã thiết bị").strong().color(Color32::WHITE))
                                        .fill(BLUE2),
                                )
                                .clicked()
                            {
                                ctx.copy_text(hw_code.clone());
                                state.license_feedback = Some((
                                    format!("✔ Đã sao chép Mã thiết bị '{hw_code}' vào bộ nhớ tạm!"),
                                    false,
                                ));
                            }
                        });

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Bước 2: Nhập Mã kích hoạt (Key) do tác giả cung cấp:")
                                .size(13.0)
                                .strong()
                                .color(INK),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut state.license_key_input)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .font(egui::TextStyle::Monospace)
                                .hint_text("Dán mã Key bắt đầu bằng QLPM1-... vào đây"),
                        );

                        if let Some((msg, is_err)) = &state.license_feedback {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(msg)
                                    .size(12.5)
                                    .strong()
                                    .color(if *is_err { DANGER } else { OK }),
                            );
                        }

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    Vec2::new(260.0, 42.0),
                                    egui::Button::new(
                                        RichText::new("🔓 KÍCH HOẠT BẢN QUYỀN NGAY")
                                            .size(14.5)
                                            .strong()
                                            .color(Color32::WHITE),
                                    )
                                    .fill(OK),
                                )
                                .clicked()
                            {
                                match qlpm_common::license::activate_and_save_key(&state.license_key_input) {
                                    Ok(verified) => {
                                        let who = verified.customer_name.clone();
                                        let exp = verified.expiry_date_str.clone();
                                        state.license_state = LicenseState::Valid(verified);
                                        state.license_key_input.clear();
                                        state.license_feedback = None;
                                        state.toast(
                                            format!("🎉 Kích hoạt bản quyền thành công cho '{who}' (Thời hạn: {exp})!"),
                                            false,
                                        );
                                    }
                                    Err(err) => {
                                        state.license_feedback = Some((err, true));
                                    }
                                }
                            }
                            if ui
                                .add_sized(Vec2::new(125.0, 42.0), egui::Button::new("📋 Dán Key"))
                                .clicked()
                            {
                                if let Ok(out) = std::process::Command::new("powershell")
                                    .args(["-NoProfile", "-STA", "-Command", "Get-Clipboard -Raw"])
                                    .output()
                                {
                                    let clip = String::from_utf8_lossy(&out.stdout).trim().to_string();
                                    if !clip.is_empty() {
                                        state.license_key_input = clip;
                                    }
                                }
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Thoát chương trình").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                    });
            });
        });
}

fn send_vk_tap(state: &mut AppState, sid: &str, vk: u16) {
    for down in [true, false] {
        state.dispatch_cmd(
            vec![sid.to_string()],
            ToAgent::Input {
                kind: "key".into(),
                x: 0.0,
                y: 0.0,
                button: 0,
                delta: 0,
                vk,
                down,
                text: String::new(),
            },
        );
    }
}

fn send_vk_combo(state: &mut AppState, sid: &str, mod_vk: u16, key_vk: u16) {
    for (vk, down) in [(mod_vk, true), (key_vk, true), (key_vk, false), (mod_vk, false)] {
        state.dispatch_cmd(
            vec![sid.to_string()],
            ToAgent::Input {
                kind: "key".into(),
                x: 0.0,
                y: 0.0,
                button: 0,
                delta: 0,
                vk,
                down,
                text: String::new(),
            },
        );
    }
}

fn push_vk_key(out: &mut Vec<ToAgent>, vk: u16, down: bool) {
    out.push(ToAgent::Input {
        kind: "key".into(),
        x: 0.0,
        y: 0.0,
        button: 0,
        delta: 0,
        vk,
        down,
        text: String::new(),
    });
}

fn push_vk_combo(out: &mut Vec<ToAgent>, mods: &[u16], key_vk: u16) {
    for &m in mods {
        push_vk_key(out, m, true);
    }
    push_vk_key(out, key_vk, true);
    push_vk_key(out, key_vk, false);
    for &m in mods.iter().rev() {
        push_vk_key(out, m, false);
    }
}

fn send_vk_multi_combo(state: &mut AppState, sid: &str, mods: &[u16], key_vk: u16) {
    let mut cmds = Vec::new();
    push_vk_combo(&mut cmds, mods, key_vk);
    for cmd in cmds {
        state.dispatch_cmd(vec![sid.to_string()], cmd);
    }
}

fn egui_key_to_vk(key: egui::Key) -> Option<(u16, bool)> {
    // Trả về (Windows Virtual-Key code, is_special_non_printable)
    use egui::Key;
    match key {
        // Phím điều hướng & chức năng (luôn gửi trực tiếp dù có/không có Ctrl/Alt)
        Key::Enter => Some((0x0D, true)),
        Key::Backspace => Some((0x08, true)),
        Key::Tab => Some((0x09, true)),
        Key::Escape => Some((0x1B, true)),
        Key::Insert => Some((0x2D, true)),
        Key::Delete => Some((0x2E, true)),
        Key::Home => Some((0x24, true)),
        Key::End => Some((0x23, true)),
        Key::PageUp => Some((0x21, true)),
        Key::PageDown => Some((0x22, true)),
        Key::ArrowLeft => Some((0x25, true)),
        Key::ArrowUp => Some((0x26, true)),
        Key::ArrowRight => Some((0x27, true)),
        Key::ArrowDown => Some((0x28, true)),
        Key::F1 => Some((0x70, true)),
        Key::F2 => Some((0x71, true)),
        Key::F3 => Some((0x72, true)),
        Key::F4 => Some((0x73, true)),
        Key::F5 => Some((0x74, true)),
        Key::F6 => Some((0x75, true)),
        Key::F7 => Some((0x76, true)),
        Key::F8 => Some((0x77, true)),
        Key::F9 => Some((0x78, true)),
        Key::F10 => Some((0x79, true)),
        Key::F11 => Some((0x7A, true)),
        Key::F12 => Some((0x7B, true)),
        // Phím chữ cái A-Z (chỉ gửi dạng VK khi đi kèm Ctrl/Alt để không gõ đúp với Event::Text)
        Key::A => Some((0x41, false)),
        Key::B => Some((0x42, false)),
        Key::C => Some((0x43, false)),
        Key::D => Some((0x44, false)),
        Key::E => Some((0x45, false)),
        Key::F => Some((0x46, false)),
        Key::G => Some((0x47, false)),
        Key::H => Some((0x48, false)),
        Key::I => Some((0x49, false)),
        Key::J => Some((0x4A, false)),
        Key::K => Some((0x4B, false)),
        Key::L => Some((0x4C, false)),
        Key::M => Some((0x4D, false)),
        Key::N => Some((0x4E, false)),
        Key::O => Some((0x4F, false)),
        Key::P => Some((0x50, false)),
        Key::Q => Some((0x51, false)),
        Key::R => Some((0x52, false)),
        Key::S => Some((0x53, false)),
        Key::T => Some((0x54, false)),
        Key::U => Some((0x55, false)),
        Key::V => Some((0x56, false)),
        Key::W => Some((0x57, false)),
        Key::X => Some((0x58, false)),
        Key::Y => Some((0x59, false)),
        Key::Z => Some((0x5A, false)),
        // Phím số 0-9 & dấu câu thường dùng trong tổ hợp phím (Ctrl+0, Ctrl+Plus, Ctrl+Minus, Ctrl+Space...)
        Key::Num0 => Some((0x30, false)),
        Key::Num1 => Some((0x31, false)),
        Key::Num2 => Some((0x32, false)),
        Key::Num3 => Some((0x33, false)),
        Key::Num4 => Some((0x34, false)),
        Key::Num5 => Some((0x35, false)),
        Key::Num6 => Some((0x36, false)),
        Key::Num7 => Some((0x37, false)),
        Key::Num8 => Some((0x38, false)),
        Key::Num9 => Some((0x39, false)),
        Key::Space => Some((0x20, false)),
        Key::Minus => Some((0xBD, false)),
        Key::Plus | Key::Equals => Some((0xBB, false)),
        Key::OpenBracket => Some((0xDB, false)),
        Key::CloseBracket => Some((0xDD, false)),
        Key::Backslash => Some((0xDC, false)),
        Key::Semicolon => Some((0xBA, false)),
        Key::Quote => Some((0xDE, false)),
        Key::Comma => Some((0xBC, false)),
        Key::Period => Some((0xBE, false)),
        Key::Slash => Some((0xBF, false)),
        Key::Backtick => Some((0xC0, false)),
        _ => None,
    }
}

fn forward_remote_input(
    ctx: &egui::Context,
    resp: &egui::Response,
    scr: egui::Rect,
    state: &mut AppState,
    sid: &str,
) {
    let norm = |pos: egui::Pos2| -> (f32, f32) {
        (
            ((pos.x - scr.min.x) / scr.width().max(1.0)).clamp(0.0, 1.0),
            ((pos.y - scr.min.y) / scr.height().max(1.0)).clamp(0.0, 1.0),
        )
    };
    let hovered = resp.hovered();
    let allow_kbd = !ctx.wants_keyboard_input();
    let mut out_cmds = Vec::new();
    ctx.input(|i| {
        let mut sent_copy = false;
        let mut sent_cut = false;
        let mut sent_paste = false;
        for ev in &i.events {
            match ev {
                egui::Event::PointerMoved(p) if hovered && scr.contains(*p) => {
                    let (x, y) = norm(*p);
                    out_cmds.push(ToAgent::Input {
                        kind: "move".into(),
                        x,
                        y,
                        button: 0,
                        delta: 0,
                        vk: 0,
                        down: false,
                        text: String::new(),
                    });
                }
                egui::Event::PointerButton { pos, button, pressed, .. } if hovered && scr.contains(*pos) => {
                    let (x, y) = norm(*pos);
                    let b = match button {
                        egui::PointerButton::Primary => 0,
                        egui::PointerButton::Secondary => 1,
                        egui::PointerButton::Middle => 2,
                        _ => 0,
                    };
                    out_cmds.push(ToAgent::Input {
                        kind: if *pressed { "down".into() } else { "up".into() },
                        x,
                        y,
                        button: b,
                        delta: 0,
                        vk: 0,
                        down: false,
                        text: String::new(),
                    });
                }
                egui::Event::MouseWheel { delta, .. } if hovered => {
                    let d = (delta.y * 120.0) as i32;
                    if d != 0 {
                        let (x, y) = i.pointer.hover_pos().map(&norm).unwrap_or((0.5, 0.5));
                        out_cmds.push(ToAgent::Input {
                            kind: "wheel".into(),
                            x,
                            y,
                            button: 0,
                            delta: d,
                            vk: 0,
                            down: false,
                            text: String::new(),
                        });
                    }
                }
                // egui chuyển Ctrl+C / Ctrl+X / Ctrl+V thành Event::Copy / Cut / Paste — chuyển tiếp nguyên bản sang máy trạm!
                egui::Event::Copy if allow_kbd => {
                    sent_copy = true;
                    push_vk_combo(&mut out_cmds, &[0x11], 0x43);
                }
                egui::Event::Cut if allow_kbd => {
                    sent_cut = true;
                    push_vk_combo(&mut out_cmds, &[0x11], 0x58);
                }
                egui::Event::Paste(_) if allow_kbd => {
                    sent_paste = true;
                    push_vk_combo(&mut out_cmds, &[0x11], 0x56);
                }
                egui::Event::Text(txt) if allow_kbd && !txt.is_empty() && !i.modifiers.ctrl && !i.modifiers.alt && !i.modifiers.command => {
                    let clean: String = txt.chars().filter(|&c| c >= ' ').collect();
                    if !clean.is_empty() {
                        out_cmds.push(ToAgent::Input {
                            kind: "text".into(),
                            x: 0.0,
                            y: 0.0,
                            button: 0,
                            delta: 0,
                            vk: 0,
                            down: false,
                            text: clean,
                        });
                    }
                }
                egui::Event::Key { key, pressed, modifiers, .. } if allow_kbd => {
                    if let Some((vk, is_special)) = egui_key_to_vk(*key) {
                        let has_ctrl_or_alt = modifiers.ctrl || modifiers.alt || modifiers.command;
                        if has_ctrl_or_alt {
                            if *pressed {
                                // Chống gửi trùng nếu egui đã phát Event::Copy / Cut / Paste cùng khung hình
                                let is_dup_ccp = (modifiers.ctrl || modifiers.command)
                                    && !modifiers.alt
                                    && !modifiers.shift
                                    && ((vk == 0x43 && sent_copy)
                                        || (vk == 0x58 && sent_cut)
                                        || (vk == 0x56 && sent_paste));
                                if !is_dup_ccp {
                                    let mut mods = Vec::with_capacity(3);
                                    if modifiers.ctrl || modifiers.command {
                                        mods.push(0x11); // VK_CONTROL
                                    }
                                    if modifiers.alt {
                                        mods.push(0x12); // VK_MENU (Alt)
                                    }
                                    if modifiers.shift {
                                        mods.push(0x10); // VK_SHIFT
                                    }
                                    push_vk_combo(&mut out_cmds, &mods, vk);
                                }
                            }
                        } else if is_special {
                            if modifiers.shift {
                                if *pressed {
                                    push_vk_combo(&mut out_cmds, &[0x10], vk);
                                }
                            } else {
                                push_vk_key(&mut out_cmds, vk, *pressed);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    });
    for cmd in out_cmds {
        state.dispatch_cmd(vec![sid.to_string()], cmd);
    }
}

fn generate_quiz_questions(
    api_key: &str,
    model: &str,
    subj: &str,
    grade: &str,
    lesson: &str,
    source_text: &str,
    count: usize,
) -> Vec<crate::model::QuizQuestion> {
    if !api_key.trim().is_empty() {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let m = if model.trim().is_empty() { "gemini-2.5-flash" } else { model.trim() };
            let ctx_part = if source_text.trim().is_empty() {
                String::new()
            } else {
                format!("\nDựa chặt chẽ vào nội dung SGK sau đây:\n\"\"\"\n{}\n\"\"\"\n", source_text.trim())
            };
            let prompt = format!(
                "Tạo đúng {count} câu hỏi trắc nghiệm tiếng Việt môn {subj}, {grade}, bài '{lesson}'.{ctx_part} \
                 Chỉ trả về mảng JSON thuần dạng [{{\"text\":\"...\",\"options\":[\"A\",\"B\",\"C\",\"D\"],\"correct\":0}}] không kèm markdown."
            );
            let body = serde_json::json!({
                "contents": [{ "parts": [{ "text": prompt }] }]
            })
            .to_string();
            let tmp = std::env::temp_dir().join("qlpm_ai_req.json");
            if std::fs::write(&tmp, &body).is_ok() {
                let ps = format!(
                    "[Console]::OutputEncoding=[Text.Encoding]::UTF8; \
                     $r=Invoke-RestMethod -Method Post -ContentType 'application/json; charset=utf-8' \
                     -Uri 'https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}' \
                     -InFile '{}'; Write-Output $r.candidates[0].content.parts[0].text",
                    m.replace('\'', ""),
                    api_key.trim().replace('\'', ""),
                    tmp.display()
                );
                if let Ok(out) = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
                    .creation_flags(0x0800_0000)
                    .output()
                {
                    let raw = String::from_utf8_lossy(&out.stdout);
                    let trimmed = raw
                        .trim()
                        .trim_start_matches("```json")
                        .trim_start_matches("```")
                        .trim_end_matches("```")
                        .trim();
                    if let Ok(parsed) = serde_json::from_str::<Vec<crate::model::QuizQuestion>>(trimmed) {
                        if !parsed.is_empty() {
                            return parsed;
                        }
                    }
                }
            }
        }
    }

    // Chế độ Offline thông minh: nếu giáo viên có dán nội dung SGK, trích xuất trực tiếp các câu kiến thức trong SGK!
    let sentences: Vec<String> = source_text
        .split(['.', '\n', ';', '•', '-'])
        .map(|s| s.trim().to_string())
        .filter(|s| s.chars().count() >= 22)
        .collect();

    if !sentences.is_empty() {
        let mut qs = Vec::new();
        for i in 0..count {
            let fact = &sentences[i % sentences.len()];
            let correct_pos = i % 4;
            let distractors = [
                "Mọi dữ liệu trên RAM vẫn được giữ nguyên vĩnh viễn sau khi tắt nguồn máy tính.",
                "Máy tính có thể tự động kết nối Internet mà không cần bất kỳ thiết bị mạng hay sóng truyền dẫn nào.",
                "Tất cả các tệp tin trên máy tính đều có cùng một phần mở rộng duy nhất là .exe.",
            ];
            let mut opts = [String::new(), String::new(), String::new(), String::new()];
            let mut d_idx = 0;
            for slot in 0..4 {
                if slot == correct_pos {
                    opts[slot] = fact.clone();
                } else {
                    opts[slot] = distractors[d_idx % distractors.len()].to_string();
                    d_idx += 1;
                }
            }
            qs.push(crate::model::QuizQuestion {
                text: format!(
                    "Câu {}: Theo nội dung bài '{}' ({} - {}), phát biểu nào sau đây là ĐÚNG?",
                    i + 1,
                    lesson,
                    subj,
                    grade
                ),
                options: opts,
                correct: correct_pos,
            });
        }
        return qs;
    }

    let mut qs = Vec::new();
    for i in 1..=count {
        qs.push(crate::model::QuizQuestion {
            text: format!("[{subj} - {grade}] Câu {i} ({lesson}): Phát biểu nào dưới đây là đúng?"),
            options: [
                format!("Phương án A câu {i}"),
                format!("Phương án B câu {i} (đúng)"),
                format!("Phương án C câu {i}"),
                format!("Phương án D câu {i}"),
            ],
            correct: 1,
        });
    }
    qs
}
