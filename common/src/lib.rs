//! Thư viện dùng chung giữa máy giáo viên và máy trạm:
//! giao thức mạng, xác thực theo mã phòng, chụp màn hình (Windows GDI).

pub mod capture;
pub mod license;
pub mod proto;

pub const VERSION: &str = "16.8.8";
pub const BUILD_DATE: &str = "02/01/2027";
/// Nhật ký phiên bản hiển thị tại mục Giới thiệu / Thông tin phiên bản (không gắn vào tên phần mềm).
pub const RELEASE_CHANGELOG: &[(&str, &str)] = &[
    (
        "16.8.8",
        "Nâng cấp 6 trò chơi 3D trên máy học sinh phủ kín 100% toàn màn hình (che cả thanh Taskbar, tự nhận phím điều khiển), bổ sung Chướng ngại vật 3D trên đường chạy và Rào chắn Chướng ngại vật chặn vòng (bắt buộc trả lời đúng câu hỏi trắc nghiệm mới hạ rào qua vòng), kèm nút Gửi game toàn màn hình 1 chạm ngay trên Thư viện trò chơi.",
    ),
    (
        "16.8.7",
        "Bổ sung nút '🗑 Xóa' chủ đề/bộ câu hỏi trong Trắc nghiệm nhanh (cả danh sách bên trái lẫn khung biên tập) và sửa lỗi chồng chữ 'Đúng' ở cột đáp án; nâng cấp phần Tự luận trong Phòng thi AI nội bộ LAN cho phép học sinh đính kèm trực tiếp tệp bài thực hành (Excel .xlsx, Word .docx, PowerPoint .pptx, PDF, Python, Scratch, ảnh, ZIP...) gửi thẳng về thư mục TuLuan_LAN trên máy giáo viên.",
    ),
    (
        "16.8.6",
        "Nâng cấp bộ nhận diện đề thi Word (.docx) chuẩn đề cương trường học Việt Nam: tự nhận diện mục 'C. ĐÁP ÁN VÀ HƯỚNG DẪN TRẢ LỜI' kèm cả 2 kiểu bảng đáp án ('1.C | 2.A ...' và 'Câu | 1..18 / Đ.A | C..B'), tự tách phần II. Tự luận kèm hướng dẫn trả lời, tự trích tiêu đề/Môn/Lớp từ khung đầu đề, bổ sung tab '👁 Xem trước đề & Đáp án' ngay trong phần mềm và tự lưu kèm phần Trắc nghiệm vào Ngân hàng câu hỏi.",
    ),
    (
        "16.8.5",
        "Nâng cấp toàn diện Sơ đồ chỗ ngồi, nhập Excel kèm mã máy và tự động ghi điểm Thường xuyên (TX): xếp lại dãy bàn luôn giữ nguyên vị trí theo số máy (hiển thị ô trống dự phòng cho máy ngoại tuyến như may06); bổ sung nút '📂 Nạp Excel kèm mã máy' xếp thẳng học sinh vào đúng máy & thêm cột Mã máy trong Sổ điểm; danh sách bên phải hiển thị nhãn tên máy bên cạnh học sinh đã xếp + nút 'Ẩn HS đã xếp chỗ' (cả trong hộp thoại chọn ghế); tự động chấm và điền điểm bài kiểm tra Phòng thi LAN vào cột Thường xuyên (TX 1/2/3/4 hoặc tự chọn TX trống) ngay khi học sinh nộp bài.",
    ),
    (
        "16.8.4",
        "Bổ sung tính năng Nạp đề thi trực tiếp từ tệp (Word .docx, .txt, .json) ngay trong giao diện Quản lí phòng máy AI (cả tab Phòng thi AI nội bộ LAN lẫn Trắc nghiệm nhanh): mở hộp thoại chọn tệp chuẩn UTF-8 luôn nổi trên màn hình, tự đọc trực tiếp Word .docx không cần cài Office, tự nhận diện phương án nhiều dòng/chung dòng, đáp án gạch chân/chữ đỏ/dấu *, dòng Đáp án, bảng Đáp án cuối đề và cả phần Tự luận.",
    ),
    (
        "16.8.3",
        "Khắc phục triệt để lỗi một số máy trạm không tự khởi động ngầm cùng Windows và vẫn hiện tên cũ 'Ver 16.1': nâng cấp cơ chế tự khởi động 3 lớp bền vững (Task Scheduler Admin -AtLogOn không khóa cứng tên máy/user cũ + dự phòng HKCU\\Run & Startup .lnk tự nhường bản Admin 4.5s + xóa cờ StartupApproved bị chặn), bản Admin tự tiếp quản nếu chạy sau bản thường, và tự động cập nhật đồng bộ DisplayName/DisplayVersion trong Windows Registry cả khi nâng cấp từ xa qua LAN lẫn khi khởi động.",
    ),
    (
        "16.8.2",
        "Hỗ trợ đầy đủ toàn bộ phím tắt khi điều khiển máy trạm từ xa: chuyển tiếp nguyên bản Ctrl+C/V/X/A/S/Z/Y/F/W/T/P/R, Alt+*, Shift+Mũi tên/Home/End/Tab, F1–F12, Home/End/PageUp/PageDown/Insert/Delete (không còn bị chặn hoặc gõ đúp), bổ sung menu ⌨ Phím tắt nhanh (Alt+Tab, Win+D, Win+E, Win+R, Ctrl+Shift+Esc).",
    ),
    (
        "16.8.1",
        "Sửa triệt để lỗi không gửi được tệp xuống máy trạm: sửa hộp thoại chọn tệp/thư mục giữ chuẩn tiếng Việt UTF-8 và luôn nổi trên cửa sổ chính, nới rộng thời gian ghi TCP (60–240s) + điều tiết nhịp gửi theo dung lượng chống ngắt kết nối khi gửi tệp lớn tới 32–40 máy, tự đổi tên dự phòng khi tệp trên máy học sinh đang mở, và hiển thị xác nhận đã nhận tệp từ máy trạm.",
    ),
    (
        "16.8.0",
        "Tích hợp trực tiếp Phòng thi 'Giáo viên thời đại AI' chạy nội bộ qua mạng LAN ngay trong QuanLiPhongMay.exe (cổng 8688, không cần đăng nhập Google, không cần Internet): giáo viên nhập đề từ Word (.docx) / PDF / văn bản / Ngân hàng câu hỏi rồi bấm 1 nút phát thẳng bài kiểm tra xuống toàn bộ máy học sinh (tự điền sẵn Họ tên, Lớp, Số máy), giám sát chuyển tab, chấm điểm tự động và thu bài trực tiếp về máy giáo viên.",
    ),
    (
        "16.7.3",
        "Tự động đặt tên & số thứ tự máy trạm trên máy giáo viên theo đúng tên máy tính (hostname, VD: may01..may36 tự xếp chuẩn 1..36), cố định cặp Tên máy ↔ IP đi kèm trong hồ sơ theo MAC (không còn sinh bản trùng khi đổi IP/đổi tên), hiển thị trực tiếp Tên máy · IP trên thẻ màn hình và bổ sung nút chuột phải 'Khóa cố định IP' gửi lệnh đặt IP tĩnh từ xa.",
    ),
    (
        "16.7.2",
        "Nâng cấp quyền Quản trị viên (RL HIGHEST) cho Máy trạm Học sinh: Bộ cài đặt yêu cầu quyền Administrator 1 lần lúc cài để đăng ký tác vụ tự khởi động quyền cao nhất (không bật UAC khi mở máy), giúp máy giáo viên điều khiển chuột/phím được cả cửa sổ hệ thống quyền Admin (Ethernet Properties, Task Manager, Device Manager) và chạy lệnh cấu hình IP / cài phần mềm từ xa không bị Windows UIPI chặn.",
    ),
    (
        "16.7.1",
        "Khắc phục triệt để tình trạng tự văng máy trạm khỏi phòng máy: tách luồng giải mã Trình chiếu khỏi luồng TCP trên máy yếu, bổ sung nhịp sống 2 chiều (Ping 4s / Pong 10s), giới hạn write_timeout 15s + tự đóng socket cũ khi nối lại, gia hạn dung sai chớp mạng 60s và thêm thời gian ân hạn 18s trước khi ẩn máy ngoại tuyến.",
    ),
    (
        "16.7.0",
        "Hỗ trợ Đa Cấp Học toàn diện (Tiểu học Khối 1–5, THCS Khối 6–9, THPT Khối 10–12, Đại học / Cao đẳng / Trung tâm Năm 1–4 & Chứng chỉ CNTT, và Liên cấp): bộ chọn cấp học 1 chạm trên thanh công cụ, Cài đặt và Trò chơi; tích hợp sẵn ngân hàng câu hỏi & mảnh ghép mẫu theo từng cấp; AI tạo đề và báo cáo hoạt động tự thích ứng theo cấp học & tên trường.",
    ),
    (
        "16.6.3",
        "Sửa lỗi trò chơi 3D không hiện trên màn hình máy học sinh (script quá dài cho dòng lệnh, nay chạy từ tệp .ps1 và báo lỗi về máy giáo viên). Chặn website không cần quyền quản trị: khi không ghi được tệp hosts, máy trạm tự giám sát trình duyệt và đóng tab bị cấm.",
    ),
    (
        "16.6.2",
        "Khắc phục triệt để lỗi nâng cấp phần mềm Máy trạm từ Máy chủ qua mạng LAN: nhúng trực tiếp gói MayTram 2MB vào máy chủ, truyền theo đợt chống nghẽn Switch 24-40 máy và tự thay thế nguyên tử trên NTFS không cần khớp lại mật khẩu cũ.",
    ),
    (
        "16.6.1",
        "Bổ sung mục Lớp học & Phân hóa bộ câu hỏi theo Khối (Khối 6, 7, 8, 9 hoặc riêng từng lớp) ngay trong phần Trò chơi học tập; tự động chuyển bộ câu hỏi tương ứng theo khối khi giáo viên chọn lớp.",
    ),
    (
        "16.6.0",
        "Bổ sung bộ 6 Trò chơi 3D Toàn Màn Hình (Đua Siêu Xe, Phi Thuyền Không Gian, Hải Trình Đại Dương, Thám Hiểm Rừng Xanh, Hiệp Sĩ Cưỡi Rồng, Đỉnh Fansipan): học sinh điều khiển toàn màn hình, cứ đến trạm chặng tự động bật hộp câu hỏi trắc nghiệm để trả lời vượt chặng.",
    ),
    (
        "16.5.0",
        "Nâng cấp toàn diện Trò chơi học tập lên Đồ họa 3D thời gian thực (Đua xe 3D góc nhìn sau đuôi xe có Nitro & cổng laser, Leo đỉnh Fansipan 3D có tuyết rơi, Sàn đấu Rung chuông vàng 3D & Lật mảnh ghép khối nổi 3D).",
    ),
    (
        "16.4.1",
        "Tên phần mềm chuẩn hóa 'Quản lí phòng máy AI' (bỏ ghi chú Ver khỏi tên); hiển thị phiên bản tự động tại Thanh trạng thái & mục Giới thiệu.",
    ),
    (
        "16.4.0",
        "Trò chơi học tập hiển thị & chơi trực tiếp trên màn hình máy học sinh thật; bắt buộc trả lời đúng mới vượt cổng đua; thêm trình soạn câu hỏi & đáp án ngay trong trò chơi.",
    ),
    (
        "16.3.0",
        "Báo cáo hoạt động tự động theo ngày & theo từng máy trạm (tùy chỉnh tiêu chí, từ khóa cảnh báo, tự xuất CSV & báo cáo in HTML).",
    ),
    (
        "16.2.1",
        "Tự động quét đa dải mạng LAN, tự mở tường lửa mọi cấu hình mạng & đặt IP máy chủ trực tiếp từ khay hệ thống máy trạm.",
    ),
    (
        "16.2.0",
        "Giám sát qua Camera máy trạm trực tiếp (tường Camera toàn phòng, phóng to HD, chụp ảnh minh chứng) & nâng cấp MayTram 1 chạm qua LAN.",
    ),
    (
        "16.1.0",
        "Tự động triển khai cài đặt & gỡ ứng dụng hàng loạt từ máy chủ xuống máy trạm qua mạng LAN.",
    ),
];
/// Phiên bản giao thức nhị phân/JSON (`>= 5` hỗ trợ Bộ 6 Game 3D Toàn Màn Hình bật câu hỏi theo chặng + Giám sát Camera).
pub const PROTO_REV: u32 = 5;
pub const AUTHOR_NAME: &str = "Nguyễn Biên Cương";
pub const AUTHOR_ROLE: &str = "Giáo viên dạy môn Tin học";
pub const AUTHOR_SCHOOL: &str = "Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi";
pub const AUTHOR_SHORT: &str = "Tác giả: Nguyễn Biên Cương · THCS Nguyễn Đôn (Sơn Tịnh, Quảng Ngãi)";
pub const AUTHOR_FULL: &str = "Bản quyền tác giả: Nguyễn Biên Cương — Giáo viên dạy môn Tin học, Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi";
pub const DEFAULT_TCP_PORT: u16 = 8686;
pub const DEFAULT_UDP_PORT: u16 = 45454;
pub const DEFAULT_ROOM_KEY: &str = "phongmay";

use sha2::{Digest, Sha256};

/// Băm SHA-256 (hex) dùng cho xác thực 2 chiều theo mã phòng.
pub fn sha256_hex(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            h.update(b"|");
        }
        h.update(p.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Chuẩn hóa mã phòng (bỏ khoảng trắng thừa hai đầu và không phân biệt chữ HOA/thường để tránh gõ nhầm CapsLock khi cài từng máy).
pub fn norm_room_key(room_key: &str) -> String {
    room_key.trim().to_lowercase()
}

/// Bằng chứng máy trạm biết mã phòng (trả lời nonce của giáo viên).
pub fn agent_proof(room_key: &str, teacher_nonce: &str) -> String {
    let k = norm_room_key(room_key);
    sha256_hex(&["QLPM-AGENT", &k, teacher_nonce])
}

/// Bằng chứng máy giáo viên biết mã phòng (trả lời nonce của máy trạm).
pub fn teacher_proof(room_key: &str, agent_nonce: &str) -> String {
    let k = norm_room_key(room_key);
    sha256_hex(&["QLPM-TEACHER", &k, agent_nonce])
}

/// Mã nhận diện phòng công khai trong gói UDP (không lộ mã phòng).
pub fn room_tag(room_key: &str) -> String {
    let k = norm_room_key(room_key);
    sha256_hex(&["QLPM-ROOM", &k])[..16].to_string()
}

/// Mã băm mật khẩu bảo vệ gỡ cài đặt / quản trị máy trạm.
pub fn admin_hash(password: &str) -> String {
    sha256_hex(&["QLPM-ADMIN-PW", password.trim()])
}

/// Mã thông báo dừng hợp lệ theo phút (dùng để báo cho Watchdog dừng an toàn khi gỡ cài đặt đúng mật khẩu).
pub fn stop_token(uninstall_hash: &str, epoch_min: u64) -> String {
    sha256_hex(&["QLPM-STOP", uninstall_hash, &epoch_min.to_string()])
}

pub fn current_epoch_min() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() / 60)
        .unwrap_or(0)
}

/// Sinh chuỗi ngẫu nhiên đủ dùng làm nonce (không cần crate rand).
pub fn make_nonce() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut out = String::new();
    for i in 0..4u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(t);
        h.write_u64(i);
        h.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}
