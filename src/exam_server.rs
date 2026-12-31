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
    pub mc_count: usize,
    pub essay_count: usize,
    pub submission_count: usize,
}

#[derive(Clone, Debug)]
pub struct LanQuestionPreview {
    pub order: usize,
    pub is_essay: bool,
    pub text: String,
    pub options: Vec<(String, String)>,
    pub correct_id: String,
    pub sample_answer: String,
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
    pub attached_files: Vec<String>,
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
    pub fn store_version(&self) -> u64 {
        self.store.read().map(|s| s.version).unwrap_or(0)
    }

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
                let (mc_cnt, es_cnt) = count_exam_questions(e);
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
                    question_count: mc_cnt + es_cnt,
                    mc_count: mc_cnt,
                    essay_count: es_cnt,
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
            .map(|s| {
                let mut attached_files: Vec<String> = Vec::new();
                if let Some(ans_obj) = s.get("answers").and_then(|v| v.as_object()) {
                    for val in ans_obj.values() {
                        if let Some(txt) = val.as_str() {
                            for line in txt.lines() {
                                if let Some(start) = line.find("[TỆP ĐÍNH KÈM:") {
                                    let rest = &line[start + "[TỆP ĐÍNH KÈM:".len()..];
                                    let fname = rest.split(']').next().unwrap_or("").trim();
                                    if !fname.is_empty() && !attached_files.iter().any(|x| x == fname) {
                                        attached_files.push(fname.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
                LanSubmissionSummary {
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
                    attached_files,
                }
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

    pub fn exam_questions_preview(&self, exam_id: &str) -> Vec<LanQuestionPreview> {
        let st = self.store.read().unwrap_or_else(|e| e.into_inner());
        let Some(ex) = st
            .exams
            .iter()
            .find(|e| e.get("id").and_then(|v| v.as_str()) == Some(exam_id))
        else {
            return Vec::new();
        };
        let Some(arr) = ex.get("questions").and_then(|v| v.as_array()) else {
            return Vec::new();
        };
        arr.iter()
            .enumerate()
            .map(|(i, q)| {
                let is_essay = q.get("type").and_then(|v| v.as_str()) == Some("essay");
                let text = q.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let options = q
                    .get("options")
                    .and_then(|v| v.as_array())
                    .map(|opts| {
                        opts.iter()
                            .map(|o| {
                                (
                                    o.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                    o.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let correct_id = q
                    .get("correctOptionId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let sample_answer = q
                    .get("sampleAnswer")
                    .or_else(|| q.get("explanation"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                LanQuestionPreview {
                    order: q.get("order").and_then(|v| v.as_u64()).unwrap_or((i + 1) as u64) as usize,
                    is_essay,
                    text,
                    options,
                    correct_id,
                    sample_answer,
                }
            })
            .collect()
    }

    pub fn exam_to_quiz_set(&self, exam_id: &str) -> Option<QuizSet> {
        let st = self.store.read().unwrap_or_else(|e| e.into_inner());
        let ex = st
            .exams
            .iter()
            .find(|e| e.get("id").and_then(|v| v.as_str()) == Some(exam_id))?;
        let arr = ex.get("questions").and_then(|v| v.as_array())?;
        let mut questions = Vec::new();
        for q in arr {
            if q.get("type").and_then(|v| v.as_str()) == Some("essay") {
                continue;
            }
            let text = q.get("text").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
            if text.is_empty() {
                continue;
            }
            let mut opts = [String::new(), String::new(), String::new(), String::new()];
            if let Some(oa) = q.get("options").and_then(|v| v.as_array()) {
                for (k, o) in oa.iter().take(4).enumerate() {
                    opts[k] = o.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
                }
            }
            let corr = match q.get("correctOptionId").and_then(|v| v.as_str()).unwrap_or("A") {
                "B" => 1,
                "C" => 2,
                "D" => 3,
                _ => 0,
            };
            questions.push(crate::model::QuizQuestion {
                text,
                options: opts,
                correct: corr,
            });
        }
        if questions.is_empty() {
            return None;
        }
        let title = ex
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Đề trắc nghiệm")
            .to_string();
        Some(QuizSet {
            id: format!("lan_{exam_id}"),
            subject: ex.get("subject").and_then(|v| v.as_str()).unwrap_or("Tin học").to_string(),
            grade: ex.get("grade").and_then(|v| v.as_str()).unwrap_or("Lớp 6").to_string(),
            lesson: title.clone(),
            title,
            questions,
        })
    }

    pub fn delete_exam(&self, exam_id: &str) {
        let mut st = self.store.write().unwrap_or_else(|e| e.into_inner());
        st.exams.retain(|e| e.get("id").and_then(|v| v.as_str()) != Some(exam_id));
        st.submissions
            .retain(|s| s.get("examId").and_then(|v| v.as_str()) != Some(exam_id));
        st.save_exams();
        st.save_submissions();
    }

    /// Nạp trực tiếp đề thi từ tệp Word (.docx), văn bản (.txt) hoặc JSON (.json) vào Phòng thi LAN.
    /// Trả về `(exam_id, access_code, title, mc_count, essay_count)`.
    pub fn import_exam_file(
        &self,
        path: &std::path::Path,
        teacher_name: &str,
        default_grade: &str,
        duration_min: u32,
    ) -> Result<(String, String, String, usize, usize), String> {
        let raw_text = extract_text_from_exam_file(path)?;
        let clean = raw_text.trim_start_matches('\u{feff}').trim();
        let file_title = path
            .file_stem()
            .map(|s| s.to_string_lossy().trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Đề kiểm tra nhập từ tệp".to_string());

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1000);

        // 1. Kiểm tra nếu là tệp JSON (định dạng QuizSet, Exam đơn lẻ, hoặc gói { exams: [...] })
        if clean.starts_with('{') || clean.starts_with('[') {
            if let Ok(qz) = serde_json::from_str::<QuizSet>(clean) {
                let mc = qz.questions.len();
                let title = qz.title.clone();
                let code = self.import_quiz_set(&qz, teacher_name, duration_min);
                let id = self
                    .store
                    .read()
                    .ok()
                    .and_then(|s| s.exams.first().and_then(|e| e.get("id").and_then(|v| v.as_str())).map(|s| s.to_string()))
                    .unwrap_or_default();
                return Ok((id, code, title, mc, 0));
            }
            if let Ok(val) = serde_json::from_str::<Value>(clean) {
                let mut incoming: Vec<Value> = Vec::new();
                if let Some(arr) = val.get("exams").and_then(|v| v.as_array()) {
                    incoming.extend(arr.iter().cloned());
                } else if let Some(arr) = val.as_array() {
                    incoming.extend(arr.iter().cloned());
                } else if val.get("questions").and_then(|v| v.as_array()).is_some() {
                    incoming.push(val);
                }
                if !incoming.is_empty() {
                    let mut st = self.store.write().unwrap_or_else(|e| e.into_inner());
                    let mut first_res = None;
                    for (idx, mut ex) in incoming.into_iter().enumerate() {
                        let id = ex
                            .get("id")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("exam_imp_{}_{}", ts, idx + 1));
                        let code = ex
                            .get("accessCode")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| format!("PM{:04}", ((ts + idx as u64) % 9000) + 1000));
                        let title = ex
                            .get("title")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string())
                            .unwrap_or_else(|| file_title.clone());
                        if let Some(obj) = ex.as_object_mut() {
                            obj.insert("id".into(), Value::String(id.clone()));
                            obj.insert("accessCode".into(), Value::String(code.clone()));
                            obj.insert("title".into(), Value::String(title.clone()));
                            obj.entry("status").or_insert(Value::String("published".into()));
                        }
                        let (mc, es) = count_exam_questions(&ex);
                        if let Some(pos) = st
                            .exams
                            .iter()
                            .position(|e| e.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
                        {
                            st.exams[pos] = ex;
                        } else {
                            st.exams.insert(0, ex);
                        }
                        if first_res.is_none() {
                            first_res = Some((id, code, title, mc, es));
                        }
                    }
                    st.save_exams();
                    if let Some(r) = first_res {
                        return Ok(r);
                    }
                }
            }
        }

        // 2. Phân tích văn bản đề thi Việt Nam (từ Word .docx / .doc / .txt)
        let meta = extract_exam_metadata(clean);
        let parsed = parse_vietnamese_exam_text(clean);
        if parsed.is_empty() {
            return Err(
                "Không tìm thấy câu hỏi nào trong tệp. Hãy đảm bảo đề có đánh số 'Câu 1.', 'Câu 2:'... kèm phương án A. B. C. D. (hoặc dùng nút 'Trình soạn đề Web' để nạp PDF/Ảnh)."
                    .into(),
            );
        }

        let mc_count = parsed.iter().filter(|q| !q.is_essay).count();
        let essay_count = parsed.iter().filter(|q| q.is_essay).count();
        let matched_ans_count = parsed.iter().filter(|q| !q.is_essay && q.has_explicit_answer).count();
        let (mc_total_pts, essay_total_pts) = match (mc_count > 0, essay_count > 0) {
            (true, true) => (7.0, 3.0),
            (true, false) => (10.0, 0.0),
            (false, true) => (0.0, 10.0),
            (false, false) => (10.0, 0.0),
        };
        let mc_each = if mc_count > 0 {
            ((mc_total_pts / mc_count as f64) * 100.0).round() / 100.0
        } else {
            0.0
        };
        let essay_each = if essay_count > 0 {
            ((essay_total_pts / essay_count as f64) * 100.0).round() / 100.0
        } else {
            0.0
        };

        let letters = ["A", "B", "C", "D"];
        let questions_json: Vec<Value> = parsed
            .iter()
            .enumerate()
            .map(|(i, q)| {
                if q.is_essay {
                    json!({
                        "id": format!("q_{}_{}", ts, i + 1),
                        "order": i + 1,
                        "type": "essay",
                        "text": q.text,
                        "sampleAnswer": q.explanation,
                        "explanation": q.explanation,
                        "points": essay_each
                    })
                } else {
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
                        "explanation": q.explanation,
                        "points": mc_each
                    })
                }
            })
            .collect();

        let exam_id = format!("exam_file_{ts}");
        let code = format!("PM{:04}", (ts % 9000) + 1000);
        let final_title = meta.title.unwrap_or(file_title);
        let subject_str = meta.subject.unwrap_or_else(|| "Tin học".to_string());
        let grade_str = meta.grade.unwrap_or_else(|| {
            if default_grade.trim().is_empty() {
                "Lớp 6".to_string()
            } else {
                default_grade.trim().to_string()
            }
        });

        let exam_val = json!({
            "id": exam_id,
            "title": final_title,
            "description": format!(
                "Nạp trực tiếp từ tệp {} ({} câu trắc nghiệm · nhận diện {}/{} đáp án{}).",
                path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                mc_count,
                matched_ans_count,
                mc_count,
                if essay_count > 0 { format!(", {} câu tự luận", essay_count) } else { String::new() }
            ),
            "subject": subject_str,
            "grade": grade_str,
            "durationMinutes": duration_min.max(5),
            "totalPoints": 10,
            "multipleChoicePoints": mc_total_pts,
            "essayPoints": essay_total_pts,
            "teacherName": teacher_name,
            "accessCode": code,
            "status": "published",
            "targetClass": grade_str,
            "createdAt": crate::lan::now_datetime_str(),
            "settings": {
                "shuffleQuestions": false,
                "shuffleOptions": false,
                "showResultImmediately": true,
                "showAnswers": true,
                "requireFullName": true,
                "requireClass": true,
                "requireStudentId": false,
                "antiCheatProctoring": true,
                "maxTabSwitchWarnings": 3,
                "allowedAttempts": 1
            },
            "questions": questions_json
        });

        let mut st = self.store.write().unwrap_or_else(|e| e.into_inner());
        st.exams.insert(0, exam_val);
        st.save_exams();
        Ok((exam_id, code, final_title, mc_count, essay_count))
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

    if path == "/api/lan/upload" && method == "POST" {
        if let Ok(req) = serde_json::from_slice::<Value>(&body) {
            let raw_name = req.get("filename").and_then(|v| v.as_str()).unwrap_or("bai_lam.dat");
            let b64 = req.get("dataBase64").and_then(|v| v.as_str()).unwrap_or("");
            let stu = req.get("studentName").and_then(|v| v.as_str()).unwrap_or("HocSinh");
            let cls = req.get("studentClass").and_then(|v| v.as_str()).unwrap_or("");
            let comp = req.get("computerNumber").and_then(|v| v.as_str()).unwrap_or("");
            match decode_base64_bytes(b64) {
                Ok(bytes) if !bytes.is_empty() => {
                    let dir = essay_uploads_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let clean_seg = |s: &str| -> String {
                        s.trim()
                            .chars()
                            .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
                            .collect::<String>()
                            .trim_matches('.')
                            .to_string()
                    };
                    let base_fn = std::path::Path::new(raw_name)
                        .file_name()
                        .map(|n| clean_seg(&n.to_string_lossy()))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "bai_lam.dat".into());
                    let mut prefix_parts: Vec<String> = Vec::new();
                    let c_cls = clean_seg(cls);
                    let c_comp = clean_seg(comp);
                    let c_stu = clean_seg(stu);
                    if !c_cls.is_empty() {
                        prefix_parts.push(c_cls);
                    }
                    if !c_comp.is_empty() {
                        prefix_parts.push(c_comp);
                    }
                    if !c_stu.is_empty() {
                        prefix_parts.push(c_stu);
                    }
                    let saved_name = if prefix_parts.is_empty() {
                        base_fn
                    } else {
                        format!("{}_{}", prefix_parts.join("_"), base_fn)
                    };
                    let out_path = dir.join(&saved_name);
                    if std::fs::write(&out_path, &bytes).is_ok() {
                        let size_kb = ((bytes.len() + 1023) / 1024).max(1);
                        let dl_url = format!("/api/lan/files/{}", percent_encode(&saved_name));
                        send_json(
                            &mut stream,
                            "200 OK",
                            &json!({
                                "ok": true,
                                "savedName": saved_name,
                                "sizeKb": size_kb,
                                "downloadUrl": dl_url,
                                "savedPath": out_path.display().to_string()
                            }),
                        );
                    } else {
                        send_json(&mut stream, "500 Internal Server Error", &json!({ "error": "Không lưu được tệp bài nộp lên máy giáo viên." }));
                    }
                }
                _ => {
                    send_json(&mut stream, "400 Bad Request", &json!({ "error": "Dữ liệu tệp đính kèm rỗng hoặc không hợp lệ." }));
                }
            }
        } else {
            send_json(&mut stream, "400 Bad Request", &json!({ "error": "JSON tải tệp không hợp lệ." }));
        }
        return;
    }

    if let Some(raw_fn) = path.strip_prefix("/api/lan/files/") {
        if method == "GET" {
            let decoded = percent_decode(raw_fn);
            let safe_name = std::path::Path::new(&decoded)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let file_path = essay_uploads_dir().join(&safe_name);
            if !safe_name.is_empty() && file_path.exists() {
                if let Ok(bytes) = std::fs::read(&file_path) {
                    send_response(
                        &mut stream,
                        "200 OK",
                        "application/octet-stream",
                        &bytes,
                        "no-store",
                    );
                    return;
                }
            }
            send_json(&mut stream, "404 Not Found", &json!({ "error": "Không tìm thấy tệp bài nộp." }));
            return;
        }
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

/// Thư mục lưu tệp bài thực hành / tự luận (Word, Excel, PowerPoint, tệp khác...) nộp qua Phòng thi LAN trong ngày.
pub fn essay_uploads_dir() -> PathBuf {
    let dir = crate::lan::submissions_root()
        .join(crate::lan::date_folder_str())
        .join("TuLuan_LAN");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn decode_base64_bytes(input: &str) -> Result<Vec<u8>, ()> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\r' | b'\n' | b'\t' => continue,
            _ => return Err(()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct ParsedExamQuestion {
    pub is_essay: bool,
    pub text: String,
    pub options: [String; 4],
    pub correct: usize,
    pub has_explicit_answer: bool,
    pub explanation: String,
}

fn count_exam_questions(ex: &Value) -> (usize, usize) {
    let mut mc = 0usize;
    let mut es = 0usize;
    if let Some(arr) = ex.get("questions").and_then(|v| v.as_array()) {
        for q in arr {
            if q.get("type").and_then(|v| v.as_str()) == Some("essay") {
                es += 1;
            } else {
                mc += 1;
            }
        }
    }
    (mc, es)
}

/// Mở hộp thoại chọn tệp đề thi chuẩn UTF-8 luôn nổi trên cửa sổ phần mềm (`TopMost`).
pub fn pick_exam_file_dialog() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let tmp = std::env::temp_dir().join(format!("qlpm_pick_exam_{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let tmp_esc = tmp.display().to_string().replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $f=New-Object System.Windows.Forms.Form; $f.TopMost=$true; $f.StartPosition='CenterScreen'; $f.Opacity=0; $f.ShowInTaskbar=$false; \
             $d=New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Title='Chọn tệp đề thi (Word .docx, Văn bản .txt, JSON .json)'; \
             $d.Filter='Tệp đề thi (*.docx;*.txt;*.json;*.doc)|*.docx;*.txt;*.json;*.doc|Tất cả tệp (*.*)|*.*'; \
             if($d.ShowDialog($f) -eq [System.Windows.Forms.DialogResult]::OK){{ \
                 [System.IO.File]::WriteAllText('{tmp_esc}', $d.FileName, [System.Text.UTF8Encoding]::new($false)) \
             }}; \
             $f.Dispose()"
        );
        let _ = std::process::Command::new("powershell")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &ps])
            .status();
        let chosen = std::fs::read_to_string(&tmp).ok().map(|s| s.trim().to_string());
        let _ = std::fs::remove_file(&tmp);
        chosen.filter(|s| !s.is_empty()).map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Trích xuất văn bản chuẩn UTF-8 từ tệp `.docx` (giải nén trực tiếp XML không cần cài Office,
/// đồng thời tự nhận diện đáp án gạch chân / chữ đỏ trong Word để gắn dấu `*`), `.txt`, `.json` hoặc `.doc`.
pub fn extract_text_from_exam_file(path: &std::path::Path) -> Result<String, String> {
    if !path.exists() {
        return Err(format!("Không tìm thấy tệp: {}", path.display()));
    }
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    if ext == "docx" {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let tmp = std::env::temp_dir().join(format!("qlpm_docx_txt_{}.txt", std::process::id()));
            let _ = std::fs::remove_file(&tmp);
            let src_esc = path.display().to_string().replace('\'', "''");
            let dst_esc = tmp.display().to_string().replace('\'', "''");
            let ps = format!(
                r#"$ErrorActionPreference='Stop';
Add-Type -AssemblyName System.IO.Compression.FileSystem;
$z=[IO.Compression.ZipFile]::OpenRead('{src_esc}');
try {{
  $ent=$z.GetEntry('word/document.xml');
  if(-not $ent){{ throw 'Tệp .docx không hợp lệ (thiếu word/document.xml)' }}
  $sr=New-Object IO.StreamReader($ent.Open(),[Text.Encoding]::UTF8);
  [xml]$xml=$sr.ReadToEnd();
  $sr.Close();
  $lines=New-Object 'System.Collections.Generic.List[string]';
  $body=$xml.SelectSingleNode('//*[local-name()="body"]');
  function Get-ParaText($p) {{
    $sb=New-Object System.Text.StringBuilder;
    foreach($node in $p.ChildNodes){{
      $ln=$node.LocalName;
      if($ln -eq 'r'){{
        $rtxt='';
        foreach($c in $node.ChildNodes){{
          if($c.LocalName -eq 't'){{ $rtxt+=$c.InnerText }}
          elseif($c.LocalName -eq 'tab'){{ $rtxt+='   ' }}
          elseif($c.LocalName -eq 'br'){{ $rtxt+="`n" }}
        }}
        if($rtxt.Length -gt 0){{
          $rpr=$node.SelectSingleNode('./*[local-name()="rPr"]');
          $marked=$false;
          if($rpr){{
            $u=$rpr.SelectSingleNode('./*[local-name()="u"]');
            if($u -and $u.GetAttribute('val','http://schemas.openxmlformats.org/wordprocessingml/2006/main') -ne 'none'){{ $marked=$true }}
            $col=$rpr.SelectSingleNode('./*[local-name()="color"]');
            if($col){{
              $cv=($col.GetAttribute('val','http://schemas.openxmlformats.org/wordprocessingml/2006/main')+'').ToUpper();
              if($cv -match '^(FF0000|C00000|CC0000|DD0000|EE0000|E00000|DC2626|B91C1C|990000|FF1111|FF2222)$'){{ $marked=$true }}
            }}
          }}
          if($marked -and ($rtxt -match '^\s*[A-Da-d][\.\)]\s*')){{
            [void]$sb.Append('*');
          }}
          [void]$sb.Append($rtxt);
        }}
      }} elseif($ln -eq 'hyperlink'){{
        foreach($t in $node.SelectNodes('.//*[local-name()="t"]')){{ [void]$sb.Append($t.InnerText) }}
      }}
    }}
    return $sb.ToString();
  }}
  if($body){{
    foreach($ch in $body.ChildNodes){{
      if($ch.LocalName -eq 'p'){{
        $t=Get-ParaText $ch;
        foreach($sub in ($t -split "`n")){{ $lines.Add($sub) }}
      }} elseif($ch.LocalName -eq 'tbl'){{
        foreach($tr in $ch.SelectNodes('./*[local-name()="tr"]')){{
          $cells=New-Object 'System.Collections.Generic.List[string]';
          foreach($tc in $tr.SelectNodes('./*[local-name()="tc"]')){{
            $cp=New-Object 'System.Collections.Generic.List[string]';
            foreach($p in $tc.SelectNodes('./*[local-name()="p"]')){{
              $pt=(Get-ParaText $p).Trim();
              if($pt.Length -gt 0){{ $cp.Add($pt) }}
            }}
            $cells.Add(($cp -join ' '));
          }}
          if($cells.Count -gt 0){{ $lines.Add(($cells -join ' | ')) }}
        }}
      }}
    }}
  }}
  [IO.File]::WriteAllText('{dst_esc}', ($lines -join "`r`n"), [Text.UTF8Encoding]::new($false));
}} finally {{
  $z.Dispose();
}}"#
            );
            let out = std::process::Command::new("powershell")
                .creation_flags(CREATE_NO_WINDOW)
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps])
                .output()
                .map_err(|e| format!("Không chạy được bộ đọc .docx: {e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let _ = std::fs::remove_file(&tmp);
                return Err(format!("Lỗi đọc tệp Word .docx: {err}"));
            }
            let text = std::fs::read_to_string(&tmp)
                .map_err(|e| format!("Không đọc được nội dung giải nén .docx: {e}"))?;
            let _ = std::fs::remove_file(&tmp);
            return Ok(text);
        }
    }

    if ext == "doc" || ext == "rtf" {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let tmp = std::env::temp_dir().join(format!("qlpm_doc_txt_{}.txt", std::process::id()));
            let _ = std::fs::remove_file(&tmp);
            let src_esc = path.display().to_string().replace('\'', "''");
            let dst_esc = tmp.display().to_string().replace('\'', "''");
            let ps = format!(
                "$ErrorActionPreference='Stop'; \
                 $w=New-Object -ComObject Word.Application; $w.Visible=$false; \
                 try {{ $doc=$w.Documents.Open('{src_esc}', $false, $true); \
                 [IO.File]::WriteAllText('{dst_esc}', $doc.Content.Text, [Text.UTF8Encoding]::new($false)); \
                 $doc.Close($false) }} finally {{ $w.Quit() }}"
            );
            let ok = std::process::Command::new("powershell")
                .creation_flags(CREATE_NO_WINDOW)
                .args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-Command", &ps])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                if let Ok(text) = std::fs::read_to_string(&tmp) {
                    let _ = std::fs::remove_file(&tmp);
                    return Ok(text);
                }
            }
            let _ = std::fs::remove_file(&tmp);
            return Err("Tệp định dạng .doc cũ cần lưu lại sang Word .docx (File → Save As → .docx) để nạp trực tiếp.".into());
        }
    }

    if ext == "pdf" {
        return Err("Định dạng PDF cần mở bằng nút '📝 Trình soạn đề Web (PDF / Ảnh / Sửa đề)' bên cạnh (có tích hợp bộ đọc PDF & nhận diện ảnh).".into());
    }

    // Văn bản .txt / .json / .md (hỗ trợ cả UTF-8 và UTF-16 BOM)
    let raw_bytes = std::fs::read(path).map_err(|e| format!("Không đọc được tệp: {e}"))?;
    if raw_bytes.len() >= 2 && raw_bytes[0] == 0xFF && raw_bytes[1] == 0xFE {
        let u16s: Vec<u16> = raw_bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    if raw_bytes.len() >= 2 && raw_bytes[0] == 0xFE && raw_bytes[1] == 0xFF {
        let u16s: Vec<u16> = raw_bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&u16s));
    }
    Ok(String::from_utf8_lossy(&raw_bytes).into_owned())
}

/// Phân tích tệp đề (`.docx`, `.txt`, `.json`) thành bộ `QuizSet` cho tab Trắc nghiệm nhanh.
pub fn parse_file_to_quiz_set(path: &std::path::Path, default_grade: &str) -> Result<QuizSet, String> {
    let raw = extract_text_from_exam_file(path)?;
    let clean = raw.trim_start_matches('\u{feff}').trim();
    if clean.starts_with('{') {
        if let Ok(qz) = serde_json::from_str::<QuizSet>(clean) {
            return Ok(qz);
        }
    }
    let parsed = parse_vietnamese_exam_text(clean);
    let questions: Vec<crate::model::QuizQuestion> = parsed
        .into_iter()
        .filter(|q| !q.is_essay)
        .map(|q| crate::model::QuizQuestion {
            text: q.text,
            options: q.options,
            correct: q.correct,
        })
        .collect();
    if questions.is_empty() {
        return Err("Không tìm thấy câu hỏi trắc nghiệm nào trong tệp (cần định dạng Câu 1: / A. / B. / C. / D.).".into());
    }
    let fname = path
        .file_stem()
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Đề nhập từ tệp".into());
    Ok(QuizSet {
        id: format!(
            "imp_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(1)
        ),
        subject: "Tin học".into(),
        grade: default_grade.into(),
        lesson: fname.clone(),
        title: fname,
        questions,
    })
}

fn match_option_prefix(s: &str) -> Option<(usize, bool, &str)> {
    let trimmed = s.trim_start();
    let (starred, rest) = if let Some(after) = trimmed.strip_prefix('*') {
        (true, after.trim_start())
    } else {
        (false, trimmed)
    };
    let mut chars = rest.chars();
    let first = chars.next()?;
    let idx = match first {
        'A' | 'a' => 0,
        'B' | 'b' => 1,
        'C' | 'c' => 2,
        'D' | 'd' => 3,
        _ => return None,
    };
    let after_letter = chars.as_str();
    let (starred2, after_delim) = if let Some(r) = after_letter.strip_prefix("*.") {
        (true, r)
    } else if let Some(r) = after_letter.strip_prefix("*)") {
        (true, r)
    } else if let Some(r) = after_letter.strip_prefix('.') {
        (false, r)
    } else if let Some(r) = after_letter.strip_prefix(')') {
        (false, r)
    } else if let Some(r) = after_letter.strip_prefix(':') {
        (false, r)
    } else {
        return None;
    };
    // Tránh nhầm từ tiếng Việt có dấu chấm như "A.B" không có khoảng trắng nếu chữ sau không phải khoảng trắng/rỗng
    if !after_delim.is_empty() && !after_delim.starts_with(char::is_whitespace) && first.is_lowercase() {
        return None;
    }
    Some((idx, starred || starred2, after_delim.trim()))
}

/// Tách các phương án nằm chung 1 dòng (VD: `A. Hà Nội   B. Đà Nẵng   C. Huế   D. TP.HCM`).
fn split_inline_options(line: &str) -> Vec<(usize, bool, String)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut marks: Vec<(usize, usize, bool, usize)> = Vec::new(); // (start_byte, opt_idx, starred, text_start_byte)
    let mut i = 0;
    while i < bytes.len() {
        let at_boundary = i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'|';
        if at_boundary {
            let sub = &line[i..];
            if let Some((opt_idx, starred, after_trim)) = match_option_prefix(sub) {
                // Chỉ tách nội tuyến nếu trước đó là đầu dòng hoặc sau >=1 khoảng trắng + chữ in hoa A/B/C/D
                let first_ch = sub.trim_start_matches('*').trim_start().chars().next().unwrap_or(' ');
                if i == 0 || first_ch.is_ascii_uppercase() || starred {
                    let text_offset = sub.len() - after_trim.len();
                    let next_opt_ok = marks.last().map(|m| opt_idx > m.1).unwrap_or(true);
                    if next_opt_ok {
                        marks.push((i, opt_idx, starred, i + text_offset));
                        i += text_offset.max(2);
                        continue;
                    }
                }
            }
        }
        // Nhảy tới ký tự UTF-8 kế tiếp
        let ch_len = line[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        i += ch_len;
    }
    for (m_idx, m) in marks.iter().enumerate() {
        let end = marks.get(m_idx + 1).map(|n| n.0).unwrap_or(line.len());
        let txt = line[m.3..end].trim().trim_end_matches('|').trim().to_string();
        out.push((m.1, m.2, txt));
    }
    out
}

fn match_question_header(line: &str) -> Option<(Option<usize>, String)> {
    let l = line.trim();
    let low = l.to_lowercase();
    for prefix in ["câu ", "cau ", "bài ", "bai ", "question "] {
        if low.starts_with(prefix) {
            let rest = l[prefix.len()..].trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                let num = digits.parse::<usize>().ok();
                let after_num = rest[digits.len()..].trim_start();
                let body = after_num
                    .trim_start_matches([':', '.', ')', '-'])
                    .trim()
                    .to_string();
                return Some((num, body));
            }
        }
    }
    // Dạng số ở đầu dòng: "1. Nội dung..." hoặc "1) Nội dung..."
    let digits: String = l.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() && digits.len() <= 3 {
        let rest = &l[digits.len()..];
        if let Some(after) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") ")) {
            let num = digits.parse::<usize>().ok();
            let body = after.trim().to_string();
            if body.len() >= 4 {
                return Some((num, body));
            }
        }
    }
    None
}

fn extract_answer_key_map(lines: &[&str]) -> std::collections::HashMap<usize, usize> {
    let mut map = std::collections::HashMap::new();
    let mut prev_nums: Vec<usize> = Vec::new();
    for &raw_line in lines {
        let l = raw_line.trim();
        if l.is_empty() {
            continue;
        }
        // Dạng bảng: hàng số (1 | 2 | 3) theo sau là hàng chữ cái (A | B | C)
        if l.contains('|') {
            let cells: Vec<&str> = l.split('|').map(|c| c.trim()).filter(|c| !c.is_empty()).collect();
            let nums: Vec<usize> = cells
                .iter()
                .filter_map(|c| c.trim_start_matches("Câu").trim_start_matches("câu").trim().parse::<usize>().ok())
                .collect();
            if nums.len() >= 2 && nums.len() + 1 >= cells.len() {
                prev_nums = nums;
                continue;
            }
            let lets: Vec<usize> = cells
                .iter()
                .filter_map(|c| {
                    let up = c.trim().to_uppercase();
                    match up.as_str() {
                        "A" => Some(0),
                        "B" => Some(1),
                        "C" => Some(2),
                        "D" => Some(3),
                        _ => None,
                    }
                })
                .collect();
            if !prev_nums.is_empty() && lets.len() >= 2 {
                for (&n, &ans) in prev_nums.iter().zip(lets.iter()) {
                    map.insert(n, ans);
                }
                prev_nums.clear();
                continue;
            }
        }

        // Dạng cặp rời trên dòng: "1A 2B 3C", "1. A  2. C", "Câu 1: B"
        let norm = l
            .replace("Câu", " ")
            .replace("câu", " ")
            .replace("CÂU", " ")
            .replace(['|', ';', ','], " ");
        let tokens: Vec<&str> = norm.split_whitespace().collect();
        let mut ti = 0;
        while ti < tokens.len() {
            let tk = tokens[ti];
            let digits: String = tk.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                if let Ok(qnum) = digits.parse::<usize>() {
                    let rem = tk[digits.len()..].trim_matches(['.', ':', '-', ')']);
                    if rem.len() == 1 {
                        if let Some(a) = letter_to_idx(rem.chars().next().unwrap_or(' ')) {
                            map.insert(qnum, a);
                            ti += 1;
                            continue;
                        }
                    } else if rem.is_empty() && ti + 1 < tokens.len() {
                        let next = tokens[ti + 1].trim_matches(['.', ':', '-', ')']);
                        if next.len() == 1 {
                            if let Some(a) = letter_to_idx(next.chars().next().unwrap_or(' ')) {
                                map.insert(qnum, a);
                                ti += 2;
                                continue;
                            }
                        }
                    }
                }
            }
            ti += 1;
        }
    }
    map
}

fn letter_to_idx(c: char) -> Option<usize> {
    match c.to_ascii_uppercase() {
        'A' => Some(0),
        'B' => Some(1),
        'C' => Some(2),
        'D' => Some(3),
        _ => None,
    }
}

#[derive(Default, Debug)]
struct ExamHeaderMeta {
    title: Option<String>,
    subject: Option<String>,
    grade: Option<String>,
}

fn extract_exam_metadata(raw: &str) -> ExamHeaderMeta {
    let mut meta = ExamHeaderMeta::default();
    let subjects = [
        "Tin học", "Toán học", "Toán", "Vật lí", "Vật lý", "Hóa học", "Hoá học",
        "Sinh học", "Ngữ văn", "Tiếng Anh", "Lịch sử", "Địa lí", "Địa lý",
        "Khoa học tự nhiên", "KHTN", "GDCD", "Công nghệ",
    ];
    for line in raw.lines().take(12) {
        for seg in line.split('|') {
            let s = seg.trim();
            if s.is_empty() {
                continue;
            }
            let up = s.to_uppercase();
            if meta.title.is_none()
                && (up.contains("ĐỀ CƯƠNG")
                    || up.contains("ĐỀ KIỂM TRA")
                    || up.contains("ĐỀ THI")
                    || up.contains("BÀI KIỂM TRA"))
            {
                meta.title = Some(s.split_whitespace().collect::<Vec<_>>().join(" "));
            }
            if meta.subject.is_none() {
                let low = s.to_lowercase();
                for &subj in &subjects {
                    if low.contains(&subj.to_lowercase()) {
                        meta.subject = Some(subj.to_string());
                        break;
                    }
                }
            }
            if meta.grade.is_none() {
                let low = s.to_lowercase();
                for kw in ["lớp ", "lop ", "khối ", "khoi "] {
                    if let Some(pos) = low.find(kw) {
                        let after = &s[pos + kw.len()..];
                        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                        if !digits.is_empty() {
                            meta.grade = Some(format!("Lớp {digits}"));
                            break;
                        }
                    }
                }
            }
        }
    }
    meta
}

fn is_answer_section_header(line: &str) -> bool {
    let mut up = line.trim().to_uppercase();
    if up.is_empty() {
        return false;
    }
    // Bỏ tiền tố mục lớn: "C.", "B.", "III.", "II.", "PHẦN C.", "PHẦN III:"...
    for pref in [
        "PHẦN III", "PHẦN II", "PHẦN IV", "PHẦN C", "PHẦN B", "PHẦN D",
        "PHAN III", "PHAN II", "PHAN C", "III.", "II.", "IV.", "I.",
        "A.", "B.", "C.", "D.", "1.", "2.", "3.", "4.",
    ] {
        if let Some(rest) = up.strip_prefix(pref) {
            let trimmed = rest.trim_start_matches([':', '.', ')', '-', ' ']).trim();
            if !trimmed.is_empty() {
                up = trimmed.to_string();
                break;
            }
        }
    }
    // Tránh nhầm dòng "Đáp án: A" (đáp án lẻ của 1 câu hỏi)
    if up.starts_with("ĐÁP ÁN:") || up.starts_with("DAP AN:") {
        let rhs = up.split(':').nth(1).unwrap_or("").trim();
        if rhs.len() <= 2 {
            return false;
        }
    }
    up == "ĐÁP ÁN"
        || up == "DAP AN"
        || up.starts_with("BẢNG ĐÁP ÁN")
        || up.starts_with("BANG DAP AN")
        || up.starts_with("ĐÁP ÁN TRẮC NGHIỆM")
        || up.starts_with("ĐÁP ÁN VÀ HƯỚNG DẪN")
        || up.starts_with("ĐÁP ÁN - HƯỚNG DẪN")
        || up.starts_with("ĐÁP ÁN, HƯỚNG DẪN")
        || up.starts_with("HƯỚNG DẪN CHẤM")
        || up.starts_with("HƯỚNG DẪN TRẢ LỜI")
}

fn is_essay_section_header(line: &str) -> bool {
    let up = line.trim().to_uppercase();
    up.contains("TỰ LUẬN")
        && (up.starts_with("PHẦN")
            || up.starts_with("PHAN")
            || up.starts_with("II")
            || up.starts_with("B.")
            || up.starts_with("2.")
            || up.starts_with("TỰ LUẬN"))
}

fn extract_answer_sections(lines: &[&str]) -> (std::collections::HashMap<usize, usize>, std::collections::HashMap<usize, String>) {
    let mut mc_lines: Vec<&str> = Vec::new();
    let mut essay_lines: Vec<&str> = Vec::new();
    let mut in_essay = false;
    for &l in lines {
        if is_essay_section_header(l) {
            in_essay = true;
            continue;
        }
        if in_essay {
            essay_lines.push(l);
        } else {
            mc_lines.push(l);
        }
    }

    let mc_map = extract_answer_key_map(&mc_lines);
    let mut essay_map: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let mut cur_e_num: Option<usize> = None;
    let mut cur_e_text = String::new();
    let mut seq = 0usize;
    for &raw_l in &essay_lines {
        let l = raw_l.trim();
        if l.is_empty() {
            continue;
        }
        if let Some((qnum, body)) = match_question_header(l) {
            if let Some(n) = cur_e_num.take() {
                if !cur_e_text.trim().is_empty() {
                    essay_map.insert(n, cur_e_text.trim().to_string());
                }
            }
            seq += 1;
            cur_e_num = Some(qnum.unwrap_or(seq));
            cur_e_text = body;
        } else if cur_e_num.is_some() {
            if !cur_e_text.is_empty() {
                cur_e_text.push('\n');
            }
            cur_e_text.push_str(l);
        }
    }
    if let Some(n) = cur_e_num {
        if !cur_e_text.trim().is_empty() {
            essay_map.insert(n, cur_e_text.trim().to_string());
        }
    }
    (mc_map, essay_map)
}

/// Bộ phân tích thông minh đề thi tiếng Việt từ Word `.docx` / `.txt`:
/// hỗ trợ cả phương án từng dòng, phương án chung 1 dòng, đánh dấu đáp án `*A.` / gạch chân / chữ đỏ,
/// dòng `Đáp án: B`, bảng `C. ĐÁP ÁN VÀ HƯỚNG DẪN TRẢ LỜI` cuối đề (dạng `1.C | 2.A` hoặc `Câu | 1..18 / Đ.A | C..B`),
/// và phần `II. TỰ LUẬN` kèm hướng dẫn trả lời.
pub fn parse_vietnamese_exam_text(raw: &str) -> Vec<ParsedExamQuestion> {
    let all_lines: Vec<&str> = raw.lines().collect();

    // Tách phần Đáp án cuối đề (hỗ trợ cả "C. ĐÁP ÁN VÀ HƯỚNG DẪN TRẢ LỜI", "ĐÁP ÁN", "BẢNG ĐÁP ÁN"...)
    let mut answer_section_idx: Option<usize> = None;
    for (idx, &line) in all_lines.iter().enumerate() {
        if idx > 3 && is_answer_section_header(line) {
            answer_section_idx = Some(idx);
            break;
        }
    }

    let (body_lines, key_map, essay_ans_map) = if let Some(split_i) = answer_section_idx {
        let (km, em) = extract_answer_sections(&all_lines[split_i + 1..]);
        (&all_lines[..split_i], km, em)
    } else {
        (
            &all_lines[..],
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
        )
    };

    let mut out: Vec<ParsedExamQuestion> = Vec::new();
    let mut in_essay_section = false;
    let mut essay_seq = 0usize;
    let mut cur_q = String::new();
    let mut cur_num: Option<usize> = None;
    let mut opts = [String::new(), String::new(), String::new(), String::new()];
    let mut corr = 0usize;
    let mut has_ans = false;
    let mut expl = String::new();
    let mut cur_opt_idx: Option<usize> = None;

    let flush = |q: &mut String,
                 qnum: &mut Option<usize>,
                 o: &mut [String; 4],
                 c: &mut usize,
                 h_ans: &mut bool,
                 ex: &mut String,
                 opt_i: &mut Option<usize>,
                 essay_mode: bool,
                 e_seq: &mut usize,
                 out_vec: &mut Vec<ParsedExamQuestion>| {
        let qt = q.trim().to_string();
        if !qt.is_empty() {
            let filled_opts = o.iter().filter(|x| !x.trim().is_empty()).count();
            if filled_opts >= 2 {
                let mut final_opts = o.clone();
                for (k, item) in final_opts.iter_mut().enumerate() {
                    if item.trim().is_empty() {
                        *item = format!("Phương án {}", ['A', 'B', 'C', 'D'][k]);
                    }
                }
                let q_index = qnum.unwrap_or(out_vec.len() + 1);
                let mut final_c = *c;
                let mut final_has = *h_ans;
                if !final_has {
                    if let Some(&mapped) = key_map.get(&q_index) {
                        final_c = mapped;
                        final_has = true;
                    }
                }
                out_vec.push(ParsedExamQuestion {
                    is_essay: false,
                    text: qt,
                    options: final_opts,
                    correct: final_c,
                    has_explicit_answer: final_has,
                    explanation: ex.trim().to_string(),
                });
            } else if essay_mode {
                *e_seq += 1;
                let mut final_ex = ex.trim().to_string();
                if final_ex.is_empty() {
                    if let Some(num) = *qnum {
                        if let Some(ans) = essay_ans_map.get(&num) {
                            final_ex = ans.clone();
                        }
                    }
                    if final_ex.is_empty() {
                        if let Some(ans) = essay_ans_map.get(e_seq) {
                            final_ex = ans.clone();
                        }
                    }
                }
                out_vec.push(ParsedExamQuestion {
                    is_essay: true,
                    text: qt,
                    options: [String::new(), String::new(), String::new(), String::new()],
                    correct: 0,
                    has_explicit_answer: !final_ex.is_empty(),
                    explanation: final_ex,
                });
            }
        }
        q.clear();
        *qnum = None;
        *o = [String::new(), String::new(), String::new(), String::new()];
        *c = 0;
        *h_ans = false;
        ex.clear();
        *opt_i = None;
    };

    for &raw_line in body_lines {
        let l = raw_line.trim();
        if l.is_empty() || l.starts_with("---") || l.starts_with("===") || l.to_uppercase().contains("---HẾT---") {
            continue;
        }
        let up = l.to_uppercase();
        if is_essay_section_header(l) {
            flush(
                &mut cur_q,
                &mut cur_num,
                &mut opts,
                &mut corr,
                &mut has_ans,
                &mut expl,
                &mut cur_opt_idx,
                in_essay_section,
                &mut essay_seq,
                &mut out,
            );
            in_essay_section = true;
            continue;
        }
        if up.contains("TRẮC NGHIỆM") && (up.starts_with("PHẦN") || up.starts_with("I.") || up.starts_with("A.")) {
            in_essay_section = false;
            continue;
        }

        let low = l.to_lowercase();
        if low.starts_with("đáp án") || low.starts_with("dap an") || low.starts_with("đa:") || low.starts_with("answer") || low.starts_with("chọn:") {
            if let Some(rhs) = l.split(':').nth(1).or_else(|| l.split_whitespace().last()) {
                if let Some(ch) = rhs.trim().chars().find(|c| matches!(c.to_ascii_uppercase(), 'A' | 'B' | 'C' | 'D')) {
                    if let Some(a) = letter_to_idx(ch) {
                        corr = a;
                        has_ans = true;
                    }
                }
            }
            continue;
        }
        if low.starts_with("lời giải") || low.starts_with("giải thích") || low.starts_with("hướng dẫn") {
            let rhs = l.splitn(2, ':').nth(1).unwrap_or(l).trim();
            if !expl.is_empty() {
                expl.push('\n');
            }
            expl.push_str(rhs);
            continue;
        }

        if let Some((qnum, body)) = match_question_header(l) {
            flush(
                &mut cur_q,
                &mut cur_num,
                &mut opts,
                &mut corr,
                &mut has_ans,
                &mut expl,
                &mut cur_opt_idx,
                in_essay_section,
                &mut essay_seq,
                &mut out,
            );
            cur_num = qnum;
            cur_q = body;
            continue;
        }

        if !cur_q.is_empty() {
            let inline_opts = split_inline_options(l);
            if !inline_opts.is_empty() {
                for (oidx, starred, txt) in inline_opts {
                    opts[oidx] = txt;
                    cur_opt_idx = Some(oidx);
                    if starred {
                        corr = oidx;
                        has_ans = true;
                    }
                }
                continue;
            }

            if let Some(oi) = cur_opt_idx {
                if !opts[oi].is_empty() {
                    opts[oi].push(' ');
                }
                opts[oi].push_str(l);
            } else {
                cur_q.push('\n');
                cur_q.push_str(l);
            }
        }
    }

    flush(
        &mut cur_q,
        &mut cur_num,
        &mut opts,
        &mut corr,
        &mut has_ans,
        &mut expl,
        &mut cur_opt_idx,
        in_essay_section,
        &mut essay_seq,
        &mut out,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multiline_inline_star_and_end_key_and_essay() {
        let sample = "\
PHẦN I: TRẮC NGHIỆM
Câu 1: Đơn vị đo tốc độ mạng phổ biến là gì?
A. Kilogram   *B. Mbps   C. Mét   D. Lít
Câu 2: Thiết bị nào dùng để kết nối các máy tính trong phòng máy?
A. Loa
B. Chuột
C. Switch
D. Máy in
Câu 3: Giao thức truyền trang web là gì?
A. HTTP
B. FTP
C. SMTP
D. DNS
Đáp án: A

PHẦN II: TỰ LUẬN
Câu 4: Em hãy nêu 2 quy tắc an toàn khi sử dụng Internet.

ĐÁP ÁN
1 | 2 | 3
B | C | A
";
        let qs = parse_vietnamese_exam_text(sample);
        assert_eq!(qs.len(), 4);
        assert!(!qs[0].is_essay);
        assert_eq!(qs[0].correct, 1);
        assert_eq!(qs[0].options[1], "Mbps");
        assert_eq!(qs[1].correct, 2);
        assert_eq!(qs[2].correct, 0);
        assert!(qs[3].is_essay);
        assert!(qs[3].text.contains("an toàn"));
    }

    #[test]
    fn parses_school_docx_formats_with_c_dap_an_and_essay_guide() {
        let sample = "\
UBND XÃ SƠN TỊNH TRƯỜNG THCS NGUYỄN ĐÔN | ĐỀ CƯƠNG CUỐI HỌC KỲ I NĂM HỌC 2026 – 2027 Môn Tin học - Lớp 9
I. TRẮC NGHIỆM
Câu 1. Chất lượng thông tin gồm mấy tiêu chí?
A. 2.   B. 3.   C. 4.   D. 5.
Câu 2. Bốn tiêu chí đánh giá chất lượng thông tin gồm:
A. Tính mới, tính chính xác, tính đầy đủ, tính sử dụng được.
B. Sai.
C. Sai 2.
D. Sai 3.
II. TỰ LUẬN
Câu 1. Trình bày vai trò của xác thực dữ liệu trong Excel.
-----------HẾT-----------
C. ĐÁP ÁN VÀ HƯỚNG DẪN TRẢ LỜI
I. TRẮC NGHIỆM
1.C | 2.A
II. TỰ LUẬN
Câu 1. Hạn chế sai sót khi nhập dữ liệu vào bảng tính.
";
        let meta = extract_exam_metadata(sample);
        assert_eq!(meta.subject.as_deref(), Some("Tin học"));
        assert_eq!(meta.grade.as_deref(), Some("Lớp 9"));
        let qs = parse_vietnamese_exam_text(sample);
        assert_eq!(qs.len(), 3);
        assert_eq!(qs[0].correct, 2);
        assert_eq!(qs[1].correct, 0);
        assert!(qs[2].is_essay);
        assert!(qs[2].explanation.contains("Hạn chế sai sót"));
    }

    #[test]
    fn parses_real_uploaded_docx_answer_table_variants() {
        let table_v2 = "\
I. TRẮC NGHIỆM
Câu 1. Hỏi 1?
A. 1   B. 2   C. 3   D. 4
Câu 2. Hỏi 2?
A. 1   B. 2   C. 3   D. 4
Câu 3. Hỏi 3?
A. 1   B. 2   C. 3   D. 4
-----------HẾT-----------
C. ĐÁP ÁN VÀ HƯỚNG DẪN TRẢ LỜI
I. TRẮC NGHIỆM
Câu | 1 | 2 | 3
Đ.A | C | A | B
";
        let qs = parse_vietnamese_exam_text(table_v2);
        assert_eq!(qs.len(), 3);
        assert_eq!(qs[0].correct, 2);
        assert_eq!(qs[1].correct, 0);
        assert_eq!(qs[2].correct, 1);
    }

    #[test]
    fn verifies_real_docx_from_env_if_provided() {
        let Ok(paths) = std::env::var("QLPM_TEST_DOCX_PATHS") else {
            return;
        };
        let expected_ans = "CABCBC CBAA CB CBDC ABAA BDAC BABBAA DBCA BC".replace(' ', "");
        let letters = ['A', 'B', 'C', 'D'];
        for raw_p in paths.split(';') {
            let p = std::path::Path::new(raw_p.trim());
            if !p.exists() {
                continue;
            }
            let text = extract_text_from_exam_file(p).expect("extract docx");
            let meta = extract_exam_metadata(&text);
            let qs = parse_vietnamese_exam_text(&text);
            let got_ans: String = qs.iter().map(|q| letters[q.correct]).collect();
            println!(
                "Verified {}: title={:?}, subj={:?}, grade={:?}, count={}, explicit_ans={}, answers={}",
                p.display(),
                meta.title,
                meta.subject,
                meta.grade,
                qs.len(),
                qs.iter().filter(|q| q.has_explicit_answer).count(),
                got_ans
            );
            assert_eq!(qs.len(), 36, "Expected 36 questions in {}", p.display());
            assert_eq!(got_ans, expected_ans, "Answers mismatch in {}", p.display());
        }
    }
}
