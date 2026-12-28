# Quản lí phòng máy AI (Open Source)

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)
[![Language: Rust](https://img.shields.io/badge/Language-Rust%202021-orange.svg)](https://www.rust-lang.org/)
[![Platform: Windows 10/11](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078D6.svg)](#cài-đặt-nhanh)
[![Ủng hộ tác giả](https://img.shields.io/badge/%E2%98%95-%E1%BB%A6ng%20h%E1%BB%99%20t%C3%A1c%20gi%E1%BA%A3-ff813f.svg)](#-ủng-hộ-tác-giả-mời-ly-cà-phê)

**Quản lí phòng máy AI** là phần mềm mã nguồn mở điều khiển, giám sát và tổ chức dạy học trong phòng máy tính **qua mạng LAN nội bộ (không cần Internet)**, hỗ trợ đầy đủ **Đa Cấp Học** từ Tiểu học, THCS, THPT đến Đại học / Cao đẳng / Trung tâm Tin học và Liên cấp.

> **Tác giả:** Nguyễn Biên Cương — Giáo viên môn Tin học, Trường THCS Nguyễn Đôn, xã Sơn Tịnh, tỉnh Quảng Ngãi.  
> **Giấy phép:** [GNU General Public License v3.0 (GPLv3)](LICENSE) — Miễn phí 100% cho mọi trường học và cộng đồng giáo dục.

---

## Tính năng nổi bật

- **100% Mạng LAN nội bộ:** Tự động dò tìm và kết nối máy trạm qua TCP (`8686`) / UDP (`45454`) theo mã phòng (`room_key`), không phụ thuộc Internet.
- **Hỗ trợ Đa Cấp Học:** Chuyển đổi 1 chạm trên thanh công cụ cho **Tiểu học (Khối 1–5)**, **THCS (Khối 6–9)**, **THPT (Khối 10–12)**, **Đại học / CĐ / Trung tâm (Năm 1–4, Chứng chỉ CNTT)** và **Liên cấp**, kèm sẵn ngân hàng câu hỏi mẫu theo từng khối.
- **Giám sát & Điều khiển thời gian thực:** Quan sát đồng thời 24–40 màn hình học sinh, trình chiếu màn hình giáo viên, khóa máy, che màn hình, khóa phím chuột, điều khiển từ xa và giám sát webcam.
- **Quản lí lớp học thông minh:** Nhập danh sách lớp nhanh từ vnEdu / SMAS / Excel (dán trực tiếp `Ctrl+V`), tự nhận diện khối lớp, tự xếp sơ đồ chỗ ngồi, gọi tên ngẫu nhiên và chấm điểm thực hành.
- **Truyền tệp, Thu bài & Chặn Web / Ứng dụng:** Phát đề thi và thu bài thực hành qua LAN không cần USB; chế độ thi thực hành có đếm ngược; chặn game và website giải trí (tự động đóng tab vi phạm ngay cả khi máy học sinh chạy bằng tài khoản thường).
- **Trò chơi học tập 3D toàn màn hình & AI Tạo đề:** Tích hợp 6 thế giới 3D toàn màn hình chạy trực tiếp trên máy học sinh thật (đến từng chặng bật câu hỏi trắc nghiệm, bắt buộc trả lời đúng để đi tiếp) và trợ lý AI (Google Gemini) tạo đề trắc nghiệm bám sát SGK.
- **Nâng cấp từ xa & Báo cáo hoạt động hằng ngày:** Bấm 1 chạm **Cập nhật MayTram** để đẩy bản mới xuống toàn phòng theo đợt chống nghẽn Switch; tự động ghi nhật ký và xuất báo cáo HTML / PDF theo từng máy, từng ngày.

---

## Cấu trúc mã nguồn (Cargo Workspace)

```text
.
├── common/      # Thư viện dùng chung (qlpm_common): giao thức TCP/UDP, chụp màn hình GDI
├── agent/       # Phần mềm Máy trạm học sinh (MayTram.exe): khay hệ thống, khóa màn, 3D game, tự nâng cấp
├── src/         # Phần mềm Máy chủ giáo viên (QuanLiPhongMay.exe): giao diện egui/eframe, máy chủ LAN
├── installer/   # Bộ cài đặt 1 tệp duy nhất (CaiDat_QuanLiPhongMay_Ver16.exe) nhúng cả 2 bản chạy
└── assets/      # Biểu tượng & tài nguyên ứng dụng
```

---

## Cài đặt nhanh (Dành cho giáo viên)

1. Tải tệp `CaiDat_QuanLiPhongMay_Ver16.exe` từ mục **Releases** của kho mã nguồn.
2. Trên **máy chủ giáo viên**: chạy bộ cài và chọn **Máy giáo viên**.
3. Trên **các máy học sinh**: chạy cùng bộ cài, chọn **Máy học sinh** và giữ chung **Mã phòng** (mặc định: `phongmay`).
4. Bộ cài tự động mở tường lửa Windows và đăng ký khởi động cùng hệ thống.

---

## Hướng dẫn tự biên dịch từ mã nguồn (Windows 10/11)

### Yêu cầu
- [Rust toolchain](https://rustup.rs/) (khuyên dùng `stable-x86_64-pc-windows-msvc`)
- Visual Studio Build Tools (Desktop development with C++)

### Thứ tự biên dịch 3 giai đoạn (Bắt buộc)

Vì `quan_li_phong_may` nhúng trực tiếp `target/release/MayTram.exe` (để cập nhật máy trạm 1 chạm qua LAN), và `qlpm_installer` nhúng cả hai tệp thực thi, vui lòng biên dịch theo đúng 3 bước sau trong PowerShell:

```powershell
# Bước 1: Biên dịch Máy trạm (MayTram.exe)
cargo build --release -p qlpm_agent

# Bước 2: Biên dịch Máy chủ giáo viên (nhúng MayTram.exe vừa build)
(Get-Item src\views_admin.rs).LastWriteTime = Get-Date
cargo build --release -p quan_li_phong_may

# Bước 3: Biên dịch Bộ cài đặt 1 tệp duy nhất (nhúng cả Máy chủ + Máy trạm)
(Get-Item installer\src\main.rs).LastWriteTime = Get-Date
cargo build --release -p qlpm_installer
```

Các tệp kết quả sẽ nằm tại thư mục `target\release\`:
- `target\release\MayTram.exe`
- `target\release\quan_li_phong_may.exe`
- `target\release\CaiDat_QuanLiPhongMay_Ver16.exe`

---

## Đóng góp mã nguồn

Mọi đóng góp sửa lỗi, bổ sung bộ câu hỏi cho các môn học / cấp học khác hoặc cải tiến giao diện đều được hoan nghênh! Xem thêm hướng dẫn tại [CONTRIBUTING.md](CONTRIBUTING.md).

## ☕ Ủng hộ tác giả (Mời ly cà phê)

Phần mềm **Quản lí phòng máy AI** được chia sẻ hoàn toàn miễn phí và mở mã nguồn theo giấy phép GNU GPLv3 cho cộng đồng giáo dục. Nếu phần mềm giúp ích cho công việc giảng dạy của thầy/cô và nhà trường, thầy/cô có thể mời tác giả một ly cà phê để tiếp thêm động lực duy trì và phát triển thêm nhiều tính năng mới:

<p align="center">
  <img src="assets/donate_qr.jpg" alt="Mã QR VietQR ủng hộ tác giả Nguyễn Biên Cương" width="280" />
</p>

<p align="center">
  <b>NGUYEN BIEN CUONG</b> · <b>Agribank</b> (Chi nhánh H. Sơn Tịnh - Quảng Ngãi)<br/>
  Số tài khoản: <code>4512215002890</code> (VietQR / NAPAS 24/7)
</p>

---

## Giấy phép

Dự án được phát hành theo giấy phép **GNU General Public License v3.0 (GPLv3)**.  
Bạn có quyền tự do sử dụng, học tập, sửa đổi và chia sẻ lại phần mềm; mọi phiên bản sửa đổi khi phân phối lại phải giữ nguyên thông tin tác giả gốc và mở mã nguồn theo cùng giấy phép GPLv3. Xem chi tiết tại [LICENSE](LICENSE).
