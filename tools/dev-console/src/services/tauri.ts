/**
 * Tauri API client cho dev-console
 * Tự động gọi __TAURI__.core.invoke trong môi trường WebView2 hoặc mock khi dev trên trình duyệt.
 */

import type { AuthProfile } from '@/features/auth/types';
import type { SyncOverview, TerminalDirectory, TerminalSyncRow } from '@/features/service/types';
import type { Catalog, PersonEntry, SensorEntry, StepOutcome, TerminalEntry } from '@/features/catalog/types';

export async function tauriInvoke<T>(cmd: string, args: Record<string, any> = {}): Promise<T> {
  if (typeof window !== 'undefined' && (window as any).__TAURI__?.core?.invoke) {
    return (window as any).__TAURI__.core.invoke(cmd, args);
  }
  // Chỉ khi chạy `npm run dev` trên trình duyệt (không có Tauri): dùng dữ liệu giả để chỉnh giao diện.
  // Cửa sổ Tauri thật và bản build không bao giờ vào nhánh này (`import.meta.env.DEV` là false khi build).
  if (import.meta.env.DEV) {
    const { fakeInvoke } = await import('@/dev/fake-backend');
    return fakeInvoke(cmd, args) as Promise<T>;
  }
  throw new Error(`Tauri invoke "${cmd}" không khả dụng ngoài ứng dụng Tauri`);
}

export const tauriApi = {
  // Đăng nhập (phiên chỉ nằm trong bộ nhớ của app)
  authStatus: () => tauriInvoke<AuthProfile | null>('auth_status'),
  authServerUrl: (conf: string) => tauriInvoke<string | null>('auth_server_url', { conf }),
  authLogin: (server: string, tenantCode: string, username: string, password: string) =>
    tauriInvoke<AuthProfile>('auth_login', { server, tenantCode, username, password }),
  authLogout: () => tauriInvoke<void>('auth_logout'),

  // File Picker
  pickFile: (kind: 'image' | 'db' | 'conf' | 'json') =>
    tauriInvoke<string | null>('pick_file', { kind }),

  pickSaveFile: (name: string) =>
    tauriInvoke<string | null>('pick_save_file', { name }),

  // Service
  serviceStatus: (conf: string) =>
    tauriInvoke<any>('service_status', { conf }),

  serviceStart: (conf: string) =>
    tauriInvoke<any>('service_start', { conf }),

  serviceStop: (conf: string) =>
    tauriInvoke<any>('service_stop', { conf }),

  serviceLog: (conf: string, lines = 200) =>
    tauriInvoke<string[]>('service_log', { conf, lines }),

  cloudCheck: (conf: string, db?: string) =>
    tauriInvoke<any>('cloud_check', { conf, db }),

  syncOverview: (conf: string, db: string) =>
    tauriInvoke<SyncOverview>('sync_overview', { conf, db }),

  personSync: (db: string, partyId: number) =>
    tauriInvoke<TerminalSyncRow[]>('person_sync', { db, partyId }),

  personRemove: (db: string, partyId: number) =>
    tauriInvoke<StepOutcome[]>('person_remove', { db, partyId }),

  serviceSyncNow: (conf: string) =>
    tauriInvoke<void>('service_sync_now', { conf }),

  terminalDirectory: (db: string, terminalId: string) =>
    tauriInvoke<TerminalDirectory>('terminal_directory', { db, terminalId }),

  terminalRemoveUser: (db: string, terminalId: string, employeeNo: string) =>
    tauriInvoke<StepOutcome[]>('terminal_remove_user', { db, terminalId, employeeNo }),

  terminalSyncRetry: (db: string, partyId?: number) =>
    tauriInvoke<number>('terminal_sync_retry', { db, partyId }),

  serverConfig: (conf: string, showPassword = false) =>
    tauriInvoke<any>('server_config', { conf, showPassword }),

  servicePumps: (conf: string, db: string) =>
    tauriInvoke<any[]>('service_pumps', { conf, db }),

  // Dashboard & Outbox
  dashboard: (path: string) =>
    tauriInvoke<any>('dashboard', { path }),

  pumpDetail: (path: string, pumpId: number) =>
    tauriInvoke<any>('pump_detail', { path, pumpId }),

  outboxOverview: (path: string) =>
    tauriInvoke<any>('outbox_overview', { path }),

  outboxRetry: (path: string, id?: number) =>
    tauriInvoke<number>('outbox_retry', { path, id }),

  // Sessions
  sessionList: (path: string, pumpId?: number, state?: string, limit = 100) =>
    tauriInvoke<any[]>('session_list', {
      path,
      pumpId,
      state: state || null,
      limit,
    }),

  sessionDetail: (path: string, sessionId: number) =>
    tauriInvoke<any>('session_detail', { path, sessionId }),

  // Catalog
  loadCatalog: (path: string) =>
    tauriInvoke<Catalog>('load_catalog', { path }),

  saveCatalog: (path: string, catalog: Catalog) =>
    tauriInvoke<number>('save_catalog', { path, catalog }),

  nextCode: (catalog: Catalog, kind: 'driver' | 'vehicle') =>
    tauriInvoke<string>('next_code', { catalog, kind }),

  imagePreview: (path: string) =>
    tauriInvoke<{ data_url: string; kilobytes: number; warnings: string[] }>('image_preview', { path }),

  pushPerson: (person: PersonEntry, terminals: TerminalEntry[]) =>
    tauriInvoke<StepOutcome[]>('push_person', { person, terminals }),

  removePerson: (person: PersonEntry, terminals: TerminalEntry[]) =>
    tauriInvoke<StepOutcome[]>('remove_person', { person, terminals }),

  // Station & Hardware
  listSerialPorts: () =>
    tauriInvoke<string[]>('list_serial_ports'),

  testTerminal: (terminal: TerminalEntry) =>
    tauriInvoke<{ device_name: string | null; model: string | null; serial_number: string | null; firmware: string | null }>('test_terminal', { terminal }),

  beepTerminal: (terminal: TerminalEntry) =>
    tauriInvoke<void>('beep_terminal', { terminal }),

  readPumpStatus: (sensor: SensorEntry) =>
    tauriInvoke<{ state: string; dispensed_ml: number; sale_seq: number }>('read_pump_status', { sensor }),

  // Conf
  readEdgeConf: (path: string) =>
    tauriInvoke<any[]>('read_edge_conf', { path }),

  writeEdgeConf: (path: string, pairs: [string, string][]) =>
    tauriInvoke<void>('write_edge_conf', { path, pairs }),

  // DB
  dbOverview: (path: string) =>
    tauriInvoke<any>('db_overview', { path }),

  discover: () =>
    tauriInvoke<{ catalog: string | null; edge_conf: string | null; db: string | null }>('discover'),
};
