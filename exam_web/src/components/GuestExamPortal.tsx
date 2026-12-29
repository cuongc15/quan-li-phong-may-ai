import React, { useState, useMemo } from 'react';
import {
  Search,
  ArrowRight,
  Clock,
  ShieldAlert,
  BookOpen,
  GraduationCap,
  AlertCircle,
  LogIn,
  KeyRound,
  RefreshCw
} from 'lucide-react';
import { Exam } from '../types';

export interface GuestExamPortalProps {
  exams: Exam[];
  isLoadingCloud?: boolean;
  initialCodeError?: string;
  onSelectExam: (exam: Exam) => void;
  onJoinByCode: (code: string) => string | null;
  onOpenTeacherLogin: () => void;
  onOpenSampleGuide: () => void;
}

export const GuestExamPortal: React.FC<GuestExamPortalProps> = ({
  exams,
  isLoadingCloud = false,
  initialCodeError = '',
  onSelectExam,
  onJoinByCode,
  onOpenTeacherLogin,
  onOpenSampleGuide
}) => {
  const [codeInput, setCodeInput] = useState('');
  const [codeError, setCodeError] = useState(initialCodeError);
  const [searchQuery, setSearchQuery] = useState('');
  const [selectedGrade, setSelectedGrade] = useState<string>('all');

  const availableGrades = useMemo(() => {
    const set = new Set<string>();
    exams.forEach((e) => {
      if (e.grade && e.grade !== 'Tất cả các khối') {
        set.add(e.grade);
      }
    });
    return Array.from(set).sort();
  }, [exams]);

  const filteredExams = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return exams.filter((ex) => {
      const matchesGrade = selectedGrade === 'all' || ex.grade === selectedGrade;
      const matchesSearch =
        !q ||
        ex.title.toLowerCase().includes(q) ||
        ex.subject.toLowerCase().includes(q) ||
        ex.accessCode.toLowerCase().includes(q);
      return matchesGrade && matchesSearch;
    });
  }, [exams, searchQuery, selectedGrade]);

  const handleCodeSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const cleaned = codeInput.trim().toUpperCase();
    if (!cleaned) {
      setCodeError('Vui lòng nhập mã phòng thi do giáo viên cung cấp.');
      return;
    }
    const err = onJoinByCode(cleaned);
    if (err) {
      setCodeError(err);
    } else {
      setCodeError('');
    }
  };

  return (
    <div className="max-w-6xl mx-auto px-4 sm:px-6 lg:px-8 py-8 sm:py-12 space-y-10">
      {/* Primary Focal Anchor: Join Exam Without Account */}
      <section className="bg-white rounded-2xl border border-slate-200 p-6 sm:p-10 shadow-xs">
        <div className="max-w-2xl mx-auto text-center space-y-4">
          <p className="text-xs font-semibold text-blue-700 tracking-wide">
            Cổng vào thi trực tuyến · Không cần tạo tài khoản
          </p>
          <h1
            className="text-2xl sm:text-4xl font-bold text-slate-900 tracking-tight leading-tight"
            style={{ fontFamily: "'Outfit', sans-serif", textWrap: 'balance' }}
          >
            Vào phòng thi ngay bằng mã đề hoặc chọn bài kiểm tra
          </h1>
          <p className="text-sm sm:text-base text-slate-600 leading-relaxed">
            Học sinh không cần đăng ký hay đăng nhập. Chỉ cần nhập mã phòng thi bên dưới hoặc chọn đề giáo viên đã giao, điền <strong>Họ tên</strong> và <strong>Lớp</strong> là có thể bắt đầu làm bài ngay.
          </p>

          {/* Code Join Form */}
          <form onSubmit={handleCodeSubmit} className="pt-2 max-w-lg mx-auto space-y-2.5">
            <div className="flex flex-col sm:flex-row gap-2.5">
              <div className="relative flex-1">
                <KeyRound className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2 pointer-events-none" />
                <input
                  type="text"
                  value={codeInput}
                  onChange={(e) => {
                    setCodeInput(e.target.value.toUpperCase());
                    if (codeError) setCodeError('');
                  }}
                  placeholder="Nhập mã đề thi (VD: TOAN9GK2)"
                  aria-label="Nhập mã đề thi"
                  className="w-full pl-10 pr-4 py-3 rounded-xl border border-slate-300 bg-slate-50/50 focus:bg-white focus:border-blue-600 focus:ring-2 focus:ring-blue-500/20 focus:outline-none text-sm font-mono font-bold tracking-wider uppercase text-slate-900"
                />
              </div>
              <button
                type="submit"
                className="px-6 py-3 rounded-xl bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold flex items-center justify-center gap-2 transition-colors cursor-pointer whitespace-nowrap shrink-0"
              >
                <span>Vào phòng thi</span>
                <ArrowRight className="w-4 h-4" />
              </button>
            </div>

            {codeError && (
              <div className="flex items-center justify-center gap-1.5 text-xs font-medium text-rose-700 bg-rose-50 border border-rose-200 rounded-lg px-3 py-2 text-left">
                <AlertCircle className="w-4 h-4 text-rose-600 shrink-0" />
                <span>{codeError}</span>
              </div>
            )}
          </form>
        </div>
      </section>

      {/* Open Exams Catalog */}
      <section className="space-y-5">
        <div className="flex flex-col md:flex-row md:items-end justify-between gap-4">
          <div>
            <h2
              className="text-xl sm:text-2xl font-bold text-slate-900 tracking-tight"
              style={{ fontFamily: "'Outfit', sans-serif" }}
            >
              Danh sách đề thi đang mở
            </h2>
            <p className="text-xs sm:text-sm text-slate-500 mt-1">
              Chọn đúng bài kiểm tra của lớp để điểm danh Họ tên, Lớp và làm bài ngay.
            </p>
          </div>

          {/* Search & Grade Filter */}
          <div className="flex flex-wrap items-center gap-2.5">
            <div className="relative">
              <Search className="w-4 h-4 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
              <input
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Tìm tên đề, môn học, mã..."
                className="pl-9 pr-3.5 py-2 rounded-lg border border-slate-200 bg-white text-xs text-slate-800 focus:outline-none focus:border-blue-500 w-56"
              />
            </div>

            {availableGrades.length > 0 && (
              <div className="flex items-center gap-1 p-1 bg-slate-100 rounded-lg overflow-x-auto">
                <button
                  type="button"
                  onClick={() => setSelectedGrade('all')}
                  className={`px-3 py-1.5 rounded-md text-xs font-medium transition-colors whitespace-nowrap cursor-pointer ${
                    selectedGrade === 'all'
                      ? 'bg-white text-slate-900 shadow-2xs'
                      : 'text-slate-600 hover:text-slate-900'
                  }`}
                >
                  Tất cả ({exams.length})
                </button>
                {availableGrades.map((g) => (
                  <button
                    key={g}
                    type="button"
                    onClick={() => setSelectedGrade(g)}
                    className={`px-3 py-1.5 rounded-md text-xs font-medium transition-colors whitespace-nowrap cursor-pointer ${
                      selectedGrade === g
                        ? 'bg-white text-slate-900 shadow-2xs'
                        : 'text-slate-600 hover:text-slate-900'
                    }`}
                  >
                    {g}
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>

        {isLoadingCloud && exams.length === 0 ? (
          <div className="bg-white rounded-2xl border border-slate-200 p-12 text-center space-y-3">
            <RefreshCw className="w-6 h-6 text-blue-600 animate-spin mx-auto" />
            <p className="text-sm font-medium text-slate-600">Đang tải danh sách đề thi từ hệ thống...</p>
          </div>
        ) : filteredExams.length === 0 ? (
          <div className="bg-white rounded-2xl border border-slate-200 p-10 text-center space-y-3">
            <GraduationCap className="w-8 h-8 text-slate-400 mx-auto" />
            <h3 className="text-base font-semibold text-slate-800">
              {exams.length === 0
                ? 'Hiện chưa có đề thi nào đang mở'
                : 'Không tìm thấy đề thi phù hợp'}
            </h3>
            <p className="text-xs text-slate-500 max-w-md mx-auto">
              {exams.length === 0
                ? 'Thầy cô cần đăng nhập tài khoản Giáo viên để tải lên đề mới và mở phòng thi.'
                : 'Hãy thử xóa từ khóa tìm kiếm hoặc chọn lại "Tất cả" các khối lớp.'}
            </p>
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-5">
            {filteredExams.map((exam) => {
              const mcCount = (exam.questions || []).filter(
                (q) => (q.type || 'multiple_choice') === 'multiple_choice'
              ).length;
              const essayCount = (exam.questions || []).filter((q) => q.type === 'essay').length;

              return (
                <article
                  key={exam.id}
                  className="bg-white rounded-2xl border border-slate-200 p-5 flex flex-col justify-between gap-4 hover:border-blue-300 transition-colors"
                >
                  <div className="space-y-2.5">
                    {/* Clean unboxed metadata */}
                    <div className="flex items-center justify-between gap-2 text-xs text-slate-500">
                      <span className="truncate">
                        {exam.subject} · {exam.grade}
                      </span>
                      <span className="font-mono font-semibold text-slate-700 shrink-0 tabular-nums">
                        Mã: {exam.accessCode}
                      </span>
                    </div>

                    <h3 className="text-base font-bold text-slate-900 leading-snug line-clamp-2">
                      {exam.title}
                    </h3>

                    <p className="text-xs text-slate-500 line-clamp-2 leading-relaxed">
                      {exam.description || 'Bài kiểm tra trực tuyến không yêu cầu tài khoản.'}
                    </p>

                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-slate-600 pt-1 tabular-nums">
                      <span className="inline-flex items-center gap-1 font-medium text-slate-800">
                        <Clock className="w-3.5 h-3.5 text-slate-400" />
                        {exam.durationMinutes} phút
                      </span>
                      <span aria-hidden="true" className="text-slate-300">·</span>
                      <span>
                        {mcCount} TN{essayCount > 0 ? ` + ${essayCount} TL` : ''}
                      </span>
                      <span aria-hidden="true" className="text-slate-300">·</span>
                      <span>Thang {exam.totalPoints}đ</span>
                      {exam.settings?.antiCheatProctoring && (
                        <>
                          <span aria-hidden="true" className="text-slate-300">·</span>
                          <span className="inline-flex items-center gap-1 text-amber-700 font-medium">
                            <ShieldAlert className="w-3.5 h-3.5" />
                            Giám sát tab
                          </span>
                        </>
                      )}
                    </div>
                  </div>

                  <div className="pt-3.5 border-t border-slate-100 flex items-center justify-between gap-3">
                    <span className="text-xs text-slate-500 truncate">
                      {exam.teacherName || 'Giáo viên bộ môn'}
                    </span>
                    <button
                      type="button"
                      onClick={() => onSelectExam(exam)}
                      className="px-4 py-2 rounded-lg bg-emerald-600 hover:bg-emerald-700 text-white text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer whitespace-nowrap shrink-0"
                    >
                      <span>Vào làm bài</span>
                      <ArrowRight className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </section>

      {/* Compact Teacher Utility Strip */}
      <section className="bg-white rounded-2xl border border-slate-200 p-5 sm:p-6 flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div className="space-y-1">
          <h3 className="text-sm font-bold text-slate-900">
            Khu vực dành cho Giáo viên
          </h3>
          <p className="text-xs text-slate-600">
            Tải file Word đề mẫu chuẩn (.docx), tạo đề thi từ Word/PDF/Ảnh hoặc đăng nhập để quản lý bảng điểm lớp học.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2.5 shrink-0">
          <button
            type="button"
            onClick={onOpenSampleGuide}
            className="px-4 py-2 rounded-lg border border-slate-300 bg-white hover:bg-slate-50 text-slate-700 text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer whitespace-nowrap"
          >
            <BookOpen className="w-3.5 h-3.5 text-blue-600" />
            <span>Xem Đề Mẫu & Tải Word (.docx)</span>
          </button>
          <button
            type="button"
            onClick={onOpenTeacherLogin}
            className="px-4 py-2 rounded-lg bg-slate-900 hover:bg-slate-800 text-white text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer whitespace-nowrap"
          >
            <LogIn className="w-3.5 h-3.5" />
            <span>Đăng nhập Giáo viên</span>
          </button>
        </div>
      </section>
    </div>
  );
};
