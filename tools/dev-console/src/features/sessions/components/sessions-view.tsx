'use client';

import * as React from 'react';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Card, CardContent, CardHeader, CardTitle, CardDescription } from '@/components/ui/card';
import { StatusBadge } from '@/components/status-badge';
import { DetailDialog } from '@/components/detail-dialog';
import { Paginator } from '@/components/paginator';
import { EmptyState } from '@/components/empty';
import { TableEmptyRow } from '@/components/table-empty-row';
import { SkeletonTable } from '@/components/skeleton-table';
import { tauriApi } from '@/services/tauri';
import { toast } from 'sonner';
import {
  Clock,
  Fuel,
  Search,
  Filter,
  Eye,
  ArrowRight,
  User,
  Truck,
  CreditCard,
  RefreshCw,
  Calendar,
  CheckCircle2,
  XCircle,
  AlertTriangle,
} from 'lucide-react';

/** Các trạng thái của phiên đổ trong DB của dịch vụ (khớp máy trạng thái trụ). */
const SESSION_STATES = ['paired', 'unlocking', 'ready', 'pumping', 'completed', 'enable_failed', 'timed_out', 'aborted', 'cancelled'];

const stateTone = (state?: string) =>
  state === 'completed' || state === 'ready'
    ? 'success'
    : ['paired', 'unlocking', 'pumping'].includes(state ?? '')
      ? 'warning'
      : ['enable_failed', 'timed_out', 'aborted'].includes(state ?? '')
        ? 'error'
        : 'neutral';

/** Đã lên server chưa: `sent` = đã sync, `pending` = còn ở local chờ gửi, `dead` = gửi lỗi, rỗng = phiên chưa kết thúc hoặc không cần gửi. */
const SYNC_VIEW: Record<string, { tone: 'success' | 'warning' | 'error' | 'neutral'; label: string }> = {
  sent: { tone: 'success', label: 'Đã sync lên server' },
  pending: { tone: 'warning', label: 'Chưa sync, chỉ ở local' },
  dead: { tone: 'error', label: 'Gửi lỗi, chưa sync' },
};
const syncOf = (s: { sync_status?: string | null; state?: string }) =>
  s.sync_status
    ? SYNC_VIEW[s.sync_status]
    : ['paired', 'unlocking', 'ready', 'pumping'].includes(s.state ?? '')
      ? { tone: 'neutral' as const, label: 'Đang diễn ra' }
      : { tone: 'neutral' as const, label: 'Không cần sync' };

const fmtTime = (ms?: number | null) => (ms ? new Date(ms).toLocaleString('vi-VN') : '—');
const fmtLiters = (ml?: number | null) => (ml == null ? '—' : `${(ml / 1000).toLocaleString('vi-VN', { maximumFractionDigits: 2 })} L`);
const METHOD_LABEL: Record<string, string> = { card: 'thẻ', face: 'khuôn mặt', fingerprint: 'vân tay' };
const STATE_LABEL: Record<string, string> = {
  idle: 'Bắt đầu',
  paired: 'Đã ghép tài xế và xe',
  unlocking: 'Đang mở khóa trụ',
  ready: 'Sẵn sàng bơm',
  pumping: 'Đang bơm',
  completed: 'Hoàn tất',
  enable_failed: 'Mở khóa lỗi',
  timed_out: 'Quá thời gian chờ',
  aborted: 'Bị ngắt giữa chừng',
  cancelled: 'Đã hủy',
};
export const stateLabel = (state?: string | null) => (state ? STATE_LABEL[state] ?? state : 'Chưa rõ');

interface SessionsViewProps {
  dbPath: string;
}

export function SessionsView({ dbPath }: SessionsViewProps) {
  const [sessions, setSessions] = React.useState<any[]>([]);
  const [isLoading, setIsLoading] = React.useState(false);
  const [pumpOptions, setPumpOptions] = React.useState<{ id: number; name: string }[]>([]);
  const [selectedPump, setSelectedPump] = React.useState<string>('all');
  const [selectedState, setSelectedState] = React.useState<string>('all');
  const [selectedSync, setSelectedSync] = React.useState<string>('all');
  const [limit, setLimit] = React.useState<number>(100);

  // Pagination
  const [currentPage, setCurrentPage] = React.useState(1);
  const [pageSize, setPageSize] = React.useState(15);

  // Detail Modal
  const [detailOpen, setDetailOpen] = React.useState(false);
  const [selectedSessionId, setSelectedSessionId] = React.useState<number | null>(null);
  const [detailData, setDetailData] = React.useState<any>(null);
  const [loadingDetail, setLoadingDetail] = React.useState(false);

  const fetchSessions = React.useCallback(async () => {
    if (!dbPath) return;
    setIsLoading(true);
    try {
      const pId = selectedPump !== 'all' ? Number(selectedPump) : undefined;
      const st = selectedState !== 'all' ? selectedState : undefined;
      const list = await tauriApi.sessionList(dbPath, pId, st, limit);
      setSessions((list || []).filter((s: any) => selectedSync === 'all' || s.sync_status === selectedSync));
      setCurrentPage(1);
    } catch (e: any) {
      console.error(e);
      toast.error(`Không thể tải danh sách phiên: ${e?.message || e}`);
    } finally {
      setIsLoading(false);
    }
  }, [dbPath, selectedPump, selectedState, selectedSync, limit]);

  React.useEffect(() => {
    fetchSessions();
  }, [fetchSessions]);

  // Danh sách trụ lấy từ DB của dịch vụ (không gõ cứng số trụ)
  React.useEffect(() => {
    if (!dbPath) return;
    tauriApi
      .dashboard(dbPath)
      .then((d) => setPumpOptions((d?.pumps ?? []).map((p: any) => ({ id: p.id, name: p.name }))))
      .catch(() => setPumpOptions([]));
  }, [dbPath]);

  const handleOpenDetail = async (id: number) => {
    setSelectedSessionId(id);
    setDetailOpen(true);
    setLoadingDetail(true);
    try {
      const d = await tauriApi.sessionDetail(dbPath, id);
      setDetailData(d);
    } catch (e: any) {
      toast.error(`Không thể tải chi tiết phiên: ${e?.message || e}`);
    } finally {
      setLoadingDetail(false);
    }
  };

  // Slice for current page
  const totalItems = sessions.length;
  const startIndex = (currentPage - 1) * pageSize;
  const paginatedRows = sessions.slice(startIndex, startIndex + pageSize);

  return (
    <div className="space-y-4">
      {/* Filter Toolbar */}
      <Card className="border border-border shadow-xs">
        <CardContent className="p-3">
          <div className="flex flex-col sm:flex-row items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2.5 w-full sm:w-auto">
              <div className="flex items-center gap-2">
                <span className="text-xs font-medium text-muted-foreground whitespace-nowrap">Trụ bơm:</span>
                <Select value={selectedPump} onValueChange={setSelectedPump}>
                  <SelectTrigger className="h-8 w-28 text-xs">
                    <SelectValue placeholder="Tất cả" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="all">Tất cả trụ</SelectItem>
                    {pumpOptions.map((p) => (
                      <SelectItem key={p.id} value={String(p.id)}>
                        Trụ {p.id} · {p.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>

              <div className="flex items-center gap-2">
                <span className="text-xs font-medium text-muted-foreground whitespace-nowrap">Trạng thái:</span>
                <Select value={selectedState} onValueChange={setSelectedState}>
                  <SelectTrigger className="h-8 w-32 text-xs">
                    <SelectValue placeholder="Tất cả" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="all">Tất cả</SelectItem>
                    {SESSION_STATES.map((state) => (
                      <SelectItem key={state} value={state}>
                        {stateLabel(state)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              </div>

              <div className="flex items-center gap-2">
                <span className="text-xs font-medium text-muted-foreground whitespace-nowrap">Đồng bộ:</span>
                <Select value={selectedSync} onValueChange={setSelectedSync}>
                  <SelectTrigger className="h-8 w-44 text-xs">
                    <SelectValue placeholder="Tất cả" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="all">Tất cả</SelectItem>
                    <SelectItem value="pending">Chưa sync (chỉ ở local)</SelectItem>
                    <SelectItem value="sent">Đã sync lên server</SelectItem>
                    <SelectItem value="dead">Gửi lỗi</SelectItem>
                  </SelectContent>
                </Select>
              </div>

              <div className="flex items-center gap-2">
                <span className="text-xs font-medium text-muted-foreground whitespace-nowrap">Giới hạn:</span>
                <Select value={String(limit)} onValueChange={(v) => setLimit(Number(v))}>
                  <SelectTrigger className="h-8 w-24 text-xs">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="50">50 bản ghi</SelectItem>
                    <SelectItem value="100">100 bản ghi</SelectItem>
                    <SelectItem value="200">200 bản ghi</SelectItem>
                  </SelectContent>
                </Select>
              </div>
            </div>

            <Button
              variant="outline"
              size="sm"
              onClick={fetchSessions}
              disabled={isLoading}
              className="h-8 text-xs gap-1.5 self-end sm:self-auto"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${isLoading ? 'animate-spin' : ''}`} />
              Làm mới
            </Button>
          </div>
        </CardContent>
      </Card>

      {/* Main Table */}
      <Card className="border border-border shadow-xs">
        <CardContent className="p-0">
          {isLoading ? (
            <div className="p-6">
              <SkeletonTable rows={8} cols={7} />
            </div>
          ) : totalItems === 0 ? (
            <EmptyState
              title="Không có phiên đổ nào"
              description="Chưa có dữ liệu phiên cấp phát nhiên liệu nào khớp với bộ lọc."
              className="py-12"
            />
          ) : (
            <Table>
              <TableHeader>
                <TableRow className="bg-muted/30">
                  <TableHead className="w-16">ID</TableHead>
                  <TableHead>Trụ</TableHead>
                  <TableHead>Thời gian</TableHead>
                  <TableHead>Tài xế</TableHead>
                  <TableHead>Xe</TableHead>
                  <TableHead>Lần bơm</TableHead>
                  <TableHead className="text-right">Lượng (L)</TableHead>
                  <TableHead>Trạng thái</TableHead>
                  <TableHead>Đồng bộ</TableHead>
                  <TableHead className="w-20 text-center">Chi tiết</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {paginatedRows.map((s) => (
                  <TableRow
                    key={s.id}
                    className="cursor-pointer hover:bg-muted/40 transition-colors"
                    onClick={() => handleOpenDetail(s.id)}
                  >
                    <TableCell className="font-semibold text-xs">#{s.id}</TableCell>
                    <TableCell className="font-medium text-xs">
                      {s.pump_name || `Trụ ${s.pump_id}`}
                    </TableCell>
                    <TableCell className="text-xs text-muted-foreground whitespace-nowrap">
                      {fmtTime(s.paired_at)}
                    </TableCell>
                    <TableCell className="text-xs">
                      <div className="font-medium text-foreground">{s.driver || '—'}</div>
                      {s.driver_code && (
                        <div className="text-[11px] text-muted-foreground font-mono">{s.driver_code}</div>
                      )}
                    </TableCell>
                    <TableCell className="text-xs">
                      <div className="font-medium text-foreground">{s.plate || s.vehicle || '—'}</div>
                      {s.vehicle_code && (
                        <div className="text-[11px] text-muted-foreground font-mono">{s.vehicle_code}</div>
                      )}
                    </TableCell>
                    <TableCell className="font-mono text-xs text-muted-foreground">
                      {s.sale_seq != null ? `#${s.sale_seq}` : '—'}
                    </TableCell>
                    <TableCell className="text-right font-semibold text-xs text-foreground">
                      {fmtLiters(s.pumped_ml)}
                    </TableCell>
                    <TableCell>
                      <StatusBadge tone={stateTone(s.state)}>{stateLabel(s.state)}</StatusBadge>
                    </TableCell>
                    <TableCell className="whitespace-nowrap">
                      <span title={s.sync_error ?? ''}>
                        <StatusBadge tone={syncOf(s).tone}>{syncOf(s).label}</StatusBadge>
                      </span>
                      {s.sync_status === 'sent' && s.synced_at && <p className="mt-0.5 text-[11px] text-muted-foreground">{fmtTime(s.synced_at)}</p>}
                    </TableCell>
                    <TableCell className="text-center" onClick={(e) => e.stopPropagation()}>
                      <Button
                        variant="ghost"
                        size="sm"
                        className="h-7 w-7 p-0"
                        onClick={() => handleOpenDetail(s.id)}
                      >
                        <Eye className="h-4 w-4 text-muted-foreground" />
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>

      {/* Standard Paginator */}
      <Paginator
        currentPage={currentPage}
        pageSize={pageSize}
        totalItems={totalItems}
        onPageChange={(p, ps) => {
          setCurrentPage(p);
          setPageSize(ps);
        }}
      />

      {/* Chi tiết phiên đổ */}
      <DetailDialog
        open={detailOpen}
        onOpenChange={setDetailOpen}
        title={`Phiên đổ #${selectedSessionId}`}
        description={
          detailData?.session
            ? `${detailData.session.pump_name || `Trụ ${detailData.session.pump_id}`} · bắt đầu ${fmtTime(detailData.session.paired_at)}`
            : undefined
        }
        className="max-w-2xl"
      >
        {loadingDetail ? (
          <div className="py-12 flex flex-col items-center justify-center gap-2">
            <div className="h-6 w-6 animate-spin rounded-full border-2 border-primary border-t-transparent" />
            <span className="text-xs text-muted-foreground">Đang tải chi tiết phiên...</span>
          </div>
        ) : detailData ? (
          <div className="space-y-5 text-sm">
            {/* 1. Kết quả: số lít, trạng thái, đã lên server chưa */}
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border bg-card p-4">
              <div>
                <p className="text-xs text-muted-foreground">Số lít đã đổ</p>
                <p className="text-3xl font-bold tabular-nums text-foreground">{fmtLiters(detailData.sale?.pumped_ml)}</p>
              </div>
              <div className="flex flex-col items-end gap-1.5">
                <StatusBadge tone={stateTone(detailData.session?.state)} className="text-sm">
                  {stateLabel(detailData.session?.state)}
                </StatusBadge>
                <StatusBadge tone={syncOf(detailData.session ?? {}).tone}>{syncOf(detailData.session ?? {}).label}</StatusBadge>
              </div>
            </div>

            {/* 2. Ai đổ */}
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              {[
                { title: 'Tài xế', name: detailData.session?.driver_name, code: detailData.session?.driver_code, method: detailData.session?.driver_method, cred: detailData.session?.driver_credential },
                { title: 'Xe', name: detailData.session?.vehicle_plate, code: detailData.session?.vehicle_code, method: detailData.session?.vehicle_method, cred: detailData.session?.vehicle_credential },
              ].map((who) => (
                <div key={who.title} className="rounded-lg border bg-card p-3">
                  <p className="text-xs text-muted-foreground">{who.title}</p>
                  <p className="mt-0.5 text-base font-semibold text-foreground">{who.name || '—'}</p>
                  {who.code && <p className="font-mono text-xs text-muted-foreground">{who.code}</p>}
                  {who.cred && (
                    <p className="mt-2 text-xs text-muted-foreground">
                      Xác thực bằng <b className="text-foreground">{METHOD_LABEL[who.method] ?? who.method}</b>
                      <span className="ml-1 font-mono">{who.cred}</span>
                    </p>
                  )}
                </div>
              ))}
            </div>

            {/* 3. Diễn biến theo thứ tự thời gian */}
            <div>
              <p className="mb-2 font-semibold text-foreground">Diễn biến</p>
              {detailData.events && detailData.events.length > 0 ? (
                <ol className="space-y-0 rounded-lg border bg-card px-4 py-3">
                  {detailData.events.map((t: any, idx: number) => {
                    const previous = detailData.events[idx - 1];
                    const seconds = previous ? Math.round((t.at_ms - previous.at_ms) / 1000) : null;
                    const last = idx === detailData.events.length - 1;
                    return (
                      <li key={idx} className="flex gap-3">
                        <div className="flex flex-col items-center">
                          <span className={`mt-1.5 h-2.5 w-2.5 rounded-full ${last ? 'bg-primary' : 'bg-muted-foreground/40'}`} />
                          {!last && <span className="w-px flex-1 bg-border" />}
                        </div>
                        <div className="flex flex-1 items-baseline justify-between gap-3 pb-3">
                          <div>
                            <p className="font-medium text-foreground">{stateLabel(t.to_state)}</p>
                            {seconds !== null && <p className="text-xs text-muted-foreground">sau {seconds} giây</p>}
                          </div>
                          <span className="whitespace-nowrap text-xs text-muted-foreground">{fmtTime(t.at_ms)}</span>
                        </div>
                      </li>
                    );
                  })}
                </ol>
              ) : (
                <p className="text-xs italic text-muted-foreground">Không có dữ liệu diễn biến</p>
              )}
            </div>

            {/* 4. Giao dịch bơm */}
            {detailData.sale && (
              <div>
                <p className="mb-2 font-semibold text-foreground">Giao dịch bơm</p>
                <dl className="grid grid-cols-2 gap-x-6 gap-y-2 rounded-lg border bg-card p-3 text-sm sm:grid-cols-3">
                  <div><dt className="text-xs text-muted-foreground">Lần bơm</dt><dd className="font-medium">#{detailData.sale.seq}</dd></div>
                  <div><dt className="text-xs text-muted-foreground">Bộ số đọc lít</dt><dd className="font-medium">{detailData.sale.sensor_serial}</dd></div>
                  <div><dt className="text-xs text-muted-foreground">Số trên đồng hồ</dt><dd className="font-medium">{fmtLiters(detailData.sale.total_ml)}</dd></div>
                  <div><dt className="text-xs text-muted-foreground">Bắt đầu bơm</dt><dd className="font-medium">{fmtTime(detailData.sale.started_at)}</dd></div>
                  <div><dt className="text-xs text-muted-foreground">Bơm xong</dt><dd className="font-medium">{fmtTime(detailData.sale.finished_at)}</dd></div>
                </dl>
              </div>
            )}

            {/* 5. Nhật ký xác thực */}
            {detailData.auth_log && detailData.auth_log.length > 0 && (
              <div>
                <p className="mb-2 font-semibold text-foreground">Xác thực của phiên</p>
                <div className="rounded-lg border bg-card px-3">
                  {detailData.auth_log.map((log: any, idx: number) => (
                    <div key={idx} className="flex items-center justify-between gap-3 border-b py-2 last:border-none">
                      <div>
                        <p className="font-medium text-foreground">
                          {log.kind === 'vehicle' ? 'Xe' : 'Tài xế'} · {log.party_name}
                        </p>
                        <p className="text-xs text-muted-foreground">
                          Quét {METHOD_LABEL[log.method] ?? log.method} <span className="font-mono">{log.external_id}</span>
                        </p>
                      </div>
                      <StatusBadge tone={log.decision === 'accept' ? 'success' : 'danger'}>{log.decision === 'accept' ? 'Chấp nhận' : 'Từ chối'}</StatusBadge>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        ) : (
          <EmptyState title="Không tìm thấy phiên" description="Không có thông tin chi tiết." />
        )}
      </DetailDialog>
    </div>
  );
}
