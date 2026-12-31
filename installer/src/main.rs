//! Bộ cài đặt độc lập (Single-EXE Setup Wizard) cho Phòng máy Tin học:
//! Nhúng trực tiếp cả `QuanLiPhongMay.exe` (Máy giáo viên) và `MayTram.exe` (Máy học sinh).
//! Hỗ trợ cả giao diện đồ họa tiếng Việt lẫn tham số cài đặt hàng loạt im lặng (`--silent-agent`, `--silent-teacher`, `--uninstall`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use egui::{Color32, FontData, FontDefinitions, FontFamily, RichText, Stroke, Vec2};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const TEACHER_BYTES: &[u8] = include_bytes!("../../target/release/quan_li_phong_may.exe");
const AGENT_BYTES: &[u8] = include_bytes!("../../target/release/MayTram.exe");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum InstallRole {
    Teacher,
    Student,
    Both,
}

fn hidden_cmd(prog: &str) -> Command {
    let mut c = Command::new(prog);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

fn install_root() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| r"C:\Users\Public".into());
    PathBuf::from(base).join("QuanLiPhongMay")
}

fn program_data_dir() -> PathBuf {
    let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    PathBuf::from(base).join("QuanLiPhongMay")
}

fn load_app_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(include_bytes!("../../assets/icon_64.png"))
        .ok()?
        .into_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn main() -> eframe::Result<()> {
    // Kiểm tra chế độ dòng lệnh im lặng (dành cho kỹ thuật viên triển khai hàng loạt)
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        let mut mode: Option<&str> = None;
        let mut room = String::from("phongmay");
        let mut room_name = String::from("Phòng máy 1");
        let mut server = String::new();
        let mut password = String::from("123456");
        let mut no_launch = false;
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--silent-agent" => mode = Some("agent"),
                "--silent-teacher" => mode = Some("teacher"),
                "--silent-both" => mode = Some("both"),
                "--uninstall" => mode = Some("uninstall"),
                "--no-launch" => no_launch = true,
                "--room" if i + 1 < args.len() => {
                    room = args[i + 1].clone();
                    i += 1;
                }
                "--room-name" if i + 1 < args.len() => {
                    room_name = args[i + 1].clone();
                    i += 1;
                }
                "--server" if i + 1 < args.len() => {
                    server = args[i + 1].clone();
                    i += 1;
                }
                "--password" if i + 1 < args.len() => {
                    password = args[i + 1].clone();
                    i += 1;
                }
                _ => {}
            }
            i += 1;
        }
        if let Some(m) = mode {
            let mut log = Vec::new();
                let res = match m {
                    "agent" => perform_install(InstallRole::Student, &room_name, &room, &server, &password, true, !no_launch, &mut log),
                    "teacher" => perform_install(InstallRole::Teacher, &room_name, &room, &server, &password, true, !no_launch, &mut log),
                    "both" => perform_install(InstallRole::Both, &room_name, &room, "", &password, true, !no_launch, &mut log),
                    "uninstall" => perform_uninstall(&password, &mut log),
                    _ => Ok(()),
                };
            if res.is_err() {
                std::process::exit(1);
            }
            return Ok(());
        }
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Bộ cài đặt Quản lí phòng máy AI — Tác giả: Nguyễn Biên Cương (THCS Nguyễn Đôn)")
        .with_inner_size([670.0, 645.0])
        .with_resizable(false);
    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Bộ cài đặt Quản lí phòng máy AI",
        options,
        Box::new(|cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(InstallerApp {
                role: InstallRole::Teacher,
                room_name: "Phòng máy 1".into(),
                room_key: "phongmay".into(),
                server_ip: String::new(),
                admin_password: "123456".into(),
                create_desktop_icon: true,
                launch_after: true,
                logs: vec![
                    "Sẵn sàng cài đặt bộ phần mềm Quản lí phòng máy qua mạng LAN (Windows 10 / 11 64-bit)."
                        .into(),
                    "Bản quyền tác giả: Nguyễn Biên Cương — Giáo viên Tin học, Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi."
                        .into(),
                ],
                done_ok: None,
            }))
        }),
    )
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for p in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(p) {
            fonts.font_data.insert("vn".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "vn".into());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "vn".into());
            break;
        }
    }
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::light());
}

struct InstallerApp {
    role: InstallRole,
    room_name: String,
    room_key: String,
    server_ip: String,
    admin_password: String,
    create_desktop_icon: bool,
    launch_after: bool,
    logs: Vec<String>,
    done_ok: Option<bool>,
}

impl eframe::App for InstallerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let blue = Color32::from_rgb(0x1F, 0x4E, 0x9C);
        let accent = Color32::from_rgb(0x25, 0x63, 0xEB);
        let ok_col = Color32::from_rgb(0x16, 0xA3, 0x4A);
        let danger = Color32::from_rgb(0xDC, 0x26, 0x26);
        let muted = Color32::from_rgb(0x5B, 0x6B, 0x80);

        egui::TopBottomPanel::top("hdr")
            .exact_height(74.0)
            .frame(egui::Frame::NONE.fill(blue).inner_margin(egui::Margin::symmetric(20, 10)))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("BỘ CÀI ĐẶT QUẢN LÍ PHÒNG MÁY AI")
                        .size(18.5)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new("Tác giả: Nguyễn Biên Cương — Giáo viên môn Tin học, Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi")
                        .size(12.0)
                        .strong()
                        .color(Color32::from_rgb(0xFD, 0xE6, 0x8A)),
                );
                ui.label(
                    RichText::new("Hệ thống điều khiển, trình chiếu màn hình & thu bài phòng máy qua mạng LAN")
                        .size(11.5)
                        .color(Color32::from_rgb(0xDB, 0xEA, 0xFE)),
                );
            });

        egui::TopBottomPanel::bottom("ftr")
            .exact_height(28.0)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xCB, 0xD5, 0xE1)))
                    .inner_margin(egui::Margin::symmetric(16, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("© Bản quyền tác giả: Nguyễn Biên Cương · Giáo viên Tin học · Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi")
                            .size(11.5)
                            .strong()
                            .color(blue),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Phiên bản gói: {}", qlpm_common::VERSION))
                                .size(11.5)
                                .strong()
                                .color(accent),
                        );
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0xF1, 0xF5, 0xF9))
                    .inner_margin(18.0),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("1. Chọn vai trò của máy tính này:").size(14.5).strong().color(blue));
                ui.add_space(6.0);

                let roles = [
                    (
                        InstallRole::Teacher,
                        "Máy Giáo Viên (Máy chủ điều khiển cả phòng)",
                        "Cài bảng điều khiển giáo viên, mở cổng mạng LAN TCP 8686 & UDP 45454, tạo lối tắt Desktop.",
                    ),
                    (
                        InstallRole::Student,
                        "Máy Học Sinh (Máy trạm kết nối mạng LAN)",
                        "Cài phần mềm máy trạm MayTram.exe tự chạy ngầm cùng Windows, tự tìm máy giáo viên và tạo thư mục Bài tập / Nộp bài.",
                    ),
                    (
                        InstallRole::Both,
                        "Cài đặt Cả Hai trên máy này (Chạy thử nghiệm ngay trên 1 máy)",
                        "Cài cả Máy giáo viên và Máy học sinh kết nối trực tiếp để kiểm tra tính năng ngay lập tức.",
                    ),
                ];

                for (r, title, desc) in roles {
                    let selected = self.role == r;
                    let resp = egui::Frame::NONE
                        .fill(if selected {
                            Color32::from_rgb(0xEF, 0xF6, 0xFF)
                        } else {
                            Color32::WHITE
                        })
                        .stroke(Stroke::new(
                            if selected { 2.0_f32 } else { 1.0_f32 },
                            if selected {
                                accent
                            } else {
                                Color32::from_rgb(0xCB, 0xD5, 0xE1)
                            },
                        ))
                        .corner_radius(8.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut self.role, r, RichText::new(title).strong().size(13.5));
                            });
                            ui.label(RichText::new(desc).size(11.8).color(muted));
                        })
                        .response
                        .interact(egui::Sense::click());
                    if resp.clicked() {
                        self.role = r;
                    }
                    ui.add_space(5.0);
                }

                ui.add_space(6.0);
                ui.label(RichText::new("2. Cấu hình kết nối phòng máy:").size(14.5).strong().color(blue));
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(Color32::WHITE)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0xCB, 0xD5, 0xE1)))
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        egui::Grid::new("cfg_g").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                            if self.role != InstallRole::Student {
                                ui.label("Tên phòng máy:");
                                ui.add(egui::TextEdit::singleline(&mut self.room_name).desired_width(240.0));
                                ui.end_row();
                            }
                            ui.label("Mã phòng (phải giống nhau):");
                            ui.add(egui::TextEdit::singleline(&mut self.room_key).desired_width(240.0));
                            ui.end_row();
                            if self.role == InstallRole::Student {
                                ui.label("IP Máy giáo viên:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.server_ip)
                                        .desired_width(240.0)
                                        .hint_text("Để trống = Tự động tìm trong mạng LAN"),
                                );
                                ui.end_row();
                            }
                            ui.label("Mật khẩu giáo viên (bảo vệ gỡ cài đặt):");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.admin_password)
                                    .password(true)
                                    .desired_width(240.0)
                                    .hint_text("Mặc định: 123456"),
                            );
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        ui.checkbox(&mut self.create_desktop_icon, "Tạo biểu tượng ngoài màn hình nền (Desktop) & Start Menu");
                        ui.checkbox(&mut self.launch_after, "Khởi chạy phần mềm ngay sau khi cài đặt hoàn tất");
                    });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            Vec2::new(230.0, 38.0),
                            egui::Button::new(
                                RichText::new("⬇ Bắt đầu Cài đặt ngay")
                                    .size(14.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(accent),
                        )
                        .clicked()
                    {
                        self.logs.clear();
                        let rk = if self.room_key.trim().is_empty() {
                            "phongmay".to_string()
                        } else {
                            self.room_key.trim().to_string()
                        };
                        let rn = if self.room_name.trim().is_empty() {
                            "Phòng máy 1".to_string()
                        } else {
                            self.room_name.trim().to_string()
                        };
                        let srv = if self.role == InstallRole::Both {
                            String::new()
                        } else {
                            self.server_ip.trim().to_string()
                        };
                        let pw = if self.admin_password.trim().is_empty() {
                            "123456".to_string()
                        } else {
                            self.admin_password.trim().to_string()
                        };
                        match perform_install(
                            self.role,
                            &rn,
                            &rk,
                            &srv,
                            &pw,
                            self.create_desktop_icon,
                            self.launch_after,
                            &mut self.logs,
                        ) {
                            Ok(()) => self.done_ok = Some(true),
                            Err(e) => {
                                self.logs.push(format!("[TỪ CHỐI / LỖI] {e}"));
                                self.done_ok = Some(false);
                            }
                        }
                    }

                    if ui
                        .add_sized(
                            Vec2::new(150.0, 38.0),
                            egui::Button::new(RichText::new("Gỡ cài đặt").color(danger)),
                        )
                        .clicked()
                    {
                        self.logs.clear();
                        match perform_uninstall(self.admin_password.trim(), &mut self.logs) {
                            Ok(()) => self.done_ok = Some(true),
                            Err(e) => {
                                self.logs.push(format!("[TỪ CHỐI / LỖI] {e}"));
                                self.done_ok = Some(false);
                            }
                        }
                    }

                    if let Some(ok) = self.done_ok {
                        ui.label(
                            RichText::new(if ok {
                                "✔ Đã thực hiện thành công!"
                            } else {
                                "✖ Có lỗi xảy ra (xem chi tiết bên dưới)"
                            })
                            .strong()
                            .color(if ok { ok_col } else { danger }),
                        );
                    }
                });

                ui.add_space(8.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgb(0x0F, 0x17, 0x2A))
                    .corner_radius(6.0)
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical().max_height(95.0).show(ui, |ui| {
                            for line in &self.logs {
                                ui.label(
                                    RichText::new(line)
                                        .size(11.5)
                                        .color(Color32::from_rgb(0xE2, 0xE8, 0xF0)),
                                );
                            }
                        });
                    });
            });
    }
}

fn stop_running_processes() {
    let root = install_root().display().to_string().replace('\'', "''");
    let ps = format!(
        "Get-Process -Name 'QuanLiPhongMay','MayTram','MayTram_Ver16' -ErrorAction SilentlyContinue | \
         Where-Object {{ -not $_.Path -or $_.Path.StartsWith('{root}', [System.StringComparison]::OrdinalIgnoreCase) -or $_.ProcessName -like 'MayTram*' }} | \
         Stop-Process -Force -ErrorAction SilentlyContinue"
    );
    let _ = hidden_cmd("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .status();
    std::thread::sleep(std::time::Duration::from_millis(600));
}

/// Lấy chính xác thư mục hệ thống thực tế của Windows (hỗ trợ cả Desktop đồng bộ OneDrive).
fn known_folder(special_name: &str, fallback: PathBuf) -> PathBuf {
    let ps = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Environment]::GetFolderPath('{special_name}')"
    );
    if let Ok(out) = hidden_cmd("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .output()
    {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            let p = PathBuf::from(s);
            if p.exists() {
                return p;
            }
        }
    }
    fallback
}

/// Tạo lối tắt `.lnk` chuẩn Unicode UTF-16 qua COM `IShellLinkW` + `IPersistFile`
/// (khắc phục triệt để lỗi `WScript.Shell` không lưu được tên tiếng Việt có dấu như `Quản lí...` và tự gán biểu tượng `.exe`).
fn create_shortcut(lnk_path: &Path, target: &Path, work_dir: &Path, desc: &str) -> bool {
    create_shortcut_with_args(lnk_path, target, "", work_dir, desc)
}

fn create_shortcut_with_args(lnk_path: &Path, target: &Path, args: &str, work_dir: &Path, desc: &str) -> bool {
    if let Some(parent) = lnk_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let esc = |s: &str| s.replace('\'', "''");
    let ps = format!(
        r#"Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Text;
[ComImport, Guid("00021401-0000-0000-C000-000000000046")]
class ShellLink {{ }}
[ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown), Guid("000214F9-0000-0000-C000-000000000046")]
interface IShellLinkW {{
    void GetPath([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszFile, int cchMaxPath, IntPtr pfd, int fFlags);
    void GetIDList(out IntPtr ppidl);
    void SetIDList(IntPtr pidl);
    void GetDescription([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszName, int cchMaxName);
    void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string pszName);
    void GetWorkingDirectory([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszDir, int cchMaxPath);
    void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string pszDir);
    void GetArguments([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszArgs, int cchMaxPath);
    void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string pszArgs);
    void GetHotkey(out short pwHotkey);
    void SetHotkey(short wHotkey);
    void GetShowCmd(out int piShowCmd);
    void SetShowCmd(int iShowCmd);
    void GetIconLocation([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder pszIconPath, int cchIconPath, out int piIcon);
    void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string pszIconPath, int iIcon);
    void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string pszPathRel, int dwReserved);
    void Resolve(IntPtr hwnd, int fFlags);
    void SetPath([MarshalAs(UnmanagedType.LPWStr)] string pszFile);
}}
public class QlpmShortcut {{
    [DllImport("shell32.dll")]
    public static extern void SHChangeNotify(int wEventId, uint uFlags, IntPtr dwItem1, IntPtr dwItem2);
    public static void Save(string lnk, string target, string args, string wd, string desc) {{
        IShellLinkW s = (IShellLinkW)(new ShellLink());
        s.SetPath(target);
        if (!string.IsNullOrEmpty(args)) s.SetArguments(args);
        s.SetWorkingDirectory(wd);
        s.SetDescription(desc);
        s.SetIconLocation(target, 0);
        ((IPersistFile)s).Save(lnk, true);
        SHChangeNotify(0x08000000, 0, IntPtr.Zero, IntPtr.Zero);
    }}
}}
'@; [QlpmShortcut]::Save('{lnk}', '{tgt}', '{arg}', '{wd}', '{dsc}')"#,
        lnk = esc(&lnk_path.display().to_string()),
        tgt = esc(&target.display().to_string()),
        arg = esc(args),
        wd = esc(&work_dir.display().to_string()),
        dsc = esc(desc),
    );
    let _ = hidden_cmd("powershell")
        .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .status();
    lnk_path.exists()
}

fn verify_and_signal_stop(entered_pw: &str) -> Result<(), String> {
    let candidates = [
        install_root().join(r"MayTram\agent.json"),
        program_data_dir().join("agent.json"),
    ];
    let mut existing_hash: Option<String> = None;
    for p in &candidates {
        if let Ok(txt) = std::fs::read_to_string(p) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt.trim_start_matches('\u{feff}')) {
                if let Some(h) = v.get("uninstall_hash").and_then(|x| x.as_str()) {
                    if !h.is_empty() {
                        existing_hash = Some(h.to_string());
                        break;
                    }
                }
            }
        }
    }
    if let Some(expected) = existing_hash {
        let given = qlpm_common::admin_hash(entered_pw);
        if given != expected {
            return Err("Sai mật khẩu giáo viên! Không được phép gỡ hoặc ghi đè cấu hình máy trạm.".into());
        }
        let tok = qlpm_common::stop_token(&expected, qlpm_common::current_epoch_min());
        let _ = std::fs::create_dir_all(program_data_dir());
        let _ = std::fs::write(program_data_dir().join("stop.token"), &tok);
        let agent_dir = install_root().join("MayTram");
        let _ = std::fs::create_dir_all(&agent_dir);
        let _ = std::fs::write(agent_dir.join("stop.token"), &tok);
    }
    stop_running_processes();
    Ok(())
}

fn cleanup_stop_tokens() {
    let _ = std::fs::remove_file(program_data_dir().join("stop.token"));
    let _ = std::fs::remove_file(install_root().join(r"MayTram\stop.token"));
}

/// Đăng ký tác vụ Windows Task Scheduler chạy MayTram.exe ở quyền cao nhất (`RunLevel = Highest` / Administrator)
/// mỗi khi đăng nhập mà không bật hộp thoại UAC, không giới hạn thời gian chạy (`PT0S`) và chạy cả khi dùng pin.
fn register_elevated_logon_task(agent_exe: &Path) -> bool {
    let esc = |s: &str| s.replace('\'', "''");
    let exe_s = esc(&agent_exe.display().to_string());
    let dir_s = esc(
        &agent_exe
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    );
    let ps = format!(
        "$ErrorActionPreference='Stop'; \
         $act=New-ScheduledTaskAction -Execute '{exe_s}' -WorkingDirectory '{dir_s}'; \
         $trg=New-ScheduledTaskTrigger -AtLogOn; \
         $set=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Seconds 0) -MultipleInstances IgnoreNew; \
         try {{ \
             $pri=New-ScheduledTaskPrincipal -GroupId 'S-1-5-32-545' -RunLevel Highest; \
             Register-ScheduledTask -TaskName 'QLPM_MayTram_Logon' -Action $act -Trigger $trg -Principal $pri -Settings $set -Force | Out-Null \
         }} catch {{ \
             $u=[System.Security.Principal.WindowsIdentity]::GetCurrent().Name; \
             $pri=New-ScheduledTaskPrincipal -UserId $u -LogonType Interactive -RunLevel Highest; \
             Register-ScheduledTask -TaskName 'QLPM_MayTram_Logon' -Action $act -Trigger $trg -Principal $pri -Settings $set -Force | Out-Null \
         }}"
    );
    if hidden_cmd("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return true;
    }

    let quoted = format!("\"{}\"", agent_exe.display());
    hidden_cmd("schtasks")
        .args([
            "/Create",
            "/TN",
            "QLPM_MayTram_Logon",
            "/TR",
            &quoted,
            "/SC",
            "ONLOGON",
            "/RL",
            "HIGHEST",
            "/F",
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
fn perform_install(
    role: InstallRole,
    room_name: &str,
    room_key: &str,
    server_ip: &str,
    admin_password: &str,
    create_desktop_icon: bool,
    launch_after: bool,
    log: &mut Vec<String>,
) -> Result<(), String> {
    verify_and_signal_stop(admin_password)?;
    let root = install_root();
    std::fs::create_dir_all(&root).map_err(|e| format!("Không tạo được thư mục cài đặt: {e}"))?;

    let desktop = known_folder(
        "Desktop",
        PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Desktop"),
    );
    let start_menu = known_folder(
        "Programs",
        PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
            .join(r"Microsoft\Windows\Start Menu\Programs"),
    );

    let mut teacher_exe_out: Option<PathBuf> = None;
    let mut agent_exe_out: Option<PathBuf> = None;

    if role == InstallRole::Teacher || role == InstallRole::Both {
        let exe_path = root.join("QuanLiPhongMay.exe");
        let prev_gv = root.join("QuanLiPhongMay.prev.exe");
        let _ = std::fs::remove_file(&prev_gv);
        if exe_path.exists() {
            let _ = std::fs::rename(&exe_path, &prev_gv);
        }
        std::fs::write(&exe_path, TEACHER_BYTES)
            .map_err(|e| format!("Không ghi được QuanLiPhongMay.exe: {e}"))?;
        let _ = std::fs::remove_file(&prev_gv);
        log.push(format!("✔ Đã cài Máy chủ Giáo viên: {}", exe_path.display()));

        // Cài sẵn cả MayTram.exe và bản sao bộ cài đặt trong thư mục cài đặt để máy chủ luôn sẵn sàng đẩy cập nhật qua LAN
        let agent_dir = root.join("MayTram");
        let _ = std::fs::create_dir_all(&agent_dir);
        let _ = std::fs::write(agent_dir.join("MayTram.exe"), AGENT_BYTES);
        if let Ok(self_exe) = std::env::current_exe() {
            let _ = std::fs::copy(&self_exe, root.join("CaiDat_QuanLiPhongMay_Ver16.exe"));
        }

        // Ghi cấu hình mã phòng & tên phòng ban đầu nếu chưa có state.json
        let gv_data = root.join("GiaoVien");
        let _ = std::fs::create_dir_all(&gv_data);
        let state_path = gv_data.join("state.json");
        if let Ok(existing) = std::fs::read_to_string(&state_path) {
            if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&existing) {
                if let Some(s) = val.get_mut("settings") {
                    s["room_key"] = serde_json::Value::String(room_key.into());
                    s["room_name"] = serde_json::Value::String(room_name.into());
                }
                let _ = std::fs::write(&state_path, serde_json::to_string_pretty(&val).unwrap_or_default());
            }
        }

        // Mở tường lửa Windows trên TẤT CẢ cấu hình mạng (Domain, Private, Public)
        let _ = hidden_cmd("netsh")
            .args(["advfirewall", "firewall", "delete", "rule", "name=QLPM May giao vien TCP 8686"])
            .status();
        let _ = hidden_cmd("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=QLPM May giao vien TCP 8686",
                "dir=in",
                "action=allow",
                "profile=any",
                "protocol=TCP",
                "localport=8686-8696",
            ])
            .status();
        let _ = hidden_cmd("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=QLPM May giao vien App",
                "dir=in",
                "action=allow",
                "profile=any",
                &format!("program={}", exe_path.display()),
            ])
            .status();
        let _ = hidden_cmd("netsh")
            .args(["advfirewall", "firewall", "delete", "rule", "name=QLPM Kham pha LAN UDP 45454"])
            .status();
        let _ = hidden_cmd("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=QLPM Kham pha LAN UDP 45454",
                "dir=in",
                "action=allow",
                "profile=any",
                "protocol=UDP",
                "localport=45454-45460",
            ])
            .status();
        log.push("✔ Đã cấu hình quy tắc tường lửa cho TCP 8686 & UDP 45454.".into());

        let desc_gv = "Phần mềm Quản lí phòng máy AI — Tác giả: Nguyễn Biên Cương (THCS Nguyễn Đôn)";
        create_shortcut(&start_menu.join("Quản lí phòng máy AI.lnk"), &exe_path, &root, desc_gv);
        if create_desktop_icon {
            let d_lnk = desktop.join("Quản lí phòng máy AI.lnk");
            let ok = create_shortcut(&d_lnk, &exe_path, &root, desc_gv);
            if ok {
                log.push(format!("✔ Đã tạo biểu tượng ngoài Desktop: {}", d_lnk.display()));
            } else {
                log.push("⚠ Không thể ghi biểu tượng ra Desktop (vui lòng kiểm tra quyền thư mục Desktop).".into());
            }
        }
        teacher_exe_out = Some(exe_path);
    }

    if role == InstallRole::Student || role == InstallRole::Both {
        let agent_dir = root.join("MayTram");
        std::fs::create_dir_all(&agent_dir).map_err(|e| format!("Không tạo được thư mục MayTram: {e}"))?;
        let agent_exe = agent_dir.join("MayTram.exe");
        let prev_agent = agent_dir.join("MayTram.prev.exe");
        let _ = std::fs::remove_file(&prev_agent);
        if agent_exe.exists() {
            let _ = std::fs::rename(&agent_exe, &prev_agent);
        }
        std::fs::write(&agent_exe, AGENT_BYTES)
            .map_err(|e| format!("Không ghi được MayTram.exe: {e}"))?;
        let _ = std::fs::remove_file(&prev_agent);
        log.push(format!("✔ Đã cài Máy trạm Học sinh: {}", agent_exe.display()));

        // Lưu agent.json cả cạnh MayTram.exe và trong %ProgramData%\QuanLiPhongMay
        let uninstall_hash = qlpm_common::admin_hash(admin_password);
        let watchdog_on = role == InstallRole::Student;
        let cfg_json = serde_json::json!({
            "room_key": room_key,
            "server": server_ip,
            "tcp_port": 8686,
            "udp_port": 45454,
            "watchdog_enabled": watchdog_on,
            "uninstall_hash": uninstall_hash
        })
        .to_string();
        let _ = std::fs::write(agent_dir.join("agent.json"), &cfg_json);
        let pdata = program_data_dir();
        if std::fs::create_dir_all(&pdata).is_ok() {
            let _ = std::fs::write(pdata.join("agent.json"), &cfg_json);
        }
        log.push(format!(
            "✔ Đã lưu cấu hình kết nối (Mã phòng: '{}', Máy chủ: {}).",
            room_key,
            if server_ip.is_empty() { "Tự tìm qua LAN" } else { server_ip }
        ));

        // Tạo sẵn thư mục Bài tập nhận & Nộp bài ngoài Desktop học sinh
        let _ = std::fs::create_dir_all(desktop.join("BaiTapNhan"));
        let _ = std::fs::create_dir_all(desktop.join("NopBai"));
        log.push("✔ Đã tạo thư mục Desktop\\BaiTapNhan và Desktop\\NopBai.".into());

        // Mở tường lửa UDP 45454 trên tất cả cấu hình mạng (Domain, Private, Public)
        let _ = hidden_cmd("netsh")
            .args(["advfirewall", "firewall", "delete", "rule", "name=QLPM May tram UDP 45454"])
            .status();
        let _ = hidden_cmd("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=QLPM May tram UDP 45454",
                "dir=in",
                "action=allow",
                "profile=any",
                "protocol=UDP",
                "localport=45454-45460",
            ])
            .status();
        let _ = hidden_cmd("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=QLPM May tram App",
                "dir=in",
                "action=allow",
                "profile=any",
                &format!("program={}", agent_exe.display()),
            ])
            .status();

        // Đăng ký tự động khởi động 3 lớp bền vững cùng Windows khi đăng nhập (chỉ khi cài riêng Máy học sinh)
        if role == InstallRole::Student {
            let quoted = format!("\"{}\"", agent_exe.display());
            let fallback_cmd = format!("\"{}\" --startup-fallback", agent_exe.display());
            let startup = known_folder(
                "Startup",
                PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
                    .join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
            );
            let startup_lnk = startup.join("QLPM_MayTram.lnk");

            // Lớp 1 (Admin): Tác vụ Task Scheduler quyền cao nhất (RL HIGHEST, không khóa cứng tên máy cũ)
            let elevated_ok = register_elevated_logon_task(&agent_exe);

            // Lớp 2 & 3 (Dự phòng): Luôn duy trì khóa HKCU\Run và Startup .lnk với --startup-fallback
            // (tự chờ 4.5s nhường bản Admin chạy trước; đảm bảo 100% không bao giờ mất tự khởi động sau khi đổi tên máy!)
            let _ = hidden_cmd("reg")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "QLPM_MayTram",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &fallback_cmd,
                    "/f",
                ])
                .status();
            let _ = hidden_cmd("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
                    "/v",
                    "QLPM_MayTram",
                    "/f",
                ])
                .status();
            let _ = hidden_cmd("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
                    "/v",
                    "QLPM_MayTram.lnk",
                    "/f",
                ])
                .status();
            create_shortcut_with_args(
                &startup_lnk,
                &agent_exe,
                "--startup-fallback",
                &agent_dir,
                "Tự khởi động Máy trạm phòng máy",
            );

            if elevated_ok {
                log.push("✔ Đã kích hoạt tự khởi động 3 lớp (Task Scheduler Admin RL HIGHEST + HKCU\\Run & Startup dự phòng) + Watchdog.".into());
            } else {
                let _ = hidden_cmd("schtasks")
                    .args([
                        "/Create",
                        "/TN",
                        "QLPM_MayTram_Logon",
                        "/TR",
                        &quoted,
                        "/SC",
                        "ONLOGON",
                        "/F",
                    ])
                    .status();
                log.push("⚠ Không thể đăng ký quyền Quản trị viên; đã bật tự khởi động 3 lớp quyền thường + Watchdog.".into());
            }
        }
        if create_desktop_icon {
            let hs_lnk = desktop.join("Máy trạm phòng máy.lnk");
            if create_shortcut(&hs_lnk, &agent_exe, &agent_dir, "Máy trạm phòng máy Tin học") {
                log.push(format!("✔ Đã tạo biểu tượng ngoài Desktop: {}", hs_lnk.display()));
            }
        }
        agent_exe_out = Some(agent_exe);
    }

    // Sao lưu chính bộ cài vào thư mục cài đặt để gỡ cài đặt từ Windows Settings nếu cần
    if let Ok(self_exe) = std::env::current_exe() {
        let uninst_exe = root.join("CaiDat_QuanLiPhongMay_Ver16.exe");
        let _ = std::fs::copy(&self_exe, &uninst_exe);
        let uninst_cmd = format!("\"{}\" --uninstall", uninst_exe.display());
        let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\QuanLiPhongMay";
        let _ = hidden_cmd("reg")
            .args(["add", key, "/v", "DisplayName", "/d", "Quản lí phòng máy AI", "/f"])
            .status();
        let _ = hidden_cmd("reg")
            .args([
                "add",
                key,
                "/v",
                "Publisher",
                "/d",
                "Nguyễn Biên Cương - Giáo viên Tin học, Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi",
                "/f",
            ])
            .status();
        let _ = hidden_cmd("reg")
            .args(["add", key, "/v", "DisplayVersion", "/d", qlpm_common::VERSION, "/f"])
            .status();
        let _ = hidden_cmd("reg")
            .args(["add", key, "/v", "UninstallString", "/d", &uninst_cmd, "/f"])
            .status();
        // Dọn mọi mục Uninstall cũ có tên "Quản lí phòng máy AI Ver 16.1" nếu từng cài từ phiên bản cũ
        let ps_clean = "$ErrorActionPreference='SilentlyContinue'; \
            $roots=@('HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall','HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall','HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall'); \
            foreach($r in $roots){ Get-ChildItem $r | ForEach-Object { \
                $p=Get-ItemProperty $_.PSPath; \
                if($p.DisplayName -like 'Quản lí phòng máy AI Ver 16.*' -and $_.PSChildName -ne 'QuanLiPhongMay'){ Remove-Item $_.PSPath -Recurse -Force } \
            } }";
        let _ = hidden_cmd("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps_clean])
            .status();
    }

    // Chỉ xóa stop.token ngay trước khi khởi chạy bản mới (đảm bảo Watchdog cũ không hồi sinh giữa chừng)
    cleanup_stop_tokens();

    if launch_after {
        if let Some(gv) = teacher_exe_out {
            let _ = Command::new(&gv).current_dir(&root).spawn();
            log.push("▶ Đã khởi chạy phần mềm Máy chủ Giáo viên!".into());
        }
        if let Some(hs) = agent_exe_out {
            if role == InstallRole::Both {
                std::thread::sleep(std::time::Duration::from_millis(600));
            }
            let _ = Command::new(&hs)
                .current_dir(hs.parent().unwrap_or(&root))
                .spawn();
            log.push("▶ Đã khởi chạy Máy trạm Học sinh ở khay hệ thống (System Tray)!".into());
        }
    }

    log.push("🎉 CÀI ĐẶT HOÀN TẤT!".into());
    Ok(())
}

fn perform_uninstall(admin_password: &str, log: &mut Vec<String>) -> Result<(), String> {
    verify_and_signal_stop(admin_password)?;
    log.push("✔ Đã xác thực mật khẩu giáo viên và dừng tiến trình máy trạm.".into());

    let _ = hidden_cmd("schtasks")
        .args(["/Delete", "/TN", "QLPM_MayTram_Logon", "/F"])
        .status();

    let _ = hidden_cmd("reg")
        .args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "QLPM_MayTram",
            "/f",
        ])
        .status();
    let _ = hidden_cmd("reg")
        .args([
            "delete",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\QuanLiPhongMay",
            "/f",
        ])
        .status();

    let desktop = known_folder(
        "Desktop",
        PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Desktop"),
    );
    let start_menu = known_folder(
        "Programs",
        PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
            .join(r"Microsoft\Windows\Start Menu\Programs"),
    );
    let startup = known_folder("Startup", start_menu.join("Startup"));

    for lnk in [
        desktop.join("Quản lí phòng máy AI.lnk"),
        desktop.join("Máy trạm phòng máy.lnk"),
        start_menu.join("Quản lí phòng máy AI.lnk"),
        startup.join("QLPM_MayTram.lnk"),
    ] {
        let _ = std::fs::remove_file(lnk);
    }
    log.push("✔ Đã xóa biểu tượng Desktop, Start Menu và tự khởi động.".into());

    let root = install_root();
    let _ = std::fs::remove_file(root.join("QuanLiPhongMay.exe"));
    let _ = std::fs::remove_dir_all(root.join("MayTram"));
    log.push(format!("✔ Đã gỡ tệp chương trình trong {}.", root.display()));
    log.push("✔ Đã hoàn tất gỡ cài đặt (dữ liệu bài nộp và sổ điểm vẫn được giữ an toàn).".into());
    Ok(())
}
