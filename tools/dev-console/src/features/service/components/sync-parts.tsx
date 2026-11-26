'use client';

import * as React from 'react';
import { Copy, Cpu, ScanFace, Send, Trash2, Users } from 'lucide-react';
import { StatusBadge, type StatusTone } from '@/components/status-badge';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { tauriApi } from '@/services/tauri';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { stateLabel } from '@/features/sessions/components/sessions-view';
import type { DeviceCard, LocalPerson, LocalSale, SyncOverview, TerminalSyncRow } from '../types';

export const formatTime = (ms: number | null | undefined) =>
  ms ? new Date(ms).toLocaleString('vi-VN', { hour12: false, dateStyle: 'short', timeStyle: 'medium' }) : '-';
export const formatLiters = (ml: number) => `${(ml / 1000).toLocaleString('vi-VN', { maximumFractionDigits: 2 })} L`;

/** Tải `sync_overview` và làm mới theo nhịp; lỗi được giữ lại để hiện thay vì dữ liệu giả. */
export function useSyncOverview(svcConf: string, dbPath: string, intervalMs: number | null) {
  const [data, setData] = React.useState<SyncOverview | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const [loading, setLoading] = React.useState(false);

  const reload = React.useCallback(async () => {
    if (!dbPath || !svcConf) return;
    setLoading(true);
    try {
      setData(await tauriApi.syncOverview(svcConf, dbPath));
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [svcConf, dbPath]);

  React.useEffect(() => {
    void reload();
    if (!intervalMs) return;
    const timer = setInterval(() => void reload(), intervalMs);
    return () => clearInterval(timer);
  }, [reload, intervalMs]);

  return { data, error, loading, reload };
}

function Dot({ tone }: { tone: StatusTone }) {
  const color = { success: 'bg-emerald-500', danger: 'bg-red-500', error: 'bg-red-500', warning: 'bg-amber-500', info: 'bg-primary', neutral: 'bg-zinc-400' }[tone];
  return <span className={`inline-block h-2.5 w-2.5 shrink-0 rounded-full ${color}`} />;
}

const SENSOR_VIEW: Record<string, { tone: StatusTone; label: string }> = {
  chạy: { tone: 'success', label: 'Đang chạy' },
  lỗi: { tone: 'danger', label: 'Mất kết nối' },
  dừng: { tone: 'neutral', label: 'Đã dừng' },
  'chưa rõ': { tone: 'neutral', label: 'Chưa rõ' },
};

/** Một dòng của thẻ trụ: biểu tượng, tên thiết bị, chi tiết (cổng, địa chỉ, tiến độ) và nhãn trạng thái ở cuối dòng. */
function DeviceRow({ icon, label, detail, badge }: { icon: React.ReactNode; label: string; detail: React.ReactNode; badge: React.ReactNode }) {
  return (
    <div className="flex items-center gap-3 border-t py-2.5 first:border-t-0">
      <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md bg-muted text-muted-foreground">{icon}</span>
      <div className="min-w-0 flex-1">
        <p className="text-sm font-medium leading-tight text-foreground">{label}</p>
        <div className="mt-0.5 text-xs text-muted-foreground tabular-nums">{detail}</div>
      </div>
      <span className="shrink-0">{badge}</span>
    </div>
  );
}

/** Thẻ một trụ: tên và số liệu hôm nay, rồi từng thiết bị một dòng gồm tên, chi tiết và trạng thái. */
export function DeviceCardView({ device, serviceRunning, dbPath }: { device: DeviceCard; serviceRunning: boolean; dbPath?: string }) {
  const [open, setOpen] = React.useState(false);
  const sensorKey = serviceRunning ? device.sensor.state : 'dừng';
  const sensor = SENSOR_VIEW[sensorKey] ?? SENSOR_VIEW['chưa rõ'];
  const t = device.terminal;
  const total = t.synced + t.pending + t.failed;
  const sync: { tone: StatusTone; label: string } =
    total === 0
      ? { tone: 'neutral', label: 'Chưa có gì để đẩy' }
      : !t.reachable && t.synced < total
        ? { tone: 'neutral', label: 'Chờ máy kết nối' }
        : t.failed > 0
          ? { tone: 'danger', label: `Lỗi ${t.failed} mục` }
          : t.pending > 0
            ? { tone: 'warning', label: `Chờ đẩy ${t.pending} mục` }
            : { tone: 'success', label: 'Đã đầy đủ' };
  const percent = total === 0 ? 0 : Math.round((t.synced / total) * 100);
  // Liệt kê MỌI vấn đề của trụ (không chỉ cái đầu tiên), mỗi dòng ghi rõ thiết bị nào gặp chuyện gì
  const problems: { who: string; text: string }[] = [];
  if (!device.enabled) problems.push({ who: 'Trụ', text: 'đang tắt' });
  if (sensorKey === 'lỗi' && device.sensor.note) problems.push({ who: 'Bộ số đọc lít', text: device.sensor.note });
  if (!t.reachable && t.host) problems.push({ who: 'Máy chấm công', text: `không kết nối được tới ${t.host}` });
  if (t.last_error) problems.push({ who: 'Máy chấm công', text: t.last_error });

  return (
    <div
      className={`rounded-xl border bg-card p-4 shadow-xs ${dbPath ? 'cursor-pointer transition-colors hover:border-primary/50' : ''}`}
      onClick={dbPath ? () => setOpen(true) : undefined}
    >
      {dbPath && <PumpDetailDialog open={open} onClose={() => setOpen(false)} device={device} dbPath={dbPath} serviceRunning={serviceRunning} />}
      <div className="flex items-start justify-between gap-3">
        <p className="text-base font-semibold leading-tight">{device.name}</p>
        <StatusBadge tone={device.enabled ? 'success' : 'neutral'}>{device.enabled ? 'Trụ đang bật' : 'Trụ đang tắt'}</StatusBadge>
      </div>

      {/* Số liệu hôm nay: nhãn rõ ràng, số lớn */}
      <div className="mt-3 grid grid-cols-2 gap-2">
        <div className="rounded-lg bg-muted px-3 py-2">
          <p className="text-xs text-muted-foreground">Số lượt đổ hôm nay</p>
          <p className="text-lg font-bold leading-tight tabular-nums">{device.sales_today}</p>
        </div>
        <div className="rounded-lg bg-muted px-3 py-2">
          <p className="text-xs text-muted-foreground">Số lít đã đổ hôm nay</p>
          <p className="text-lg font-bold leading-tight tabular-nums">{formatLiters(device.ml_today)}</p>
        </div>
      </div>

      <div className="mt-2">
        <DeviceRow
          icon={<Cpu className="h-3.5 w-3.5" />}
          label="Bộ số đọc lít"
          detail={`Cổng ${device.sensor.com_port ?? '?'}`}
          badge={<StatusBadge tone={sensor.tone}>{sensor.label}</StatusBadge>}
        />
        <DeviceRow
          icon={<ScanFace className="h-3.5 w-3.5" />}
          label="Máy chấm công"
          detail={t.host ?? 'Chưa có địa chỉ IP'}
          badge={<StatusBadge tone={t.reachable ? 'success' : 'danger'}>{t.reachable ? 'Đã kết nối' : 'Mất kết nối'}</StatusBadge>}
        />
        <DeviceRow
          icon={<Users className="h-3.5 w-3.5" />}
          label="Người, xe trên máy"
          detail={
            <span className="flex items-center gap-2">
              <span className="h-1.5 w-20 shrink-0 overflow-hidden rounded-full bg-muted">
                <span className="block h-full rounded-full bg-primary" style={{ width: `${percent}%` }} />
              </span>
              <span className="whitespace-nowrap">
                {t.synced}/{total} mục
              </span>
            </span>
          }
          badge={<StatusBadge tone={sync.tone}>{sync.label}</StatusBadge>}
        />
      </div>

      {problems.length > 0 && (
        <ul className="mt-2 space-y-1 rounded-md bg-muted px-2.5 py-2 text-xs text-muted-foreground">
          {problems.map((item, i) => (
            <li key={i} className="break-words">
              <b className="text-foreground">{item.who}:</b> {item.text}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

// Đơn vị đồng bộ xuống máy là một NGƯỜI (hồ sơ, thẻ, khuôn mặt đẩy chung một lần), nên chỉ còn dòng kind = 'party'.
const QUEUE_KIND: Record<string, string> = { party: 'Người (hồ sơ, thẻ, khuôn mặt)' };
const QUEUE_STATE: Record<string, { tone: StatusTone; label: string }> = {
  synced: { tone: 'success', label: 'đã lên máy' },
  pending: { tone: 'warning', label: 'đang chờ' },
  failed: { tone: 'danger', label: 'lỗi' },
  dead: { tone: 'danger', label: 'lỗi, dừng thử' },
};

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="flex items-baseline justify-between gap-4 py-1.5">
      <span className="shrink-0 text-muted-foreground">{label}</span>
      <span className="break-all text-right font-medium">{children}</span>
    </div>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div>
      <p className="mb-1.5 font-semibold text-foreground">{title}</p>
      <div className="divide-y rounded-lg border bg-card px-3">{children}</div>
    </div>
  );
}

/** Chi tiết một trụ để hỗ trợ từ xa: cấu hình bộ số, máy chấm công (mật khẩu bị che), hàng đợi, lỗi, các phiên gần nhất. */
function PumpDetailDialog({ open, onClose, device, dbPath, serviceRunning }: { open: boolean; onClose: () => void; device: DeviceCard; dbPath: string; serviceRunning: boolean }) {
  const [detail, setDetail] = React.useState<any>(null);
  const [error, setError] = React.useState<string | null>(null);

  React.useEffect(() => {
    if (!open) return;
    setDetail(null);
    setError(null);
    tauriApi.pumpDetail(dbPath, device.id).then(setDetail).catch((e) => setError(String(e)));
  }, [open, dbPath, device.id]);

  const t = detail?.terminal;
  const sn = detail?.sensor;
  const url = t ? `${t.https ? 'https' : 'http'}://${t.host}:${t.port}` : '';
  const sensorLabel = (SENSOR_VIEW[serviceRunning ? device.sensor.state : 'dừng'] ?? SENSOR_VIEW['chưa rõ']).label;

  const copyAll = async () => {
    if (!detail) return;
    const lines = [
      `${device.name} (trụ #${device.id}) · ${device.enabled ? 'đang bật' : 'đang tắt'}`,
      `Bộ số đọc lít: ${sn ? `${sn.com_port}, ${sn.baud} baud, địa chỉ ${sn.serial}` : 'chưa có'} · ${sensorLabel}${device.sensor.note ? ` (${device.sensor.note})` : ''}`,
      `Máy chấm công: ${t ? `${t.id}, ${url}, tài khoản ${t.username}, mật khẩu ${t.password_hint}` : 'chưa có'} · ${device.terminal.reachable ? 'đã kết nối' : 'mất kết nối'}`,
      `Hàng đợi: ${(detail.queue ?? []).map((q: any) => `${QUEUE_KIND[q.kind] ?? q.kind} ${QUEUE_STATE[q.state]?.label ?? q.state} ${q.n}`).join('; ') || 'trống'}`,
      ...(detail.errors ?? []).map((e: any) => `Lỗi ${QUEUE_KIND[e.kind] ?? e.kind} #${e.ref_id}: ${e.last_error ?? '—'} (đã thử ${e.attempts} lần)`),
    ];
    try {
      await navigator.clipboard.writeText(lines.join('\n'));
      toast.success('Đã sao chép thông tin trụ');
    } catch {
      toast.error('Không sao chép được');
    }
  };

  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()}>
      <DialogContent size="lg" className="max-h-[90vh] overflow-y-auto" onClick={(e) => e.stopPropagation()}>
        <DialogHeader>
          <DialogTitle>{device.name}</DialogTitle>
          <DialogDescription>
            Trụ #{device.id} · {device.enabled ? 'đang bật' : 'đang tắt'}
          </DialogDescription>
        </DialogHeader>
        {error && <p className="rounded-md border border-destructive-border bg-destructive-subtle px-3 py-2 text-sm text-destructive-subtle-foreground">{error}</p>}
        {!detail && !error && <p className="py-8 text-center text-sm text-muted-foreground">Đang tải...</p>}
        {detail && (
          <div className="space-y-4 text-sm">
            <Section title="Bộ số đọc lít">
              <Field label="Trạng thái">
                <StatusBadge tone={(SENSOR_VIEW[serviceRunning ? device.sensor.state : 'dừng'] ?? SENSOR_VIEW['chưa rõ']).tone}>{sensorLabel}</StatusBadge>
              </Field>
              {device.sensor.note && <Field label="Ghi chú">{device.sensor.note}</Field>}
              <Field label="Cổng COM">{sn?.com_port ?? '—'}</Field>
              <Field label="Tốc độ">{sn ? `${sn.baud} baud` : '—'}</Field>
              <Field label="Địa chỉ bộ số">{sn?.serial ?? '—'}</Field>
            </Section>

            <Section title="Máy chấm công">
              <Field label="Kết nối">
                <StatusBadge tone={device.terminal.reachable ? 'success' : 'danger'}>{device.terminal.reachable ? 'Đã kết nối' : 'Mất kết nối'}</StatusBadge>
              </Field>
              <Field label="Mã máy">{t?.id ?? '—'}</Field>
              <Field label="Địa chỉ">{url || '—'}</Field>
              <Field label="Tài khoản">{t?.username ?? '—'}</Field>
              <Field label="Mật khẩu">
                <span className="font-mono" title="Chỉ hiện 3 ký tự cuối để đối chiếu">{t?.password_hint || '—'}</span>
              </Field>
            </Section>

            <Section title="Đẩy xuống máy chấm công">
              {(detail.queue ?? []).length === 0 && <p className="py-2 text-muted-foreground">Chưa có mục nào.</p>}
              {(detail.queue ?? []).map((q: any, i: number) => (
                <Field key={i} label={QUEUE_KIND[q.kind] ?? q.kind}>
                  <StatusBadge tone={QUEUE_STATE[q.state]?.tone ?? 'neutral'}>
                    {q.n} {QUEUE_STATE[q.state]?.label ?? q.state}
                  </StatusBadge>
                </Field>
              ))}
              {(detail.errors ?? []).map((e: any, i: number) => (
                <div key={i} className="py-2 text-xs text-destructive">
                  <b>
                    {QUEUE_KIND[e.kind] ?? e.kind} #{e.ref_id}
                  </b>{' '}
                  (thử {e.attempts} lần): {e.last_error ?? '—'}
                </div>
              ))}
            </Section>

            <Section title="Phiên đổ gần nhất">
              {(detail.sessions ?? []).length === 0 && <p className="py-2 text-muted-foreground">Trụ này chưa có phiên nào.</p>}
              {(detail.sessions ?? []).map((x: any) => (
                <div key={x.id} className="flex items-center justify-between gap-3 py-2">
                  <div>
                    <p className="font-medium">
                      #{x.id} · {x.driver ?? '—'} · {x.plate ?? '—'}
                    </p>
                    <p className="text-xs text-muted-foreground">{formatTime(x.state_changed_at)}</p>
                  </div>
                  <div className="text-right">
                    <p className="font-semibold tabular-nums">{x.pumped_ml != null ? formatLiters(x.pumped_ml) : '—'}</p>
                    <p className="text-xs text-muted-foreground">{stateLabel(x.state)}</p>
                  </div>
                </div>
              ))}
            </Section>
          </div>
        )}
        <DialogFooter>
          <Button variant="outline" onClick={() => void copyAll()} disabled={!detail}>
            <Copy className="mr-1.5 h-4 w-4" /> Sao chép thông tin
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Ba chip tóm tắt: server, danh mục, giao dịch. */
export function SyncChips({ overview }: { overview: SyncOverview }) {
  const { check, local } = overview;
  const diag = check.diagnosis;
  const server: { tone: StatusTone; label: string } = diag
    ? diag.level === 'ok'
      ? { tone: 'success', label: `Server: đã kết nối${check.health_ms != null ? ` (${check.health_ms} ms)` : ''}` }
      : { tone: diag.level === 'warning' ? 'warning' : 'danger', label: `Server: ${diag.title}` }
    : !check.reachable
      ? { tone: 'danger', label: 'Server: mất kết nối' }
      : check.authenticated === false
        ? { tone: 'danger', label: 'Server: khóa API sai' }
        : { tone: 'success', label: `Server: đã kết nối${check.health_ms != null ? ` (${check.health_ms} ms)` : ''}` };
  const pending = check.pending_changes;
  const catalog: { tone: StatusTone; label: string } =
    pending == null ? { tone: 'neutral', label: 'Danh mục: chưa rõ' } : pending === 0 ? { tone: 'success', label: 'Danh mục: đã đồng bộ' } : { tone: 'warning', label: `Danh mục: còn ${check.pending_capped ? 'hơn ' : ''}${pending} thay đổi chưa kéo` };
  const count = (status: string) => local.outbox.find((o) => o.status === status)?.n ?? 0;
  const sales: { tone: StatusTone; label: string } =
    count('dead') > 0
      ? { tone: 'danger', label: `Giao dịch: ${count('dead')} gửi lỗi` }
      : count('pending') > 0
        ? { tone: 'warning', label: `Giao dịch: ${count('pending')} chờ gửi` }
        : { tone: 'success', label: 'Giao dịch: đã gửi hết' };
  return (
    <div className="flex flex-wrap gap-2">
      {[server, catalog, sales].map((chip) => (
        <StatusBadge key={chip.label} tone={chip.tone} className="h-9 px-3 text-sm">
          {chip.label}
        </StatusBadge>
      ))}
    </div>
  );
}

/** Hộp chẩn đoán kết nối: chỉ hiện khi có vấn đề. Nói rõ nguyên nhân, cách xử lý, khóa đang dùng (7 ký tự cuối) và lỗi gần nhất của dịch vụ. */
export function ConnectionDiagnosis({ overview }: { overview: SyncOverview }) {
  const { check } = overview;
  const diag = check.diagnosis;
  if (!diag || diag.level === 'ok') return null;
  const border = diag.level === 'warning' ? 'border-amber-300 bg-amber-50 text-amber-900' : 'border-red-300 bg-red-50 text-red-900';
  return (
    <div className={`rounded-lg border px-4 py-3 text-sm ${border}`} role="alert">
      <p className="font-semibold">{diag.title}</p>
      <p className="mt-1">{diag.hint}</p>
      <dl className="mt-2 space-y-0.5 text-xs">
        <div className="flex gap-2">
          <dt className="w-28 shrink-0 opacity-70">Server</dt>
          <dd className="font-mono">{check.server}</dd>
        </div>
        {check.key_tail && (
          <div className="flex gap-2">
            <dt className="w-28 shrink-0 opacity-70">Khóa trong edge.conf</dt>
            <dd className="font-mono">…{check.key_tail} <span className="font-sans opacity-70">(đối chiếu với trang admin)</span></dd>
          </div>
        )}
        {check.health_error && !check.reachable && (
          <div className="flex gap-2">
            <dt className="w-28 shrink-0 opacity-70">Lỗi gốc</dt>
            <dd className="font-mono break-all">{check.health_error}</dd>
          </div>
        )}
        {check.service_errors?.length > 0 && (
          <div className="flex gap-2">
            <dt className="w-28 shrink-0 opacity-70">Dịch vụ báo</dt>
            <dd className="font-mono break-all">{check.service_errors.map((l, i) => <div key={i}>{l}</div>)}</dd>
          </div>
        )}
      </dl>
    </div>
  );
}

/** So khớp số lượng giữa server và local. */
export function CompareTable({ overview }: { overview: SyncOverview }) {
  const server = overview.server_counts;
  const local = overview.local.counts;
  const rows: [string, number | undefined, number][] = [
    ['Trụ', server?.pumps, local.pumps],
    ['Máy chấm công', server?.terminals, local.terminals],
    ['Tài xế', server?.drivers, local.drivers],
    ['Xe', server?.vehicles, local.vehicles],
    ['Thẻ / mặt / vân tay', server?.credentials, local.credentials],
  ];
  return (
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead>Danh mục</TableHead>
          <TableHead className="text-right">Server</TableHead>
          <TableHead className="text-right">Local (trạm)</TableHead>
          <TableHead>Trạng thái</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map(([label, s, l]) => (
          <TableRow key={label}>
            <TableCell className="font-medium">{label}</TableCell>
            <TableCell className="text-right tabular-nums">{s ?? '-'}</TableCell>
            <TableCell className="text-right tabular-nums">{l}</TableCell>
            <TableCell>
              {s === undefined ? <StatusBadge tone="neutral">Chưa lấy được server</StatusBadge> : s === l ? <StatusBadge tone="success">Khớp</StatusBadge> : <StatusBadge tone="warning">Lệch {l - s > 0 ? `+${l - s}` : l - s}</StatusBadge>}
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

const SYNC_STATE: Record<string, { tone: StatusTone; label: string }> = {
  synced: { tone: 'success', label: 'Đã đẩy' },
  pending: { tone: 'warning', label: 'Chờ đẩy' },
  failed: { tone: 'danger', label: 'Lỗi, sẽ thử lại' },
  dead: { tone: 'danger', label: 'Lỗi, đã dừng thử' },
};

/** Phân biệt đẩy mới (chưa lần nào) với sửa rồi đẩy lại (đã đẩy bản cũ). */
function syncLabel(row: TerminalSyncRow): { tone: StatusTone; label: string } {
  if (row.state === 'pending') {
    return row.pushed_fingerprint === null ? { tone: 'warning', label: 'Mới, chưa đẩy' } : { tone: 'warning', label: 'Đã sửa, chờ đẩy lại' };
  }
  return SYNC_STATE[row.state];
}

/** Chi tiết đẩy một người hoặc xe xuống từng máy chấm công, kèm nút đẩy lại ngay. */
function PersonSyncDialog({ person, dbPath, onClose, onChanged }: { person: LocalPerson | null; dbPath: string; onClose: () => void; onChanged: () => void }) {
  const [rows, setRows] = React.useState<TerminalSyncRow[]>([]);
  const load = React.useCallback(async () => {
    if (person) setRows(await tauriApi.personSync(dbPath, person.id).catch(() => []));
  }, [person, dbPath]);
  React.useEffect(() => {
    void load();
  }, [load]);

  const retry = async () => {
    if (!person) return;
    try {
      const n = await tauriApi.terminalSyncRetry(dbPath, person.id);
      toast.success(`Đang gửi lại ${n} mục xuống máy chấm công`);
      await load();
      onChanged();
    } catch (e) {
      toast.error(String(e));
    }
  };

  return (
    <Dialog open={person !== null} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="max-w-3xl">
        <DialogHeader>
          <DialogTitle>
            {person?.code} · {person?.name}
            {person?.plate ? ` · ${person.plate}` : ''}
          </DialogTitle>
          <DialogDescription>
            Trạng thái đẩy xuống từng máy chấm công. Sửa thông tin người hoặc xe làm ở trang quản trị, trạm sẽ kéo về và tự đẩy xuống máy.
          </DialogDescription>
        </DialogHeader>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Trụ</TableHead>
              <TableHead>Nội dung</TableHead>
              <TableHead>Trạng thái</TableHead>
              <TableHead>Dấu vân tay đã đẩy</TableHead>
              <TableHead>Lỗi</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.length === 0 && (
              <TableRow>
                <TableCell colSpan={5} className="py-6 text-center text-muted-foreground">
                  Chưa có mục nào cần đẩy xuống máy.
                </TableCell>
              </TableRow>
            )}
            {rows.map((r) => {
              const v = syncLabel(r);
              return (
                <TableRow key={`${r.terminal_id}-${r.kind}-${r.ref_id}`}>
                  <TableCell className="whitespace-nowrap">Trụ {r.pump_id}</TableCell>
                  <TableCell>{r.what}</TableCell>
                  <TableCell>
                    <StatusBadge tone={v.tone}>{v.label}</StatusBadge>
                  </TableCell>
                  <TableCell className="font-mono text-xs tabular-nums" title="Dấu vân tay của trạng thái đã đẩy thành công (hồ sơ, thẻ, khuôn mặt); trống là máy chưa nhận đủ">
                    {r.pushed_fingerprint ?? '—'}
                  </TableCell>
                  <TableCell className="max-w-[18rem] truncate text-xs text-muted-foreground" title={r.last_error ?? ''}>
                    {r.last_error ? `${r.last_error} (thử ${r.attempts} lần)` : ''}
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            Đóng
          </Button>
          <Button onClick={() => void retry()} disabled={rows.every((r) => r.state === 'synced')}>
            Đẩy lại ngay
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Ô trạng thái của một người trên một máy chấm công (một trụ). */
function TerminalCell({ cell, reachable }: { cell?: LocalPerson['terminals'][number]; reachable: boolean }) {
  if (!cell) return <span className="text-xs text-muted-foreground">—</span>;
  const hint = cell.done === cell.total ? 'Người này (hồ sơ, thẻ, khuôn mặt) đã lên máy chấm công này' : 'Người này chưa lên đủ máy chấm công này (hồ sơ, thẻ, khuôn mặt đẩy chung một lần)';
  const badge = (tone: 'success' | 'danger' | 'warning' | 'neutral', label: string) => (
    <span title={hint}>
      <StatusBadge tone={tone}>{label}</StatusBadge>
    </span>
  );
  if (cell.state === 'synced') return badge('success', 'Có');
  if (cell.state === 'failed') return badge('danger', 'Lỗi');
  return reachable ? badge('warning', 'Đang gửi') : badge('neutral', 'Máy mất kết nối');
}

/** Danh sách tài xế, xe: mỗi trụ (máy chấm công) một cột để thấy ngay người nào còn thiếu ở trụ nào. */
export function PeopleTable({
  people,
  devices,
  dbPath,
  onChanged,
  manual = false,
}: {
  people: LocalPerson[];
  devices: DeviceCard[];
  dbPath: string;
  onChanged: () => void;
  manual?: boolean;
}) {
  const [selected, setSelected] = React.useState<LocalPerson | null>(null);
  const [toRemove, setToRemove] = React.useState<LocalPerson | null>(null);
  const [busy, setBusy] = React.useState(false);

  const push = async (person: LocalPerson) => {
    try {
      const n = await tauriApi.terminalSyncRetry(dbPath, person.id);
      toast.success(`Đang gửi ${n} mục của ${person.code} xuống máy chấm công`);
      onChanged();
    } catch (e) {
      toast.error(String(e));
    }
  };

  const remove = async () => {
    if (!toRemove) return;
    setBusy(true);
    try {
      const outcomes = await tauriApi.personRemove(dbPath, toRemove.id);
      const failed = outcomes.filter((o) => !o.ok);
      if (failed.length === 0) toast.success(`Đã xoá ${toRemove.code} khỏi ${new Set(outcomes.map((o) => o.terminal)).size} máy chấm công`);
      else toast.error(`Xoá chưa xong: ${failed.map((o) => `${o.terminal} (${o.error})`).join('; ')}`);
      setToRemove(null);
      onChanged();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Table className="[&_td]:px-2.5 [&_th]:px-2.5">
        <TableHeader>
          <TableRow>
            <TableHead>Mã</TableHead>
            <TableHead>Tên / biển số</TableHead>
            <TableHead>Xác thực</TableHead>
            <TableHead>Trên server</TableHead>
            {devices.map((d) => (
              <TableHead key={d.terminal.id} className="whitespace-nowrap text-center" title={`${d.name} · máy chấm công ${d.terminal.host ?? ''}`}>
                {d.name.split('·')[0].trim()}
              </TableHead>
            ))}
            <TableHead>Cập nhật</TableHead>
            {manual && <TableHead className="text-right">Thao tác</TableHead>}
          </TableRow>
        </TableHeader>
        <TableBody>
          {people.length === 0 && (
            <TableRow>
              <TableCell colSpan={6 + devices.length} className="py-8 text-center text-muted-foreground">
                Trạm chưa có tài xế hay xe nào (chưa kéo danh mục).
              </TableCell>
            </TableRow>
          )}
          {people.map((p) => (
            <TableRow key={p.id} className="cursor-pointer" onClick={() => setSelected(p)}>
              <TableCell className="font-mono text-xs">{p.code}</TableCell>
              <TableCell>{p.kind === 'vehicle' ? `${p.name}${p.plate ? ` · ${p.plate}` : ''}` : p.name}</TableCell>
              <TableCell>
                {p.methods ? (
                  <div className="flex gap-1">
                    {p.methods.split(',').map((m) => (
                      <StatusBadge key={m} tone="info">
                        {m === 'card' ? 'Thẻ' : m === 'face' ? 'Khuôn mặt' : m}
                      </StatusBadge>
                    ))}
                  </div>
                ) : (
                  <span className="text-xs text-muted-foreground">Chưa đăng ký</span>
                )}
              </TableCell>
              <TableCell>{p.on_server ? <StatusBadge tone="success">Có</StatusBadge> : <StatusBadge tone="warning">Chưa thấy</StatusBadge>}</TableCell>
              {devices.map((d) => (
                <TableCell key={d.terminal.id} className="text-center">
                  <TerminalCell cell={p.terminals?.find((t) => t.terminal_id === d.terminal.id)} reachable={d.terminal.reachable} />
                </TableCell>
              ))}
              <TableCell className="text-xs text-muted-foreground">{formatTime(p.updated_at * 1000)}</TableCell>
              {manual && (
                <TableCell className="whitespace-nowrap text-right" onClick={(e) => e.stopPropagation()}>
                  <Button size="sm" variant="outline" className="mr-2 h-7 w-8 !px-0" title="Đẩy người này xuống các máy chấm công" onClick={() => void push(p)}>
                    <Send className="h-3.5 w-3.5" />
                  </Button>
                  <Button size="sm" variant="outline" className="h-7 w-8 !px-0 text-destructive" title="Xoá người này khỏi các máy chấm công" onClick={() => setToRemove(p)}>
                    <Trash2 className="h-3.5 w-3.5" />
                  </Button>
                </TableCell>
              )}
            </TableRow>
          ))}
        </TableBody>
      </Table>
      <Dialog open={toRemove !== null} onOpenChange={(open) => !open && setToRemove(null)}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>
              Xoá {toRemove?.code} khỏi máy chấm công?
            </DialogTitle>
            <DialogDescription>
              Xoá hồ sơ, thẻ và khuôn mặt của {toRemove?.name} trên các máy chấm công. Dữ liệu trên server không đổi; người này chỉ được đẩy lại khi được sửa trên server hoặc khi bấm Đẩy xuống máy sau đó.
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setToRemove(null)}>
              Huỷ
            </Button>
            <Button variant="destructive" disabled={busy} onClick={() => void remove()}>
              {busy ? 'Đang xoá...' : 'Xoá khỏi máy'}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <PersonSyncDialog person={selected} dbPath={dbPath} onClose={() => setSelected(null)} onChanged={onChanged} />
    </>
  );
}

/** Trạng thái gửi lên server của một giao dịch: nhãn, màu và câu giải thích. */
function saleStatus(s: LocalSale): { tone: StatusTone; label: string; note: string } {
  if (s.outbox_status === 'sent') return { tone: 'success', label: 'Đã lên server', note: s.sent_at ? `Server đã nhận lúc ${formatTime(s.sent_at)}.` : 'Server đã nhận.' };
  if (s.outbox_status === 'pending')
    return { tone: 'warning', label: 'Chờ gửi', note: s.last_error ? 'Gửi chưa được, dịch vụ sẽ tự thử lại.' : 'Đang chờ dịch vụ gửi lên server.' };
  if (s.outbox_status === 'dead') return { tone: 'danger', label: 'Gửi lỗi', note: 'Đã thử nhiều lần nhưng không gửi được, cần bấm gửi lại.' };
  return { tone: 'neutral', label: 'Chưa xếp hàng', note: 'Giao dịch chưa được xếp vào hàng đợi gửi.' };
}

function SaleDetailDialog({ sale, onClose }: { sale: LocalSale | null; onClose: () => void }) {
  const st = sale ? saleStatus(sale) : null;
  const rows: [string, React.ReactNode][] = sale
    ? [
        ['Số lít đã đổ', <span key="l" className="text-base font-bold tabular-nums">{formatLiters(sale.pumped_ml)}</span>],
        ['Hoàn tất lúc', formatTime(sale.finished_at)],
        ['Trụ', sale.pump_name],
        ['Tài xế', sale.driver_name],
        ['Xe', sale.plate ? `${sale.plate} · ${sale.vehicle_name}` : sale.vehicle_name],
        ['Số lần gửi', sale.attempts != null ? `${sale.attempts} lần` : '—'],
      ]
    : [];
  return (
    <Dialog open={!!sale} onOpenChange={(o) => !o && onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Chi tiết lượt đổ #{sale?.id}</DialogTitle>
          <DialogDescription>{st?.note}</DialogDescription>
        </DialogHeader>
        {sale && st && (
          <div className="space-y-3 py-2 text-sm">
            <div className="flex items-center justify-between border-b pb-3">
              <span className="text-muted-foreground">Trạng thái gửi lên server</span>
              <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
            </div>
            {rows.map(([k, v]) => (
              <div key={k} className="flex items-center justify-between gap-4">
                <span className="text-muted-foreground">{k}</span>
                <span className="text-right font-medium">{v}</span>
              </div>
            ))}
            {sale.last_error && (
              <div className="rounded-md border border-destructive-border bg-destructive-subtle p-3 text-xs text-destructive-subtle-foreground">
                <p className="mb-1 font-semibold">Lý do gửi lỗi</p>
                <p className="break-words">{sale.last_error}</p>
              </div>
            )}
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}

/** Giao dịch gần nhất: ai, xe nào, bao nhiêu lít, khi nào, đã lên server chưa. */
export function SalesTable({ sales, limit }: { sales: LocalSale[]; limit?: number }) {
  const rows = limit ? sales.slice(0, limit) : sales;
  const [selected, setSelected] = React.useState<LocalSale | null>(null);
  return (
    <>
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead>Thời gian</TableHead>
          <TableHead>Trụ</TableHead>
          <TableHead>Tài xế</TableHead>
          <TableHead>Xe</TableHead>
          <TableHead className="text-right">Số lượng</TableHead>
          <TableHead>Server</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.length === 0 && (
          <TableRow>
            <TableCell colSpan={6} className="py-8 text-center text-muted-foreground">
              Chưa có giao dịch nào.
            </TableCell>
          </TableRow>
        )}
        {rows.map((s) => (
          <TableRow key={s.id} className="cursor-pointer" onClick={() => setSelected(s)}>
            <TableCell className="whitespace-nowrap text-xs">{formatTime(s.finished_at)}</TableCell>
            <TableCell>{s.pump_name}</TableCell>
            <TableCell>{s.driver_name}</TableCell>
            <TableCell>{s.plate ?? s.vehicle_name}</TableCell>
            <TableCell className="text-right font-medium tabular-nums">{formatLiters(s.pumped_ml)}</TableCell>
            <TableCell>
              {s.outbox_status === 'sent' ? (
                <StatusBadge tone="success">Đã lên server</StatusBadge>
              ) : s.outbox_status === 'pending' ? (
                <span title={s.last_error ?? ''}><StatusBadge tone="warning">Chờ gửi</StatusBadge></span>
              ) : s.outbox_status === 'dead' ? (
                <span title={s.last_error ?? ''}><StatusBadge tone="danger">Gửi lỗi</StatusBadge></span>
              ) : (
                <StatusBadge tone="neutral">Chưa xếp hàng</StatusBadge>
              )}
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
    <SaleDetailDialog sale={selected} onClose={() => setSelected(null)} />
    </>
  );
}
