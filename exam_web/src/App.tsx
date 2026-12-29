import React, { useState, useEffect } from 'react';
import { Navbar } from './components/Navbar';
import { HomeOverview } from './components/HomeOverview';
import { ExamCreator } from './components/ExamCreator';
import { StudentExamRoom } from './components/StudentExamRoom';
import { StudentPortal } from './components/StudentPortal';
import { ExamManagement } from './components/ExamManagement';
import { InteractiveGames } from './components/InteractiveGames';
import { AIAssistantModal } from './components/AIAssistantModal';
import { FirebaseDeployGuide } from './components/FirebaseDeployGuide';
import { UserAccountModal } from './components/UserAccountModal';
import { AuthScreen } from './components/AuthScreen';
import { PublicExamJoinScreen } from './components/PublicExamJoinScreen';
import { GuestExamPortal } from './components/GuestExamPortal';
import { SampleExamGuideModal } from './components/SampleExamGuideModal';
import { GradingNotificationToast, GradingNotification } from './components/GradingNotificationToast';
import { StorageService } from './services/storage';
import { isLanExamServer, testConnection, subscribeToExams, subscribeToSubmissions, subscribeToUserProfiles } from './services/firebase';
import { Exam, ExamSubmission, UserProfile, UserRole } from './types';
import { Heart, CheckCircle2, Flame, RefreshCw, GraduationCap, Award } from 'lucide-react';

export default function App() {
  const [currentUser, setCurrentUser] = useState<UserProfile | null>(() => StorageService.getCurrentUser());
  const [userRole, setUserRole] = useState<UserRole>(() => currentUser?.role || 'teacher');
  const [currentTab, setCurrentTab] = useState<string>(() => userRole === 'student' ? 'student_portal' : 'home');

  // Ephemeral guest student state (NO account required, NOT stored in localStorage)
  const [guestStudent, setGuestStudent] = useState<UserProfile | null>(null);
  const [guestView, setGuestView] = useState<'portal' | 'join' | 'testing' | 'auth'>('portal');
  const [pendingExamCode, setPendingExamCode] = useState<string | null>(() => {
    const params = new URLSearchParams(window.location.search);
    const code = params.get('code');
    return code ? code.trim().toUpperCase() : null;
  });
  const [guestCodeError, setGuestCodeError] = useState<string>('');
  const [isInitialCloudLoading, setIsInitialCloudLoading] = useState<boolean>(true);
  const [isSampleGuideOpen, setIsSampleGuideOpen] = useState<boolean>(false);

  const [exams, setExams] = useState<Exam[]>([]);
  const [submissions, setSubmissions] = useState<ExamSubmission[]>([]);
  const [activeExamForStudent, setActiveExamForStudent] = useState<Exam | null>(null);
  const [editingExam, setEditingExam] = useState<Exam | null>(null);
  const [isCloudSynced, setIsCloudSynced] = useState(false);
  const [isAccountModalOpen, setIsAccountModalOpen] = useState(false);
  const [accountModalTab, setAccountModalTab] = useState<'register' | 'login' | 'forgot_password' | 'profile' | 'edit_profile'>('profile');
  const [syncStatusMsg, setSyncStatusMsg] = useState<string>('');

  // Live Toast Notification for Graded Exam
  const [liveNotification, setLiveNotification] = useState<GradingNotification | null>(null);
  const prevGradedSubsRef = React.useRef<Set<string>>(new Set());
  const initialLoadRef = React.useRef<boolean>(true);

  // Load initial data from StorageService & setup Firestore sync
  useEffect(() => {
    const loadedExams = StorageService.getExams();
    const loadedSubs = StorageService.getSubmissions();
    const loadedUser = StorageService.getCurrentUser();
    setExams(loadedExams);
    setSubmissions(loadedSubs);
    setCurrentUser(loadedUser);
    if (loadedUser) {
      setUserRole(loadedUser.role);
    }

    // Test connection and sync with Firestore cloud database
    testConnection()
      .then(() => {
        setIsCloudSynced(true);
        return StorageService.syncWithCloud().then(({ examCount, submissionCount, userCount }) => {
          console.log(`[Firebase Cloud] Đã đồng bộ ${examCount} đề thi, ${submissionCount} bài làm và ${userCount} tài khoản từ Firestore.`);
          setExams(StorageService.getExams());
          setSubmissions(StorageService.getSubmissions());
        });
      })
      .catch(() => {})
      .finally(() => {
        setIsInitialCloudLoading(false);
      });

    // Subscribe to Firestore real-time updates (Exams, Submissions, User profiles)
    let unsubExams: (() => void) | undefined;
    let unsubSubs: (() => void) | undefined;
    let unsubUsers: (() => void) | undefined;
    try {
      unsubExams = subscribeToExams((cloudExams) => {
        if (cloudExams) {
          const deleted = StorageService.getDeletedExamIds();
          const filtered = cloudExams.filter(e => !deleted.has(e.id));
          StorageService.replaceLocalExamsCache(filtered);
          setExams(filtered);
          setIsInitialCloudLoading(false);
        }
      });
      unsubSubs = subscribeToSubmissions(undefined, (cloudSubs) => {
        if (cloudSubs) {
          const deleted = StorageService.getDeletedExamIds();
          const filtered = cloudSubs.filter(s => !deleted.has(s.examId));
          StorageService.replaceLocalSubmissionsCache(filtered);
          setSubmissions(filtered);
        }
      });
      unsubUsers = subscribeToUserProfiles((cloudUsers) => {
        if (cloudUsers && cloudUsers.length > 0 && currentUser) {
          const match = cloudUsers.find(u => u.id === currentUser.id);
          if (match) {
            setCurrentUser(match);
          }
        }
      });
    } catch {
      // Fallback to local
    }

    // Role param (?role=student or ?role=teacher, plus LAN auto-teacher login & guest mode for lab PCs)
    const params = new URLSearchParams(window.location.search);
    const roleParam = params.get('role');
    const tabParam = params.get('tab');
    const guestParam = params.get('guest');
    if (guestParam === '1') {
      // Force clean guest exam mode on student lab PCs so previous account never hijacks check-in
      StorageService.logout();
      setCurrentUser(null);
      setGuestStudent(null);
      setGuestView('portal');
    } else if (roleParam === 'teacher' && isLanExamServer()) {
      const teacherProfile: UserProfile = loadedUser && loadedUser.role === 'teacher'
        ? loadedUser
        : {
            id: 'teacher_lan_local',
            role: 'teacher',
            fullName: params.get('teacher')?.trim() || 'Giáo viên Phòng máy',
            username: 'giaovien',
            grade: 'Giáo viên',
            className: 'Phòng máy LAN',
            school: params.get('school')?.trim() || '',
            createdAt: new Date().toISOString(),
          };
      StorageService.setCurrentUser(teacherProfile);
      setCurrentUser(teacherProfile);
      setUserRole('teacher');
      setCurrentTab(tabParam || 'manage_exams');
    } else if ((roleParam === 'student' || roleParam === 'teacher') && loadedUser) {
      setUserRole(roleParam);
      setCurrentTab(tabParam || (roleParam === 'student' ? 'student_portal' : 'home'));
    }

    return () => {
      if (unsubExams) unsubExams();
      if (unsubSubs) unsubSubs();
      if (unsubUsers) unsubUsers();
    };
  }, []);

  // Automatically resolve shared exam link (?code=XYZ) for both guest and logged-in students
  useEffect(() => {
    if (!pendingExamCode) return;

    const match = exams.find(
      (e) => e.accessCode.toUpperCase() === pendingExamCode.toUpperCase()
    );

    if (match) {
      setActiveExamForStudent(match);
      setPendingExamCode(null);
      setGuestCodeError('');
      if (currentUser) {
        setCurrentTab('student_room');
      } else {
        setGuestView('join');
      }
    } else if (!isInitialCloudLoading) {
      setGuestCodeError(`Không tìm thấy đề thi với mã "${pendingExamCode}". Vui lòng kiểm tra lại mã phòng thi với giáo viên.`);
      setPendingExamCode(null);
    }
  }, [pendingExamCode, exams, isInitialCloudLoading, currentUser]);

  // Listen for newly graded submissions in realtime
  useEffect(() => {
    if (!currentUser || submissions.length === 0) return;

    if (initialLoadRef.current) {
      // First load: cache all already graded submission IDs
      submissions.forEach((s) => {
        if (s.gradingStatus === 'graded') {
          prevGradedSubsRef.current.add(s.id);
        }
      });
      initialLoadRef.current = false;
      return;
    }

    // Check if any submission belonging to this student just became graded
    const newlyGraded = submissions.find((s) => {
      const isGraded = s.gradingStatus === 'graded';
      const alreadyNotified = prevGradedSubsRef.current.has(s.id);
      const isForCurrentStudent =
        userRole === 'student' &&
        (s.studentName.toLowerCase() === currentUser.fullName.toLowerCase() ||
         (currentUser.studentId && s.studentId === currentUser.studentId));

      return isGraded && !alreadyNotified && isForCurrentStudent;
    });

    if (newlyGraded) {
      prevGradedSubsRef.current.add(newlyGraded.id);
      const examRef = exams.find((e) => e.id === newlyGraded.examId);
      setLiveNotification({
        id: newlyGraded.id,
        examId: newlyGraded.examId,
        examTitle: examRef ? examRef.title : `Đề thi #${newlyGraded.examId}`,
        score: newlyGraded.score,
        mcScore: newlyGraded.multipleChoiceScore,
        essayScore: newlyGraded.essayScore,
        teacherFeedback: newlyGraded.teacherFeedback,
        gradedAt: new Date().toISOString()
      });
    }

    // Always keep cache updated
    submissions.forEach((s) => {
      if (s.gradingStatus === 'graded') {
        prevGradedSubsRef.current.add(s.id);
      }
    });
  }, [submissions, currentUser, userRole, exams]);

  const STUDENT_ALLOWED_TABS = ['student_portal', 'student_history', 'student_room'];

  // Enforce student RBAC: if currentUser is student, restrict strictly to learning menus
  useEffect(() => {
    if (currentUser?.role === 'student') {
      if (userRole !== 'student') {
        setUserRole('student');
      }
      if (!STUDENT_ALLOWED_TABS.includes(currentTab)) {
        setCurrentTab('student_portal');
      }
    }
  }, [currentUser, currentTab, userRole]);

  // Handler: Change Role (Strict RBAC: student cannot switch to teacher)
  const handleRoleChange = (newRole: UserRole) => {
    if (currentUser?.role === 'student') {
      // Student is restricted to student role only
      setUserRole('student');
      setCurrentTab('student_portal');
      return;
    }

    setUserRole(newRole);
    if (newRole === 'student') {
      setCurrentTab('student_portal');
    } else {
      setCurrentTab('home');
    }
  };

  // Handler: Select Tab with RBAC enforcement
  const handleSelectTab = (tab: string) => {
    if (!currentUser) {
      if (tab === 'guest_portal') {
        setActiveExamForStudent(null);
        setGuestStudent(null);
        setGuestView('portal');
      }
      return;
    }
    if (currentUser.role === 'student' && !STUDENT_ALLOWED_TABS.includes(tab)) {
      setCurrentTab('student_portal');
      return;
    }
    if (tab === 'create_exam') {
      setEditingExam(null);
    }
    setCurrentTab(tab);
    if (tab !== 'student_room') {
      setActiveExamForStudent(null);
    }
  };

  // Handler: User changes profile via modal or login
  const handleUserChange = (newUser: UserProfile) => {
    setCurrentUser(newUser);
    setGuestStudent(null);
    setUserRole(newUser.role);
    if (newUser.role === 'student') {
      setCurrentTab('student_portal');
    } else {
      setCurrentTab('home');
    }
  };

  // Handler: Logout
  const handleLogout = () => {
    StorageService.logout();
    setCurrentUser(null);
    setGuestStudent(null);
    setActiveExamForStudent(null);
    setGuestView('portal');
  };

  // Helper: Clean ?code= param from browser URL when returning to portal
  const clearUrlCodeParam = () => {
    const url = new URL(window.location.href);
    if (url.searchParams.has('code')) {
      url.searchParams.delete('code');
      window.history.replaceState({}, '', url.pathname + url.search);
    }
  };

  // Handler: Guest student selects exam from portal
  const handleGuestSelectExam = (exam: Exam) => {
    setActiveExamForStudent(exam);
    setGuestCodeError('');
    setGuestView('join');
  };

  // Handler: Guest student joins by code (returns inline error string or null on success)
  const handleGuestJoinByCode = (code: string): string | null => {
    const cleanCode = code.trim().toUpperCase();
    const found = exams.find((e) => e.accessCode.toUpperCase() === cleanCode);
    if (found) {
      setActiveExamForStudent(found);
      setGuestCodeError('');
      setGuestView('join');
      return null;
    }
    return `Không tìm thấy đề thi với mã "${cleanCode}". Vui lòng kiểm tra lại mã phòng thi với giáo viên.`;
  };

  // Handler: Guest student completes Name + Class check-in and enters active exam
  const handleGuestEnterExamRoom = (studentProfile: UserProfile) => {
    setGuestStudent(studentProfile);
    setGuestView('testing');
  };

  // Handler: Guest student exits after submission (clean computer lab handover)
  const handleGuestExitRoom = () => {
    setGuestStudent(null);
    setActiveExamForStudent(null);
    setGuestView('portal');
    clearUrlCodeParam();
  };

  // Handler: Logged-in user joins exam by access code
  const handleJoinExamByCode = (code: string) => {
    const cleanCode = code.trim().toUpperCase();
    const found = exams.find((e) => e.accessCode.toUpperCase() === cleanCode);
    if (found) {
      setActiveExamForStudent(found);
      setCurrentTab('student_room');
    } else {
      setSyncStatusMsg(`Không tìm thấy đề thi với mã "${cleanCode}".`);
      setTimeout(() => setSyncStatusMsg(''), 4000);
    }
  };

  // Handler: Start student exam directly from card
  const handleSelectExamForStudent = (examId: string) => {
    const found = exams.find((e) => e.id === examId);
    if (found) {
      setActiveExamForStudent(found);
      setCurrentTab('student_room');
    }
  };

  // Handler: Open an existing deployed exam in ExamCreator for editing
  const handleEditExam = (exam: Exam) => {
    setEditingExam(exam);
    setCurrentTab('create_exam');
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  // Handler: Save newly created or edited exam (Auto-sync to Firestore)
  const handleSaveExam = async (savedExam: Exam) => {
    const wasEditing = Boolean(editingExam);
    await StorageService.saveExam(savedExam);
    const updated = StorageService.getExams();
    setExams(updated);
    setEditingExam(null);
    setCurrentTab('manage_exams');
    setSyncStatusMsg(
      isLanExamServer()
        ? (wasEditing
            ? `Đã cập nhật đề thi "${savedExam.title}" lên máy chủ Phòng máy LAN!`
            : `Đã tạo và phát đề thi "${savedExam.title}" (Mã: ${savedExam.accessCode}) sẵn sàng trên máy chủ Phòng máy LAN!`)
        : (wasEditing
            ? `Đã cập nhật đề thi "${savedExam.title}" lên hệ thống Firebase thành công!`
            : `Đã tạo và deploy đề thi "${savedExam.title}" lên Firebase thành công!`)
    );
    setTimeout(() => setSyncStatusMsg(''), 4500);
  };

  // Handler: Delete exam
  const handleDeleteExam = async (id: string) => {
    await StorageService.deleteExam(id);
    setExams(StorageService.getExams());
    setSubmissions(StorageService.getSubmissions());
  };

  // Handler: Delete ALL exams and submissions in Firestore & local cache
  const handleDeleteAllExams = async () => {
    await StorageService.deleteAllExams();
    setExams([]);
    setSubmissions([]);
  };

  // Handler: Complete student submission
  const handleFinishSubmission = async (submission: ExamSubmission) => {
    await StorageService.saveSubmission(submission);
    setSubmissions(StorageService.getSubmissions());
  };

  const handleOpenAccountModal = (tab: 'register' | 'login' | 'forgot_password' | 'profile' | 'edit_profile' = 'profile') => {
    setAccountModalTab(tab);
    setIsAccountModalOpen(true);
  };

  return (
    <div className="min-h-screen flex flex-col bg-slate-50/70 text-slate-800 selection:bg-blue-600 selection:text-white">
      {/* Top Main Navigation (hidden only on full-bleed teacher login screen) */}
      {!(!currentUser && guestView === 'auth') && (
        <Navbar
          currentTab={currentUser ? currentTab : 'guest_portal'}
          onSelectTab={handleSelectTab}
          userRole={userRole}
          setUserRole={handleRoleChange}
          currentUser={currentUser}
          onOpenAccountModal={handleOpenAccountModal}
          onLogout={handleLogout}
          onOpenTeacherLogin={() => setGuestView('auth')}
          onOpenSampleGuide={() => setIsSampleGuideOpen(true)}
          examsCount={exams.length}
        />
      )}

      {/* ======================================================== */}
      {/* OPEN GUEST STUDENT FLOW (NO ACCOUNT REQUIRED)            */}
      {/* ======================================================== */}
      {!currentUser ? (
        guestView === 'auth' ? (
          <AuthScreen
            onLoginSuccess={handleUserChange}
            initialMode="login"
            onBackToGuestPortal={() => setGuestView('portal')}
          />
        ) : guestView === 'testing' && activeExamForStudent && guestStudent ? (
          <main className="flex-1 w-full max-w-7xl mx-auto px-4 sm:px-6 lg:px-8 pt-6">
            <StudentExamRoom
              exam={activeExamForStudent}
              currentUser={guestStudent}
              autoStart={true}
              isGuestSession={true}
              onFinishSubmission={handleFinishSubmission}
              onExitRoom={handleGuestExitRoom}
            />
          </main>
        ) : guestView === 'join' && activeExamForStudent ? (
          <main className="flex-1 w-full">
            <PublicExamJoinScreen
              exam={activeExamForStudent}
              currentUser={null}
              onEnterExamRoom={handleGuestEnterExamRoom}
              onBack={() => {
                setActiveExamForStudent(null);
                setGuestView('portal');
                clearUrlCodeParam();
              }}
              onOpenLogin={() => setGuestView('auth')}
            />
          </main>
        ) : (
          <main className="flex-1 w-full">
            <GuestExamPortal
              exams={exams}
              isLoadingCloud={isInitialCloudLoading}
              initialCodeError={guestCodeError}
              onSelectExam={handleGuestSelectExam}
              onJoinByCode={handleGuestJoinByCode}
              onOpenTeacherLogin={() => setGuestView('auth')}
              onOpenSampleGuide={() => setIsSampleGuideOpen(true)}
            />
          </main>
        )
      ) : (
        /* Main Body Content Container - LOGGED IN TEACHER OR ACCOUNT STUDENT */
        <main className="flex-1 w-full max-w-7xl mx-auto px-4 sm:px-6 lg:px-8 pt-6">
          {/* Realtime User Status & Cloud Sync Banner */}
          <div className="mb-6 p-3.5 rounded-2xl bg-gradient-to-r from-orange-500/10 via-amber-500/10 to-blue-500/10 border border-orange-200/80 flex flex-col sm:flex-row sm:items-center justify-between gap-3 text-xs">
            <div className="flex items-center gap-2.5">
              <div className={`w-8 h-8 rounded-xl text-white flex items-center justify-center shrink-0 shadow-xs ${
                currentUser.role === 'teacher' ? 'bg-orange-600' : 'bg-emerald-600'
              }`}>
                {currentUser.role === 'teacher' ? <Flame className="w-4 h-4 fill-white" /> : <GraduationCap className="w-4 h-4" />}
              </div>
              <div>
                <div className="flex items-center gap-2 flex-wrap">
                  <span className="font-bold text-slate-900">
                    Trạng thái:
                  </span>
                  <span className={`inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full text-[11px] font-black ${
                    currentUser.role === 'teacher' ? 'bg-blue-100 text-blue-800' : 'bg-emerald-100 text-emerald-800'
                  }`}>
                    <span className="w-1.5 h-1.5 rounded-full bg-emerald-500 animate-pulse" />
                    Đã đăng nhập ({currentUser.role === 'teacher' ? '👨‍🏫 Giáo viên' : `🎓 Học sinh ${currentUser.grade}`})
                  </span>
                  <span className="text-slate-500 text-[11px]">
                    Tài khoản: <strong className="text-slate-800">{currentUser.fullName}</strong> {currentUser.username && `(@${currentUser.username})`}
                  </span>
                </div>
                <p className="text-[11px] text-slate-500 mt-0.5">
                  {currentUser.role === 'student'
                    ? `Em đang truy cập phân quyền Học sinh: Lớp ${currentUser.className} - ${currentUser.school}. Chỉ tham gia các menu học tập.`
                    : 'Dữ liệu bài thi & điểm số được tự động đồng bộ thời gian thực hai chiều giữa thiết bị và Firebase Firestore.'}
                </p>
              </div>
            </div>

            {/* Banner action buttons: Strict separation between student and teacher */}
            {currentUser.role === 'student' ? (
              <div className="flex items-center gap-2 self-end sm:self-center flex-wrap">
                <button
                  type="button"
                  onClick={() => setCurrentTab('student_portal')}
                  className={`px-3 py-1.5 rounded-xl font-bold shadow-xs flex items-center gap-1.5 transition-all text-xs cursor-pointer ${
                    currentTab === 'student_portal' ? 'bg-emerald-600 text-white' : 'bg-white text-emerald-800 border border-emerald-200 hover:bg-emerald-50'
                  }`}
                >
                  <GraduationCap className="w-3.5 h-3.5" />
                  <span>Làm bài thi</span>
                </button>

                <button
                  type="button"
                  onClick={() => setCurrentTab('student_history')}
                  className={`px-3 py-1.5 rounded-xl font-bold shadow-xs flex items-center gap-1.5 transition-all text-xs cursor-pointer ${
                    currentTab === 'student_history' ? 'bg-amber-600 text-white' : 'bg-white text-amber-800 border border-amber-200 hover:bg-amber-50'
                  }`}
                >
                  <Award className="w-3.5 h-3.5" />
                  <span>Bảng điểm</span>
                </button>

                <button
                  type="button"
                  onClick={() => handleOpenAccountModal('edit_profile')}
                  className="px-3 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-900 text-white font-bold shadow-xs flex items-center gap-1.5 transition-all text-xs cursor-pointer"
                >
                  <span>✏️ Sửa thông tin</span>
                </button>
              </div>
            ) : (
              <div className="flex items-center gap-2 self-end sm:self-center flex-wrap">
                <button
                  type="button"
                  onClick={() => handleOpenAccountModal('edit_profile')}
                  className="px-3 py-1.5 rounded-xl bg-blue-600 hover:bg-blue-700 text-white font-bold shadow-xs flex items-center gap-1.5 transition-all text-xs cursor-pointer"
                >
                  <span>✏️ Sửa thông tin cá nhân</span>
                </button>

                <button
                  type="button"
                  onClick={async () => {
                    const res = await StorageService.syncWithCloud();
                    setExams(StorageService.getExams());
                    setSubmissions(StorageService.getSubmissions());
                    setSyncStatusMsg(`Đồng bộ thành công: ${res.examCount} đề thi, ${res.submissionCount} bài làm.`);
                    setTimeout(() => setSyncStatusMsg(''), 4000);
                  }}
                  className="px-3 py-1.5 rounded-xl bg-white hover:bg-slate-50 text-slate-700 font-bold border border-slate-200 shadow-2xs flex items-center gap-1.5 transition-all text-xs cursor-pointer"
                >
                  <RefreshCw className="w-3.5 h-3.5 text-blue-600" />
                  <span>Đồng bộ ngay</span>
                </button>

                <button
                  type="button"
                  onClick={() => {
                    setEditingExam(null);
                    setCurrentTab('create_exam');
                  }}
                  className="px-3.5 py-1.5 rounded-xl bg-orange-600 hover:bg-orange-700 text-white font-bold shadow-xs flex items-center gap-1.5 transition-all text-xs cursor-pointer"
                >
                  <span>+ Úp đề Word/PDF</span>
                </button>
              </div>
            )}
          </div>

          {/* ======================================================= */}
          {/* CONDITIONAL PORTALS: STRICT STUDENT LEARNING MENUS      */}
          {/* ======================================================= */}

          {/* VIEW: STUDENT PORTAL (LÀM BÀI, LỊCH SỬ) - ALWAYS FOR STUDENTS */}
          {(currentUser.role === 'student' || userRole === 'student' || currentTab === 'student_portal' || currentTab === 'student_history') && currentTab !== 'student_room' && (
            <StudentPortal
              currentUser={currentUser}
              exams={exams}
              submissions={submissions}
              onSelectExam={handleSelectExamForStudent}
              onJoinExamByCode={handleJoinExamByCode}
              onOpenAccountModal={() => handleOpenAccountModal('profile')}
            />
          )}

          {/* VIEW: TEACHER HOME OVERVIEW - ONLY FOR TEACHER */}
          {currentUser.role === 'teacher' && userRole === 'teacher' && currentTab === 'home' && (
            <HomeOverview
              exams={exams}
              currentUser={currentUser}
              onNavigateTab={(tab) => {
                if (tab === 'create_exam') setEditingExam(null);
                setCurrentTab(tab);
              }}
              onJoinExamCode={handleJoinExamByCode}
              onSelectExam={handleSelectExamForStudent}
              onDeleteExam={handleDeleteExam}
              onEditExam={handleEditExam}
            />
          )}

          {/* VIEW: EXAM CREATOR / EDITOR - ONLY FOR TEACHER */}
          {currentUser.role === 'teacher' && userRole === 'teacher' && currentTab === 'create_exam' && (
            <ExamCreator
              key={editingExam ? `edit_${editingExam.id}` : 'create_new'}
              editingExam={editingExam}
              teacherName={currentUser.fullName}
              onSaveExam={handleSaveExam}
              onCancel={() => {
                const wasEditing = Boolean(editingExam);
                setEditingExam(null);
                setCurrentTab(wasEditing ? 'manage_exams' : 'home');
              }}
            />
          )}

          {/* VIEW: EXAM MANAGEMENT & GRADEBOOK - ONLY FOR TEACHER */}
          {currentUser.role === 'teacher' && userRole === 'teacher' && currentTab === 'manage_exams' && (
            <ExamManagement
              exams={exams}
              submissions={submissions}
              onDeleteExam={handleDeleteExam}
              onDeleteAllExams={handleDeleteAllExams}
              onEditExam={handleEditExam}
              onTakeExam={(id) => {
                handleSelectExamForStudent(id);
              }}
              onUpdateSubmission={handleFinishSubmission}
              onCreateNew={() => {
                setEditingExam(null);
                setCurrentTab('create_exam');
              }}
            />
          )}

          {/* VIEW: STUDENT EXAM ROOM (ACTIVE TEST TAKING) */}
          {currentTab === 'student_room' && (
            activeExamForStudent ? (
              <StudentExamRoom
                exam={activeExamForStudent}
                currentUser={currentUser}
                onFinishSubmission={handleFinishSubmission}
                onExitRoom={() => {
                  setActiveExamForStudent(null);
                  setCurrentTab(currentUser.role === 'student' ? 'student_portal' : 'home');
                }}
              />
            ) : (
              <div className="max-w-md mx-auto bg-white p-8 rounded-3xl border border-slate-200 text-center space-y-4 shadow-sm">
                <h3 className="font-bold text-slate-900 text-lg">Chưa chọn đề thi nào</h3>
                <p className="text-xs text-slate-500">
                  Vui lòng nhập mã đề thi từ trang chủ hoặc chọn một đề từ danh sách đề có sẵn.
                </p>
                <button
                  type="button"
                  onClick={() => setCurrentTab('student_portal')}
                  className="px-5 py-2.5 rounded-xl bg-blue-600 text-white text-xs font-bold"
                >
                  Quay lại danh sách đề
                </button>
              </div>
            )
          )}

          {/* VIEW: CLASSROOM GAMES (GAMIFICATION) */}
          {currentTab === 'games' && <InteractiveGames />}

          {/* VIEW: TEACHER AI ASSISTANT - ONLY FOR TEACHER */}
          {currentUser.role === 'teacher' && currentTab === 'ai_assistant' && <AIAssistantModal />}

          {/* VIEW: FIREBASE & VERCEL DEPLOYMENT GUIDE - ONLY FOR TEACHER */}
          {currentUser.role === 'teacher' && currentTab === 'firebase_deploy' && <FirebaseDeployGuide />}
        </main>
      )}

      {/* Account Registration, Profile & Edit Modal */}
      <UserAccountModal
        isOpen={isAccountModalOpen}
        onClose={() => setIsAccountModalOpen(false)}
        currentUser={currentUser}
        onUserChange={handleUserChange}
        onLogout={handleLogout}
        initialTab={accountModalTab}
      />

      {/* Realtime Grading Notification Toast */}
      <GradingNotificationToast
        notification={liveNotification}
        onClose={() => setLiveNotification(null)}
        onViewDetails={(examId) => {
          setUserRole('student');
          setCurrentTab('student_history');
        }}
      />

      {/* Sample Exam Guide & Word (.docx) Download Modal (accessible from Guest Portal & Navbar) */}
      <SampleExamGuideModal
        isOpen={isSampleGuideOpen}
        onClose={() => setIsSampleGuideOpen(false)}
      />

      {/* Inline Sync Toast */}
      {syncStatusMsg && (
        <div className="fixed bottom-6 right-6 z-50 bg-slate-900 text-white px-4 py-3 rounded-xl shadow-lg flex items-center gap-2 text-xs font-semibold border border-slate-700">
          <CheckCircle2 className="w-4 h-4 text-emerald-400 shrink-0" />
          <span>{syncStatusMsg}</span>
        </div>
      )}

      {/* Global Footer */}
      <footer className="mt-auto border-t border-slate-200/80 bg-white/80 backdrop-blur-xs py-8 px-4 text-center text-xs text-slate-500">
        <div className="max-w-7xl mx-auto flex flex-col sm:flex-row items-center justify-between gap-4">
          <div className="flex items-center gap-2">
            <span className="font-bold text-slate-700">
              Giáo viên thời đại AI · Hệ Thống Tạo Đề Thi & Khảo Thí Thông Minh
            </span>
          </div>

          <div className="flex items-center gap-1.5 text-slate-500">
            <span>Đồng hành cùng giáo viên & học sinh Việt Nam</span>
            <Heart className="w-3.5 h-3.5 text-rose-500 fill-rose-500 inline" />
          </div>

          <div className="flex items-center gap-3">
            {currentUser ? (
              <>
                <button
                  type="button"
                  onClick={() => handleOpenAccountModal('edit_profile')}
                  className="text-blue-600 hover:text-blue-700 font-bold hover:underline cursor-pointer"
                >
                  Sửa thông tin ({currentUser.fullName})
                </button>
                <span>·</span>
                <button
                  type="button"
                  onClick={handleLogout}
                  className="text-rose-600 hover:text-rose-700 font-bold hover:underline cursor-pointer"
                >
                  Đăng xuất
                </button>
              </>
            ) : (
              <>
                <button
                  type="button"
                  onClick={() => setIsSampleGuideOpen(true)}
                  className="text-slate-600 hover:text-slate-900 font-semibold hover:underline cursor-pointer"
                >
                  Đề mẫu (.docx)
                </button>
                <span>·</span>
                <button
                  type="button"
                  onClick={() => setGuestView('auth')}
                  className="text-blue-600 hover:text-blue-700 font-bold hover:underline cursor-pointer"
                >
                  Đăng nhập Giáo viên
                </button>
              </>
            )}
            {currentUser?.role === 'teacher' && (
              <>
                <span>•</span>
                <button
                  type="button"
                  onClick={() => setCurrentTab('firebase_deploy')}
                  className="text-orange-600 hover:text-orange-700 font-bold hover:underline cursor-pointer"
                >
                  Vercel & Firebase
                </button>
              </>
            )}
          </div>
        </div>
      </footer>
    </div>
  );
}
