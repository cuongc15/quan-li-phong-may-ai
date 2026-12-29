import React from 'react';
import { 
  Sparkles, 
  FileSpreadsheet, 
  GraduationCap, 
  Gamepad2, 
  Compass, 
  Bot, 
  Flame, 
  Cloud,
  CheckCircle2,
  Share2,
  BookOpen,
  Award,
  User,
  School,
  Building,
  RefreshCw,
  LogOut,
  LogIn,
  Edit3,
  UserCheck,
  Lock
} from 'lucide-react';
import { UserProfile, UserRole } from '../types';

export interface NavbarProps {
  currentTab: string;
  onSelectTab: (tab: string) => void;
  userRole: UserRole;
  setUserRole: (role: UserRole) => void;
  currentUser: UserProfile | null;
  onOpenAccountModal: (tab?: 'register' | 'login' | 'forgot_password' | 'profile' | 'edit_profile') => void;
  onLogout?: () => void;
  onOpenExamByCode?: () => void;
  onOpenTeacherLogin?: () => void;
  onOpenSampleGuide?: () => void;
  examsCount?: number;
}

export const Navbar: React.FC<NavbarProps> = ({
  currentTab,
  onSelectTab,
  userRole,
  setUserRole,
  currentUser,
  onOpenAccountModal,
  onLogout,
  onOpenExamByCode,
  onOpenTeacherLogin,
  onOpenSampleGuide,
  examsCount = 0
}) => {
  const isTeacher = currentUser?.role === 'teacher' && userRole === 'teacher';
  const isLoggedIn = currentUser !== null;

  // Clean 3-zone top bar for unauthenticated visitors (Students can enter exams without accounts)
  if (!isLoggedIn) {
    return (
      <header className="sticky top-0 z-40 bg-white/95 backdrop-blur-md border-b border-slate-200">
        <div className="max-w-7xl mx-auto px-4 sm:px-6 lg:px-8 h-16 flex items-center justify-between gap-8">
          {/* Zone 1: Single-line Brand Wordmark */}
          <button
            id="nav-logo"
            type="button"
            onClick={() => onSelectTab('guest_portal')}
            className="text-lg font-bold tracking-tight text-slate-900 hover:text-blue-700 transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            style={{ fontFamily: "'Outfit', sans-serif" }}
          >
            Giáo viên thời đại AI
          </button>

          {/* Zone 2: Clean Single-Line Nav Links */}
          <nav className="hidden md:flex items-center gap-6 text-sm font-medium text-slate-600">
            <button
              type="button"
              onClick={() => onSelectTab('guest_portal')}
              className={`hover:text-slate-900 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                currentTab === 'guest_portal' ? 'text-blue-700 font-semibold' : ''
              }`}
            >
              Cổng vào thi ({examsCount})
            </button>
            {onOpenSampleGuide && (
              <button
                type="button"
                onClick={onOpenSampleGuide}
                className="hover:text-slate-900 transition-colors whitespace-nowrap shrink-0 cursor-pointer"
              >
                Đề mẫu (.docx)
              </button>
            )}
          </nav>

          {/* Zone 3: Single Primary Action */}
          <div className="flex items-center shrink-0">
            <button
              type="button"
              onClick={() => {
                if (onOpenTeacherLogin) {
                  onOpenTeacherLogin();
                } else {
                  onOpenAccountModal('login');
                }
              }}
              className="px-4 py-2 rounded-lg bg-slate-900 hover:bg-slate-800 text-white text-xs font-semibold flex items-center gap-1.5 transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            >
              <LogIn className="w-3.5 h-3.5" />
              <span>Đăng nhập Giáo viên</span>
            </button>
          </div>
        </div>
      </header>
    );
  }

  return (
    <header className="sticky top-0 z-40 bg-white/95 backdrop-blur-md border-b border-slate-200 shadow-xs">
      {/* Main Navbar */}
      <div className="max-w-7xl mx-auto px-4 sm:px-6 lg:px-8">
        <div className="flex items-center justify-between h-16">
          {/* Logo */}
          <div 
            id="nav-logo"
            onClick={() => onSelectTab(isTeacher ? 'home' : 'student_portal')}
            className="flex items-center gap-3 cursor-pointer select-none group"
          >
            <div className={`w-10 h-10 rounded-xl flex items-center justify-center text-white font-black text-xl shadow-md transition-transform group-hover:scale-105 ${
              isTeacher 
                ? 'bg-gradient-to-br from-blue-600 to-indigo-700 shadow-blue-500/20' 
                : 'bg-gradient-to-br from-emerald-600 to-teal-700 shadow-emerald-500/20'
            }`}>
              {isTeacher ? 'AI' : 'HS'}
            </div>
            <div>
              <div className="flex items-center gap-1.5">
                <span className="font-bold text-slate-900 text-base sm:text-lg tracking-tight group-hover:text-blue-600 transition-colors whitespace-nowrap">
                  {isTeacher ? 'Giáo viên thời đại AI' : 'Góc Học Sinh'}
                </span>
              </div>
              <p className="text-[11px] text-slate-500 hidden sm:block">
                {currentUser.school ? `${currentUser.school} · ${currentUser.className}` : currentUser.grade}
              </p>
            </div>
          </div>

          {/* Desktop Navigation Links - ONLY VISIBLE WHEN LOGGED IN */}
          {isLoggedIn ? (
            <nav className="hidden lg:flex items-center gap-1">
              {isTeacher ? (
                /* TEACHER MENUS */
                <>
                  <button
                    id="tab-home"
                    onClick={() => onSelectTab('home')}
                    className={`px-3 py-2 rounded-lg text-sm font-semibold transition-all cursor-pointer ${
                      currentTab === 'home'
                        ? 'bg-blue-50 text-blue-700 font-bold'
                        : 'text-slate-600 hover:text-slate-900 hover:bg-slate-100'
                    }`}
                  >
                    Trang chủ
                  </button>

                  <button
                    id="tab-exam-creator"
                    onClick={() => onSelectTab('create_exam')}
                    className={`px-3 py-2 rounded-lg text-sm font-semibold flex items-center gap-1.5 transition-all cursor-pointer ${
                      currentTab === 'create_exam'
                        ? 'bg-blue-600 text-white shadow-xs font-bold'
                        : 'text-slate-700 hover:text-blue-700 hover:bg-blue-50'
                    }`}
                  >
                    <Sparkles className="w-4 h-4" />
                    Tạo đề thi AI
                  </button>

                  <button
                    id="tab-exam-management"
                    onClick={() => onSelectTab('manage_exams')}
                    className={`px-3 py-2 rounded-lg text-sm font-semibold flex items-center gap-1.5 transition-all cursor-pointer ${
                      currentTab === 'manage_exams'
                        ? 'bg-blue-50 text-blue-700 font-bold'
                        : 'text-slate-600 hover:text-slate-900 hover:bg-slate-100'
                    }`}
                  >
                    <FileSpreadsheet className="w-4 h-4" />
                    Quản lý & Điểm số
                  </button>
                </>
              ) : (
                /* STUDENT MENUS - STREAMLINED EXAM & SCORECARD */
                <>
                  <button
                    id="tab-student-portal"
                    onClick={() => onSelectTab('student_portal')}
                    className={`px-3.5 py-2 rounded-lg text-sm font-semibold flex items-center gap-1.5 transition-all cursor-pointer ${
                      currentTab === 'student_portal'
                        ? 'bg-emerald-600 text-white shadow-xs font-bold'
                        : 'text-slate-700 hover:text-emerald-700 hover:bg-emerald-50'
                    }`}
                  >
                    <GraduationCap className="w-4 h-4" />
                    Làm bài thi ({currentUser.grade})
                  </button>

                  <button
                    id="tab-student-history"
                    onClick={() => onSelectTab('student_history')}
                    className={`px-3.5 py-2 rounded-lg text-sm font-semibold flex items-center gap-1.5 transition-all cursor-pointer ${
                      currentTab === 'student_history'
                        ? 'bg-amber-600 text-white shadow-xs font-bold'
                        : 'text-slate-700 hover:text-amber-700 hover:bg-amber-50'
                    }`}
                  >
                    <Award className="w-4 h-4" />
                    Lịch sử & Điểm số
                  </button>
                </>
              )}
            </nav>
          ) : (
            <div className="hidden lg:flex items-center gap-2 text-xs font-semibold text-slate-500 bg-slate-100 px-3 py-1.5 rounded-xl">
              <Lock className="w-3.5 h-3.5 text-slate-400" />
              <span>Chức năng sẽ mở sau khi đăng nhập tài khoản</span>
            </div>
          )}

          {/* Right Action buttons */}
          <div className="flex items-center gap-2">
            {isLoggedIn ? (
              <>
                {/* Role indicator / switch: ONLY TEACHER CAN TOGGLE, STUDENT IS LOCKED TO STUDENT LEARNING */}
                {currentUser.role === 'teacher' ? (
                  <div className="flex items-center bg-slate-100 p-1 rounded-xl border border-slate-200">
                    <button
                      id="role-teacher-btn"
                      onClick={() => {
                        setUserRole('teacher');
                        onSelectTab('home');
                      }}
                      className={`px-2.5 py-1 rounded-lg text-xs font-bold transition-all cursor-pointer ${
                        isTeacher
                          ? 'bg-white text-blue-700 shadow-xs'
                          : 'text-slate-500 hover:text-slate-800'
                      }`}
                    >
                      👨‍🏫 Giáo viên
                    </button>
                    <button
                      id="role-student-btn"
                      onClick={() => {
                        setUserRole('student');
                        onSelectTab('student_portal');
                      }}
                      className={`px-2.5 py-1 rounded-lg text-xs font-bold transition-all cursor-pointer ${
                        !isTeacher
                          ? 'bg-emerald-600 text-white shadow-xs'
                          : 'text-slate-500 hover:text-slate-800'
                      }`}
                    >
                      🎓 Xem như HS
                    </button>
                  </div>
                ) : (
                  <div className="hidden sm:inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-emerald-50 border border-emerald-200 text-emerald-800 text-xs font-bold">
                    <GraduationCap className="w-4 h-4 text-emerald-600" />
                    <span>Học sinh ({currentUser.grade})</span>
                  </div>
                )}

                {/* Quick Join Exam Code for Student */}
                {currentUser.role === 'student' && onOpenExamByCode && (
                  <button
                    type="button"
                    onClick={onOpenExamByCode}
                    className="hidden sm:inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-emerald-600 hover:bg-emerald-700 text-white text-xs font-bold transition-all cursor-pointer shadow-xs"
                  >
                    <BookOpen className="w-3.5 h-3.5" />
                    <span>Nhập mã đề</span>
                  </button>
                )}

                {/* Logged in User Profile Pill Button */}
                <div className="flex items-center gap-1 bg-slate-50 border border-slate-200 rounded-2xl p-1 pr-2">
                  <button
                    type="button"
                    onClick={() => onOpenAccountModal('profile')}
                    title="Xem hồ sơ & đổi tài khoản"
                    className="flex items-center gap-2 text-left cursor-pointer group"
                  >
                    <div className={`w-8 h-8 rounded-xl flex items-center justify-center text-white text-xs font-black shadow-xs ${
                      isTeacher ? 'bg-blue-600' : 'bg-emerald-600'
                    }`}>
                      {currentUser.fullName.slice(0, 1).toUpperCase()}
                    </div>
                    <div className="hidden sm:block">
                      <div className="flex items-center gap-1">
                        <span className="text-xs font-bold text-slate-800 group-hover:text-blue-600 truncate max-w-[120px]">
                          {currentUser.fullName}
                        </span>
                        <span className="w-2 h-2 rounded-full bg-emerald-500 shrink-0" title="Online" />
                      </div>
                      <span className="text-[10px] text-slate-400 block truncate max-w-[120px]">
                        {currentUser.username ? `@${currentUser.username}` : currentUser.grade}
                      </span>
                    </div>
                  </button>

                  {/* Edit profile shortcut */}
                  <button
                    type="button"
                    onClick={() => onOpenAccountModal('edit_profile')}
                    title="Chỉnh sửa thông tin cá nhân"
                    className="w-7 h-7 rounded-lg hover:bg-slate-200 text-slate-500 hover:text-blue-600 flex items-center justify-center transition-colors cursor-pointer"
                  >
                    <Edit3 className="w-3.5 h-3.5" />
                  </button>

                  {/* Logout button - direct without blocking window.confirm */}
                  {onLogout && (
                    <button
                      type="button"
                      onClick={onLogout}
                      title="Đăng xuất"
                      className="w-7 h-7 rounded-lg hover:bg-rose-100 text-slate-400 hover:text-rose-600 flex items-center justify-center transition-colors cursor-pointer"
                    >
                      <LogOut className="w-3.5 h-3.5" />
                    </button>
                  )}
                </div>
              </>
            ) : (
              /* When NOT logged in */
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => onOpenAccountModal('login')}
                  className="px-3.5 py-2 rounded-xl bg-blue-600 hover:bg-blue-700 text-white text-xs font-bold shadow-xs flex items-center gap-1.5 transition-all cursor-pointer"
                >
                  <LogIn className="w-3.5 h-3.5" />
                  <span>Đăng Nhập</span>
                </button>

                <button
                  type="button"
                  onClick={() => onOpenAccountModal('register')}
                  className="px-3.5 py-2 rounded-xl border border-slate-200 hover:bg-slate-50 text-slate-700 text-xs font-bold flex items-center gap-1.5 transition-all cursor-pointer"
                >
                  <span>+ Tạo tài khoản</span>
                </button>
              </div>
            )}

            {/* Cloud Sync Button - ONLY FOR TEACHER */}
            {currentUser?.role === 'teacher' && (
              <button
                id="btn-nav-firebase"
                onClick={() => onSelectTab('firebase_deploy')}
                title="Đồng bộ Vercel & Firebase Cloud"
                className={`p-2 sm:px-2.5 sm:py-1.5 rounded-xl text-xs font-bold flex items-center gap-1.5 border transition-all cursor-pointer ${
                  currentTab === 'firebase_deploy'
                    ? 'bg-orange-600 text-white border-orange-600 shadow-xs'
                    : 'bg-orange-50 text-orange-700 border-orange-200 hover:bg-orange-100'
                }`}
              >
                <Flame className="w-4 h-4 text-orange-600" />
                <span className="hidden md:inline">Cloud Sync</span>
              </button>
            )}
          </div>
        </div>

        {/* Mobile Tab Bar (Only when logged in) */}
        {isLoggedIn && (
          <div className="lg:hidden flex items-center gap-1 py-2 overflow-x-auto border-t border-slate-100 scrollbar-none">
            {isTeacher ? (
              <>
                <button
                  onClick={() => onSelectTab('home')}
                  className={`px-3 py-1.5 rounded-lg text-xs whitespace-nowrap font-medium ${
                    currentTab === 'home' ? 'bg-blue-600 text-white' : 'bg-slate-100 text-slate-700'
                  }`}
                >
                  Trang chủ
                </button>
                <button
                  onClick={() => onSelectTab('create_exam')}
                  className={`px-3 py-1.5 rounded-lg text-xs whitespace-nowrap font-medium flex items-center gap-1 ${
                    currentTab === 'create_exam' ? 'bg-blue-600 text-white' : 'bg-blue-50 text-blue-700'
                  }`}
                >
                  <Sparkles className="w-3 h-3" />
                  Tạo đề AI
                </button>
                <button
                  onClick={() => onSelectTab('manage_exams')}
                  className={`px-3 py-1.5 rounded-lg text-xs whitespace-nowrap font-medium ${
                    currentTab === 'manage_exams' ? 'bg-blue-600 text-white' : 'bg-slate-100 text-slate-700'
                  }`}
                >
                  Quản lý đề
                </button>
              </>
            ) : (
              <>
                <button
                  onClick={() => onSelectTab('student_portal')}
                  className={`px-3 py-1.5 rounded-lg text-xs whitespace-nowrap font-medium flex items-center gap-1 ${
                    currentTab === 'student_portal' ? 'bg-emerald-600 text-white' : 'bg-emerald-50 text-emerald-700'
                  }`}
                >
                  <GraduationCap className="w-3 h-3" />
                  Làm bài thi
                </button>
                <button
                  onClick={() => onSelectTab('student_history')}
                  className={`px-3 py-1.5 rounded-lg text-xs whitespace-nowrap font-medium flex items-center gap-1 ${
                    currentTab === 'student_history' ? 'bg-amber-600 text-white' : 'bg-amber-50 text-amber-700'
                  }`}
                >
                  <Award className="w-3 h-3" />
                  Lịch sử & Điểm số
                </button>
              </>
            )}
          </div>
        )}
      </div>
    </header>
  );
};
