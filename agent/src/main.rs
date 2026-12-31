//! Máy trạm (học sinh) — Quản lí phòng máy AI
//! Chạy nền khi người dùng đăng nhập, hiện biểu tượng ở khay hệ thống,
//! kết nối tới máy giáo viên trong mạng LAN theo mã phòng và tự bảo vệ trước thao tác tắt ngang.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod net;
mod state;
mod ui;
mod webcam;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Bước 1 của nâng cấp từ xa qua LAN: tách tiến trình nâng cấp độc lập và trả mã thoát 0 ngay lập tức
    // để MayTram bản cũ kịp gửi gói tin báo cáo "Hoàn tất" về máy chủ Giáo viên trước khi tự dừng.
    if args.iter().any(|a| a == "--self-upgrade") {
        if let Err(e) = spawn_detached_self_upgrader(&args[1..]) {
            eprintln!("Lỗi khởi tạo nâng cấp MayTram: {e}");
            std::process::exit(1);
        }
        return;
    }

    // Bước 2 của nâng cấp từ xa qua LAN: dừng hợp lệ bản cũ + Watchdog, đổi tên NTFS chống khóa tệp, ghi bản mới và khởi chạy lại.
    if args.iter().any(|a| a == "--self-upgrade-apply") {
        perform_self_upgrade_apply(&args[1..]);
        return;
    }

    // Chế độ tiến trình canh gác (Watchdog) chống học sinh tắt MayTram.exe
    if args.iter().any(|a| a == "--watchdog") {
        run_watchdog();
        return;
    }

    // Tiện ích dòng lệnh cho bộ cài: MayTram.exe --set-config <room_key> [server_ip]
    if args.len() >= 3 && args[1] == "--set-config" {
        let mut cfg = state::AgentConfig::load();
        cfg.room_key = args[2].clone();
        cfg.server = args.get(3).cloned().unwrap_or_default();
        match cfg.save() {
            Ok(p) => println!("Đã lưu cấu hình: {}", p.display()),
            Err(e) => {
                eprintln!("Lỗi lưu cấu hình: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    // Chế độ dự phòng tự khởi động qua HKCU\Run & Startup: chờ 4.5s nhường tác vụ Admin (QLPM_MayTram_Logon) chạy trước.
    // Nếu tác vụ Admin đã chạy thì thoát êm; nếu vì lý do gì Task Scheduler không kích hoạt (đổi tên máy, khác tài khoản...) thì tự chạy ngay!
    if args.iter().any(|a| a == "--startup-fallback") {
        std::thread::sleep(std::time::Duration::from_millis(4500));
        if ui::mutex_exists("Local\\QLPM_MayTram_SingleInstance") {
            return;
        }
    }

    let elevated = is_running_elevated();
    if !ui::single_instance() {
        // Nếu bản quyền Admin khởi chạy trễ hơn bản dự phòng quyền thường -> chủ động tiếp quản để luôn giữ quyền Admin
        if elevated && !ui::mutex_exists("Local\\QLPM_MayTram_Elevated") {
            if !takeover_non_elevated_instance() {
                return;
            }
        } else {
            return; // đã có một bản đang chạy trong phiên này
        }
    }
    if elevated {
        let _ = ui::acquire_named_mutex("Local\\QLPM_MayTram_Elevated");
    }
    ui::set_dpi_aware();

    let cfg = state::AgentConfig::load();
    state::log(&format!(
        "Khởi động máy trạm v{} (mã phòng đã cấu hình, máy chủ: {}, bảo vệ: {}, quyền: {})",
        qlpm_common::VERSION,
        if cfg.server.is_empty() { "tự tìm" } else { &cfg.server },
        if cfg.watchdog_enabled { "bật" } else { "tắt" },
        if elevated { "Quản trị viên (Admin)" } else { "Người dùng thường" }
    ));

    // Tự động sửa chữa khóa tự khởi động 3 lớp & đồng bộ tên/phiên bản trong Windows Registry trên máy học sinh
    if cfg.watchdog_enabled {
        if let Ok(self_exe) = std::env::current_exe() {
            std::thread::spawn(move || {
                ensure_autostart_and_registry(&self_exe);
            });
        }
    }

    actions::start_background_workers(cfg.clone());
    net::start(cfg);
    ui::run();
}

fn spawn_detached_self_upgrader(raw_args: &[String]) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let self_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let tmp_dir = std::env::temp_dir();
    let mut upgrader_path = tmp_dir.join("qlpm_maytram_upgrader.exe");
    if std::fs::copy(&self_exe, &upgrader_path).is_err() {
        upgrader_path = tmp_dir.join(format!("qlpm_maytram_upgrader_{}.exe", std::process::id()));
        std::fs::copy(&self_exe, &upgrader_path).map_err(|e| e.to_string())?;
    }

    let mut cmd = std::process::Command::new(&upgrader_path);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.arg("--self-upgrade-apply");
    for a in raw_args {
        if a != "--self-upgrade" {
            cmd.arg(a);
        }
    }
    cmd.spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn perform_self_upgrade_apply(raw_args: &[String]) {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use sysinfo::{ProcessesToUpdate, System};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut new_room: Option<String> = None;
    let mut new_server: Option<String> = None;
    let mut i = 0;
    while i < raw_args.len() {
        match raw_args[i].as_str() {
            "--room" if i + 1 < raw_args.len() => {
                let v = raw_args[i + 1].trim().to_string();
                if !v.is_empty() {
                    new_room = Some(v);
                }
                i += 1;
            }
            "--server" if i + 1 < raw_args.len() => {
                let v = raw_args[i + 1].trim().to_string();
                if !v.is_empty() {
                    new_server = Some(v);
                }
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    // Chờ 350ms để MayTram cũ kịp đẩy gói InstallProgress("Hoàn tất") về máy chủ
    std::thread::sleep(std::time::Duration::from_millis(350));

    let Ok(self_exe) = std::env::current_exe() else { return };
    let Ok(new_bytes) = std::fs::read(&self_exe) else { return };
    let my_pid = std::process::id();

    let std_install_dir = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Users\Public"))
        .join("QuanLiPhongMay")
        .join("MayTram");
    let primary_exe = std_install_dir.join("MayTram.exe");

    let mut target_exes: Vec<PathBuf> = vec![primary_exe.clone()];
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    for (pid, pr) in sys.processes() {
        if pid.as_u32() == my_pid {
            continue;
        }
        let pname = pr.name().to_string_lossy().to_lowercase();
        if pname == "maytram.exe" || pname == "maytram_ver16.exe" {
            if let Some(ep) = pr.exe() {
                let ep_buf = ep.to_path_buf();
                let ep_low = ep_buf.to_string_lossy().to_lowercase();
                if !ep_low.contains("qlpm_maytram_upgrader")
                    && !ep_low.contains("qlpm_caidat")
                    && !target_exes.iter().any(|x| x.to_string_lossy().eq_ignore_ascii_case(&ep_buf.to_string_lossy()))
                {
                    target_exes.push(ep_buf);
                }
            }
        }
    }

    // Thu thập mọi cấu hình agent.json hiện có để tạo đúng stop.token hợp lệ (không bị sai lệch mật khẩu)
    let mut cfg_dirs: Vec<PathBuf> = vec![state::data_dir(), std_install_dir.clone()];
    for te in &target_exes {
        if let Some(d) = te.parent() {
            let db = d.to_path_buf();
            if !cfg_dirs.contains(&db) {
                cfg_dirs.push(db);
            }
        }
    }

    let mut base_cfg: Option<state::AgentConfig> = None;
    let now_min = qlpm_common::current_epoch_min();
    let mut token_files: Vec<PathBuf> = Vec::new();

    for d in &cfg_dirs {
        let _ = std::fs::create_dir_all(d);
        let cfg_p = d.join("agent.json");
        let hash = if let Ok(txt) = std::fs::read_to_string(&cfg_p) {
            if let Ok(parsed) = serde_json::from_str::<state::AgentConfig>(txt.trim_start_matches('\u{feff}')) {
                if base_cfg.is_none() {
                    base_cfg = Some(parsed.clone());
                }
                parsed.uninstall_hash
            } else {
                qlpm_common::admin_hash("123456")
            }
        } else {
            base_cfg
                .as_ref()
                .map(|c| c.uninstall_hash.clone())
                .unwrap_or_else(|| qlpm_common::admin_hash("123456"))
        };
        let tok = qlpm_common::stop_token(&hash, now_min);
        let tf = d.join("stop.token");
        if std::fs::write(&tf, &tok).is_ok() {
            token_files.push(tf);
        }
    }

    // Chờ tối đa 3.2 giây để MayTram cũ & Watchdog tự nhận diện stop.token và thoát êm; nếu còn kẹt thì ép dừng
    let wait_start = std::time::Instant::now();
    loop {
        if !ui::mutex_exists("Local\\QLPM_MayTram_SingleInstance")
            && !ui::mutex_exists("Local\\QLPM_MayTram_Watchdog")
        {
            break;
        }
        if wait_start.elapsed() > std::time::Duration::from_millis(2700) {
            sys.refresh_processes(ProcessesToUpdate::All, true);
            for (pid, pr) in sys.processes() {
                if pid.as_u32() == my_pid {
                    continue;
                }
                let pname = pr.name().to_string_lossy().to_lowercase();
                if pname == "maytram.exe" || pname == "maytram_ver16.exe" {
                    let _ = pr.kill();
                }
            }
        }
        if wait_start.elapsed() > std::time::Duration::from_millis(3600) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(180));
    }

    // Ghi đè nguyên tử tại mọi vị trí MayTram (đổi tên tệp cũ sang .prev.exe trước để Windows NTFS không bao giờ báo khóa tệp)
    let mut launch_exe = primary_exe.clone();
    for (idx, target_exe) in target_exes.iter().enumerate() {
        if let Some(parent) = target_exe.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let prev_exe = target_exe.with_extension("prev.exe");
        let _ = std::fs::remove_file(&prev_exe);
        if target_exe.exists() {
            let _ = std::fs::rename(target_exe, &prev_exe);
        }
        let mut wrote = false;
        for _ in 0..8 {
            if std::fs::write(target_exe, &new_bytes).is_ok() {
                wrote = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        let _ = std::fs::remove_file(&prev_exe);
        if wrote && idx == 0 {
            launch_exe = target_exe.clone();
        } else if wrote && !primary_exe.exists() {
            launch_exe = target_exe.clone();
        }
    }

    // Bảo toàn cấu hình kết nối & lưu IP máy giáo viên để kết nối lại tức thì (<50ms)
    let mut final_cfg = base_cfg.unwrap_or_default();
    if let Some(rk) = new_room {
        final_cfg.room_key = rk;
    }
    if let Some(srv_ip) = new_server {
        final_cfg.last_teacher_ip = srv_ip;
    }
    final_cfg.watchdog_enabled = true;
    if let Ok(json) = serde_json::to_string_pretty(&final_cfg) {
        for te in &target_exes {
            if let Some(d) = te.parent() {
                let _ = std::fs::write(d.join("agent.json"), &json);
            }
        }
        let _ = std::fs::write(state::data_dir().join("agent.json"), &json);
    }

    // Cập nhật đầy đủ 3 lớp tự khởi động (Task Scheduler Admin + HKCU\Run dự phòng + Startup .lnk dự phòng)
    // và đồng bộ tên/phiên bản phần mềm trong Windows Registry (xóa nhãn cũ Ver 16.1).
    ensure_autostart_and_registry(&launch_exe);

    // Chỉ xóa stop.token SAU KHI tiến trình cũ đã thoát hẳn và bản mới đã ghi xong
    for tf in token_files {
        let _ = std::fs::remove_file(tf);
    }
    std::thread::sleep(std::time::Duration::from_millis(120));

    // Khởi chạy ngay MayTram phiên bản mới
    let mut launch_cmd = std::process::Command::new(&launch_exe);
    launch_cmd.creation_flags(CREATE_NO_WINDOW);
    if let Some(dir) = launch_exe.parent() {
        launch_cmd.current_dir(dir);
    }
    let _ = launch_cmd.spawn();
}

/// Khi bản Admin khởi động sau bản dự phòng quyền thường, dừng êm bản quyền thường để tiếp quản quyền Admin.
fn takeover_non_elevated_instance() -> bool {
    use sysinfo::{ProcessesToUpdate, System};
    let my_pid = std::process::id();
    let cfg = state::AgentConfig::load();
    let tok = qlpm_common::stop_token(&cfg.uninstall_hash, qlpm_common::current_epoch_min());
    let mut token_files = Vec::new();
    for dir in [
        Some(state::data_dir()),
        std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())),
    ]
    .into_iter()
    .flatten()
    {
        let tf = dir.join("stop.token");
        if std::fs::write(&tf, &tok).is_ok() {
            token_files.push(tf);
        }
    }

    let mut sys = System::new();
    let start = std::time::Instant::now();
    let mut acquired = false;
    while start.elapsed() < std::time::Duration::from_millis(3000) {
        if ui::single_instance() {
            acquired = true;
            break;
        }
        if start.elapsed() > std::time::Duration::from_millis(1200) {
            sys.refresh_processes(ProcessesToUpdate::All, true);
            for (pid, pr) in sys.processes() {
                if pid.as_u32() == my_pid {
                    continue;
                }
                let pname = pr.name().to_string_lossy().to_lowercase();
                if pname == "maytram.exe" || pname == "maytram_ver16.exe" {
                    let _ = pr.kill();
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }

    for tf in token_files {
        let _ = std::fs::remove_file(tf);
    }
    acquired
}

/// Bảo đảm đồng thời 3 lớp tự khởi động bền vững (không bao giờ mất khi đổi tên máy tính hay khác tài khoản)
/// và cập nhật đúng DisplayName / DisplayVersion trong Windows Uninstall Registry (xóa nhãn cũ "Ver 16.1").
fn ensure_autostart_and_registry(agent_exe: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let elevated = is_running_elevated();

    // 1. Lớp 1 (Admin): Tác vụ Task Scheduler kích hoạt cho MỌI phiên đăng nhập (-AtLogOn, không khóa cứng tên máy cũ)
    if elevated {
        let _ = register_elevated_logon_task(agent_exe);
    }

    // 2. Lớp 2 (Dự phòng): Khóa HKCU\Run với cờ --startup-fallback (luôn giữ lại, tự nhường bản Admin 4.5s)
    let fallback_cmd = format!("\"{}\" --startup-fallback", agent_exe.display());
    let _ = Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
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
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    // Xóa cờ tắt khởi động trong Task Manager (StartupApproved) nếu từng bị học sinh/Windows vô hiệu hóa
    for approved_key in [
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run", "QLPM_MayTram"),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder", "QLPM_MayTram.lnk"),
    ] {
        let _ = Command::new("reg")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["delete", approved_key.0, "/v", approved_key.1, "/f"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    // 3. Lớp 3 (Dự phòng): Lối tắt trong thư mục Startup (%APPDATA%\...\Startup\QLPM_MayTram.lnk) với --startup-fallback
    if let Ok(appdata) = std::env::var("APPDATA") {
        let startup_lnk = PathBuf::from(appdata)
            .join(r"Microsoft\Windows\Start Menu\Programs\Startup\QLPM_MayTram.lnk");
        let esc = |s: &str| s.replace('\'', "''");
        let lnk_s = esc(&startup_lnk.display().to_string());
        let exe_s = esc(&agent_exe.display().to_string());
        let dir_s = esc(
            &agent_exe
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        );
        let ps_lnk = format!(
            "$ErrorActionPreference='SilentlyContinue'; \
             $w=New-Object -ComObject WScript.Shell; \
             $s=$w.CreateShortcut('{lnk_s}'); \
             $s.TargetPath='{exe_s}'; \
             $s.Arguments='--startup-fallback'; \
             $s.WorkingDirectory='{dir_s}'; \
             $s.Description='Tu khoi dong May tram phong may'; \
             $s.Save()"
        );
        let _ = Command::new("powershell")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_lnk])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    // 4. Đồng bộ tên & phiên bản hiện tại trong Windows Registry (sửa dứt điểm các máy còn hiện "Ver 16.1" sau khi nâng cấp qua LAN)
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\QuanLiPhongMay";
    let _ = Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["add", key, "/v", "DisplayName", "/d", "Quản lí phòng máy AI", "/f"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["add", key, "/v", "DisplayVersion", "/d", qlpm_common::VERSION, "/f"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new("reg")
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "add",
            key,
            "/v",
            "Publisher",
            "/d",
            "Nguyễn Biên Cương - Giáo viên Tin học, Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi",
            "/f",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    // Dọn các mục Uninstall cũ khác khóa (nếu bản Ver 16.1 cũ tạo subkey riêng có chữ "Ver 16.1")
    let ps_clean = format!(
        "$ErrorActionPreference='SilentlyContinue'; \
         $roots=@('HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall','HKLM:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall','HKLM:\\Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall'); \
         foreach($r in $roots){{ Get-ChildItem $r | ForEach-Object {{ \
             $p=Get-ItemProperty $_.PSPath; \
             if($p.DisplayName -like 'Quản lí phòng máy AI Ver 16.*'){{ \
                 if($_.PSChildName -eq 'QuanLiPhongMay'){{ \
                     Set-ItemProperty $_.PSPath -Name DisplayName -Value 'Quản lí phòng máy AI'; \
                     Set-ItemProperty $_.PSPath -Name DisplayVersion -Value '{}'; \
                 }} else {{ Remove-Item $_.PSPath -Recurse -Force }} \
             }} \
         }} }}",
        qlpm_common::VERSION
    );
    let _ = Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_clean])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn is_running_elevated() -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new("net")
        .creation_flags(CREATE_NO_WINDOW)
        .arg("session")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn register_elevated_logon_task(agent_exe: &std::path::Path) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let esc = |s: &str| s.replace('\'', "''");
    let exe_s = esc(&agent_exe.display().to_string());
    let dir_s = esc(
        &agent_exe
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    );
    // Dùng -AtLogOn cho MỌI người dùng (không khóa cứng tên máy tính/user cũ) và nhóm BUILTIN\Users (S-1-5-32-545) với RunLevel Highest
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
    if Command::new("powershell")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return true;
    }

    let quoted = format!("\"{}\"", agent_exe.display());
    Command::new("schtasks")
        .creation_flags(CREATE_NO_WINDOW)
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
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_watchdog() {
    if !ui::acquire_named_mutex("Local\\QLPM_MayTram_Watchdog") {
        return;
    }
    loop {
        std::thread::sleep(std::time::Duration::from_millis(2000));
        let cfg = state::AgentConfig::load();
        if !cfg.watchdog_enabled || state::is_authorized_stop(&cfg) {
            return;
        }
        if !ui::mutex_exists("Local\\QLPM_MayTram_SingleInstance") {
            if let Ok(exe) = std::env::current_exe() {
                let mut cmd = std::process::Command::new(&exe);
                if let Some(dir) = exe.parent() {
                    cmd.current_dir(dir);
                }
                let _ = cmd.spawn();
            }
        }
    }
}
