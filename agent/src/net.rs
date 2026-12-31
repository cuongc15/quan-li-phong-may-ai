//! Kết nối mạng của máy trạm: tự tìm máy giáo viên (UDP), bắt tay xác thực 2 chiều,
//! nhận lệnh và gửi trạng thái / ảnh màn hình.

use crate::state::{self, st, AgentConfig, Outbox, OUTBOX};
use crate::{actions, ui};
use qlpm_common::proto::{read_frame, write_frame, AgentInfo, Beacon, ToAgent, ToTeacher};
use std::io::BufReader;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Luồng nền giải mã khung trình chiếu riêng (chỉ giữ khung mới nhất) để KHÔNG BAO GIỜ làm chậm vòng đọc TCP trên máy yếu.
static BCAST_SLOT: std::sync::LazyLock<Mutex<Option<(Vec<u8>, bool)>>> =
    std::sync::LazyLock::new(|| Mutex::new(None));
static BCAST_WORKER: std::sync::Once = std::sync::Once::new();

fn enqueue_broadcast_frame(bin: Vec<u8>, lock_input: bool) {
    *BCAST_SLOT.lock().unwrap_or_else(|e| e.into_inner()) = Some((bin, lock_input));
    BCAST_WORKER.call_once(|| {
        thread::spawn(|| loop {
            let item = BCAST_SLOT.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some((jpg, lock_in)) = item {
                if let Some((w, h, rgba)) = qlpm_common::capture::decode_to_rgba(&jpg) {
                    let mut bgra = rgba;
                    for px in bgra.chunks_exact_mut(4) {
                        px.swap(0, 2);
                    }
                    let mut s = st();
                    s.broadcast = Some(state::BroadcastFrame { w, h, bgra });
                    s.broadcast_lock_input = lock_in;
                    s.broadcast_last = Some(Instant::now());
                    drop(s);
                    ui::refresh();
                }
            } else {
                thread::sleep(Duration::from_millis(12));
            }
        });
    });
}

pub fn start(_initial_cfg: AgentConfig) {
    thread::spawn(move || loop {
        // Luôn đọc lại agent.json mới nhất ở mỗi vòng kết nối (nếu giáo viên vừa sửa IP / Mã phòng từ khay hệ thống là nhận ngay)
        let cfg = AgentConfig::load();
        let mut connected_once = false;

        // Bước 1: Thử IP máy chủ được cấu hình thủ công trước (nếu có). Nếu sai hoặc máy chủ đổi IP DHCP -> TỰ ĐỘNG chuyển sang dò tìm LAN!
        if !cfg.server.trim().is_empty() {
            let s = cfg.server.trim();
            let addr_str = if s.contains(':') {
                s.to_string()
            } else {
                format!("{s}:{}", cfg.tcp_port)
            };
            if let Some(addr) = addr_str.to_socket_addrs().ok().and_then(|mut a| a.next()) {
                match session(&cfg, addr) {
                    Ok(()) => {
                        connected_once = true;
                        state::log("Mất kết nối với máy giáo viên.");
                    }
                    Err(e) => {
                        let msg = format!("IP cố định {addr} không phản hồi ({e}) — đang tự động dò tìm máy chủ trong LAN...");
                        st().last_error = msg.clone();
                        state::log(&msg);
                    }
                }
                on_disconnected();
            }
        }

        // Bước 2: Thử lại IP máy chủ từng kết nối thành công gần nhất (vào thẳng bằng TCP Unicast trong <1.5s, không tạo kết nối thăm dò rác)
        if !connected_once && !cfg.last_teacher_ip.trim().is_empty() {
            let last_s = format!("{}:{}", cfg.last_teacher_ip.trim(), cfg.tcp_port);
            if let Ok(addr) = last_s.parse::<SocketAddr>() {
                for attempt in 0..2 {
                    match session(&cfg, addr) {
                        Ok(()) => {
                            connected_once = true;
                            state::log("Mất kết nối với máy giáo viên — sẽ kết nối lại nhanh.");
                            on_disconnected();
                            break;
                        }
                        Err(e) => {
                            st().last_error = format!("Kết nối {addr}: {e}");
                            on_disconnected();
                            if attempt == 0 {
                                thread::sleep(Duration::from_millis(900));
                            }
                        }
                    }
                }
            }
        }

        // Bước 3: Dò tìm máy chủ đa phương thức (UDP Broadcast + UDP Unicast toàn dải 254 IP + Quét cổng TCP 8686 toàn dải LAN)
        if !connected_once {
            if let Some(addr) = wait_for_beacon(&cfg) {
                match session(&cfg, addr) {
                    Ok(()) => state::log("Mất kết nối với máy giáo viên."),
                    Err(e) => {
                        let msg = format!("Kết nối {addr} thất bại: {e}");
                        st().last_error = msg.clone();
                        state::log(&msg);
                    }
                }
                on_disconnected();
            }
        }

        thread::sleep(Duration::from_millis(1200));
    });
}

fn on_disconnected() {
    ui::close_active_game_ui();
    *OUTBOX.lock().unwrap_or_else(|e| e.into_inner()) = None;
    {
        let mut s = st();
        s.connected = false;
        s.disconnected_at = Some(Instant::now());
        s.broadcast = None;
        s.broadcast_last = None;
        s.stream = None;
        s.cam_stream = None;
    }
    ui::refresh();
}

/// Tìm tất cả địa chỉ IPv4 thực tế trên các card mạng đang hoạt động của máy trạm (bỏ qua 127.x và 169.254.x).
fn detect_local_ipv4_list() -> Vec<std::net::Ipv4Addr> {
    let mut out: Vec<std::net::Ipv4Addr> = Vec::new();
    let mut push_ip = |ip: std::net::Ipv4Addr| {
        let oct = ip.octets();
        if oct[0] != 127 && !(oct[0] == 169 && oct[1] == 254) && oct[0] != 0 && !out.contains(&ip) {
            out.push(ip);
        }
    };

    for probe_dst in ["8.8.8.8:80", "192.168.1.1:80", "192.168.0.1:80", "10.0.0.1:80", "172.16.0.1:80"] {
        if let Ok(s) = UdpSocket::bind("0.0.0.0:0") {
            if s.connect(probe_dst).is_ok() {
                if let Ok(SocketAddr::V4(v4)) = s.local_addr() {
                    push_ip(*v4.ip());
                }
            }
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Ok(o) = std::process::Command::new("ipconfig")
            .creation_flags(0x0800_0000)
            .output()
        {
            let txt = String::from_utf8_lossy(&o.stdout);
            for line in txt.lines() {
                if line.contains("IPv4") || line.contains("IP Address") {
                    if let Some(rhs) = line.split(':').next_back() {
                        let cand = rhs.trim().trim_end_matches("(Preferred)").trim();
                        if let Ok(ip) = cand.parse::<std::net::Ipv4Addr>() {
                            push_ip(ip);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Tự động tìm máy giáo viên qua 4 lớp xuyên mọi loại Switch / Tường lửa Public / Router phụ:
/// 1) Kiểm tra nhanh localhost (127.0.0.1) nếu chạy trên cùng máy
/// 2) Phát gói thăm dò UDP Unicast trực tiếp tới toàn bộ 254 địa chỉ IP trong dải mạng + Directed Broadcast trên TỪNG card mạng (xuyên hoàn toàn tường lửa chiều vào trên máy học sinh!)
/// 3) Nghe gói UDP Beacon từ máy giáo viên trên cổng `udp_port`
/// 4) Quét nhanh cổng TCP `tcp_port` (8686) song song trên toàn dải `/24` nếu mạng phòng máy chặn hoàn toàn giao thức UDP!
fn wait_for_beacon(cfg: &AgentConfig) -> Option<SocketAddr> {
    let tag = qlpm_common::room_tag(&cfg.room_key);
    let local_ips = detect_local_ipv4_list();

    // 1. Gửi thăm dò UDP chủ động (Broadcast + Directed Subnet Broadcast + Unicast 1..=254 xuyên Switch chặn Broadcast)
    let mut bind_targets: Vec<std::net::Ipv4Addr> = local_ips.clone();
    if bind_targets.is_empty() {
        bind_targets.push(std::net::Ipv4Addr::UNSPECIFIED);
    }

    for bind_ip in &bind_targets {
        if let Ok(probe) = UdpSocket::bind((*bind_ip, 0)) {
            let _ = probe.set_broadcast(true);
            let _ = probe.set_read_timeout(Some(Duration::from_millis(450)));
            let rp1 = cfg.udp_port.saturating_add(1);
            let _ = probe.send_to(b"QLPM_PROBE", ("127.0.0.1", rp1));
            let _ = probe.send_to(b"QLPM_PROBE", ("255.255.255.255", rp1));

            if !bind_ip.is_unspecified() {
                let o = bind_ip.octets();
                // Directed broadcast (VD: 192.168.1.255)
                let _ = probe.send_to(b"QLPM_PROBE", (std::net::Ipv4Addr::new(o[0], o[1], o[2], 255), rp1));
                // Unicast trực tiếp tới cả 254 IP trong dải mạng (chỉ mất ~2ms, mở lỗ NAT/Firewall chiều về!)
                for host in 1u8..=254 {
                    if host != o[3] {
                        let _ = probe.send_to(b"QLPM_PROBE", (std::net::Ipv4Addr::new(o[0], o[1], o[2], host), rp1));
                    }
                }
            }

            let mut buf = [0u8; 2048];
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_millis(550) {
                if let Ok((n, src)) = probe.recv_from(&mut buf) {
                    if let Ok(b) = serde_json::from_slice::<Beacon>(&buf[..n]) {
                        if b.magic == "QLPM" {
                            if b.room_tag == tag {
                                return Some(SocketAddr::new(src.ip(), b.port));
                            } else {
                                st().last_error = format!(
                                    "Tìm thấy máy chủ {} (Phòng '{}') nhưng KHÁC MÃ PHÒNG! Đang cài: '{}'",
                                    src.ip(),
                                    b.room_name,
                                    cfg.room_key
                                );
                            }
                        }
                    }
                } else {
                    break;
                }
            }
        }
    }

    // 2. Lắng nghe thụ động gói Beacon từ máy giáo viên trên cổng udp_port
    if let Ok(sock) = UdpSocket::bind(("0.0.0.0", cfg.udp_port)) {
        let _ = sock.set_read_timeout(Some(Duration::from_millis(600)));
        let mut buf = [0u8; 2048];
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1400) {
            if let Ok((n, src)) = sock.recv_from(&mut buf) {
                if let Ok(b) = serde_json::from_slice::<Beacon>(&buf[..n]) {
                    if b.magic == "QLPM" {
                        if b.room_tag == tag {
                            return Some(SocketAddr::new(src.ip(), b.port));
                        } else {
                            st().last_error = format!(
                                "Tìm thấy máy chủ {} (Phòng '{}') nhưng KHÁC MÃ PHÒNG! Đang cài: '{}'",
                                src.ip(),
                                b.room_name,
                                cfg.room_key
                            );
                        }
                    }
                }
            }
        }
    }

    // 3. Quét trực tiếp cổng TCP máy chủ (8686) trên toàn dải /24 (dành cho mạng chặn sạch giao thức UDP hoặc khác VLAN/Router phụ)
    if let Some(found) = scan_tcp_subnet_for_teacher(&local_ips, cfg.tcp_port) {
        return Some(found);
    }

    None
}

fn scan_tcp_subnet_for_teacher(local_ips: &[std::net::Ipv4Addr], tcp_port: u16) -> Option<SocketAddr> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    let mut prefixes: Vec<[u8; 3]> = Vec::new();
    for ip in local_ips {
        let o = ip.octets();
        // Bỏ qua các dải ảo phổ biến của VirtualBox (192.168.56.x) để ưu tiên mạng LAN thật
        if !(o[0] == 192 && o[1] == 168 && o[2] == 56) && !prefixes.contains(&[o[0], o[1], o[2]]) {
            prefixes.push([o[0], o[1], o[2]]);
        }
    }
    // Nếu máy học sinh cắm qua bộ phát phụ (VD 192.168.0.x) nối ra lớp mạng chính 192.168.1.x của trường, quét kèm 192.168.1.x & 192.168.0.x
    for common in [[192, 168, 1], [192, 168, 0]] {
        if !prefixes.is_empty() && !prefixes.contains(&common) && prefixes.len() < 3 {
            prefixes.push(common);
        }
    }
    if prefixes.is_empty() {
        return None;
    }

    let mut candidates: Vec<SocketAddr> = Vec::with_capacity(prefixes.len() * 254);
    for pref in &prefixes {
        for host in 1u8..=254 {
            let ip = std::net::Ipv4Addr::new(pref[0], pref[1], pref[2], host);
            if !local_ips.contains(&ip) {
                candidates.push(SocketAddr::new(std::net::IpAddr::V4(ip), tcp_port));
            }
        }
    }

    let idx_shared = Arc::new(Mutex::new(0usize));
    let stop_flag = Arc::new(AtomicBool::new(false));
    let found_addr: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));
    let list_arc = Arc::new(candidates);

    let mut handles = Vec::with_capacity(24);
    for _ in 0..24 {
        let idx_c = Arc::clone(&idx_shared);
        let stop_c = Arc::clone(&stop_flag);
        let found_c = Arc::clone(&found_addr);
        let list_c = Arc::clone(&list_arc);
        handles.push(thread::spawn(move || loop {
            if stop_c.load(Ordering::Relaxed) {
                return;
            }
            let cur = {
                let mut g = idx_c.lock().unwrap_or_else(|e| e.into_inner());
                if *g >= list_c.len() {
                    return;
                }
                let v = *g;
                *g += 1;
                v
            };
            let target = list_c[cur];
            if TcpStream::connect_timeout(&target, Duration::from_millis(140)).is_ok() {
                if !stop_c.swap(true, Ordering::Relaxed) {
                    *found_c.lock().unwrap_or_else(|e| e.into_inner()) = Some(target);
                }
                return;
            }
        }));
    }
    for h in handles {
        let _ = h.join();
    }
    let res = *found_addr.lock().unwrap_or_else(|e| e.into_inner());
    res
}

fn collect_info(local_ip: String) -> AgentInfo {
    let hostname = sysinfo::System::host_name().unwrap_or_else(|| std::env::var("COMPUTERNAME").unwrap_or_default());
    let mac = mac_address::get_mac_address().ok().flatten().map(|m| m.to_string()).unwrap_or_default();
    let mac_clean = mac.replace([':', '-'], "").to_uppercase();
    // Phòng máy Ghost/Bootrom thường trùng tên máy hoặc trùng card mạng ảo (VirtualBox 0A0027, VMware 005056...)
    let is_virtual_or_empty = mac_clean.is_empty()
        || mac_clean.starts_with("0A0027")
        || mac_clean.starts_with("005056")
        || mac_clean.starts_with("000569")
        || mac_clean.starts_with("00155D");
    let machine_id = if is_virtual_or_empty && !local_ip.is_empty() && local_ip != "127.0.0.1" {
        format!("{}-{}-{}", hostname.to_uppercase(), mac_clean, local_ip.replace('.', "-"))
    } else {
        format!("{}-{}", hostname.to_uppercase(), mac_clean)
    };
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();
    let cpu = sys.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default();
    let (sw, sh) = qlpm_common::capture::screen_size();
    AgentInfo {
        version: qlpm_common::VERSION.into(),
        machine_id,
        hostname,
        user: std::env::var("USERNAME").unwrap_or_default(),
        ip: local_ip,
        mac,
        os: sysinfo::System::long_os_version().unwrap_or_else(|| "Windows".into()),
        cpu,
        ram_gb: ((sys.total_memory() as f64) / 1024.0 / 1024.0 / 1024.0).round() as u32,
        screen_w: sw,
        screen_h: sh,
        // Không quét phần cứng Camera trong bước bắt tay TCP để tránh trễ kết nối trên máy bàn không có Webcam
        cameras: Vec::new(),
        proto_rev: qlpm_common::PROTO_REV,
    }
}

fn session(cfg: &AgentConfig, addr: SocketAddr) -> std::io::Result<()> {
    let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(4))?;
    stream.set_nodelay(true)?;
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let local_ip = stream.local_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    let mut w = stream.try_clone()?;
    let mut r = BufReader::with_capacity(256 * 1024, stream.try_clone()?);

    // 1) Hello
    let my_nonce = qlpm_common::make_nonce();
    write_frame(&mut w, &ToTeacher::Hello { info: collect_info(local_ip), nonce: my_nonce.clone() }, &[])?;
    // 2) Challenge: kiểm tra máy giáo viên thật sự biết mã phòng
    let (msg, _) = read_frame::<_, ToAgent>(&mut r)?;
    let ToAgent::Challenge { nonce, proof, room_name } = msg else {
        return Err(std::io::Error::other("bắt tay sai giao thức"));
    };
    if proof != qlpm_common::teacher_proof(&cfg.room_key, &my_nonce) {
        return Err(std::io::Error::other("máy giáo viên không đúng mã phòng"));
    }
    write_frame(&mut w, &ToTeacher::Auth { proof: qlpm_common::agent_proof(&cfg.room_key, &nonce) }, &[])?;
    // 3) Welcome
    let (msg, _) = read_frame::<_, ToAgent>(&mut r)?;
    let ToAgent::Welcome { thumb_interval_ms, station_name, student_name } = msg else {
        return Err(std::io::Error::other("bị từ chối xác thực"));
    };

    // Sau khi bắt tay thành công: đặt timeout đọc rộng (60s/nhịp, cho phép 1 nhịp gia hạn = 120s tổng) để nhận tệp lớn mượt mà
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));

    // Kênh gửi (luồng ghi tự gửi nhịp sống Pong mỗi 10s + đóng socket ngay nếu lỗi ghi để tự nối lại tức thì)
    let (ctrl_tx, ctrl_rx) = mpsc::channel::<(ToTeacher, Vec<u8>)>();
    let (img_tx, img_rx) = mpsc::sync_channel::<(ToTeacher, Vec<u8>)>(3);
    *OUTBOX.lock().unwrap_or_else(|e| e.into_inner()) = Some(Outbox { ctrl: ctrl_tx, img: img_tx });
    let writer = thread::spawn(move || {
        let mut last_tx = Instant::now();
        loop {
            // ưu tiên gói điều khiển
            loop {
                match ctrl_rx.try_recv() {
                    Ok((m, b)) => {
                        if write_frame(&mut w, &m, &b).is_err() {
                            let _ = w.shutdown(std::net::Shutdown::Both);
                            return;
                        }
                        last_tx = Instant::now();
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            match img_rx.recv_timeout(Duration::from_millis(25)) {
                Ok((m, b)) => {
                    if write_frame(&mut w, &m, &b).is_err() {
                        let _ = w.shutdown(std::net::Shutdown::Both);
                        return;
                    }
                    last_tx = Instant::now();
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            // Nhịp sống chủ động mỗi 10s để máy chủ luôn biết máy trạm còn sống ngay cả khi luồng Status bận
            if last_tx.elapsed() >= Duration::from_secs(10) {
                if write_frame(&mut w, &ToTeacher::Pong, &[]).is_err() {
                    let _ = w.shutdown(std::net::Shutdown::Both);
                    return;
                }
                last_tx = Instant::now();
            }
        }
    });

    {
        let mut s = st();
        s.connected = true;
        s.teacher_addr = addr.to_string();
        s.room_name = room_name;
        s.thumb_interval_ms = thumb_interval_ms.clamp(500, 60_000);
        s.station_name = station_name;
        s.student_name = student_name;
        s.last_error.clear();
        s.disconnected_at = None;
    }
    // Lưu lại địa chỉ IP máy giáo viên vừa xác thực thành công để lần khởi động sau vào thẳng qua TCP (<5ms)
    let found_ip = addr.ip().to_string();
    if found_ip != "127.0.0.1" && cfg.last_teacher_ip != found_ip {
        let mut updated = cfg.clone();
        updated.last_teacher_ip = found_ip;
        let _ = updated.save();
    }
    state::log(&format!("Đã kết nối máy giáo viên {addr}"));
    ui::refresh();

    // Quét danh sách thiết bị Camera bất đồng bộ trên luồng phụ sau khi đã bắt tay thành công
    thread::spawn(|| {
        let cams = crate::webcam::list_cameras();
        state::send(ToTeacher::CameraList { cameras: cams }, Vec::new());
    });

    // Vòng nhận lệnh (bỏ qua an toàn nếu gặp lệnh mới chưa hỗ trợ; cho phép 1 nhịp gia hạn khi chớp mạng)
    let mut idle_timeouts = 0u8;
    let result = loop {
        match qlpm_common::proto::read_frame_tolerant::<_, ToAgent>(&mut r) {
            Ok((Some(msg), bin)) => {
                idle_timeouts = 0;
                handle(msg, bin);
            }
            Ok((None, _)) => {
                idle_timeouts = 0;
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) && idle_timeouts < 1 =>
            {
                idle_timeouts += 1;
                if !state::send(ToTeacher::Pong, Vec::new()) {
                    break e;
                }
            }
            Err(e) => break e,
        }
    };
    {
        let mut s = st();
        s.stream = None;
        s.cam_stream = None;
    }
    let _ = stream.shutdown(std::net::Shutdown::Both);
    *OUTBOX.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = writer.join();
    if result.kind() == std::io::ErrorKind::UnexpectedEof {
        Ok(())
    } else {
        Err(result)
    }
}

fn handle(msg: ToAgent, bin: Vec<u8>) {
    match msg {
        ToAgent::Ping => {
            state::send(ToTeacher::Pong, Vec::new());
        }
        ToAgent::Challenge { .. } | ToAgent::Welcome { .. } => {}
        ToAgent::Lock { on, message } => {
            {
                let mut s = st();
                s.locked = on;
                s.lock_message = message;
            }
            ui::refresh();
        }
        ToAgent::Blank { on } => {
            st().blanked = on;
            ui::refresh();
        }
        ToAgent::InputLock { on } => {
            st().input_locked = on;
            ui::refresh();
        }
        ToAgent::Message { title, text, big } => {
            if big {
                st().big_text = Some((text, Instant::now() + Duration::from_secs(10)));
                ui::refresh();
            } else {
                ui::message_box(if title.is_empty() { "Thông báo từ giáo viên".into() } else { title }, text);
            }
        }
        ToAgent::Chat { text } => ui::message_box("Tin nhắn từ giáo viên".into(), text),
        ToAgent::SetIdentity { station_name, student_name } => {
            let mut s = st();
            s.station_name = station_name;
            s.student_name = student_name;
            drop(s);
            ui::refresh();
        }
        ToAgent::Thumbnail { interval_ms } => st().thumb_interval_ms = interval_ms.clamp(500, 60_000),
        ToAgent::StreamStart { max_w, quality, fps } => st().stream = Some((max_w.clamp(320, 3840), quality, fps.clamp(1, 20))),
        ToAgent::StreamStop => st().stream = None,
        ToAgent::CamStart { cam_idx, max_w, quality, fps } => {
            st().cam_stream = Some((cam_idx, max_w.clamp(160, 1920), quality.clamp(20, 90), fps.clamp(1, 20)));
        }
        ToAgent::CamStop => st().cam_stream = None,
        ToAgent::BroadcastFrame { lock_input } => {
            enqueue_broadcast_frame(bin, lock_input);
        }
        ToAgent::BroadcastStop => {
            let mut s = st();
            s.broadcast = None;
            s.broadcast_last = None;
            drop(s);
            ui::refresh();
        }
        ToAgent::Input { kind, x, y, button, delta, vk, down, text } => actions::inject_input(&kind, x, y, button, delta, vk, down, &text),
        ToAgent::QuizQuestion { question_idx, text, options, time_limit_s } => {
            ui::show_quiz_dialog(question_idx, text, options, time_limit_s);
        }
        ToAgent::QuizEnd | ToAgent::GameStop => {
            ui::close_active_game_ui();
        }
        ToAgent::GameStart { mode, title, player_label, questions } => {
            ui::show_interactive_game(mode, title, player_label, questions);
        }
        ToAgent::ExamState { active, title, remaining_s } => {
            let mut s = st();
            if active && remaining_s > 0 {
                s.exam = Some((title, Instant::now() + Duration::from_secs(remaining_s as u64)));
            } else {
                s.exam = None;
            }
            drop(s);
            ui::refresh();
        }
        other => {
            // Các lệnh có thể tốn thời gian chạy ở luồng riêng
            thread::spawn(move || actions::run_command(other, bin));
        }
    }
}
