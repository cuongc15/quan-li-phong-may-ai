import { Document, Packer, Paragraph, TextRun, AlignmentType } from 'docx';

export type SampleTemplateKey = 'mixed' | 'mc_only';

export interface SampleExamTemplate {
  key: SampleTemplateKey;
  label: string;
  fileNameBase: string;
  summary: string;
  subject: string;
  grade: string;
  mcPoints: number;
  essayPoints: number;
  rawText: string;
}

export const SAMPLE_EXAM_TEMPLATES: Record<SampleTemplateKey, SampleExamTemplate> = {
  mixed: {
    key: 'mixed',
    label: 'Đề hỗn hợp (Trắc nghiệm + Tự luận)',
    fileNameBase: 'De_Mau_Chuan_TracNghiem_TuLuan',
    summary: 'Gồm 6 câu Trắc nghiệm (7đ) + 2 câu Tự luận (3đ), ngăn cách bằng HẾT và đáp án đầy đủ bên dưới.',
    subject: 'Tin học',
    grade: 'Lớp 8',
    mcPoints: 7,
    essayPoints: 3,
    rawText: `TRƯỜNG THCS MẪU CHUẨN
ĐỀ KIỂM TRA GIỮA KỲ I - NĂM HỌC 2025 - 2026
Môn: Tin học - Lớp 8
Thời gian làm bài: 45 phút

I. Phần trắc nghiệm (7.0 điểm)
Câu 1(NB): Chiếc máy tính cơ học đầu tiên có tên là gì?
A. Pascaline.
B. Babbage.
C. Charles.
D. Digitus.

Câu 2(NB): Thành phần điện tử chính trong máy tính thế hệ thứ nhất là gì?
A. Bóng bán dẫn.
B. Đèn điện tử chân không.
C. Mạch tích hợp.
D. Bộ vi xử lý.

Câu 3(NB): Thông tin số là thông tin được mã hóa thành gì?
A. Các dãy bit.
B. Các bức ảnh.
C. Các dòng điện.
D. Các đoạn phim.

Câu 4(TH): Đặc điểm nào sau đây KHÔNG thuộc về thông tin số?
A. Nhiều người có thể truy cập đồng thời.
B. Chỉ cho phép một người sử dụng tại một thời điểm.
C. Có công cụ hỗ trợ tìm kiếm, xử lý, chuyển đổi hiệu quả.
D. Có thể truy cập từ xa nếu được phép.

Câu 5(VD): Nguồn thông tin nào đáng tin cậy nhất khi tìm hiểu quy định của Bộ Giáo dục?
A. Bài viết cá nhân trên mạng xã hội không ghi nguồn.
B. Cổng thông tin điện tử có tên miền .gov.vn của cơ quan nhà nước.
C. Tin nhắn truyền miệng trong nhóm trò chuyện.
D. Quảng cáo trực tuyến trên trang web không rõ chủ sở hữu.

Câu 6(NB): Hành động nào sau đây KHÔNG vi phạm đạo đức và pháp luật khi dùng công nghệ số?
A. Đăng tải thông tin sai sự thật lên mạng.
B. Ghi âm trái phép cuộc trò chuyện của người khác.
C. Tải bài trình chiếu của người khác về rồi nhận là của mình.
D. Tặng đĩa nhạc có bản quyền em đã mua hợp pháp cho bạn.

II. Phần tự luận (3.0 điểm)
Câu 7(TH): Em hãy nêu 3 đặc điểm chính của thông tin số.
Câu 8(VD): Bạn An tự ý tải ảnh của bạn Khoa về chỉnh sửa rồi dùng trong bài thuyết trình mà không xin phép. Theo em, bạn An làm đúng hay sai? Vì sao?

-----------HẾT----------
Thí sinh không được sử dụng tài liệu. Cán bộ coi thi không giải thích gì thêm.

ĐÁP ÁN
1.A  2.B  3.A  4.B  5.B  6.D

câu 7. Ba đặc điểm chính của thông tin số gồm: dễ dàng được nhân bản và lan truyền nhanh chóng; khó bị xóa bỏ hoàn toàn; có thể truy cập từ xa và nhiều người cùng truy cập đồng thời nếu được phép.
câu 8. Bạn An làm sai. Vì ảnh do bạn Khoa chụp thuộc quyền tác giả của Khoa; việc tự ý chỉnh sửa và sử dụng khi chưa được sự đồng ý của tác giả là vi phạm bản quyền và thiếu tôn trọng trong môi trường số.`
  },
  mc_only: {
    key: 'mc_only',
    label: 'Đề 100% Trắc nghiệm (10 điểm)',
    fileNameBase: 'De_Mau_Chuan_TracNghiem_100',
    summary: 'Gồm 5 câu Trắc nghiệm (10đ), ngăn cách bằng HẾT và bảng đáp án dạng 1.A 2.B bên dưới.',
    subject: 'Toán học',
    grade: 'Lớp 9',
    mcPoints: 10,
    essayPoints: 0,
    rawText: `TRƯỜNG THCS MẪU CHUẨN
ĐỀ KIỂM TRA 15 PHÚT - MÔN TOÁN 9
Thời gian làm bài: 15 phút

I. Phần trắc nghiệm (10.0 điểm)
Câu 1: Đồ thị hàm số y = 2x - 3 đi qua điểm nào dưới đây?
A. M(1; -1)
B. N(0; 3)
C. P(2; 2)
D. Q(-1; -1)

Câu 2: Phương trình bậc hai ax² + bx + c = 0 (a ≠ 0) có nghiệm kép khi và chỉ khi:
A. Δ > 0
B. Δ = 0
C. Δ < 0
D. a và c trái dấu

Câu 3: Cho đường tròn (O; 5cm). Dây cung AB dài 8cm. Khoảng cách từ tâm O đến dây AB bằng:
A. 3 cm
B. 4 cm
C. 2 cm
D. 3.5 cm

Câu 4: Nghiệm của hệ phương trình { 2x + y = 5 ; x - y = 1 } là:
A. (2; 1)
B. (1; 2)
C. (3; -1)
D. (-2; 1)

Câu 5: Căn bậc hai số học của 64 là:
A. -8
B. 8
C. 32
D. ±8

-----------HẾT----------

ĐÁP ÁN
1.A  2.B  3.A  4.A  5.B`
  }
};

function triggerBlobDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/**
 * Generate a genuine Word (.docx) file matching the exact parser specification.
 * Teachers can open this in Microsoft Word, edit questions/answers, and upload directly back.
 */
export async function downloadSampleDocx(templateKey: SampleTemplateKey = 'mixed'): Promise<string> {
  const template = SAMPLE_EXAM_TEMPLATES[templateKey];
  const lines = template.rawText.split('\n');

  const paragraphs = lines.map((line) => {
    const trimmed = line.trim();
    const isHeader =
      trimmed.startsWith('TRƯỜNG ') ||
      trimmed.startsWith('ĐỀ KIỂM TRA') ||
      trimmed === 'ĐÁP ÁN';
    const isSection =
      /^I\.\s+/i.test(trimmed) ||
      /^II\.\s+/i.test(trimmed);
    const isHet = /HẾT/.test(trimmed);
    const isQuestionStart = /^(?:Câu|Bài|Question)\s*\d+/i.test(trimmed);

    if (isQuestionStart) {
      const colonIdx = trimmed.indexOf(':');
      if (colonIdx > 0 && colonIdx < 24) {
        return new Paragraph({
          spacing: { before: 120, after: 40 },
          children: [
            new TextRun({
              text: trimmed.slice(0, colonIdx + 1),
              bold: true,
              font: 'Times New Roman',
              size: 26 // 13pt
            }),
            new TextRun({
              text: trimmed.slice(colonIdx + 1),
              font: 'Times New Roman',
              size: 26
            })
          ]
        });
      }
    }

    return new Paragraph({
      alignment: isHeader || isHet ? AlignmentType.CENTER : AlignmentType.LEFT,
      spacing: {
        before: isSection ? 180 : isHeader ? 60 : 40,
        after: isSection ? 80 : 40
      },
      children: [
        new TextRun({
          text: line,
          bold: isHeader || isSection || isHet,
          font: 'Times New Roman',
          size: isHeader ? 28 : 26
        })
      ]
    });
  });

  const doc = new Document({
    sections: [
      {
        properties: {},
        children: paragraphs
      }
    ]
  });

  const blob = await Packer.toBlob(doc);
  const filename = `${template.fileNameBase}.docx`;
  triggerBlobDownload(blob, filename);
  return filename;
}

/**
 * Download plain text (.txt) sample exam template.
 */
export function downloadSampleTxt(templateKey: SampleTemplateKey = 'mixed'): string {
  const template = SAMPLE_EXAM_TEMPLATES[templateKey];
  const blob = new Blob(['\uFEFF' + template.rawText], { type: 'text/plain;charset=utf-8' });
  const filename = `${template.fileNameBase}.txt`;
  triggerBlobDownload(blob, filename);
  return filename;
}
