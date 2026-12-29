import React, { useState } from 'react';
import {
  X,
  Download,
  FileText,
  CheckCircle2,
  Copy,
  Sparkles,
  BookOpen
} from 'lucide-react';
import {
  SAMPLE_EXAM_TEMPLATES,
  SampleTemplateKey,
  downloadSampleDocx,
  downloadSampleTxt
} from '../utils/sampleDocx';

export interface SampleExamGuideModalProps {
  isOpen: boolean;
  onClose: () => void;
  onInsertSample?: (rawText: string, meta: { subject: string; grade: string; mcPoints: number; essayPoints: number }) => void;
}

export const SampleExamGuideModal: React.FC<SampleExamGuideModalProps> = ({
  isOpen,
  onClose,
  onInsertSample
}) => {
  const [selectedKey, setSelectedKey] = useState<SampleTemplateKey>('mixed');
  const [isDownloadingDocx, setIsDownloadingDocx] = useState(false);
  const [feedbackMsg, setFeedbackMsg] = useState('');

  if (!isOpen) return null;

  const activeTemplate = SAMPLE_EXAM_TEMPLATES[selectedKey];

  const showToast = (msg: string) => {
    setFeedbackMsg(msg);
    setTimeout(() => setFeedbackMsg(''), 3500);
  };

  const handleDownloadWord = async () => {
    setIsDownloadingDocx(true);
    try {
      const filename = await downloadSampleDocx(selectedKey);
      showToast(`Đã tải tệp Word chuẩn "${filename}". Thầy cô mở bằng Word sửa nội dung rồi tải lên lại nhé!`);
    } catch {
      showToast('Không thể tạo tệp Word lúc này. Thầy cô vui lòng thử tải bản .txt.');
    } finally {
      setIsDownloadingDocx(false);
    }
  };

  const handleDownloadTxt = () => {
    const filename = downloadSampleTxt(selectedKey);
    showToast(`Đã tải tệp văn bản mẫu "${filename}".`);
  };

  const handleCopyText = async () => {
    try {
      await navigator.clipboard.writeText(activeTemplate.rawText);
      showToast('Đã sao chép toàn bộ nội dung đề mẫu chuẩn vào bộ nhớ tạm.');
    } catch {
      showToast('Không thể sao chép tự động, thầy cô có thể bấm tải file mẫu.');
    }
  };

  const handleInsertIntoEditor = () => {
    if (onInsertSample) {
      onInsertSample(activeTemplate.rawText, {
        subject: activeTemplate.subject,
        grade: activeTemplate.grade,
        mcPoints: activeTemplate.mcPoints,
        essayPoints: activeTemplate.essayPoints
      });
      onClose();
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-slate-900/60 backdrop-blur-xs overflow-y-auto"
      onClick={onClose}
    >
      <div
        className="bg-white rounded-2xl max-w-4xl w-full shadow-2xl border border-slate-200 overflow-hidden my-6 flex flex-col max-h-[90vh]"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="px-6 py-5 border-b border-slate-200 flex items-start justify-between gap-4 bg-slate-50/70">
          <div>
            <div className="flex items-center gap-2 text-xs font-semibold text-blue-700 mb-1">
              <BookOpen className="w-4 h-4" />
              <span>Hướng dẫn cấu trúc đề thi chuẩn</span>
            </div>
            <h2 className="text-xl font-bold text-slate-900 tracking-tight" style={{ fontFamily: "'Outfit', sans-serif" }}>
              Đề Mẫu Chuẩn & Tải Tệp Word (.docx)
            </h2>
            <p className="text-xs text-slate-500 mt-1">
              Soạn đề theo đúng 4 quy tắc bên dưới để hệ thống tự động tách câu hỏi, phân loại Trắc nghiệm / Tự luận và ghép đáp án chuẩn xác 100%.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Đóng hộp thoại đề mẫu"
            className="w-9 h-9 rounded-lg border border-slate-200 bg-white text-slate-500 hover:text-slate-900 hover:bg-slate-100 flex items-center justify-center shrink-0 cursor-pointer transition-colors"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="p-6 overflow-y-auto space-y-6">
          {/* 4-Step Structural Rules */}
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3">
            <div className="p-4 rounded-xl bg-slate-50 border border-slate-200 space-y-1.5">
              <div className="text-xs font-bold text-blue-700">01. Phần Trắc nghiệm</div>
              <p className="text-xs text-slate-600 leading-relaxed">
                Đặt dòng tiêu đề <code className="font-mono text-slate-900 font-semibold">I. Phần trắc nghiệm</code>. Mỗi câu bắt đầu bằng <code className="font-mono text-slate-900 font-semibold">Câu 1:</code> và 4 đáp án <code className="font-mono text-slate-900 font-semibold">A. B. C. D.</code>
              </p>
            </div>

            <div className="p-4 rounded-xl bg-slate-50 border border-slate-200 space-y-1.5">
              <div className="text-xs font-bold text-blue-700">02. Phần Tự luận (nếu có)</div>
              <p className="text-xs text-slate-600 leading-relaxed">
                Đặt dòng tiêu đề <code className="font-mono text-slate-900 font-semibold">II. Phần tự luận</code>. Các câu đánh số tiếp theo như <code className="font-mono text-slate-900 font-semibold">Câu 7:</code>, không cần phương án A/B/C/D.
              </p>
            </div>

            <div className="p-4 rounded-xl bg-slate-50 border border-slate-200 space-y-1.5">
              <div className="text-xs font-bold text-blue-700">03. Dòng ngăn cách cuối đề</div>
              <p className="text-xs text-slate-600 leading-relaxed">
                Đặt chữ <code className="font-mono text-slate-900 font-semibold">-----------HẾT----------</code> ở cuối đề. Hệ thống tự động tìm phần đáp án ngay sau chữ HẾT cuối cùng.
              </p>
            </div>

            <div className="p-4 rounded-xl bg-slate-50 border border-slate-200 space-y-1.5">
              <div className="text-xs font-bold text-blue-700">04. Khối Đáp án chuẩn</div>
              <p className="text-xs text-slate-600 leading-relaxed">
                Trắc nghiệm viết <code className="font-mono text-slate-900 font-semibold">1.A 2.B 3.D</code>. Tự luận viết mỗi câu một dòng dạng <code className="font-mono text-slate-900 font-semibold">câu 7. câu trả lời...</code>
              </p>
            </div>
          </div>

          {/* Template Selector + Action Row */}
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 pt-1">
            <div className="inline-flex items-center gap-1 p-1 bg-slate-100 rounded-lg self-start">
              <button
                type="button"
                onClick={() => setSelectedKey('mixed')}
                className={`px-3 py-1.5 rounded-md text-xs font-semibold transition-colors whitespace-nowrap cursor-pointer ${
                  selectedKey === 'mixed'
                    ? 'bg-white text-slate-900 shadow-xs'
                    : 'text-slate-600 hover:text-slate-900'
                }`}
              >
                Trắc nghiệm + Tự luận
              </button>
              <button
                type="button"
                onClick={() => setSelectedKey('mc_only')}
                className={`px-3 py-1.5 rounded-md text-xs font-semibold transition-colors whitespace-nowrap cursor-pointer ${
                  selectedKey === 'mc_only'
                    ? 'bg-white text-slate-900 shadow-xs'
                    : 'text-slate-600 hover:text-slate-900'
                }`}
              >
                100% Trắc nghiệm
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={handleDownloadWord}
                disabled={isDownloadingDocx}
                className="px-4 py-2 rounded-lg bg-blue-600 hover:bg-blue-700 disabled:bg-blue-400 text-white text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer whitespace-nowrap"
              >
                <Download className="w-3.5 h-3.5" />
                <span>{isDownloadingDocx ? 'Đang tạo file Word...' : 'Tải file Word mẫu (.docx)'}</span>
              </button>

              <button
                type="button"
                onClick={handleDownloadTxt}
                className="px-3.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 text-slate-700 text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer whitespace-nowrap"
              >
                <FileText className="w-3.5 h-3.5" />
                <span>Tải mẫu (.txt)</span>
              </button>

              <button
                type="button"
                onClick={handleCopyText}
                className="px-3.5 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-50 text-slate-700 text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer whitespace-nowrap"
              >
                <Copy className="w-3.5 h-3.5" />
                <span>Sao chép văn bản</span>
              </button>
            </div>
          </div>

          {feedbackMsg && (
            <div className="px-4 py-2.5 rounded-xl bg-emerald-50 border border-emerald-200 text-emerald-800 text-xs font-medium flex items-center gap-2">
              <CheckCircle2 className="w-4 h-4 text-emerald-600 shrink-0" />
              <span>{feedbackMsg}</span>
            </div>
          )}

          {/* Clean Monospace Template Preview */}
          <div className="space-y-2">
            <div className="flex items-center justify-between text-xs text-slate-500">
              <span>{activeTemplate.label} · {activeTemplate.subject} · {activeTemplate.grade}</span>
              <span className="font-mono text-slate-600">{activeTemplate.fileNameBase}.docx</span>
            </div>
            <pre className="p-5 rounded-xl bg-slate-900 text-slate-100 font-mono text-xs leading-relaxed overflow-x-auto max-h-80 overflow-y-auto whitespace-pre-wrap border border-slate-800">
              {activeTemplate.rawText}
            </pre>
          </div>
        </div>

        {/* Footer */}
        <div className="px-6 py-4 border-t border-slate-200 bg-slate-50/70 flex flex-wrap items-center justify-between gap-3">
          <p className="text-xs text-slate-500">
            Mẹo: Nếu đề của thầy cô chưa có phần đáp án, hệ thống cũng có nút <strong>Tự bổ sung đáp án sau chữ HẾT</strong>.
          </p>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={onClose}
              className="px-4 py-2 rounded-lg border border-slate-200 bg-white hover:bg-slate-100 text-slate-700 text-xs font-semibold cursor-pointer transition-colors"
            >
              Đóng
            </button>
            {onInsertSample && (
              <button
                type="button"
                onClick={handleInsertIntoEditor}
                className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-700 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer transition-colors"
              >
                <Sparkles className="w-3.5 h-3.5" />
                <span>Nạp đề mẫu này & Bóc tách thử</span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
