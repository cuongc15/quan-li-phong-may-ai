#![allow(dead_code)]
//! Máy chủ mạng LAN thực sự cho Máy Giáo Viên:
//! - Lắng nghe kết nối TCP (mặc định 8686) từ các máy trạm `MayTram.exe`
//! - Xác thực 2 chiều theo `room_key` (SHA-256 challenge-response)
//! - Phát gói tin khám phá UDP định kỳ (45454) để máy trạm tự động tìm thấy
//! - Truyền hình ảnh màn hình giáo viên, điều khiển từ xa, gửi/thu bài, chạy lệnh hệ thống.

use qlpm_common::proto::{
    read_frame, read_frame_tolerant, write_frame, AgentInfo, AgentStatus, Beacon, DirEntry, ProcInfo, ToAgent, ToTeacher,
};
use std::collections::HashMap;
use std::io::BufReader;
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct ServerLiveConfig {
    pub room_key: String,
    pub room_name: String,
    pub tcp_port: u16,
    pub udp_port: u16,
    pub thumb_interval_ms: u64,
    pub broadcasting: bool,
    pub broadcast_lock_input: bool,
    pub broadcast_max_w: u32,
    pub broadcast_quality: u8,
    /// Nếu Some(station_id), phát màn hình của máy học sinh đó tới các máy còn lại ("Chiếu bài bạn").
    pub broadcast_student_id: Option<String>,
    /// machine_id -> (tên máy, tên học sinh)
    pub identities: HashMap<String, (String, String)>,
    /// Dải mạng phụ cần quét thêm (VD: "192.168.0, 192.168.2")
    pub extra_subnets: String,
}

struct ClientQueues {
    ctrl: Sender<(ToAgent, Arc<Vec<u8>>)>,
    frame: SyncSender<(ToAgent, Vec<u8>)>,
    generation: u64,
    shutdown_stream: Option<TcpStream>,
}

#[derive(Debug)]
pub enum ServerEvent {
    Connected {
        station_id: String,
        info: AgentInfo,
    },
    Disconnected {
        station_id: String,
    },
    AuthRejected {
        ip: String,
        hostname: String,
    },
    Status {
        station_id: String,
        status: AgentStatus,
    },
    Thumb {
        station_id: String,
        w: u32,
        h: u32,
        jpeg: Vec<u8>,
    },
    RemoteFrame {
        station_id: String,
        w: u32,
        h: u32,
        jpeg: Vec<u8>,
    },
    CamFrame {
        station_id: String,
        w: u32,
        h: u32,
        jpeg: Vec<u8>,
    },
    CameraList {
        station_id: String,
        cameras: Vec<String>,
    },
    CameraError {
        station_id: String,
        error: String,
    },
    Processes {
        station_id: String,
        list: Vec<ProcInfo>,
    },
    Installed {
        station_id: String,
        list: Vec<(String, String)>,
    },
    InstallProgress {
        station_id: String,
        app_name: String,
        state: String,
        done: bool,
        ok: bool,
        detail: String,
    },
    FileSaved {
        station_id: String,
        filename: String,
        saved_path: PathBuf,
        size_kb: u32,
        source: String,
    },
    CollectDone {
        station_id: String,
        count: u32,
        total_bytes: u64,
    },
    DirList {
        station_id: String,
        subpath: String,
        entries: Vec<DirEntry>,
    },
    ExecResult {
        station_id: String,
        id: u64,
        output: String,
    },
    RaiseHand {
        station_id: String,
        on: bool,
    },
    Chat {
        station_id: String,
        text: String,
    },
    QuizAnswer {
        station_id: String,
        question_idx: usize,
        option_idx: usize,
        elapsed_s: f32,
    },
    GameProgress {
        station_id: String,
        mode: String,
        gate_passed: u32,
        total_gates: u32,
        wrong_attempts: u32,
        elapsed_s: f32,
        finished: bool,
    },
    Log {
        station_id: String,
        ok: bool,
        text: String,
    },
}

pub struct LanHandle {
    pub local_ip: String,
    pub listening: bool,
    pub status: String,
    pub events: Receiver<ServerEvent>,
    pub cfg: Arc<RwLock<ServerLiveConfig>>,
    clients: Arc<Mutex<HashMap<String, ClientQueues>>>,
}

impl LanHandle {
    /// Gửi lệnh tới 1 máy trạm cụ thể. Trả `true` nếu máy đang kết nối thật.
    pub fn send_to(&self, station_id: &str, msg: ToAgent, bin: Vec<u8>) -> bool {
        let shared = Arc::new(bin);
        let map = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(q) = map.get(station_id) {
            q.ctrl.send((msg, shared)).is_ok()
        } else {
            false
        }
    }

    /// Gửi lệnh tới danh sách máy trạm (chia sẻ chung bộ đệm Arc không nhân bản RAM).
    /// Với các gói nhị phân lớn (>= 512 KB, VD nâng cấp MayTram hoặc cài phần mềm cho 24-40 máy),
    /// tự động rải theo từng đợt 4 máy / 280ms trên luồng phụ để không làm nghẽn Switch 100Mbps hoặc hết thời gian chờ TCP.
    pub fn send_many(&self, station_ids: &[String], msg: ToAgent, bin: &[u8]) -> usize {
        let shared = Arc::new(bin.to_vec());
        if bin.len() >= 512 * 1024 && station_ids.len() > 3 {
            let clients_arc = Arc::clone(&self.clients);
            let ids_owned: Vec<String> = station_ids.to_vec();
            let (chunk_sz, delay_ms) = if bin.len() >= 5 * 1024 * 1024 {
                (3usize, 900u64)
            } else {
                (4usize, 450u64)
            };
            let count_now = {
                let map = self.clients.lock().unwrap_or_else(|e| e.into_inner());
                ids_owned.iter().filter(|id| map.contains_key(*id)).count()
            };
            thread::spawn(move || {
                for chunk in ids_owned.chunks(chunk_sz) {
                    {
                        let map = clients_arc.lock().unwrap_or_else(|e| e.into_inner());
                        for id in chunk {
                            if let Some(q) = map.get(id) {
                                let _ = q.ctrl.send((msg.clone(), Arc::clone(&shared)));
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(delay_ms));
                }
            });
            return count_now;
        }

        let map = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        let mut sent = 0;
        for id in station_ids {
            if let Some(q) = map.get(id) {
                if q.ctrl.send((msg.clone(), Arc::clone(&shared))).is_ok() {
                    sent += 1;
                }
            }
        }
        sent
    }

    /// Gửi lệnh tới toàn bộ máy trạm đang kết nối.
    pub fn send_all(&self, msg: ToAgent, bin: &[u8]) -> usize {
        let shared = Arc::new(bin.to_vec());
        let map = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        let mut sent = 0;
        for q in map.values() {
            if q.ctrl.send((msg.clone(), Arc::clone(&shared))).is_ok() {
                sent += 1;
            }
        }
        sent
    }

    pub fn connected_count(&self) -> usize {
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

/// Thư mục gốc lưu dữ liệu bài nộp trên máy giáo viên.
pub fn submissions_root() -> PathBuf {
    let base = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    let docs = PathBuf::from(&base).join("Documents");
    let root = if docs.exists() {
        docs.join("QuanLiPhongMay").join("BaiNop")
    } else {
        PathBuf::from(base).join("QuanLiPhongMay_BaiNop")
    };
    let _ = std::fs::create_dir_all(&root);
    root
}

/// Thư mục cấu hình & sao lưu của máy giáo viên.
pub fn app_data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    let dir = PathBuf::from(base).join("QuanLiPhongMay");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Xác định tất cả địa chỉ IPv4 đang hoạt động trên các card mạng LAN/Wi-Fi của máy giáo viên.
pub fn detect_all_local_ipv4s() -> Vec<std::net::Ipv4Addr> {
    let mut out: Vec<std::net::Ipv4Addr> = Vec::new();
    let mut push_ip = |ip: std::net::Ipv4Addr| {
        let oct = ip.octets();
        if oct[0] != 127 && !(oct[0] == 169 && oct[1] == 254) && oct[0] != 0 && !out.contains(&ip) {
            out.push(ip);
        }
    };

    for dst in ["8.8.8.8:80", "192.168.1.1:80", "192.168.0.1:80", "10.0.0.1:80", "172.16.0.1:80"] {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect(dst).is_ok() {
                if let Ok(std::net::SocketAddr::V4(v4)) = sock.local_addr() {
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

/// Xác định địa chỉ IPv4 mạng LAN chính của máy giáo viên.
pub fn detect_local_ip() -> String {
    if let Some(first) = detect_all_local_ipv4s().into_iter().find(|ip| {
        let o = ip.octets();
        // Ưu tiên card mạng LAN thật hơn card ảo VirtualBox 192.168.56.x
        !(o[0] == 192 && o[1] == 168 && o[2] == 56)
    }) {
        return first.to_string();
    }
    if let Some(any) = detect_all_local_ipv4s().into_iter().next() {
        return any.to_string();
    }
    "127.0.0.1".to_string()
}

fn safe_rel_path(rel: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for c in Path::new(&rel.replace('/', "\\")).components() {
        if let Component::Normal(seg) = c {
            let clean: String = seg
                .to_string_lossy()
                .chars()
                .map(|ch| if r#"\/:*?"<>|"#.contains(ch) { '_' } else { ch })
                .collect();
            if !clean.is_empty() {
                out.push(clean);
            }
        }
    }
    if out.as_os_str().is_empty() {
        out.push("bai_nop.dat");
    }
    out
}

pub fn date_folder_str() -> String {
    // Tính ngày YYYY-MM-DD từ UNIX_EPOCH (UTC+7)
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() + 7 * 3600)
        .unwrap_or(0);
    let days = (secs / 86400) as i64;
    // Thuật toán Howard Hinnant chuyển số ngày sang năm-tháng-ngày
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn now_hm_str() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() + 7 * 3600)
        .unwrap_or(0);
    let rem = secs % 86400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    format!("{h:02}:{m:02}")
}

pub fn now_hms_str() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() + 7 * 3600)
        .unwrap_or(0);
    let rem = secs % 86400;
    let h = rem / 3600;
    let m = (rem % 3600) / 60;
    let s = rem % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

pub fn now_datetime_str() -> String {
    format!("{} {}", date_folder_str(), now_hm_str())
}

/// Khởi chạy máy chủ TCP 8686 + phát tín hiệu UDP 45454 + luồng phát màn hình.
pub fn start_lan_services(
    tcp_port: u16,
    udp_port: u16,
    room_key: String,
    room_name: String,
    identities: HashMap<String, (String, String)>,
    egui_ctx: egui::Context,
) -> LanHandle {
    let local_ip = detect_local_ip();
    let (ev_tx, ev_rx) = mpsc::channel::<ServerEvent>();
    let cfg = Arc::new(RwLock::new(ServerLiveConfig {
        room_key,
        room_name,
        tcp_port,
        udp_port,
        thumb_interval_ms: 2000,
        broadcasting: false,
        broadcast_lock_input: true,
        broadcast_max_w: 1366,
        broadcast_quality: 60,
        broadcast_student_id: None,
        identities,
        extra_subnets: String::new(),
    }));
    let clients: Arc<Mutex<HashMap<String, ClientQueues>>> = Arc::new(Mutex::new(HashMap::new()));
    let ip_by_raw_id: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));

    // 1. TCP Server lắng nghe máy trạm thật (tự động chọn cổng kế tiếp 8687..8696 nếu 8686 đang bận)
    let mut bound: Option<(TcpListener, u16)> = None;
    for cand in tcp_port..=tcp_port.saturating_add(10) {
        if let Ok(l) = TcpListener::bind(("0.0.0.0", cand)) {
            bound = Some((l, cand));
            break;
        }
    }
    let mut actual_tcp_port = tcp_port;
    let tcp_ok = match bound {
        Some((listener, chosen_port)) => {
            actual_tcp_port = chosen_port;
            if let Ok(mut c) = cfg.write() {
                c.tcp_port = chosen_port;
            }
            let cfg_c = Arc::clone(&cfg);
            let clients_c = Arc::clone(&clients);
            let raw_map_c = Arc::clone(&ip_by_raw_id);
            let ev_c = ev_tx.clone();
            let ctx_c = egui_ctx.clone();
            thread::spawn(move || {
                let mut gen_counter = 1u64;
                for incoming in listener.incoming() {
                    if let Ok(stream) = incoming {
                        let gen_id = gen_counter;
                        gen_counter = gen_counter.wrapping_add(1);
                        let cfg_s = Arc::clone(&cfg_c);
                        let clients_s = Arc::clone(&clients_c);
                        let raw_map_s = Arc::clone(&raw_map_c);
                        let ev_s = ev_c.clone();
                        let ctx_s = ctx_c.clone();
                        thread::spawn(move || {
                            handle_agent_connection(stream, gen_id, cfg_s, clients_s, raw_map_s, ev_s, ctx_s);
                        });
                    }
                }
            });
            true
        }
        None => false,
    };

    // 2. Luồng phản hồi tức thì (UDP udp_port+1..+5) + phát Beacon định kỳ (UDP udp_port)
    if tcp_ok {
        let cfg_r = Arc::clone(&cfg);
        let ip_r = local_ip.clone();
        let mut bound_resp = None;
        for rp in udp_port.saturating_add(1)..=udp_port.saturating_add(5) {
            if let Ok(s) = UdpSocket::bind(("0.0.0.0", rp)) {
                bound_resp = Some(s);
                break;
            }
        }
        if let Some(resp_sock) = bound_resp {
            thread::spawn(move || {
                let mut buf = [0u8; 512];
                while let Ok((n, src)) = resp_sock.recv_from(&mut buf) {
                    if buf[..n].starts_with(b"QLPM") {
                        let c = cfg_r.read().unwrap_or_else(|e| e.into_inner());
                        let beacon = Beacon {
                            magic: "QLPM".into(),
                            room_tag: qlpm_common::room_tag(&c.room_key),
                            room_name: c.room_name.clone(),
                            ip: ip_r.clone(),
                            port: c.tcp_port,
                        };
                        if let Ok(bytes) = serde_json::to_vec(&beacon) {
                            let _ = resp_sock.send_to(&bytes, src);
                        }
                    }
                }
            });
        }

        let cfg_b = Arc::clone(&cfg);
        let ip_b = local_ip.clone();
        thread::spawn(move || {
            let mut tick = 0u32;
            loop {
                {
                    let (rk, rn, tp, up, extra) = {
                        let c = cfg_b.read().unwrap_or_else(|e| e.into_inner());
                        (
                            c.room_key.clone(),
                            c.room_name.clone(),
                            c.tcp_port,
                            c.udp_port,
                            c.extra_subnets.clone(),
                        )
                    };
                    broadcast_beacon_once(&rk, &rn, &ip_b, tp, up);
                    // Mỗi ~6 giây tự động rải gói Unicast gọi trực tiếp toàn bộ 254 IP để đánh thức cả các máy bị Switch chặn Broadcast!
                    if tick % 3 == 0 {
                        sweep_unicast_beacon_subnets(&rk, &rn, &ip_b, tp, up, &extra);
                    }
                }
                tick = tick.wrapping_add(1);
                thread::sleep(Duration::from_millis(2000));
            }
        });

        // 3. Luồng chụp & phát màn hình giáo viên (hoặc điều phối chiếu bài học sinh)
        let cfg_cast = Arc::clone(&cfg);
        let clients_cast = Arc::clone(&clients);
        thread::spawn(move || {
            let mut was_broadcasting = false;
            let mut prev_student_src: Option<String> = None;
            loop {
                let (on, lock_in, max_w, qual, stu_src) = {
                    let c = cfg_cast.read().unwrap_or_else(|e| e.into_inner());
                    (
                        c.broadcasting,
                        c.broadcast_lock_input,
                        c.broadcast_max_w,
                        c.broadcast_quality,
                        c.broadcast_student_id.clone(),
                    )
                };
                if on {
                    was_broadcasting = true;
                    if stu_src != prev_student_src {
                        let empty = Arc::new(Vec::new());
                        let map = clients_cast.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(old_id) = prev_student_src.take() {
                            if let Some(q) = map.get(&old_id) {
                                let _ = q.ctrl.send((ToAgent::StreamStop, Arc::clone(&empty)));
                            }
                        }
                        if let Some(new_id) = &stu_src {
                            if let Some(q) = map.get(new_id) {
                                let _ = q.ctrl.send((
                                    ToAgent::StreamStart {
                                        max_w,
                                        quality: qual,
                                        fps: 8,
                                    },
                                    Arc::clone(&empty),
                                ));
                                let _ = q.ctrl.send((ToAgent::BroadcastStop, Arc::clone(&empty)));
                                let _ = q.ctrl.send((ToAgent::InputLock { on: false }, Arc::clone(&empty)));
                            }
                        }
                        prev_student_src = stu_src.clone();
                    }

                    if stu_src.is_none() {
                        let has_clients = !clients_cast.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
                        if has_clients {
                            if let Some((_w, _h, jpg)) = qlpm_common::capture::capture_primary(max_w, qual, true) {
                                let map = clients_cast.lock().unwrap_or_else(|e| e.into_inner());
                                for q in map.values() {
                                    let _ = q.frame.try_send((
                                        ToAgent::BroadcastFrame { lock_input: lock_in },
                                        jpg.clone(),
                                    ));
                                }
                            }
                        }
                        thread::sleep(Duration::from_millis(125));
                    } else {
                        thread::sleep(Duration::from_millis(200));
                    }
                } else {
                    if was_broadcasting {
                        was_broadcasting = false;
                        let empty = Arc::new(Vec::new());
                        let map = clients_cast.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(old_id) = prev_student_src.take() {
                            if let Some(q) = map.get(&old_id) {
                                let _ = q.ctrl.send((ToAgent::StreamStop, Arc::clone(&empty)));
                            }
                        }
                        for q in map.values() {
                            let _ = q.ctrl.send((ToAgent::BroadcastStop, Arc::clone(&empty)));
                        }
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            }
        });
    }

    let status = if tcp_ok {
        format!("LAN :{actual_tcp_port}")
    } else {
        format!("Cổng {tcp_port} đang bận")
    };

    LanHandle {
        local_ip,
        listening: tcp_ok,
        status,
        events: ev_rx,
        cfg,
        clients,
    }
}

fn handle_agent_connection(
    stream: TcpStream,
    gen_id: u64,
    cfg: Arc<RwLock<ServerLiveConfig>>,
    clients: Arc<Mutex<HashMap<String, ClientQueues>>>,
    ip_by_raw_id: Arc<Mutex<HashMap<String, String>>>,
    ev_tx: Sender<ServerEvent>,
    ctx: egui::Context,
) {
    let peer_ip = stream.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let Ok(mut w) = stream.try_clone() else { return };
    let Ok(r_raw) = stream.try_clone() else { return };
    let shutdown_handle = stream.try_clone().ok();
    let mut r = BufReader::with_capacity(256 * 1024, r_raw);

    // Bước 1: Đọc Hello từ máy trạm
    let Ok((ToTeacher::Hello { mut info, nonce: agent_nonce }, _)) = read_frame::<_, ToTeacher>(&mut r) else {
        return;
    };
    if !peer_ip.is_empty() && peer_ip != "127.0.0.1" {
        info.ip = peer_ip;
    }

    // Chống trùng machine_id khi phòng máy cài bằng bản Ghost / Bootrom (chỉ tách đuôi -ip- nếu ĐANG có 2 máy cùng online đồng thời)
    let raw_id = info.machine_id.trim().to_string();
    let station_id = if raw_id.is_empty() {
        format!("pc-{}", info.ip.replace('.', "-"))
    } else if !info.ip.is_empty() && info.ip != "127.0.0.1" {
        let raw_active = clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(&raw_id);
        let mut rmap = ip_by_raw_id.lock().unwrap_or_else(|e| e.into_inner());
        match rmap.get(&raw_id) {
            None => {
                rmap.insert(raw_id.clone(), info.ip.clone());
                raw_id
            }
            Some(first_ip) if first_ip == &info.ip => raw_id,
            Some(_) if !raw_active => {
                // Cùng 1 máy trạm vừa đổi sang IP mới (VD: chuyển sang IP tĩnh) -> cập nhật IP và giữ nguyên station_id gốc
                rmap.insert(raw_id.clone(), info.ip.clone());
                raw_id
            }
            Some(_) => format!("{}-ip-{}", raw_id, info.ip.replace('.', "-")),
        }
    } else {
        raw_id
    };
    info.machine_id = station_id.clone();

    let (room_key, room_name, thumb_ms, st_name, stu_name) = {
        let c = cfg.read().unwrap_or_else(|e| e.into_inner());
        let (sn, stn) = c
            .identities
            .get(&info.machine_id)
            .cloned()
            .unwrap_or_else(|| (info.hostname.clone(), info.user.clone()));
        (c.room_key.clone(), c.room_name.clone(), c.thumb_interval_ms, sn, stn)
    };

    // Bước 2: Gửi Challenge + bằng chứng máy giáo viên
    let teacher_nonce = qlpm_common::make_nonce();
    let proof = qlpm_common::teacher_proof(&room_key, &agent_nonce);
    if write_frame(
        &mut w,
        &ToAgent::Challenge {
            nonce: teacher_nonce.clone(),
            proof,
            room_name,
        },
        &[],
    )
    .is_err()
    {
        return;
    }

    // Bước 3: Kiểm tra bằng chứng máy trạm
    let Ok((ToTeacher::Auth { proof: agent_proof }, _)) = read_frame::<_, ToTeacher>(&mut r) else {
        return;
    };
    if agent_proof != qlpm_common::agent_proof(&room_key, &teacher_nonce) {
        let _ = ev_tx.send(ServerEvent::AuthRejected {
            ip: info.ip,
            hostname: info.hostname,
        });
        ctx.request_repaint();
        return;
    }

    // Bước 4: Gửi Welcome
    if write_frame(
        &mut w,
        &ToAgent::Welcome {
            thumb_interval_ms: thumb_ms,
            station_name: st_name.clone(),
            student_name: stu_name,
        },
        &[],
    )
    .is_err()
    {
        return;
    }

    // Mở luồng ghi riêng cho máy trạm này + heartbeat Ping mỗi 4s
    // Nếu cùng station_id vừa mở kết nối mới, đóng ngay socket cũ để tránh 2 phiên song song đá nhau!
    let (ctrl_tx, ctrl_rx) = mpsc::channel::<(ToAgent, Arc<Vec<u8>>)>();
    let (frame_tx, frame_rx) = mpsc::sync_channel::<(ToAgent, Vec<u8>)>(2);
    {
        let mut map = clients.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(old) = map.insert(
            station_id.clone(),
            ClientQueues {
                ctrl: ctrl_tx.clone(),
                frame: frame_tx,
                generation: gen_id,
                shutdown_stream: shutdown_handle,
            },
        ) {
            if let Some(old_sock) = old.shutdown_stream {
                let _ = old_sock.shutdown(std::net::Shutdown::Both);
            }
        }
    }

    let _ = ev_tx.send(ServerEvent::Connected {
        station_id: station_id.clone(),
        info: info.clone(),
    });
    ctx.request_repaint();

    // Yêu cầu danh sách tiến trình ban đầu
    let _ = ctrl_tx.send((ToAgent::ListProcesses, Arc::new(Vec::new())));

    let writer = thread::spawn(move || {
        let mut last_ping = std::time::Instant::now();
        loop {
            loop {
                match ctrl_rx.try_recv() {
                    Ok((m, b)) => {
                        let large = b.len() >= 256 * 1024;
                        if large {
                            // Nới rộng write_timeout (60–240s theo dung lượng tệp) để gửi tệp lớn tới 32–40 máy không bị ngắt TCP giữa chừng
                            let extra_s = ((b.len() as u64) / (256 * 1024)).clamp(60, 240);
                            let _ = w.set_write_timeout(Some(Duration::from_secs(extra_s)));
                        }
                        let wr = write_frame(&mut w, &m, b.as_slice());
                        if large {
                            let _ = w.set_write_timeout(Some(Duration::from_secs(15)));
                        }
                        if wr.is_err() {
                            let _ = w.shutdown(std::net::Shutdown::Both);
                            return;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return,
                }
            }
            match frame_rx.recv_timeout(Duration::from_millis(30)) {
                Ok((m, b)) => {
                    if write_frame(&mut w, &m, &b).is_err() {
                        let _ = w.shutdown(std::net::Shutdown::Both);
                        return;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if last_ping.elapsed() >= Duration::from_secs(4) {
                last_ping = std::time::Instant::now();
                if write_frame(&mut w, &ToAgent::Ping, &[]).is_err() {
                    let _ = w.shutdown(std::net::Shutdown::Both);
                    return;
                }
            }
        }
    });

    // Vòng đọc dữ liệu từ máy trạm (bỏ qua an toàn gói tin lạ; cho phép 1 lần gia hạn khi chớp mạng -> tổng 60s)
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let mut idle_timeouts = 0u8;
    loop {
        let (maybe_msg, bin) = match read_frame_tolerant::<_, ToTeacher>(&mut r) {
            Ok(v) => {
                idle_timeouts = 0;
                v
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) && idle_timeouts < 1 =>
            {
                idle_timeouts += 1;
                if ctrl_tx.send((ToAgent::Ping, Arc::new(Vec::new()))).is_err() {
                    break;
                }
                continue;
            }
            Err(_) => break,
        };
        let Some(msg) = maybe_msg else {
            continue;
        };
        let mut repaint = true;
        match msg {
            ToTeacher::Pong | ToTeacher::Hello { .. } | ToTeacher::Auth { .. } => {
                repaint = false;
            }
            ToTeacher::Status { status } => {
                let _ = ev_tx.send(ServerEvent::Status {
                    station_id: station_id.clone(),
                    status,
                });
            }
            ToTeacher::Thumb { w, h } => {
                let _ = ev_tx.send(ServerEvent::Thumb {
                    station_id: station_id.clone(),
                    w,
                    h,
                    jpeg: bin,
                });
            }
            ToTeacher::Frame { w, h } => {
                // Nếu máy này đang được chọn làm nguồn "Chiếu bài bạn", chuyển tiếp khung hình sang các máy còn lại
                let (relay, lock_in) = {
                    let c = cfg.read().unwrap_or_else(|e| e.into_inner());
                    (
                        c.broadcasting && c.broadcast_student_id.as_deref() == Some(station_id.as_str()),
                        c.broadcast_lock_input,
                    )
                };
                if relay {
                    let map = clients.lock().unwrap_or_else(|e| e.into_inner());
                    for (other_id, q) in map.iter() {
                        if other_id != &station_id {
                            let _ = q.frame.try_send((
                                ToAgent::BroadcastFrame { lock_input: lock_in },
                                bin.clone(),
                            ));
                        }
                    }
                }
                let _ = ev_tx.send(ServerEvent::RemoteFrame {
                    station_id: station_id.clone(),
                    w,
                    h,
                    jpeg: bin,
                });
            }
            ToTeacher::CamFrame { w, h } => {
                let _ = ev_tx.send(ServerEvent::CamFrame {
                    station_id: station_id.clone(),
                    w,
                    h,
                    jpeg: bin,
                });
            }
            ToTeacher::CameraList { cameras } => {
                let _ = ev_tx.send(ServerEvent::CameraList {
                    station_id: station_id.clone(),
                    cameras,
                });
            }
            ToTeacher::CameraError { error } => {
                let _ = ev_tx.send(ServerEvent::CameraError {
                    station_id: station_id.clone(),
                    error,
                });
            }
            ToTeacher::Processes { list } => {
                let _ = ev_tx.send(ServerEvent::Processes {
                    station_id: station_id.clone(),
                    list,
                });
            }
            ToTeacher::Installed { list } => {
                let _ = ev_tx.send(ServerEvent::Installed {
                    station_id: station_id.clone(),
                    list,
                });
            }
            ToTeacher::FileData { rel_path, source } => {
                let folder_label = cfg
                    .read()
                    .unwrap_or_else(|e| e.into_inner())
                    .identities
                    .get(&station_id)
                    .map(|(n, _)| n.clone())
                    .unwrap_or_else(|| info.hostname.clone());
                let clean_station: String = folder_label
                    .chars()
                    .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
                    .collect();
                let target_dir = if source == "fetch" {
                    submissions_root().join("TaiVe").join(&clean_station)
                } else {
                    submissions_root().join(date_folder_str()).join(&clean_station)
                };
                let rel = safe_rel_path(&rel_path);
                let full = target_dir.join(&rel);
                if let Some(p) = full.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                if std::fs::write(&full, &bin).is_ok() {
                    let size_kb = ((bin.len() + 1023) / 1024).max(1) as u32;
                    let _ = ev_tx.send(ServerEvent::FileSaved {
                        station_id: station_id.clone(),
                        filename: rel.to_string_lossy().to_string(),
                        saved_path: full,
                        size_kb,
                        source,
                    });
                }
            }
            ToTeacher::CollectDone { count, total_bytes } => {
                let _ = ev_tx.send(ServerEvent::CollectDone {
                    station_id: station_id.clone(),
                    count,
                    total_bytes,
                });
            }
            ToTeacher::DirList { subpath, entries } => {
                let _ = ev_tx.send(ServerEvent::DirList {
                    station_id: station_id.clone(),
                    subpath,
                    entries,
                });
            }
            ToTeacher::ExecResult { id, output } => {
                let _ = ev_tx.send(ServerEvent::ExecResult {
                    station_id: station_id.clone(),
                    id,
                    output,
                });
            }
            ToTeacher::RaiseHand { on } => {
                let _ = ev_tx.send(ServerEvent::RaiseHand {
                    station_id: station_id.clone(),
                    on,
                });
            }
            ToTeacher::Chat { text } => {
                let _ = ev_tx.send(ServerEvent::Chat {
                    station_id: station_id.clone(),
                    text,
                });
            }
            ToTeacher::QuizAnswer {
                question_idx,
                option_idx,
                elapsed_s,
            } => {
                let _ = ev_tx.send(ServerEvent::QuizAnswer {
                    station_id: station_id.clone(),
                    question_idx,
                    option_idx,
                    elapsed_s,
                });
            }
            ToTeacher::GameProgress {
                mode,
                gate_passed,
                total_gates,
                wrong_attempts,
                elapsed_s,
                finished,
            } => {
                let _ = ev_tx.send(ServerEvent::GameProgress {
                    station_id: station_id.clone(),
                    mode,
                    gate_passed,
                    total_gates,
                    wrong_attempts,
                    elapsed_s,
                    finished,
                });
            }
            ToTeacher::InstallProgress {
                app_name,
                state,
                done,
                ok,
                detail,
            } => {
                let _ = ev_tx.send(ServerEvent::InstallProgress {
                    station_id: station_id.clone(),
                    app_name,
                    state,
                    done,
                    ok,
                    detail,
                });
            }
            ToTeacher::Log { ok, text } => {
                let _ = ev_tx.send(ServerEvent::Log {
                    station_id: station_id.clone(),
                    ok,
                    text,
                });
            }
        }
        if repaint {
            ctx.request_repaint();
        }
    }

    let _ = stream.shutdown(std::net::Shutdown::Both);
    {
        let mut map = clients.lock().unwrap_or_else(|e| e.into_inner());
        if map.get(&station_id).map(|q| q.generation == gen_id).unwrap_or(false) {
            map.remove(&station_id);
            let _ = ev_tx.send(ServerEvent::Disconnected { station_id });
            ctx.request_repaint();
        }
    }
    let _ = writer.join();
}

/// Gửi gói Wake-on-LAN thật (6x 0xFF + 16x MAC) qua UDP cổng 7 & 9.
pub fn send_wol_packet(mac_str: &str) -> Result<(), String> {
    let bytes: Vec<u8> = mac_str
        .split(|c| c == ':' || c == '-')
        .filter_map(|p| u8::from_str_radix(p, 16).ok())
        .collect();
    if bytes.len() != 6 {
        return Err(format!("Địa chỉ MAC không hợp lệ: {mac_str}"));
    }
    let mut packet = Vec::with_capacity(102);
    packet.extend_from_slice(&[0xFF; 6]);
    for _ in 0..16 {
        packet.extend_from_slice(&bytes);
    }
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    sock.set_broadcast(true).map_err(|e| e.to_string())?;
    let _ = sock.send_to(&packet, "255.255.255.255:7");
    sock.send_to(&packet, "255.255.255.255:9")
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn broadcast_beacon_once(room_key: &str, room_name: &str, local_ip: &str, tcp_port: u16, udp_port: u16) {
    let ifaces = detect_all_local_ipv4s();
    if ifaces.is_empty() {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            let _ = sock.set_broadcast(true);
            let beacon = Beacon {
                magic: "QLPM".into(),
                room_tag: qlpm_common::room_tag(room_key),
                room_name: room_name.into(),
                ip: local_ip.into(),
                port: tcp_port,
            };
            if let Ok(bytes) = serde_json::to_vec(&beacon) {
                let _ = sock.send_to(&bytes, ("255.255.255.255", udp_port));
                let _ = sock.send_to(&bytes, ("127.0.0.1", udp_port));
            }
        }
        return;
    }

    // Phát trên TỪNG card mạng LAN/Wi-Fi thực tế của máy chủ (kèm cả Directed Subnet Broadcast VD: 192.168.1.255)
    for iface_ip in ifaces {
        if let Ok(sock) = UdpSocket::bind((iface_ip, 0)) {
            let _ = sock.set_broadcast(true);
            let beacon = Beacon {
                magic: "QLPM".into(),
                room_tag: qlpm_common::room_tag(room_key),
                room_name: room_name.into(),
                ip: iface_ip.to_string(),
                port: tcp_port,
            };
            if let Ok(bytes) = serde_json::to_vec(&beacon) {
                let o = iface_ip.octets();
                let directed = std::net::Ipv4Addr::new(o[0], o[1], o[2], 255);
                let _ = sock.send_to(&bytes, (directed, udp_port));
                let _ = sock.send_to(&bytes, ("255.255.255.255", udp_port));
                let _ = sock.send_to(&bytes, ("127.0.0.1", udp_port));
            }
        }
    }
}

fn parse_subnet_prefixes(extra_subnets: &str, ifaces: &[std::net::Ipv4Addr]) -> Vec<([u8; 3], std::net::Ipv4Addr)> {
    let mut prefixes: Vec<([u8; 3], std::net::Ipv4Addr)> = Vec::new();
    let default_src = ifaces
        .first()
        .copied()
        .unwrap_or(std::net::Ipv4Addr::UNSPECIFIED);

    for &ip in ifaces {
        let o = ip.octets();
        if !(o[0] == 192 && o[1] == 168 && o[2] == 56)
            && !prefixes.iter().any(|(p, _)| *p == [o[0], o[1], o[2]])
        {
            prefixes.push(([o[0], o[1], o[2]], ip));
        }
    }

    for token in extra_subnets.split([',', ';', '\n', ' ']) {
        let clean = token.trim().trim_end_matches("/24").trim_end_matches(".0").trim_end_matches(".*");
        if clean.is_empty() {
            continue;
        }
        let nums: Vec<u8> = clean.split('.').filter_map(|s| s.trim().parse::<u8>().ok()).collect();
        if nums.len() >= 3 {
            let p = [nums[0], nums[1], nums[2]];
            if !prefixes.iter().any(|(existing, _)| *existing == p) {
                prefixes.push((p, default_src));
            }
        }
    }
    prefixes
}

/// Rải trực tiếp gói UDP Unicast tới toàn bộ 254 địa chỉ IP của từng dải mạng (xuyên hoàn toàn Switch chặn Broadcast!).
pub fn sweep_unicast_beacon_subnets(
    room_key: &str,
    room_name: &str,
    local_ip: &str,
    tcp_port: u16,
    udp_port: u16,
    extra_subnets: &str,
) -> usize {
    let ifaces = detect_all_local_ipv4s();
    let prefixes = parse_subnet_prefixes(extra_subnets, &ifaces);
    let mut count_subnets = 0usize;

    for (pref, src_ip) in prefixes {
        let bind_addr = if src_ip.is_unspecified() {
            ("0.0.0.0", 0)
        } else {
            // Bind trên 0.0.0.0:0 để định tuyến sang được cả dải mạng phụ khác lớp IP (cross-subnet / router phụ)
            ("0.0.0.0", 0)
        };
        if let Ok(sock) = UdpSocket::bind(bind_addr) {
            let adv_ip = if !src_ip.is_unspecified() {
                src_ip.to_string()
            } else {
                local_ip.to_string()
            };
            let beacon = Beacon {
                magic: "QLPM".into(),
                room_tag: qlpm_common::room_tag(room_key),
                room_name: room_name.into(),
                ip: adv_ip,
                port: tcp_port,
            };
            if let Ok(bytes) = serde_json::to_vec(&beacon) {
                for host in 1u8..=254 {
                    let dst = std::net::Ipv4Addr::new(pref[0], pref[1], pref[2], host);
                    if dst != src_ip {
                        let _ = sock.send_to(&bytes, (dst, udp_port));
                    }
                }
                count_subnets += 1;
            }
        }
    }
    count_subnets
}

/// Phát ngay 3 đợt khám phá (gồm cả Broadcast đa card mạng + Unicast toàn bộ 254 IP) khi giáo viên bấm "Làm mới".
pub fn send_discovery_burst(
    room_key: String,
    room_name: String,
    tcp_port: u16,
    udp_port: u16,
    local_ip: String,
    extra_subnets: String,
) {
    thread::spawn(move || {
        sweep_unicast_beacon_subnets(&room_key, &room_name, &local_ip, tcp_port, udp_port, &extra_subnets);
        for _ in 0..3 {
            broadcast_beacon_once(&room_key, &room_name, &local_ip, tcp_port, udp_port);
            thread::sleep(Duration::from_millis(250));
        }
    });
}

/// Mở thông hoàn toàn Tường lửa Windows trên Máy chủ Giáo viên (cả 3 chế độ Domain, Private, Public) với quyền Quản trị viên.
pub fn open_teacher_firewall_elevated() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let exe_path = std::env::current_exe()
            .map(|p| p.to_string_lossy().replace('\'', "''"))
            .unwrap_or_default();
        let inner_cmd = format!(
            "netsh advfirewall firewall delete rule name=\"QLPM May giao vien TCP 8686\" >nul 2>&1 & \
             netsh advfirewall firewall delete rule name=\"QLPM Kham pha LAN UDP 45454\" >nul 2>&1 & \
             netsh advfirewall firewall add rule name=\"QLPM May giao vien TCP 8686\" dir=in action=allow profile=any protocol=TCP localport=8686-8696 & \
             netsh advfirewall firewall add rule name=\"QLPM Kham pha LAN UDP 45454\" dir=in action=allow profile=any protocol=UDP localport=45454-45460 & \
             netsh advfirewall firewall add rule name=\"QLPM May giao vien App\" dir=in action=allow profile=any program=\"{exe_path}\""
        );
        let ps = format!(
            "Start-Process -FilePath 'cmd.exe' -ArgumentList '/c {inner_cmd}' -Verb RunAs -WindowStyle Hidden -Wait"
        );
        return std::process::Command::new("powershell")
            .creation_flags(0x0800_0000)
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    }
    #[cfg(not(windows))]
    {
        false
    }
}
