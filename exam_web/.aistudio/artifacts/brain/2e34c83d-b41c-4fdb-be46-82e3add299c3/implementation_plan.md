# Cổng Vào Thi Không Cần Tài Khoản & Trung Tâm Đề Mẫu Chuẩn (.docx)

Cho phép học sinh vào làm bài thi ngay lập tức bằng mã đề, danh sách đề đang mở hoặc link chia sẻ mà không cần đăng ký/đăng nhập tài khoản, đồng thời bổ sung hướng dẫn trực quan và tính năng tải file Word mẫu chuẩn (.docx) giúp giáo viên soạn và bóc tách đề chính xác 100%.

## Quyết Định Thiết Kế & Lựa Chọn Mặc Định

> [!IMPORTANT] Do thầy cô bỏ qua phần câu hỏi làm rõ, kế hoạch này áp dụng các phương án tối ưu nhất cho bối cảnh lớp học và phòng máy tính. Thầy cô có thể phản hồi để điều chỉnh trước khi tiến hành xây dựng.

- **Luồng truy cập không cần tài khoản (Mặc định đề xuất):** Mở thẳng **Cổng Vào Thi Nhanh** ngay khi truy cập ứng dụng (nhập mã đề hoặc chọn đề đang mở), không bắt buộc màn hình đăng nhập; nút **Đăng nhập Giáo viên** luôn sẵn sàng ở thanh điều hướng trên cùng.
- **Thông tin thí sinh trước giờ làm bài (Mặc định đề xuất):** Thu thập gọn 4 trường cốt lõi gồm **Họ và tên**, **Lớp**, **Tiết học** (Tiết 1–8) và **Số máy** (tùy chọn), kèm mật khẩu phòng thi nếu giáo viên có cài đặt. Không tạo tài khoản, không lưu phiên đăng nhập dai dẳng trên trình duyệt phòng máy.
- **Trải nghiệm Đề mẫu chuẩn (Mặc định đề xuất):** Hiển thị khung hướng dẫn cấu trúc trực quan ngay trong mục Tạo đề thi kèm 3 thao tác một chạm: **Tải file Word chuẩn (.docx)** (mở sửa bằng Microsoft Word rồi tải ngược lại hệ thống), **Tải file văn bản (.txt)** và **Chèn mẫu vào khung bóc tách thử ngay**.

---

## 1. Tổng Quan & Giá Trị Cốt Lõi

- **Ứng dụng giải quyết điều gì:** Loại bỏ hoàn toàn rào cản đăng ký/quên mật khẩu cho học sinh khi làm bài kiểm tra, xử lý dứt điểm tình trạng kẹt tài khoản học sinh tiết trước trên máy tính dùng chung, và cung cấp bộ khung đề mẫu chuẩn để giáo viên soạn đề trắc nghiệm + tự luận một lần là hệ thống tự nhận diện trọn vẹn câu hỏi và đáp án.
- **Đối tượng sử dụng:**
  - **Học sinh (Khách không tài khoản):** Vào thi trong phòng máy theo tiết hoặc tại nhà qua mã phòng thi/link giáo viên gửi.
  - **Giáo viên (Có tài khoản):** Tải đề mẫu `.docx`, biên soạn câu hỏi/đáp án, tải lên để phát hành phòng thi và chấm điểm tự động trên sổ điểm Cloud Firestore.
- **Lợi ích chính:** Rút thời gian chuẩn bị vào thi của cả lớp xuống dưới 15 giây; bài làm vẫn đồng bộ thời gian thực về bảng điểm giáo viên đầy đủ Họ tên, Lớp, Tiết học, Số máy.

---

## 2. Trải Nghiệm Người Dùng & Thiết Kế Giao Diện

### Các Luồng Tương Tác Chính

1. **Luồng Học sinh vào thi không cần tài khoản (Trang chủ công khai):**
   - Học sinh mở trang web → Thấy ngay **Cổng Vào Thi Trực Tuyến** với ô nhập **Mã phòng thi** nổi bật ở trung tâm và danh sách các đề thi đang mở bên dưới (có bộ lọc theo Khối lớp và Môn học).
   - Khi nhập mã đề hợp lệ, bấm vào một thẻ đề thi, hoặc mở thẳng đường dẫn chia sẻ (`?code=...`), hệ thống chuyển ngay sang **Màn hình điểm danh vào phòng thi** (hỗ trợ trạng thái đang tải đồng bộ Firestore nếu vừa mở link).
   - Học sinh nhập **Họ và tên**, **Lớp**, chọn **Tiết học**, điền **Số máy** (không bắt buộc SBD/tài khoản) → Bấm **Bắt đầu làm bài**.
   - Làm bài (trắc nghiệm + tự luận) và nộp bài → Điểm trắc nghiệm & tự luận lưu thẳng lên Cloud Firestore và hiện kết quả ngay (theo cấu hình xem điểm của giáo viên).
   - Sau khi xem điểm, bấm **Hoàn tất & Nhường máy cho bạn tiếp theo** để xóa sạch phiên tạm trong bộ nhớ và quay về Cổng vào thi trống sạch.

2. **Luồng Giáo viên đăng nhập & quản trị:**
   - Từ thanh điều hướng trên cùng, giáo viên bấm **Đăng nhập Giáo viên** → Mở giao diện đăng nhập/đăng ký hiện có.
   - Sau khi đăng nhập với vai trò Giáo viên, toàn bộ khu vực Quản trị (Trang chủ, Tạo đề thi, Quản lý & Bảng điểm) hiển thị bình thường, tách biệt hoàn toàn với luồng học sinh khách.

3. **Luồng Giáo viên xem & tải Đề mẫu chuẩn (.docx):**
   - Trong màn hình **Tạo Đề Thi**, thêm khu vực **Hướng dẫn định dạng & Tải Đề Mẫu Chuẩn** gọn gàng (có thể mở modal xem chi tiết cấu trúc).
   - Trình bày trực quan 4 phần cấu trúc chuẩn bằng bố cục rõ ràng, dễ đối chiếu:
     1. **Phần I – Trắc nghiệm:** `I. Phần trắc nghiệm`, câu hỏi dạng `Câu 1:` hoặc `Câu 1(NB):`, 4 lựa chọn `A.` `B.` `C.` `D.`
     2. **Phần II – Tự luận (nếu có):** `II. Phần tự luận`, các câu nối tiếp như `Câu 37:`, `Câu 38:`...
     3. **Dòng kết thúc đề:** `-----------HẾT----------`
     4. **Phần Đáp án (sau chữ HẾT cuối cùng):** Trắc nghiệm dạng `1.A  2.B  3.C  4.D`, tự luận dạng `câu 37. câu trả lời chuẩn...`
   - Cung cấp 3 nút hành động tức thì: **Tải file Word mẫu (.docx)** (tạo tệp Word chuẩn có thể chỉnh sửa và tải lên lại), **Tải mẫu (.txt)**, và **Nạp mẫu vào khung soạn**.

### Ngôn Ngữ Thiết Kế & Thị Giác

- **Phong cách thẩm mỹ:** Giáo dục hiện đại, gọn gàng, tin cậy (EdTech sáng sủa, tập trung cao vào nội dung thi và thao tác nhanh).
- **Bảng màu (tỷ lệ 60–30–10):**
  - *60% Nền trung tính:* Nền trắng xám dịu (`#F8FAFC` / `bg-slate-50`) giảm mỏi mắt khi học sinh đọc đề lâu.
  - *30% Bề mặt cấu trúc:* Thẻ trắng sắc nét (`#FFFFFF`) kết hợp đường viền mảnh (`#E2E8F0` / `border-slate-200`), phân tách bằng khoảng trắng thoáng thay vì lồng nhiều hộp viền.
  - *10% Điểm nhấn chức năng:* Xanh dương giáo dục (`#2563EB`) cho hành động chính của giáo viên & nhập mã phòng thi; Xanh ngọc (`#059669`) cho nút bắt đầu/nộp bài thi của học sinh; Cảnh báo rõ ràng bằng biểu tượng kèm nhãn văn bản (không chỉ dựa vào màu).
- **Chữ viết & Phân cấp:**
  - Giữ cặp phông chữ đã cấu hình của ứng dụng (`Outfit` cho tiêu đề hiển thị, `Plus Jakarta Sans` cho nội dung đề và biểu mẫu), số liệu thời gian/điểm dùng chữ số thẳng hàng (`tabular-nums`), mã phòng thi dùng phông monospace rõ nét.
  - Metadata trên thẻ đề thi (Môn học · Khối lớp · Thời lượng · Cấu trúc câu) trình bày bằng văn bản sạch phân cách bởi dấu `·`, loại bỏ các cụm nhãn dạng viên thuốc xếp chồng gây rối mắt và bỏ các chấm tròn nhấp nháy trang trí.
- **Thanh điều hướng (Top Bar) 3 vùng rõ ràng:**
  - *Vùng trái:* Biểu trưng tên hệ thống một dòng gọn gàng.
  - *Vùng giữa:* Các liên kết điều hướng một dòng (khi là Khách: Cổng vào thi, Hướng dẫn vào thi; khi là Giáo viên: Trang chủ, Tạo đề thi, Quản lý & Điểm số).
  - *Vùng phải:* Một nút hành động chính duy nhất (**Đăng nhập Giáo viên** khi chưa đăng nhập, hoặc cụm tài khoản khi đã đăng nhập).
- **Phản hồi tương tác:** Phản hồi bấm/lọc mượt dưới 200ms; có trạng thái chờ đồng bộ Cloud khi mở link `?code=...`, thông báo lỗi mã đề trực tiếp ngay dưới ô nhập (thay thế hoàn toàn `window.alert` / `window.prompt`), và hộp thông báo xác nhận khi tải file Word mẫu thành công.

---

## 3. Các Quyết Định Sản Phẩm & Đánh Đổi Chính

- **Quyết định 1: Phiên khách tạm thời trong bộ nhớ (Ephemeral Guest Session) thay vì lưu vào localStorage**
  - *Giải pháp chọn:* Lưu thông tin học sinh không tài khoản trong trạng thái React tạm thời cho phiên làm bài hiện tại, không ghi đè khóa đăng nhập vĩnh viễn của trình duyệt.
  - *Lý do:* Giải quyết triệt để vấn đề phòng máy nhiều tiết liên tiếp; khi học sinh nộp bài xong hoặc tải lại trang (F5), máy trở về trạng thái sạch sẵn sàng cho học sinh tiết sau mà không cần thao tác đăng xuất rườm rà.
  - *Phương án đã cân nhắc:* Tự động tạo tài khoản ẩn lưu vào `localStorage` và Firestore `/users` — loại bỏ vì gây rác dữ liệu người dùng và khiến học sinh tiết sau dính nhầm tên bạn tiết trước.

- **Quyết định 2: Xuất file Đề mẫu dạng Word `.docx` chuẩn (OOXML) trực tiếp tại trình duyệt**
  - *Giải pháp chọn:* Sử dụng thư viện tạo tệp Word chuẩn (`docx`) để xuất ra file `.docx` thật có định dạng tiêu đề, câu hỏi trắc nghiệm, tự luận, dòng `HẾT` và khối đáp án chuẩn.
  - *Lý do:* Giáo viên mở bằng Microsoft Word/WPS/Google Docs không bị cảnh báo định dạng, chỉnh sửa tự nhiên và khi tải lại vào trình bóc tách Word (`mammoth`) của ứng dụng sẽ nhận diện chính xác 100%.
  - *Phương án đã cân nhắc:* Chỉ xuất file `.txt` hoặc HTML giả đuôi `.doc` — loại bỏ vì trình bóc tách Word hiện tại đọc định dạng `.docx` thực thụ.

- **Quyết định 3: Cho phép nộp bài Khách thẳng lên Cloud Firestore**
  - *Giải pháp chọn:* Giữ nguyên cơ chế đọc `/exams` công khai và ghi `/submissions` hợp lệ (có `studentName`, `examId`, `labPeriod`, `computerNumber`, `score`) mà không ép buộc đăng nhập tài khoản học sinh, đồng thời giữ rào chắn đăng nhập cho toàn bộ thao tác tạo/xóa đề và xem bảng điểm của giáo viên.
  - *Lý do:* Tối ưu tốc độ vào thi cho lớp học đông học sinh, đồng thời đảm bảo giáo viên vẫn nhận bài nộp thời gian thực trên bảng điểm.

---

## 4. Kiến Trúc Kỹ Thuật & Chiến Lược Dữ Liệu

### Sơ Đồ Kiến Trúc Hệ Thống

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│                       CỔNG ĐỊNH TUYẾN ỨNG DỤNG (APP SHELL)                   │
│   Đọc tham số ?code=XYZ  •  Đồng bộ Realtime Firestore  •  Quản lý vai trò   │
└───────────────┬──────────────────────────────────────────────┬───────────────┘
                │                                              │
      [Chưa đăng nhập / Khách]                       [Giáo viên đã đăng nhập]
                │                                              │
                ▼                                              ▼
┌───────────────────────────────────────┐    ┌─────────────────────────────────┐
│    CỔNG VÀO THI NHANH (KHÔNG TK)      │    │   KHÔNG GIAN GIÁO VIÊN          │
│  • Ô nhập Mã phòng thi (focus chính)  │    │  • Trang chủ & Kho đề thi       │
│  • Danh sách đề đang mở + Lọc Khối    │    │  • Trình Tạo Đề Thi AI          │
│  • Nút "Đăng nhập Giáo viên"          │    │    └─ Modal/Khung Đề Mẫu Chuẩn  │
└───────────────┬───────────────────────┘    │       + Xuất Word (.docx/.txt)  │
                │ Chọn đề / Nhập mã / ?code  │  • Quản lý & Sổ điểm Realtime   │
                ▼                            └────────────────┬────────────────┘
┌───────────────────────────────────────┐                     │
│   ĐIỂM DANH VÀO PHÒNG THI (TẠM THỜI)  │                     │
│  • Họ tên, Lớp, Tiết học, Số máy      │                     │
│  • Kiểm tra mật khẩu đề (nếu có)      │                     │
│  • Tạo phiên guestStudent trong RAM   │                     │
└───────────────┬───────────────────────┘                     │
                │ Bắt đầu làm bài                             │
                ▼                                             │
┌───────────────────────────────────────┐                     │
│     PHÒNG THI TRỰC TUYẾN HỌC SINH     │                     │
│  • Làm TN + Tự luận, Đếm ngược, Tab   │                     │
│  • Chấm điểm & Xem kết quả tức thì    │                     │
│  • Nút "Nhường máy cho bạn tiếp theo" │                     │
└───────────────┬───────────────────────┘                     │
                │ Lưu bài nộp (Submission)                    │ Đọc/Ghi Đề & Điểm
                ▼                                             ▼
┌──────────────────────────────────────────────────────────────────────────────┐
│             LỚP LƯU TRỮ & ĐỒNG BỘ (StorageService + Firestore)               │
│   Collection /exams (Đọc công khai)  •  Collection /submissions (Nộp bài)    │
│   Collection /users (Tài khoản GV)   •  Local cache + Tombstone đề đã xóa    │
└──────────────────────────────────────────────────────────────────────────────┘
```

### Mô Hình Dữ Liệu & Trạng Thái

- **Phiên Khách (`guestStudent`):** Đối tượng `UserProfile` tạm thời với `role: 'student'` chỉ tồn tại trong bộ nhớ phiên thi hiện tại (không ghi vào `localStorage` tài khoản), mang theo `fullName`, `className`, `grade`, `labPeriod`, `computerNumber`.
- **Liên kết mã đề chờ xử lý (`pendingExamCode`):** Lưu mã từ tham số URL `?code=XYZ` ngay lúc tải trang; ngay khi dữ liệu `/exams` từ Cloud Firestore tải xong, tự động khớp mã và đưa thẳng thí sinh vào màn hình điểm danh của đề đó (hoặc báo rõ nếu mã không tồn tại).
- **Bản ghi Bài nộp (`ExamSubmission`):** Lưu trực tiếp vào Firestore `/submissions` gồm `examId`, `studentName`, `studentClass`, `labPeriod`, `computerNumber`, đáp án TN/TL, điểm số và nhật ký giám sát tab.
- **Trình tạo tệp Word mẫu (`DocxTemplateGenerator`):** Đóng gói trực tiếp các mẫu đề chuẩn (mẫu hỗn hợp Trắc nghiệm + Tự luận có `-----------HẾT----------` và đáp án `1.D` / `câu 37. ...`, hoặc mẫu thuần Trắc nghiệm) thành tệp `.docx` hợp lệ tải ngay về máy giáo viên.

### Ánh Xạ Tương Tác & Xử Lý Trạng Thái

| Khu vực tương tác | Hành động người dùng | Chuyển đổi trạng thái & Xử lý |
| :--- | :--- | :--- |
| **Cổng Vào Thi Nhanh** | Nhập mã đề & bấm *Vào phòng thi* | Chuẩn hóa in hoa, tìm trong danh sách `exams`; nếu khớp mở màn hình Điểm danh, nếu sai hiện lỗi nội tuyến ngay dưới ô nhập (không dùng `alert`). |
| **Cổng Vào Thi Nhanh** | Lọc theo Khối lớp / Môn học & chọn thẻ đề | Lọc danh sách `exams` theo thời gian thực; bấm *Vào làm bài* chuyển sang màn hình Điểm danh với đề đã chọn. |
| **Liên kết chia sẻ `?code=`** | Học sinh mở link trên máy chưa đăng nhập | Giữ `pendingExamCode`, hiện trạng thái tải ngắn khi đồng bộ Firestore, tự mở màn hình Điểm danh khi tìm thấy đề. |
| **Màn hình Điểm danh** | Điền Họ tên, Lớp, Tiết, Số máy & bấm *Bắt đầu* | Kiểm tra trường bắt buộc và mật khẩu đề (nếu giáo viên bật); khởi tạo `guestStudent` trong RAM và vào thẳng chế độ làm bài (bỏ qua bước nhập lại thông tin trong phòng thi). |
| **Phòng thi (sau khi nộp)** | Bấm *Hoàn tất & Nhường máy* | Xóa `guestStudent`, xóa `activeExamForStudent`, làm sạch tham số `?code=` trên URL và quay về Cổng Vào Thi Nhanh trống sạch. |
| **Thanh điều hướng** | Bấm *Đăng nhập Giáo viên* | Mở màn hình đăng nhập/đăng ký (có nút quay lại Cổng vào thi học sinh bất cứ lúc nào). |
| **Trung tâm Đề Mẫu** | Bấm *Xem Đề Mẫu*, *Tải Word (.docx)*, *Tải (.txt)* hoặc *Chèn mẫu* | Mở hộp thoại minh họa cấu trúc 4 phần, tạo và tải tệp `.docx`/`.txt` tức thì, hoặc điền sẵn đề mẫu vào khung soạn và chạy bóc tách thử ngay. |
