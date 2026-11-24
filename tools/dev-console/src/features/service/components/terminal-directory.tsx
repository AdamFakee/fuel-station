'use client';

import * as React from 'react';
import { toast } from 'sonner';
import { Download } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { StatusBadge, type StatusTone } from '@/components/status-badge';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { tauriApi } from '@/services/tauri';
import type { DeviceCard, DirectoryRow, TerminalDirectory } from '../types';

const STATUS: Record<DirectoryRow['status'], { tone: StatusTone; label: string }> = {
  khop: { tone: 'success', label: 'Khớp danh mục' },
  thieu_tren_may: { tone: 'warning', label: 'Chưa có trên máy' },
  thua_tren_may: { tone: 'danger', label: 'Thừa: danh mục không có' },
  lech: { tone: 'warning', label: 'Khác danh mục' },
};

/** Đọc người, xe đang nằm trên MỘT máy chấm công và so với danh mục của trạm. Chỉ đọc; xoá chỉ cho người thừa, có xác nhận. */
export function TerminalDirectoryPanel({ dbPath, devices }: { dbPath: string; devices: DeviceCard[] }) {
  const [terminalId, setTerminalId] = React.useState('');
  const [data, setData] = React.useState<TerminalDirectory | null>(null);
  const [loading, setLoading] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  React.useEffect(() => {
    if (!terminalId && devices.length > 0) setTerminalId(devices.find((d) => d.terminal.reachable)?.terminal.id ?? devices[0].terminal.id);
  }, [devices, terminalId]);

  const load = React.useCallback(async () => {
    if (!terminalId) return;
    setLoading(true);
    setError(null);
    try {
      setData(await tauriApi.terminalDirectory(dbPath, terminalId));
    } catch (e) {
      setData(null);
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [dbPath, terminalId]);

  const remove = async (row: DirectoryRow) => {
    try {
      const outcomes = await tauriApi.terminalRemoveUser(dbPath, terminalId, row.code);
      const failed = outcomes.filter((o) => !o.ok);
      if (failed.length === 0) toast.success(`Đã xoá ${row.code} khỏi máy`);
      else toast.error(`Xoá chưa xong: ${failed.map((o) => o.error).join('; ')}`);
      await load();
    } catch (e) {
      toast.error(String(e));
    }
  };

  const counts = (data?.rows ?? []).reduce<Record<string, number>>((acc, r) => ({ ...acc, [r.status]: (acc[r.status] ?? 0) + 1 }), {});
  const rows = [...(data?.rows ?? [])].sort((a, b) => (a.status === 'khop' ? 1 : 0) - (b.status === 'khop' ? 1 : 0) || a.code.localeCompare(b.code));

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-3">
        <Select value={terminalId} onValueChange={(v) => { setTerminalId(v); setData(null); }}>
          <SelectTrigger className="h-8 w-72 text-xs">
            <SelectValue placeholder="Chọn máy chấm công" />
          </SelectTrigger>
          <SelectContent>
            {devices.map((d) => (
              <SelectItem key={d.terminal.id} value={d.terminal.id}>
                {d.name} · {d.terminal.host} {d.terminal.reachable ? '' : '(mất kết nối)'}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button size="sm" onClick={() => void load()} disabled={loading || !terminalId}>
          <Download className="mr-1.5 h-4 w-4" /> {loading ? 'Đang đọc máy...' : 'Đọc danh sách từ máy'}
        </Button>
        {data && (
          <span className="text-sm text-muted-foreground">
            Máy có {data.users} người, {data.cards} thẻ · khớp {counts.khop ?? 0} · chưa có {counts.thieu_tren_may ?? 0} · khác {counts.lech ?? 0} · thừa {counts.thua_tren_may ?? 0}
          </span>
        )}
      </div>
      {error && <p className="rounded-md border border-destructive-border bg-destructive-subtle px-3 py-2 text-sm text-destructive-subtle-foreground">{error}</p>}
      {!data && !error && <p className="text-sm text-muted-foreground">Bấm "Đọc danh sách từ máy" để xem máy đang lưu những ai, và so với danh mục của trạm.</p>}
      {data && (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Mã</TableHead>
              <TableHead>Tên trên máy</TableHead>
              <TableHead>Tên trong danh mục</TableHead>
              <TableHead>Thẻ trên máy</TableHead>
              <TableHead>Mặt</TableHead>
              <TableHead>Kết quả</TableHead>
              <TableHead className="text-right">Thao tác</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((r) => (
              <TableRow key={r.code}>
                <TableCell className="font-mono text-xs">{r.code}</TableCell>
                <TableCell>{r.device_name ?? '-'}</TableCell>
                <TableCell>{r.catalog_name ?? '-'}</TableCell>
                <TableCell className="font-mono text-xs">{r.device_cards.join(', ') || '-'}</TableCell>
                <TableCell className="tabular-nums">{r.faces}</TableCell>
                <TableCell>
                  <span title={r.diffs.join('\n')}>
                    <StatusBadge tone={STATUS[r.status].tone}>{STATUS[r.status].label}</StatusBadge>
                  </span>
                  {r.diffs.length > 0 && <p className="mt-0.5 text-[11px] text-muted-foreground">{r.diffs.join(' · ')}</p>}
                </TableCell>
                <TableCell className="text-right">
                  {r.status === 'thua_tren_may' && (
                    <Button size="sm" variant="outline" className="h-7 text-xs text-destructive" onClick={() => void remove(r)}>
                      Xoá khỏi máy
                    </Button>
                  )}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
    </div>
  );
}
