import type { Catalog, CredentialEntry, PersonEntry, PumpEntry, SensorEntry, TerminalEntry } from '@/features/catalog/types';

/** Giống `logic.rs`: mã người chỉ chữ và số, tối đa 32 ký tự (máy chấm công không nhận ký tự khác). */
export const PERSON_CODE_PATTERN = /^[A-Za-z0-9]{1,32}$/;

export const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

export const blankSensor = (n: number): SensorEntry => ({ serial: 1000 + n, com_port: `COM${n}`, baud: 9600, version: 1 });

export const blankTerminal = (n: number): TerminalEntry => ({
  id: `T${n}`,
  host: `192.168.1.${100 + n}`,
  port: 80,
  https: false,
  username: 'admin',
  password: '',
  version: 1,
});

export function newPump(catalog: Catalog): PumpEntry {
  const n = Math.max(0, ...catalog.pumps.map((p) => p.id)) + 1;
  return { id: n, name: `Trụ ${n}`, note: null, enabled: true, version: 1, sensor: blankSensor(n), terminal: blankTerminal(n) };
}

export function newPerson(catalog: Catalog, kind: PersonEntry['kind'], code: string): PersonEntry {
  const id = Math.max(1000, ...catalog.people.map((p) => p.id)) + 1;
  return { id, kind, code, name: '', plate: null, status: 'active', valid_from: null, valid_to: null, allowed_here: true, version: 1, credentials: [] };
}

export const nextCredentialId = (catalog: Catalog) =>
  Math.max(0, ...catalog.people.flatMap((p) => p.credentials.map((c) => c.id))) + 1;

/** Kiểm tra một người trước khi lưu hoặc đẩy; trả thông báo lỗi tiếng Việt hoặc null. */
export function validatePerson(person: PersonEntry): string | null {
  if (!PERSON_CODE_PATTERN.test(person.code)) {
    return `Mã “${person.code}” không hợp lệ: chỉ chữ và số, tối đa 32 ký tự (máy chấm công không nhận ký tự khác).`;
  }
  if (person.kind === 'vehicle' && person.credentials.some((c) => c.method !== 'card')) {
    return 'Xe chỉ được có thẻ: hãy xóa mặt, vân tay trước khi đổi sang Xe.';
  }
  return null;
}

export function validateCatalog(catalog: Catalog): string | null {
  for (const person of catalog.people) {
    const error = validatePerson(person);
    if (error) return `${person.code || '(chưa có mã)'}: ${error}`;
  }
  return null;
}

/**
 * Tăng `version` đúng thực thể đã đổi so với bản lúc tải (`original`): edge-service chỉ áp bản mới hơn.
 * Giống bản cũ `legacy/index.legacy.html`.
 */
export function bumpVersions(catalog: Catalog, original: Catalog): Catalog {
  const next = clone(catalog);
  const strip = (o: object) => {
    const c = clone(o) as Record<string, unknown>;
    delete c.version;
    return c;
  };
  const changed = (now: object, was?: object | null) => !was || JSON.stringify(strip(now)) !== JSON.stringify(strip(was));
  const bump = <T extends { version: number }>(now: T, was?: T | null): number =>
    changed(now, was) ? (was ? was.version + 1 : 1) : (was as T).version;

  for (const pump of next.pumps) {
    const was = original.pumps.find((p) => p.id === pump.id);
    const flat = (p: PumpEntry) => ({ ...p, sensor: undefined, terminal: undefined });
    pump.version = bump(flat(pump) as PumpEntry, was && (flat(was) as PumpEntry));
    if (pump.sensor) pump.sensor.version = bump(pump.sensor, was?.sensor);
    if (pump.terminal) pump.terminal.version = bump(pump.terminal, was?.terminal);
  }
  for (const person of next.people) {
    const was = original.people.find((p) => p.id === person.id);
    for (const credential of person.credentials) {
      credential.version = bump<CredentialEntry>(credential, was?.credentials.find((c) => c.id === credential.id));
    }
    const flat = (p: PersonEntry) => ({ ...p, credentials: undefined });
    person.version = bump(flat(person) as unknown as PersonEntry, was && (flat(was) as unknown as PersonEntry));
  }
  return next;
}

/** Epoch giây sang chuỗi `datetime-local` và ngược lại. */
export const secondsToLocal = (seconds: number | null): string => {
  if (!seconds) return '';
  const d = new Date(seconds * 1000);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
};
export const localToSeconds = (text: string): number | null => (text ? Math.floor(new Date(text).getTime() / 1000) : null);
