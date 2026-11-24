'use client';

import * as React from 'react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Button } from '@/components/ui/button';
import { StatCard } from '@/components/stat-card';
import { StatusBadge } from '@/components/status-badge';
import { tauriApi } from '@/services/tauri';
import { toast } from 'sonner';
import { Clock, CreditCard, Database, FolderOpen, Fuel, Receipt, RefreshCw, ScanFace, Send, ShieldAlert, ShieldCheck, Users } from 'lucide-react';

interface DatabaseViewProps {
  dbPath: string;
  setDbPath: (val: string) => void;
}

/** Tên bảng trong DB (do lệnh `db_overview` trả về) → nhãn dễ đọc, icon và cách tô màu. */
const TABLES: Record<string, { label: string; icon: React.ReactElement; warnWhenPositive?: boolean }> = {
  'trụ': { label: 'Trụ bơm', icon: <Fuel /> },
  'máy chấm công': { label: 'Máy chấm công', icon: <ScanFace /> },
  'người và xe': { label: 'Tài xế và xe', icon: <Users /> },
  'thẻ, mặt': { label: 'Thẻ và khuôn mặt', icon: <CreditCard /> },
  'phiên đổ': { label: 'Phiên đổ', icon: <Clock /> },
  'giao dịch': { label: 'Giao dịch', icon: <Receipt /> },
  'nhật ký xác thực': { label: 'Lượt xác thực', icon: <ShieldCheck /> },
  'outbox chờ gửi': { label: 'Giao dịch chờ gửi lên server', icon: <Send />, warnWhenPositive: true },
};

const METHOD_LABEL: Record<string, string> = { card: 'Thẻ', face: 'Khuôn mặt', fingerprint: 'Vân tay' };
const KIND_LABEL: Record<string, string> = { party: 'Hồ sơ', credential: 'Thẻ hoặc khuôn mặt' };
const fmtTime = (ms?: number | null) => (ms ? new Date(ms).toLocaleString('vi-VN', { hour12: false }) : '—');

export function DatabaseView({ dbPath, setDbPath }: DatabaseViewProps) {
  const [data, setData] = React.useState<any>(null);
  const [isLoading, setIsLoading] = React.useState(false);

  const load = React.useCallback(async () => {
    if (!dbPath) return;
    setIsLoading(true);
    try {
      setData(await tauriApi.dbOverview(dbPath));
    } catch (e: any) {
      toast.error(`Không thể đọc DB: ${e.message || e}`);
    } finally {
      setIsLoading(false);
    }
  }, [dbPath]);

  React.useEffect(() => {
    void load();
  }, [load]);

  const pickFile = async () => {
    try {
      const path = await tauriApi.pickFile('db');
      if (path) {
        setDbPath(path);
        localStorage.setItem('dbPath', path);
        toast.success('Đã đổi tệp cơ sở dữ liệu');
      }
    } catch (e: any) {
      toast.error(`Không chọn được tệp: ${e.message || e}`);
    }
  };

  const counts: { 'bảng': string; 'số': number }[] = data?.counts ?? [];
  const errors: any[] = data?.terminal_sync_errors ?? [];
  const logs: any[] = data?.auth_log ?? [];
  const fileName = dbPath.split(/[\\/]/).pop() || 'edge.db';

  return (
    <div className="space-y-4">
      {/* Tệp đang xem: một dòng gọn, không cần khung lớn */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
            <Database className="h-5 w-5" />
          </span>
          <div className="min-w-0">
            <p className="font-semibold leading-tight">{fileName}</p>
            <p className="truncate font-mono text-xs text-muted-foreground" title={dbPath}>
              {dbPath || 'Chưa chọn tệp'}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <Button variant="outline" className="h-9" onClick={() => void load()} disabled={isLoading}>
            <RefreshCw className={`mr-1.5 h-4 w-4 ${isLoading ? 'animate-spin' : ''}`} /> Làm mới
          </Button>
          <Button variant="outline" className="h-9" onClick={() => void pickFile()}>
            <FolderOpen className="mr-1.5 h-4 w-4" /> Đổi tệp
          </Button>
        </div>
      </div>

      {/* Số bản ghi của từng bảng */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
        {counts.length === 0 ? (
          <p className="col-span-full py-6 text-center text-sm text-muted-foreground">
            {isLoading ? 'Đang đọc...' : 'Chưa đọc được dữ liệu. Hãy chọn đúng tệp edge.db.'}
          </p>
        ) : (
          counts.map((row) => {
            const meta: { label: string; icon: React.ReactElement; warnWhenPositive?: boolean } = TABLES[row['bảng']] ?? { label: row['bảng'], icon: <Database /> };
            const n = Number(row['số']);
            return (
              <StatCard
                key={row['bảng']}
                title={meta.label}
                value={n.toLocaleString('vi-VN')}
                icon={meta.icon}
                tone={meta.warnWhenPositive && n > 0 ? 'warning' : 'neutral'}
              />
            );
          })
        )}
      </div>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        {/* Mục bị máy chấm công từ chối */}
        <Card className="border shadow-xs">
          <CardHeader className="flex flex-row items-center gap-2 pb-2">
            <ShieldAlert className="h-4 w-4 text-destructive" />
            <CardTitle className="text-sm font-semibold">Mục chưa lên được máy chấm công</CardTitle>
          </CardHeader>
          <CardContent className="p-0">
            {errors.length === 0 ? (
              <p className="py-8 text-center text-sm text-muted-foreground">Không có mục nào bị lỗi.</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>Máy</TableHead>
                    <TableHead>Mục</TableHead>
                    <TableHead>Lý do</TableHead>
                    <TableHead className="text-right">Đã thử</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {errors.map((e, i) => (
                    <TableRow key={i}>
                      <TableCell className="font-mono text-xs">{e.terminal_id}</TableCell>
                      <TableCell className="text-sm">
                        {KIND_LABEL[e.kind] ?? e.kind} <span className="text-xs text-muted-foreground">#{e.ref_id}</span>
                      </TableCell>
                      <TableCell className="max-w-[18rem] whitespace-normal text-sm text-destructive">{e.last_error || '—'}</TableCell>
                      <TableCell className="whitespace-nowrap text-right text-sm tabular-nums">{e.attempts} lần</TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>

        {/* Các lượt quét gần nhất */}
        <Card className="border shadow-xs">
          <CardHeader className="flex flex-row items-center gap-2 pb-2">
            <Clock className="h-4 w-4 text-primary" />
            <CardTitle className="text-sm font-semibold">Lượt quét thẻ, khuôn mặt gần nhất</CardTitle>
          </CardHeader>
          <CardContent className="p-0">
            {logs.length === 0 ? (
              <p className="py-8 text-center text-sm text-muted-foreground">Chưa có lượt quét nào.</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <TableHead>Thời gian</TableHead>
                    <TableHead>Người quét</TableHead>
                    <TableHead>Cách quét</TableHead>
                    <TableHead>Kết quả</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {logs.map((l) => (
                    <TableRow key={l.id}>
                      <TableCell className="whitespace-nowrap text-xs text-muted-foreground">{fmtTime(l.at_ms)}</TableCell>
                      <TableCell className="text-sm font-medium">{l.party_name || <span className="font-normal text-muted-foreground">Không nhận ra</span>}</TableCell>
                      <TableCell className="whitespace-nowrap text-sm">
                        {METHOD_LABEL[l.method] ?? l.method ?? '—'}
                        {l.external_id && <span className="ml-1 font-mono text-xs text-muted-foreground">{l.external_id}</span>}
                      </TableCell>
                      <TableCell>
                        <StatusBadge tone={l.decision === 'accept' ? 'success' : 'danger'}>{l.decision === 'accept' ? 'Chấp nhận' : 'Từ chối'}</StatusBadge>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  );
}
