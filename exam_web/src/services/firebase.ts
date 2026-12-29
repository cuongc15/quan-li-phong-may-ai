import { initializeApp, getApps, getApp } from 'firebase/app';
import { getAuth } from 'firebase/auth';
import { 
  getFirestore, 
  doc, 
  getDoc, 
  getDocs, 
  setDoc, 
  deleteDoc, 
  collection, 
  onSnapshot, 
  getDocFromServer,
  query,
  orderBy
} from 'firebase/firestore';
import firebaseConfig from '../../firebase-applet-config.json';
import { Exam, ExamSubmission, UserProfile } from '../types';

export enum OperationType {
  CREATE = 'create',
  UPDATE = 'update',
  DELETE = 'delete',
  LIST = 'list',
  GET = 'get',
  WRITE = 'write',
}

export interface FirestoreErrorInfo {
  error: string;
  operationType: OperationType;
  path: string | null;
  authInfo: {
    userId?: string | null;
    email?: string | null;
    emailVerified?: boolean | null;
    isAnonymous?: boolean | null;
  };
}

// Detect if running from QuanLiPhongMay built-in LAN Exam Server (port 8688 or LAN IP)
export function isLanExamServer(): boolean {
  if (typeof window === 'undefined' || !window.location) return false;
  const p = window.location.port;
  const h = window.location.hostname;
  return (
    p === '8688' ||
    h === '127.0.0.1' ||
    h === 'localhost' ||
    h.startsWith('192.168.') ||
    h.startsWith('10.') ||
    /^172\.(1[6-9]|2\d|3[01])\./.test(h)
  );
}

async function lanJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, {
    ...init,
    headers: {
      'Content-Type': 'application/json',
      ...(init?.headers || {}),
    },
  });
  if (!res.ok) {
    throw new Error(`LAN API ${res.status}: ${url}`);
  }
  return (await res.json()) as T;
}

// Lazy Firebase App initialization (avoid network errors in offline LAN mode)
const _lanMode = isLanExamServer();
const app = _lanMode ? null : (getApps().length > 0 ? getApp() : initializeApp(firebaseConfig));
export const db = app ? getFirestore(app, firebaseConfig.firestoreDatabaseId) : (null as any);
export const auth = app ? getAuth(app) : (null as any);

export function handleFirestoreError(error: unknown, operationType: OperationType, path: string | null): never {
  const errInfo: FirestoreErrorInfo = {
    error: error instanceof Error ? error.message : String(error),
    authInfo: {
      userId: auth?.currentUser?.uid,
      email: auth?.currentUser?.email,
      emailVerified: auth?.currentUser?.emailVerified,
      isAnonymous: auth?.currentUser?.isAnonymous,
    },
    operationType,
    path
  };
  console.error('Firestore Error: ', JSON.stringify(errInfo));
  throw new Error(JSON.stringify(errInfo));
}

// Validate connection to LAN server or Firestore
export async function testConnection(): Promise<boolean> {
  if (isLanExamServer()) {
    try {
      const r = await lanJson<{ ok: boolean }>('/api/lan/ping');
      return Boolean(r.ok);
    } catch {
      return false;
    }
  }
  try {
    await getDocFromServer(doc(db, 'test', 'connection'));
    return true;
  } catch (error) {
    if (error instanceof Error && error.message.includes('the client is offline')) {
      console.warn("Firestore client is offline or network is limited.");
    }
    return true;
  }
}

// Recursively strip undefined values so Firestore setDoc never fails
export function sanitizeForFirestore<T>(data: T): T {
  if (data === undefined) {
    return null as unknown as T;
  }
  if (data === null || typeof data !== 'object') {
    return data;
  }

  if (Array.isArray(data)) {
    return data.map(item => sanitizeForFirestore(item)) as unknown as T;
  }

  const sanitized: Record<string, any> = {};
  for (const [key, value] of Object.entries(data)) {
    if (value !== undefined) {
      sanitized[key] = sanitizeForFirestore(value);
    }
  }
  return sanitized as T;
}

// Exam operations
export async function getExamsFromFirestore(): Promise<Exam[]> {
  if (isLanExamServer()) {
    return await lanJson<Exam[]>('/api/lan/exams');
  }
  const path = 'exams';
  try {
    const q = query(collection(db, path));
    const snapshot = await getDocs(q);
    const exams: Exam[] = [];
    snapshot.forEach((d) => {
      exams.push(d.data() as Exam);
    });
    return exams;
  } catch (error) {
    handleFirestoreError(error, OperationType.LIST, path);
  }
}

export async function saveExamToFirestore(exam: Exam): Promise<void> {
  if (isLanExamServer()) {
    await lanJson('/api/lan/exams', {
      method: 'POST',
      body: JSON.stringify(sanitizeForFirestore({ ...exam, schemaVersion: 2 })),
    });
    return;
  }
  const path = `exams/${exam.id}`;
  try {
    const cleanExam = sanitizeForFirestore({ ...exam, schemaVersion: 2 });
    await setDoc(doc(db, 'exams', exam.id), cleanExam);
  } catch (error) {
    handleFirestoreError(error, OperationType.WRITE, path);
  }
}

export async function deleteExamFromFirestore(examId: string): Promise<void> {
  if (isLanExamServer()) {
    await lanJson(`/api/lan/exams/${encodeURIComponent(examId)}`, { method: 'DELETE' });
    return;
  }
  const path = `exams/${examId}`;
  try {
    await deleteDoc(doc(db, 'exams', examId));
  } catch (error) {
    handleFirestoreError(error, OperationType.DELETE, path);
  }
}

export async function getExamByIdFromFirestore(examId: string): Promise<Exam | null> {
  if (isLanExamServer()) {
    const all = await getExamsFromFirestore();
    return all.find((e) => e.id === examId) || null;
  }
  const path = `exams/${examId}`;
  try {
    const snapshot = await getDoc(doc(db, 'exams', examId));
    if (snapshot.exists()) {
      return snapshot.data() as Exam;
    }
    return null;
  } catch (error) {
    handleFirestoreError(error, OperationType.GET, path);
  }
}

export async function getExamByAccessCodeFromFirestore(code: string): Promise<Exam | null> {
  const cleanCode = code.trim().toUpperCase();
  if (isLanExamServer()) {
    const all = await getExamsFromFirestore();
    return (
      all.find(
        (data) =>
          (data.accessCode && data.accessCode.toUpperCase() === cleanCode) ||
          (data.id && data.id.toUpperCase() === cleanCode)
      ) || null
    );
  }
  const path = 'exams';
  try {
    const q = query(collection(db, path));
    const snapshot = await getDocs(q);
    for (const docSnapshot of snapshot.docs) {
      const data = docSnapshot.data() as Exam;
      if (
        (data.accessCode && data.accessCode.toUpperCase() === cleanCode) ||
        (data.id && data.id.toUpperCase() === cleanCode)
      ) {
        return data;
      }
    }
    return null;
  } catch (error) {
    handleFirestoreError(error, OperationType.LIST, path);
  }
}

// Submissions operations
export async function saveSubmissionToFirestore(submission: ExamSubmission): Promise<void> {
  if (isLanExamServer()) {
    await lanJson('/api/lan/submissions', {
      method: 'POST',
      body: JSON.stringify(sanitizeForFirestore(submission)),
    });
    return;
  }
  const path = `submissions/${submission.id}`;
  try {
    const cleanSubmission = sanitizeForFirestore(submission);
    await setDoc(doc(db, 'submissions', submission.id), cleanSubmission, { merge: true });
  } catch (error) {
    handleFirestoreError(error, OperationType.WRITE, path);
  }
}

export async function getSubmissionsFromFirestore(examId?: string): Promise<ExamSubmission[]> {
  if (isLanExamServer()) {
    const all = await lanJson<ExamSubmission[]>('/api/lan/submissions');
    return examId ? all.filter((s) => s.examId === examId) : all;
  }
  const path = 'submissions';
  try {
    const snapshot = await getDocs(collection(db, path));
    const submissions: ExamSubmission[] = [];
    snapshot.forEach((d) => {
      const data = d.data() as ExamSubmission;
      if (!examId || data.examId === examId) {
        submissions.push(data);
      }
    });
    return submissions;
  } catch (error) {
    handleFirestoreError(error, OperationType.LIST, path);
  }
}

export async function deleteSubmissionsForExamFromFirestore(examId: string): Promise<void> {
  if (isLanExamServer()) {
    await lanJson(`/api/lan/submissions/by-exam/${encodeURIComponent(examId)}`, { method: 'DELETE' });
    return;
  }
  const path = 'submissions';
  try {
    const snapshot = await getDocs(collection(db, path));
    const toDelete: Promise<void>[] = [];
    snapshot.forEach((d) => {
      const data = d.data() as ExamSubmission;
      if (data.examId === examId) {
        toDelete.push(deleteDoc(doc(db, 'submissions', d.id)));
      }
    });
    await Promise.all(toDelete);
  } catch (error) {
    console.warn('[Firebase] Lỗi xóa submissions theo examId:', error);
  }
}

export async function deleteAllExamsFromFirestore(): Promise<number> {
  if (isLanExamServer()) {
    const res = await lanJson<{ deleted: number }>('/api/lan/exams', { method: 'DELETE' });
    return res.deleted || 0;
  }
  const path = 'exams';
  try {
    const snapshot = await getDocs(collection(db, path));
    const toDelete: Promise<void>[] = [];
    snapshot.forEach((d) => {
      toDelete.push(deleteDoc(doc(db, 'exams', d.id)));
    });
    await Promise.all(toDelete);
    return snapshot.size;
  } catch (error) {
    handleFirestoreError(error, OperationType.DELETE, path);
  }
}

export async function deleteAllSubmissionsFromFirestore(): Promise<number> {
  if (isLanExamServer()) {
    const res = await lanJson<{ deleted: number }>('/api/lan/submissions', { method: 'DELETE' });
    return res.deleted || 0;
  }
  const path = 'submissions';
  try {
    const snapshot = await getDocs(collection(db, path));
    const toDelete: Promise<void>[] = [];
    snapshot.forEach((d) => {
      toDelete.push(deleteDoc(doc(db, 'submissions', d.id)));
    });
    await Promise.all(toDelete);
    return snapshot.size;
  } catch (error) {
    handleFirestoreError(error, OperationType.DELETE, path);
  }
}

// Real-time listener for Exams
export function subscribeToExams(callback: (exams: Exam[]) => void): () => void {
  if (isLanExamServer()) {
    let active = true;
    let lastVer = -1;
    const poll = async () => {
      if (!active) return;
      try {
        const v = await lanJson<{ version: number }>('/api/lan/version');
        if (v.version !== lastVer) {
          lastVer = v.version;
          const list = await getExamsFromFirestore();
          if (active) callback(list);
        }
      } catch {
        // Ignore transient LAN poll errors
      }
    };
    poll();
    const timer = window.setInterval(poll, 2500);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }
  const path = 'exams';
  return onSnapshot(
    collection(db, path),
    (snapshot) => {
      const exams: Exam[] = [];
      snapshot.forEach((d) => {
        exams.push(d.data() as Exam);
      });
      callback(exams);
    },
    (error) => {
      handleFirestoreError(error, OperationType.LIST, path);
    }
  );
}

// Real-time listener for Submissions
export function subscribeToSubmissions(examId: string | undefined, callback: (submissions: ExamSubmission[]) => void): () => void {
  if (isLanExamServer()) {
    let active = true;
    let lastVer = -1;
    const poll = async () => {
      if (!active) return;
      try {
        const v = await lanJson<{ version: number }>('/api/lan/version');
        if (v.version !== lastVer) {
          lastVer = v.version;
          const list = await getSubmissionsFromFirestore(examId);
          if (active) callback(list);
        }
      } catch {
        // Ignore transient LAN poll errors
      }
    };
    poll();
    const timer = window.setInterval(poll, 2500);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }
  const path = 'submissions';
  return onSnapshot(
    collection(db, path),
    (snapshot) => {
      const submissions: ExamSubmission[] = [];
      snapshot.forEach((d) => {
        const data = d.data() as ExamSubmission;
        if (!examId || data.examId === examId) {
          submissions.push(data);
        }
      });
      callback(submissions);
    },
    (error) => {
      handleFirestoreError(error, OperationType.LIST, path);
    }
  );
}

// User Profile operations (Teachers and Students)
export async function saveUserProfileToFirestore(profile: UserProfile): Promise<void> {
  if (isLanExamServer()) {
    await lanJson('/api/lan/users', {
      method: 'POST',
      body: JSON.stringify(sanitizeForFirestore(profile)),
    });
    return;
  }
  const path = `users/${profile.id}`;
  try {
    const cleanProfile = sanitizeForFirestore(profile);
    await setDoc(doc(db, 'users', profile.id), cleanProfile, { merge: true });
  } catch (error) {
    handleFirestoreError(error, OperationType.WRITE, path);
  }
}

export async function getUserProfileFromFirestore(userId: string): Promise<UserProfile | null> {
  if (isLanExamServer()) {
    const all = await getUserProfilesFromFirestore();
    return all.find((u) => u.id === userId) || null;
  }
  const path = `users/${userId}`;
  try {
    const snapshot = await getDoc(doc(db, 'users', userId));
    if (snapshot.exists()) {
      return snapshot.data() as UserProfile;
    }
    return null;
  } catch (error) {
    handleFirestoreError(error, OperationType.GET, path);
  }
}

export async function getUserProfilesFromFirestore(): Promise<UserProfile[]> {
  if (isLanExamServer()) {
    return await lanJson<UserProfile[]>('/api/lan/users');
  }
  const path = 'users';
  try {
    const snapshot = await getDocs(collection(db, path));
    const list: UserProfile[] = [];
    snapshot.forEach((d) => {
      list.push(d.data() as UserProfile);
    });
    return list;
  } catch (error) {
    handleFirestoreError(error, OperationType.LIST, path);
  }
}

export function subscribeToUserProfiles(callback: (profiles: UserProfile[]) => void): () => void {
  if (isLanExamServer()) {
    let active = true;
    getUserProfilesFromFirestore().then((list) => { if (active) callback(list); }).catch(() => {});
    return () => { active = false; };
  }
  const path = 'users';
  return onSnapshot(
    collection(db, path),
    (snapshot) => {
      const profiles: UserProfile[] = [];
      snapshot.forEach((d) => {
        profiles.push(d.data() as UserProfile);
      });
      callback(profiles);
    },
    (error) => {
      handleFirestoreError(error, OperationType.LIST, path);
    }
  );
}

// Find user in Firestore by credential (username, email, or phone)
export async function findUserInFirestore(identifier: string): Promise<UserProfile | null> {
  const cleanId = identifier.trim().toLowerCase();
  const cleanPhone = cleanId.replace(/\s+/g, '');
  if (isLanExamServer()) {
    try {
      const all = await getUserProfilesFromFirestore();
      return (
        all.find(
          (u) =>
            (u.username && u.username.toLowerCase() === cleanId) ||
            (u.email && u.email.toLowerCase() === cleanId) ||
            (u.phoneNumber && u.phoneNumber.replace(/\s+/g, '') === cleanPhone)
        ) || null
      );
    } catch {
      return null;
    }
  }
  const path = 'users';
  try {
    const snapshot = await getDocs(collection(db, path));
    for (const docSnap of snapshot.docs) {
      const u = docSnap.data() as UserProfile;
      if (
        (u.username && u.username.toLowerCase() === cleanId) ||
        (u.email && u.email.toLowerCase() === cleanId) ||
        (u.phoneNumber && u.phoneNumber.replace(/\s+/g, '') === cleanPhone)
      ) {
        return u;
      }
    }
    return null;
  } catch (error) {
    console.warn('[Firebase] Lỗi tìm tài khoản trong Firestore:', error);
    return null;
  }
}

// Check if username or email already exists in Firestore database
export async function checkCredentialExistsInFirestore(username: string, email?: string): Promise<{ exists: boolean; reason?: string }> {
  try {
    const cleanUser = username.trim().toLowerCase();
    const cleanEmail = email ? email.trim().toLowerCase() : '';
    if (isLanExamServer()) {
      const all = await getUserProfilesFromFirestore();
      for (const u of all) {
        if (u.username && u.username.toLowerCase() === cleanUser) {
          return { exists: true, reason: `Tên tài khoản "${username}" đã có người đăng ký.` };
        }
        if (cleanEmail && u.email && u.email.toLowerCase() === cleanEmail) {
          return { exists: true, reason: `Email "${email}" đã được sử dụng cho tài khoản khác.` };
        }
      }
      return { exists: false };
    }
    const snapshot = await getDocs(collection(db, 'users'));
    for (const docSnap of snapshot.docs) {
      const u = docSnap.data() as UserProfile;
      if (u.username && u.username.toLowerCase() === cleanUser) {
        return { exists: true, reason: `Tên tài khoản "${username}" đã có người đăng ký trong Database.` };
      }
      if (cleanEmail && u.email && u.email.toLowerCase() === cleanEmail) {
        return { exists: true, reason: `Email "${email}" đã được sử dụng cho tài khoản khác trong Database.` };
      }
    }
    return { exists: false };
  } catch {
    return { exists: false };
  }
}


