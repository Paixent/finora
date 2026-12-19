// Typen, die den Strukturen im Rust-Kern entsprechen (src-tauri/src).

export type VaultState = 'needs_setup' | 'locked' | 'unlocked';
export type AuthMethod = 'windows_hello' | 'touch_id' | 'macos_password' | 'none';
export type AuthMode = 'system' | 'none';
export type Appearance = 'system' | 'light' | 'dark';

export interface AuthInfo {
  method: AuthMethod;
  available: boolean;
  detail: string | null;
}

export interface Config {
  language: string | null;
  appearance: Appearance;
  theme: string;
  autoUpdate: boolean;
  autoLockMinutes: number;
  authMode: AuthMode;
  lastVersion: string | null;
}

export interface Status {
  state: VaultState;
  auth: AuthInfo;
  config: Config;
  version: string;
  platform: 'windows' | 'macos' | 'linux' | string;
  keystore: string;
  dataDir: string;
}

export interface SecurityInfo {
  cipher: string;
  schemaVersion: number;
  createdAt: string | null;
  createdWithVersion: string | null;
  keystore: string;
  authMode: AuthMode;
}

export type Level = 'info' | 'warn' | 'error';

export interface LogEntry {
  id?: number;
  ts: string;
  level: Level;
  category: string;
  action: string;
  details: Record<string, unknown>;
}

export interface LogFilter {
  category?: string | null;
  level?: Level | null;
  search?: string | null;
  from?: string | null;
  to?: string | null;
  limit?: number;
  offset?: number;
}

export interface LogPage {
  entries: LogEntry[];
  total: number;
}

export type UpdateStatus =
  | { stage: 'checking' }
  | { stage: 'upToDate'; current: string }
  | { stage: 'available'; version: string; current: string; notes: string | null }
  | { stage: 'downloading'; version: string; downloaded: number; total: number | null }
  | { stage: 'installing'; version: string }
  | { stage: 'restarting'; version: string }
  | { stage: 'disabled' }
  | { stage: 'error'; message: string; phase: 'check' | 'install' };

export interface ApiError {
  code: string;
  message: string;
}
