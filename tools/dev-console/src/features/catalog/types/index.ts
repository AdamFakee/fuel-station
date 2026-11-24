/**
 * Kiểu của tệp catalog JSON: PHẢI khớp `crates/adapters/adapter-cloud-http/src/catalog.rs` (Rust đọc và ghi đúng tệp này).
 * Thời gian hiệu lực là epoch GIÂY (hoặc null = không giới hạn).
 */
export type PersonKind = 'driver' | 'vehicle';
export type PersonStatus = 'active' | 'blocked' | 'inactive';
export type CredentialMethod = 'card' | 'face' | 'fingerprint';
export type CredentialState = 'active' | 'revoked';

export interface SensorEntry {
  serial: number;
  com_port: string;
  baud: number;
  version: number;
}

export interface TerminalEntry {
  id: string;
  host: string;
  port: number;
  https: boolean;
  username: string;
  password: string;
  version: number;
}

export interface PumpEntry {
  id: number;
  name: string;
  note: string | null;
  enabled: boolean;
  version: number;
  sensor: SensorEntry | null;
  terminal: TerminalEntry | null;
}

export interface CredentialEntry {
  id: number;
  method: CredentialMethod;
  external_id: string;
  status: CredentialState;
  /** Đường dẫn tệp ảnh mặt (chỉ với method = face). */
  image: string | null;
  version: number;
}

export interface PersonEntry {
  id: number;
  kind: PersonKind;
  code: string;
  name: string;
  plate: string | null;
  status: PersonStatus;
  valid_from: number | null;
  valid_to: number | null;
  allowed_here: boolean;
  version: number;
  credentials: CredentialEntry[];
}

export interface Catalog {
  format: number;
  revision: number;
  pumps: PumpEntry[];
  people: PersonEntry[];
}

/** Kết quả một bước đẩy hoặc gỡ người trên một máy chấm công (`push_person`, `remove_person`). */
export interface StepOutcome {
  terminal: string;
  step: string;
  ok: boolean;
  error: string | null;
}

export const EMPTY_CATALOG: Catalog = { format: 1, revision: 0, pumps: [], people: [] };
