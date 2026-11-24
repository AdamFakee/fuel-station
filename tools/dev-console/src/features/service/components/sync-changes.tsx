'use client';

import * as React from 'react';
import { StatusBadge, type StatusTone } from '@/components/status-badge';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { tauriApi } from '@/services/tauri';
import { formatTime } from './sync-parts';

interface Change {
  at_ms: number;
  entity: string;
  code: string;
  action: 'them' | 'sua' | 'xoa';
  detail: string;
}

const ACTION: Record<Change['action'], { tone: StatusTone; label: string }> = {
  them: { tone: 'success', label: 'Thêm' },
  sua: { tone: 'warning', label: 'Sửa' },
  xoa: { tone: 'danger', label: 'Xoá' },
};

const MARK = 'thay đổi từ server | ';

/** Dịch vụ ghi mỗi thay đổi nhận từ server thành một dòng nhật ký `thay đổi từ server | lúc | loại | mã | hành động | chi tiết`. */
function parse(lines: string[]): Change[] {
  const out: Change[] = [];
  for (const line of lines) {
    const i = line.indexOf(MARK);
    if (i < 0) continue;
    const [at, entity, code, action, ...rest] = line.slice(i + MARK.length).split(' | ');
    if (!['them', 'sua', 'xoa'].includes(action)) continue;
    out.push({ at_ms: Number(at), entity, code, action: action as Change['action'], detail: rest.join(' | ') });
  }
  return out.reverse();
}

/** Những thay đổi trạm vừa nhận từ server: thêm, sửa (đổi gì), xoá gì, lúc nào. Chỉ hiện từ nhật ký, không lưu vào DB. */
export function SyncChangesPanel({ svcConf }: { svcConf: string }) {
  const [rows, setRows] = React.useState<Change[]>([]);

  React.useEffect(() => {
    const load = () =>
      void tauriApi
        .serviceLog(svcConf, 5000)
        .then((lines) => setRows(parse(lines ?? [])))
        .catch(() => setRows([]));
    load();
    const timer = setInterval(load, 5000);
    return () => clearInterval(timer);
  }, [svcConf]);

  return (
    <div className="space-y-2">
      <p className="text-sm text-muted-foreground">Từ lần bật dịch vụ này: mỗi thay đổi trạm nhận từ server hiện ở đây (đọc từ nhật ký, bật lại dịch vụ thì danh sách làm lại từ đầu).</p>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>Lúc</TableHead>
            <TableHead>Loại</TableHead>
            <TableHead>Mã</TableHead>
            <TableHead>Thay đổi</TableHead>
            <TableHead>Chi tiết</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {rows.length === 0 && (
            <TableRow>
              <TableCell colSpan={5} className="py-8 text-center text-muted-foreground">
                Chưa có thay đổi nào từ server kể từ lần bật dịch vụ này.
              </TableCell>
            </TableRow>
          )}
          {rows.map((r, i) => (
            <TableRow key={`${r.at_ms}-${r.code}-${i}`}>
              <TableCell className="whitespace-nowrap text-xs">{formatTime(r.at_ms)}</TableCell>
              <TableCell>{r.entity}</TableCell>
              <TableCell className="font-mono text-xs">{r.code}</TableCell>
              <TableCell>
                <StatusBadge tone={ACTION[r.action].tone}>{ACTION[r.action].label}</StatusBadge>
              </TableCell>
              <TableCell className="text-xs text-muted-foreground">{r.detail}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}
