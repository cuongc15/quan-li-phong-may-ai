import React, { useState } from 'react';
import {
  Clock,
  FileText,
  CheckCircle2,
  ArrowRight,
  ArrowLeft,
  User,
  Lock,
  AlertCircle,
  ShieldAlert,
  LogIn
} from 'lucide-react';
import { Exam, UserProfile } from '../types';

export interface PublicExamJoinScreenProps {
  exam: Exam;
  currentUser: UserProfile | null;
  onEnterExamRoom: (studentUser: UserProfile) => void;
  onBack?: () => void;
  onOpenLogin: () => void;
}

export const PublicExamJoinScreen: React.FC<PublicExamJoinScreenProps> = ({
  exam,
  currentUser,
  onEnterExamRoom,
  onBack,
  onOpenLogin
}) => {
  // Read optional prefill parameters sent by QuanLiPhongMay teacher app (?student=...&class=...&station=...&period=...)
  const urlParams = typeof window !== 'undefined' ? new URLSearchParams(window.location.search) : null;
  const [fullName, setFullName] = useState(currentUser?.fullName || urlParams?.get('student')?.trim() || '');
  const [className, setClassName] = useState(currentUser?.className || urlParams?.get('class')?.trim() || '');
  const [labPeriod, setLabPeriod] = useState(currentUser?.labPeriod || urlParams?.get('period')?.trim() || 'Tiết 1');
  const [computerNumber, setComputerNumber] = useState(currentUser?.computerNumber || urlParams?.get('station')?.trim() || '');
  const [examPassword, setExamPassword] = useState('');
  const [errorMessage, setErrorMessage] = useState('');

  const mcCount = (exam.questions || []).filter(
    (q) => (q.type || 'multiple_choice') === 'multiple_choice'
  ).length;
  const essayCount = (exam.questions || []).filter((q) => q.type === 'essay').length;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMessage('');

    const cleanName = fullName.trim();
    const cleanClass = className.trim();

    if (!cleanName || cleanName.length < 2) {
      setErrorMessage('Vui lòng nhập đầy đủ Họ và tên của em trước khi vào thi.');
      return;
    }

    if (!cleanClass) {
      setErrorMessage('Vui lòng nhập Lớp học của em (VD: 8A1, 9A2).');
      return;
    }

    // Check exam password if required
    if (exam.settings?.password && exam.settings.password.trim() !== '') {
      if (examPassword.trim() !== exam.settings.password.trim()) {
        setErrorMessage('Mật khẩu phòng thi không chính xác. Vui lòng kiểm tra lại với giáo viên.');
        return;
      }
    }

    // Create an ephemeral in-memory guest student profile (NOT saved as sticky login in localStorage!)
    const studentProfile: UserProfile = currentUser
      ? {
          ...currentUser,
          fullName: cleanName,
          className: cleanClass,
          labPeriod,
          computerNumber: computerNumber.trim() || undefined
        }
      : {
          id: `hs_guest_${Date.now()}`,
          role: 'student',
          fullName: cleanName,
          grade: exam.grade || 'Học sinh',
          className: cleanClass,
          school: '',
          studentId: '',
          birthYear: '',
          labPeriod,
          computerNumber: computerNumber.trim() || undefined,
          createdAt: new Date().toISOString()
        };

    onEnterExamRoom(studentProfile);
  };

  return (
    <div className="max-w-2xl mx-auto px-4 sm:px-6 py-8 sm:py-12 space-y-5">
      {/* Back navigation */}
      <div className="flex items-center justify-between gap-3">
        {onBack ? (
          <button
            type="button"
            onClick={onBack}
            className="inline-flex items-center gap-1.5 text-xs font-semibold text-slate-600 hover:text-slate-900 transition-colors cursor-pointer"
          >
            <ArrowLeft className="w-4 h-4" />
            <span>Chọn đề thi khác</span>
          </button>
        ) : (
          <span />
        )}

        {!currentUser && (
          <button
            type="button"
            onClick={onOpenLogin}
            className="inline-flex items-center gap-1.5 text-xs font-semibold text-blue-700 hover:text-blue-800 cursor-pointer"
          >
            <LogIn className="w-3.5 h-3.5" />
            <span>Đăng nhập Giáo viên</span>
          </button>
        )}
      </div>

      {/* Main Check-In Card */}
      <div className="bg-white rounded-2xl border border-slate-200 shadow-sm overflow-hidden">
        {/* Exam Header Summary */}
        <div className="p-6 sm:p-8 border-b border-slate-200 bg-slate-50/70 space-y-3">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-slate-500">
            <span className="font-semibold text-blue-700">{exam.subject}</span>
            <span aria-hidden="true">·</span>
            <span>{exam.grade}</span>
            <span aria-hidden="true">·</span>
            <span className="font-mono font-semibold text-slate-700">Mã: {exam.accessCode}</span>
          </div>

          <h1
            className="text-xl sm:text-2xl font-bold text-slate-900 tracking-tight leading-snug"
            style={{ fontFamily: "'Outfit', sans-serif" }}
          >
            {exam.title}
          </h1>

          {exam.description && (
            <p className="text-xs sm:text-sm text-slate-600 leading-relaxed">
              {exam.description}
            </p>
          )}

          {/* Clean Tabular Specs */}
          <div className="grid grid-cols-3 gap-3 pt-2 tabular-nums">
            <div className="p-3 rounded-xl bg-white border border-slate-200">
              <span className="text-[11px] text-slate-500 block">Thời gian</span>
              <span className="text-sm font-bold text-slate-900 inline-flex items-center gap-1 mt-0.5">
                <Clock className="w-3.5 h-3.5 text-blue-600" />
                {exam.durationMinutes} phút
              </span>
            </div>
            <div className="p-3 rounded-xl bg-white border border-slate-200">
              <span className="text-[11px] text-slate-500 block">Số câu hỏi</span>
              <span className="text-sm font-bold text-slate-900 inline-flex items-center gap-1 mt-0.5">
                <FileText className="w-3.5 h-3.5 text-emerald-600" />
                {(exam.questions || []).length} câu
              </span>
            </div>
            <div className="p-3 rounded-xl bg-white border border-slate-200">
              <span className="text-[11px] text-slate-500 block">Cấu trúc</span>
              <span className="text-sm font-bold text-slate-900 block mt-0.5">
                {mcCount} TN{essayCount > 0 ? ` · ${essayCount} TL` : ''}
              </span>
            </div>
          </div>
        </div>

        {/* Form Body */}
        <div className="p-6 sm:p-8 space-y-5">
          {exam.settings?.antiCheatProctoring && (
            <div className="p-3.5 rounded-xl bg-amber-50 border border-amber-200 text-amber-900 text-xs flex items-start gap-2.5">
              <ShieldAlert className="w-4 h-4 text-amber-600 shrink-0 mt-0.5" />
              <span>
                <strong>Lưu ý giám sát:</strong> Đề thi có bật phát hiện rời màn hình. Vui lòng không chuyển tab trong khi đang làm bài.
              </span>
            </div>
          )}

          {errorMessage && (
            <div className="p-3.5 rounded-xl bg-rose-50 border border-rose-200 text-rose-800 text-xs font-semibold flex items-center gap-2">
              <AlertCircle className="w-4 h-4 text-rose-600 shrink-0" />
              <span>{errorMessage}</span>
            </div>
          )}

          <form onSubmit={handleSubmit} className="space-y-4">
            <div className="flex items-center gap-2 text-sm font-bold text-slate-900">
              <User className="w-4 h-4 text-blue-600" />
              <span>Nhập thông tin học sinh (Không cần tài khoản)</span>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
              {/* Required: Full Name */}
              <div className="sm:col-span-2">
                <label
                  htmlFor="guest-student-name"
                  className="block text-xs font-semibold text-slate-700 mb-1.5"
                >
                  Họ và tên học sinh <span className="text-rose-600">*</span>
                </label>
                <input
                  id="guest-student-name"
                  type="text"
                  required
                  autoFocus
                  value={fullName}
                  onChange={(e) => {
                    setFullName(e.target.value);
                    if (errorMessage) setErrorMessage('');
                  }}
                  placeholder="Nhập đầy đủ họ và tên (VD: Nguyễn Văn An)"
                  className="w-full px-3.5 py-2.5 rounded-xl border border-slate-300 text-sm font-semibold text-slate-900 focus:outline-none focus:border-blue-600 focus:ring-2 focus:ring-blue-500/20"
                />
              </div>

              {/* Required: Class */}
              <div className="sm:col-span-2">
                <label
                  htmlFor="guest-student-class"
                  className="block text-xs font-semibold text-slate-700 mb-1.5"
                >
                  Lớp <span className="text-rose-600">*</span>
                </label>
                <input
                  id="guest-student-class"
                  type="text"
                  required
                  value={className}
                  onChange={(e) => {
                    setClassName(e.target.value);
                    if (errorMessage) setErrorMessage('');
                  }}
                  placeholder="Nhập tên lớp (VD: 8A1, 9A2)"
                  className="w-full px-3.5 py-2.5 rounded-xl border border-slate-300 text-sm font-semibold text-slate-900 focus:outline-none focus:border-blue-600 focus:ring-2 focus:ring-blue-500/20"
                />
              </div>

              {/* Optional Lab Info: Period */}
              <div>
                <label
                  htmlFor="guest-lab-period"
                  className="block text-xs font-semibold text-slate-600 mb-1.5"
                >
                  Tiết học (Phòng máy)
                </label>
                <select
                  id="guest-lab-period"
                  value={labPeriod}
                  onChange={(e) => setLabPeriod(e.target.value)}
                  className="w-full px-3 py-2.5 rounded-xl border border-slate-200 bg-slate-50/70 text-xs font-semibold text-slate-800 focus:outline-none focus:border-blue-600"
                >
                  <option value="Tiết 1">Tiết 1</option>
                  <option value="Tiết 2">Tiết 2</option>
                  <option value="Tiết 3">Tiết 3</option>
                  <option value="Tiết 4">Tiết 4</option>
                  <option value="Tiết 5">Tiết 5</option>
                  <option value="Tiết 6">Tiết 6</option>
                  <option value="Tiết 7">Tiết 7</option>
                  <option value="Tiết 8">Tiết 8</option>
                </select>
              </div>

              {/* Optional Lab Info: Computer Number */}
              <div>
                <label
                  htmlFor="guest-computer-number"
                  className="block text-xs font-semibold text-slate-600 mb-1.5"
                >
                  Số máy (Tùy chọn)
                </label>
                <input
                  id="guest-computer-number"
                  type="text"
                  value={computerNumber}
                  onChange={(e) => setComputerNumber(e.target.value)}
                  placeholder="VD: Máy 12"
                  className="w-full px-3 py-2.5 rounded-xl border border-slate-200 bg-slate-50/70 text-xs font-semibold text-slate-800 focus:outline-none focus:border-blue-600"
                />
              </div>

              {/* Exam Password if configured by Teacher */}
              {exam.settings?.password && exam.settings.password.trim() !== '' && (
                <div className="sm:col-span-2">
                  <label
                    htmlFor="guest-exam-password"
                    className="block text-xs font-semibold text-rose-700 mb-1.5 inline-flex items-center gap-1"
                  >
                    <Lock className="w-3.5 h-3.5" />
                    <span>Mật khẩu phòng thi *</span>
                  </label>
                  <input
                    id="guest-exam-password"
                    type="password"
                    required
                    value={examPassword}
                    onChange={(e) => setExamPassword(e.target.value)}
                    placeholder="Nhập mật khẩu do giáo viên cung cấp"
                    className="w-full px-3.5 py-2.5 rounded-xl border border-rose-300 text-sm font-medium focus:outline-none focus:border-rose-500 focus:ring-2 focus:ring-rose-500/20"
                  />
                </div>
              )}
            </div>

            <p className="text-[11px] text-slate-500">
              Bài làm sẽ được gửi trực tiếp về bảng điểm của giáo viên. Hệ thống không lưu tài khoản trên máy này để bạn tiết sau vào thi ngay.
            </p>

            <button
              type="submit"
              className="w-full py-3.5 rounded-xl bg-emerald-600 hover:bg-emerald-700 text-white font-semibold text-sm flex items-center justify-center gap-2 transition-colors cursor-pointer"
            >
              <CheckCircle2 className="w-4 h-4" />
              <span>Bắt đầu làm bài thi</span>
              <ArrowRight className="w-4 h-4" />
            </button>
          </form>
        </div>
      </div>
    </div>
  );
};
