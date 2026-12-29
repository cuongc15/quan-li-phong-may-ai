//! Máy chủ Web Phòng thi AI nội bộ (LAN HTTP Server, cổng mặc định 8688) tích hợp trực tiếp trong QuanLiPhongMay.exe.
//! - Phục vụ giao diện web "Giáo viên thời đại AI" hoàn toàn từ RAM (không cần Internet, không cần đăng nhập Google).
//! - Lưu trữ đề thi, bài nộp và hồ sơ cục bộ tại `%LOCALAPPDATA%\QuanLiPhongMay\GiaoVien\phong_thi_ai\`.
//! - Chia sẻ dữ liệu thời gian thực trực tiếp với giao diện Máy chủ Giáo viên.

use crate::model::QuizSet;
use crate::persistence;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

const EXAM_INDEX_HTML: &[u8] = include_bytes!("../assets/exam_web/index.html");
const EXAM_APP_JS: &[u8] = include_bytes!("../assets/exam_web/app.js");
const EXAM_APP_CSS: &[u8] = include_bytes!("../assets/exam_web/app.css");

const MAX_BODY_BYTES: usize = 32 * 1024 * 1024; // 32 MB cho đề có nhúng ảnh

#[derive(Clone, Debug)]
pub struct LanExamSummary {
    pub id: String,
    pub title: String,
    pub access_code: String,
    pub subject: String,
    pub grade: String,
    pub duration_min: u32,
    pub question_count: usize,
    pub submission_count: usize,
}

#[derive(Clone, Debug)]
pub struct LanSubmissionSummary {
    pub id: String,
    pub exam_id: String,
    pub student_name: String,
    pub student_class: String,
    pub computer_number: String,
    pub score: f64,
    pub mc_score: f64,
    pub essay_score: f64,
    pub violations: u32,
    pub submitted_at: String,
}

struct LanExamStore {
    data_dir: PathBuf,
    version: u64,
    exams: Vec<Value>,
    submissions: Vec<Value>,
    users: Vec<Value>,
    launch_tokens: std::collections::HashMap<String, String>,
    token_seq: u64,
}

impl LanExamStore {
    fn load() -> Self {
        let data_dir = persistence::data_root().join("phong_thi_ai");
        let _ = std::fs::create_dir_all(&data_dir);
        let exams = Self::read_json_vec(&data_dir.join("exams.json"));
        let submissions = Self::read_json_vec(&data_dir.join("submissions.json"));
        let users = Self::read_json_vec(&data_dir.join("users.json"));
        Self {
            data_dir,
            version: 1,
            exams,
            submissions,
            users,
            launch_tokens: std::collections::HashMap::new(),
            token_seq: 1,
        }
    }

    fn read_json_vec(path: &PathBuf) -> Vec<Value> {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<Value>>(&s).ok())
            .unwrap_or_default()
    }

    fn write_json_vec(path: &PathBuf, list: &[Value]) {
        if let Ok(txt) = serde_json::to_string_pretty(list) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, txt).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }

    fn save_exams(&mut self) {
        self.version = self.version.saturating_add(1);
        Self::write_json_vec(&self.data_dir.join("exams.json"), &self.exams);
    }

    fn save_submissions(&mut self) {
        self.version = self.version.saturating_add(1);
        Self::write_json_vec(&self.data_dir.join("submissions.json"), &self.submissions);
    }

    fn save_users(&mut self) {
        self.version = self.version.saturating_add(1);
        Self::write_json_vec(&self.data_dir.join("users.json"), &self.users);
    }
}

#[derive(Clone)]
pub struct ExamServerHandle {
    pub port: u16,
    pub listening: bool,
    store: Arc<RwLock<LanExamStore>>,
}

impl ExamServerHandle {
    pub fn exam_summaries(&self) -> Vec<LanExamSummary> {
        let st = self.store.read().unwrap_or_else(|e| e.into_inner());
        st.exams
            .iter()
            .map(|e| {
                let id = e.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let sub_cnt = st
                    .submissions
                    .iter()
                    .filter(|s| s.get("examId").and_then(|v| v.as_str()) == Some(id.as_str()))
                    .count();
                LanExamSummary {
                    id,
                    title: e
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Đề kiểm tra chưa đặt tên")
                        .to_string(),
                    access_code: e
                        .get("accessCode")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    subject: e.get("subject").and_then(|v| v.as_str()).unwrap_or("Tin học").to_string(),
                    grade: e.get("grade").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    duration_min: e.get("durationMinutes").and_then(|v| v.as_u64()).unwrap_or(15) as u32,
                    question_count: e
                        .get("questions")
                        .and_then(|v| v.as_array())
                        .map(|a| a.len())
                        .unwrap_or(0),
                    submission_count: sub_cnt,
                }
            })
            .collect()
    }

    pub fn submission_summaries(&self, exam_id: Option<&str>) -> Vec<LanSubmissionSummary> {
        let st = self.store.read().unwrap_or_else(|e| e.into_inner());
        st.submissions
            .iter()
            .filter(|s| {
                exam_id
                    .map(|eid| s.get("examId").and_then(|v| v.as_str()) == Some(eid))
                    .unwrap_or(true)
            })
            .map(|s| LanSubmissionSummary {
                id: s.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                exam_id: s.get("examId").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                student_name: s.get("studentName").and_then(|v| v.as_str()).unwrap_or("Học sinh").to_string(),
                student_class: s.get("studentClass").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                computer_number: s
                    .get("computerNumber")
                    .and_then(|v| v.as_str())
                    .or_else(|| s.get("studentId").and_then(|v| v.as_str()))
                    .unwrap_or("")
                    .to_string(),
                score: s.get("score").and_then(|v| v.as_f64()).unwrap_or(0.0),
                mc_score: s.get("multipleChoiceScore").and_then(|v| v.as_f64()).unwrap_or(0.0),
                essay_score: s.get("essayScore").and_then(|v| v.as_f64()).unwrap_or(0.0),
                violations: s.get("violationsCount").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                submitted_at: s.get("submittedAt").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            })
            .collect()
    }

    /// Chuyển đổi nhanh 1 bộ QuizSet từ Ngân hàng câu hỏi của QuanLiPhongMay sang đề thi LAN (trả về mã phòng).
    pub fn import_quiz_set(&self, qz: &QuizSet, teacher_name: &str, duration_min: u32) -> String {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1000);
        let code = format!("PM{:04}", (ts % 9000) + 1000);
        let exam_id = format!("exam_lan_{ts}");
        let n = qz.questions.len().max(1);
        let pts_each = ((10.0 / n as f64) * 100.0).round() / 100.0;
        let letters = ["A", "B", "C", "D"];
        let questions: Vec<Value> = qz
            .questions
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let corr = letters.get(q.correct).copied().unwrap_or("A");
                json!({
                    "id": format!("q_{}_{}", ts, i + 1),
                    "order": i + 1,
                    "type": "multiple_choice",
                    "text": q.text,
                    "options": [
                        { "id": "A", "text": q.options[0] },
                        { "id": "B", "text": q.options[1] },
                        { "id": "C", "text": q.options[2] },
                        { "id": "D", "text": q.options[3] }
                    ],
                    "correctOptionId": corr,
                    "explanation": "",
                    "points": pts_each
                })
            })
            .collect();

        let exam_val = json!({
            "id": exam_id,
            "title": qz.title,
            "description": format!("Chuyển từ Ngân hàng câu hỏi Quản lí phòng máy AI ({} · {} · {}).", qz.subject, qz.grade, qz.lesson),
            "subject": if qz.subject.is_empty() { "Tin học" } else { &qz.subject },
            "grade": if qz.grade.is_empty() { "Lớp 6" } else { &qz.grade },
            "durationMinutes": duration_min.max(5),
            "totalPoints": 10,
            "multipleChoicePoints": 10,
            "essayPoints": 0,
            "teacherName": teacher_name,
            "accessCode": code,
            "status": "published",
            "targetClass": qz.grade,
            "createdAt": crate::lan::now_datetime_str(),
            "settings": {
                "shuffleQuestions": true,
                "shuffleOptions": true,
                "showResultImmediately": true,
                "showAnswers": true,
                "requireFullName": true,
                "requireClass": true,
                "requireStudentId": false,
                "antiCheatProctoring": true,
                "maxTabSwitchWarnings": 3,
                "allowedAttempts": 1
            },
            "questions": questions
        });

        let mut st = self.store.write().unwrap_or_else(|e| e.into_inner());
        st.exams.insert(0, exam_val);
        st.save_exams();
        code
    }

    pub fn delete_exam(&self, exam_id: &str) {
        let mut st = self.store.write().unwrap_or_else(|e| e.into_inner());
        st.exams.retain(|e| e.get("id").and_then(|v| v.as_str()) != Some(exam_id));
        st.submissions
            .retain(|s| s.get("examId").and_then(|v| v.as_str()) != Some(exam_id));
        st.save_exams();
        st.save_submissions();
    }

    /// Tạo đường dẫn ngắn gọn `/go/<token>` (không chứa `&` hay `%`) để gửi an toàn qua mọi phiên bản MayTram.exe,
    /// trình duyệt học sinh mở lên sẽ tự động chuyển hướng HTTP 302 kèm đầy đủ Tên học sinh, Lớp, Số máy & Mã đề.
    pub fn make_launch_url(
        &self,
        host_ip: &str,
        code: Option<&str>,
        station: &str,
        student: &str,
        class_name: &str,
        period: &str,
    ) -> String {
        let mut qs = String::from("/?guest=1");
        if let Some(c) = code {
            if !c.trim().is_empty() {
                qs.push_str("&code=");
                qs.push_str(&percent_encode(c.trim()));
            }
        }
        if !station.trim().is_empty() {
            qs.push_str("&station=");
            qs.push_str(&percent_encode(station.trim()));
        }
        if !student.trim().is_empty() {
            qs.push_str("&student=");
            qs.push_str(&percent_encode(student.trim()));
        }
        if !class_name.trim().is_empty() {
            qs.push_str("&class=");
            qs.push_str(&percent_encode(class_name.trim()));
        }
        if !period.trim().is_empty() {
            qs.push_str("&period=");
            qs.push_str(&percent_encode(period.trim()));
        }
        let mut st = self.store.write().unwrap_or_else(|e| e.into_inner());
        let seq = st.token_seq;
        st.token_seq = st.token_seq.saturating_add(1);
        if st.launch_tokens.len() > 2000 {
            st.launch_tokens.clear();
        }
        let tok = format!("s{seq}");
        st.launch_tokens.insert(tok.clone(), qs);
        format!("http://{}:{}/go/{}", host_ip, self.port, tok)
    }

    pub fn teacher_url(&self, tab: &str, teacher_name: &str, school: &str) -> String {
        format!(
            "http://127.0.0.1:{}/?role=teacher&tab={}&teacher={}&school={}",
            self.port,
            percent_encode(tab),
            percent_encode(teacher_name),
            percent_encode(school)
        )
    }
}

/// Khởi chạy máy chủ HTTP phòng thi LAN trên cổng `preferred_port` (mặc định 8688, nằm trong dải tường lửa 8686-8696).
pub fn start_exam_server(preferred_port: u16) -> ExamServerHandle {
    let store = Arc::new(RwLock::new(LanExamStore::load()));
    let mut bound: Option<(TcpListener, u16)> = None;
    for offset in 0..8u16 {
        let p = preferred_port.saturating_add(offset);
        if let Ok(listener) = TcpListener::bind(("0.0.0.0", p)) {
            bound = Some((listener, p));
            break;
        }
    }

    let (port, listening) = if let Some((listener, p)) = bound {
        let store_bg = Arc::clone(&store);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let st = Arc::clone(&store_bg);
                thread::spawn(move || handle_http_client(stream, p, st));
            }
        });
        (p, true)
    } else {
        (preferred_port, false)
    };

    ExamServerHandle {
        port,
        listening,
        store,
    }
}

/// Mã hóa chuỗi UTF-8 cho tham số URL (?student=...&class=...&station=...).
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn send_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8], cache_control: &str) {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Cache-Control: {cache_control}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn send_json(stream: &mut TcpStream, status: &str, val: &Value) {
    let body = serde_json::to_vec(val).unwrap_or_else(|_| b"{}".to_vec());
    send_response(stream, status, "application/json; charset=utf-8", &body, "no-store");
}

fn handle_http_client(mut stream: TcpStream, port: u16, store: Arc<RwLock<LanExamStore>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(12)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let Ok(r_clone) = stream.try_clone() else { return };
    let mut reader = BufReader::new(r_clone);

    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = req_line.trim().split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let raw_target = parts[1];
    let path = raw_target.split('?').next().unwrap_or("/");

    let mut content_len: usize = 0;
    loop {
        let mut hline = String::new();
        let n = reader.read_line(&mut hline).unwrap_or(0);
        if n == 0 || hline == "\r\n" || hline == "\n" {
            break;
        }
        if let Some((k, v)) = hline.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_len = v.trim().parse::<usize>().unwrap_or(0);
            }
        }
    }

    if method == "OPTIONS" {
        send_response(&mut stream, "204 No Content", "text/plain", &[], "no-store");
        return;
    }

    let body = if content_len > 0 && content_len <= MAX_BODY_BYTES {
        let mut buf = vec![0u8; content_len];
        if reader.read_exact(&mut buf).is_err() {
            return;
        }
        buf
    } else if content_len > MAX_BODY_BYTES {
        send_json(&mut stream, "413 Payload Too Large", &json!({ "error": "Payload quá lớn (>32MB)" }));
        return;
    } else {
        Vec::new()
    };

    // 0. Short launch redirect (/go/<token> -> HTTP 302 /?guest=1&code=...&station=...&student=...)
    if method == "GET" {
        if let Some(tok) = path.strip_prefix("/go/") {
            let target = store
                .read()
                .ok()
                .and_then(|s| s.launch_tokens.get(tok).cloned())
                .unwrap_or_else(|| "/?guest=1".to_string());
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: {target}\r\nCache-Control: no-store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
            return;
        }
    }

    // 1. Static Frontend Assets
    if method == "GET" && path == "/assets/app.js" {
        send_response(
            &mut stream,
            "200 OK",
            "application/javascript; charset=utf-8",
            EXAM_APP_JS,
            "public, max-age=3600",
        );
        return;
    }
    if method == "GET" && path == "/assets/app.css" {
        send_response(
            &mut stream,
            "200 OK",
            "text/css; charset=utf-8",
            EXAM_APP_CSS,
            "public, max-age=3600",
        );
        return;
    }

    // 2. LAN Exam REST API
    if path == "/api/lan/ping" && method == "GET" {
        let ver = store.read().map(|s| s.version).unwrap_or(1);
        send_json(
            &mut stream,
            "200 OK",
            &json!({ "ok": true, "mode": "lan", "port": port, "version": ver, "app_version": qlpm_common::VERSION }),
        );
        return;
    }

    if path == "/api/lan/version" && method == "GET" {
        let ver = store.read().map(|s| s.version).unwrap_or(1);
        send_json(&mut stream, "200 OK", &json!({ "version": ver }));
        return;
    }

    if path == "/api/lan/exams" {
        match method {
            "GET" => {
                let list = store.read().map(|s| s.exams.clone()).unwrap_or_default();
                send_json(&mut stream, "200 OK", &Value::Array(list));
            }
            "POST" => {
                if let Ok(exam) = serde_json::from_slice::<Value>(&body) {
                    let id = exam.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let mut st = store.write().unwrap_or_else(|e| e.into_inner());
                    if !id.is_empty() {
                        if let Some(pos) = st
                            .exams
                            .iter()
                            .position(|e| e.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
                        {
                            st.exams[pos] = exam;
                        } else {
                            st.exams.insert(0, exam);
                        }
                        st.save_exams();
                    }
                    send_json(&mut stream, "200 OK", &json!({ "ok": true }));
                } else {
                    send_json(&mut stream, "400 Bad Request", &json!({ "error": "JSON đề thi không hợp lệ" }));
                }
            }
            "DELETE" => {
                let mut st = store.write().unwrap_or_else(|e| e.into_inner());
                let cnt = st.exams.len();
                st.exams.clear();
                st.save_exams();
                send_json(&mut stream, "200 OK", &json!({ "ok": true, "deleted": cnt }));
            }
            _ => send_json(&mut stream, "405 Method Not Allowed", &json!({ "error": "Method not allowed" })),
        }
        return;
    }

    if let Some(raw_id) = path.strip_prefix("/api/lan/exams/") {
        if method == "DELETE" {
            let id = percent_decode(raw_id);
            let mut st = store.write().unwrap_or_else(|e| e.into_inner());
            st.exams.retain(|e| e.get("id").and_then(|v| v.as_str()) != Some(id.as_str()));
            st.save_exams();
            send_json(&mut stream, "200 OK", &json!({ "ok": true }));
            return;
        }
    }

    if path == "/api/lan/submissions" {
        match method {
            "GET" => {
                let list = store.read().map(|s| s.submissions.clone()).unwrap_or_default();
                send_json(&mut stream, "200 OK", &Value::Array(list));
            }
            "POST" => {
                if let Ok(sub) = serde_json::from_slice::<Value>(&body) {
                    let id = sub.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let mut st = store.write().unwrap_or_else(|e| e.into_inner());
                    if !id.is_empty() {
                        if let Some(pos) = st
                            .submissions
                            .iter()
                            .position(|s| s.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
                        {
                            st.submissions[pos] = sub;
                        } else {
                            st.submissions.insert(0, sub);
                        }
                        st.save_submissions();
                    }
                    send_json(&mut stream, "200 OK", &json!({ "ok": true }));
                } else {
                    send_json(&mut stream, "400 Bad Request", &json!({ "error": "JSON bài nộp không hợp lệ" }));
                }
            }
            "DELETE" => {
                let mut st = store.write().unwrap_or_else(|e| e.into_inner());
                let cnt = st.submissions.len();
                st.submissions.clear();
                st.save_submissions();
                send_json(&mut stream, "200 OK", &json!({ "ok": true, "deleted": cnt }));
            }
            _ => send_json(&mut stream, "405 Method Not Allowed", &json!({ "error": "Method not allowed" })),
        }
        return;
    }

    if let Some(raw_eid) = path.strip_prefix("/api/lan/submissions/by-exam/") {
        if method == "DELETE" {
            let eid = percent_decode(raw_eid);
            let mut st = store.write().unwrap_or_else(|e| e.into_inner());
            st.submissions
                .retain(|s| s.get("examId").and_then(|v| v.as_str()) != Some(eid.as_str()));
            st.save_submissions();
            send_json(&mut stream, "200 OK", &json!({ "ok": true }));
            return;
        }
    }

    if path == "/api/lan/users" {
        match method {
            "GET" => {
                let list = store.read().map(|s| s.users.clone()).unwrap_or_default();
                send_json(&mut stream, "200 OK", &Value::Array(list));
            }
            "POST" => {
                if let Ok(user) = serde_json::from_slice::<Value>(&body) {
                    let id = user.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let mut st = store.write().unwrap_or_else(|e| e.into_inner());
                    if !id.is_empty() {
                        if let Some(pos) = st
                            .users
                            .iter()
                            .position(|u| u.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
                        {
                            st.users[pos] = user;
                        } else {
                            st.users.insert(0, user);
                        }
                        st.save_users();
                    }
                    send_json(&mut stream, "200 OK", &json!({ "ok": true }));
                } else {
                    send_json(&mut stream, "400 Bad Request", &json!({ "error": "JSON người dùng không hợp lệ" }));
                }
            }
            _ => send_json(&mut stream, "405 Method Not Allowed", &json!({ "error": "Method not allowed" })),
        }
        return;
    }

    // 3. AI endpoints fallback in offline LAN mode (frontend gracefully falls back to local heuristic grading)
    if path.starts_with("/api/") {
        send_json(
            &mut stream,
            "503 Service Unavailable",
            &json!({ "error": "Chế độ Phòng máy LAN ngoại tuyến — sử dụng chấm tự động cục bộ." }),
        );
        return;
    }

    // 4. SPA fallback -> index.html
    send_response(
        &mut stream,
        "200 OK",
        "text/html; charset=utf-8",
        EXAM_INDEX_HTML,
        "no-cache",
    );
}
