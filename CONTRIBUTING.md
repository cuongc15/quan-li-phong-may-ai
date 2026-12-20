# Hướng dẫn đóng góp cho Quản lí phòng máy AI

Cảm ơn bạn đã quan tâm đóng góp cho dự án mã nguồn mở **Quản lí phòng máy AI**!

## Cách đóng góp

1. **Fork** kho mã nguồn này và tạo nhánh mới từ `main`:
   ```bash
   git checkout -b feat/ten-tinh-nang
   ```
2. Chỉnh sửa mã nguồn và đảm bảo biên dịch thành công cả 3 giai đoạn trên Windows:
   ```powershell
   cargo build --release -p qlpm_agent
   (Get-Item src\views_admin.rs).LastWriteTime = Get-Date
   cargo build --release -p quan_li_phong_may
   (Get-Item installer\src\main.rs).LastWriteTime = Get-Date
   cargo build --release -p qlpm_installer
   ```
3. Kiểm tra không đưa tệp nhị phân (`*.exe`), tệp cấu hình cá nhân (`state.json`, `agent.json`), API key hoặc dữ liệu học sinh thật vào commit.
4. Tạo **Pull Request** mô tả rõ thay đổi và cách kiểm thử.

## Báo lỗi (Issues)

Khi gửi báo lỗi, vui lòng kèm theo:
- Phiên bản phần mềm (xem ở thanh trạng thái dưới cùng hoặc mục *Giới thiệu*).
- Phiên bản Windows của máy giáo viên và máy trạm.
- Các bước tái hiện lỗi và ảnh chụp màn hình / nhật ký lỗi (nếu có).
