'use client';

import * as React from 'react';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import type { SyncOverview } from '@/features/service/types';
import { SyncNowButton } from './sync-now-button';

interface CompareRow {
  label: string;
  /** Số lượng trên server; `undefined` nếu chưa hỏi được server. */
  server?: number;
  /** Số lượng máy trạm đang có trong DB cục bộ. */
  edge?: number;
}

/**
 * Máy trạm (Edge) đã có đủ dữ liệu từ server chưa: mỗi loại một dòng gồm số trên server, số tại máy trạm và kết luận bằng chữ.
 * Chỉ so số lượng (không so nội dung); độ lệch về nội dung nằm ở chip "Danh mục: còn N thay đổi chưa kéo".
 */
function CatalogCompareCardView({
  rows,
  pendingChanges,
  svcConf,
  serviceRunning,
  edgeCursor,
  onSynced,
}: {
  rows: CompareRow[];
  pendingChanges: number | null;
  svcConf: string;
  serviceRunning: boolean;
  edgeCursor: string | null;
  onSynced: () => Promise<void> | void;
}) {
  const unknown = rows.every((r) => r.server === undefined);
  const mismatched = rows.filter((r) => r.server !== undefined && r.server !== r.edge).length;
  const verdict = unknown
    ? { text: 'Chưa hỏi được server', cls: 'border-border bg-muted text-muted-foreground' }
    : mismatched > 0
      ? { text: `${mismatched} loại chưa khớp`, cls: 'border-warning-border bg-warning-subtle text-warning-subtle-foreground' }
      : pendingChanges !== null && pendingChanges > 0
        ? { text: `Đủ số lượng, còn ${pendingChanges} thay đổi chưa kéo`, cls: 'border-warning-border bg-warning-subtle text-warning-subtle-foreground' }
        : { text: 'Máy trạm đã có đủ dữ liệu', cls: 'border-success-border bg-success-subtle text-success-subtle-foreground' };

  return (
    <Card className="border shadow-xs">
      <CardHeader className="flex flex-row items-start justify-between gap-3 pb-0">
        <div className="space-y-1">
          <CardTitle className="text-sm font-semibold">Máy trạm đã có đủ dữ liệu chưa?</CardTitle>
          <p className="text-xs text-muted-foreground">
            Máy trạm là máy tính đặt tại trạm xăng, giữ bản sao dữ liệu từ server.
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <span className={`inline-flex items-center rounded border px-3 py-1 text-sm font-medium ${verdict.cls}`}>{verdict.text}</span>
          <SyncNowButton svcConf={svcConf} serviceRunning={serviceRunning} edgeCursor={edgeCursor} onSynced={onSynced} />
        </div>
      </CardHeader>
      <CardContent>
        <Table className="table-fixed">
          <TableHeader>
            <TableRow>
              <TableHead className="w-[40%] text-left">Loại dữ liệu</TableHead>
              <TableHead className="w-[20%] text-center tabular-nums">Trên server</TableHead>
              <TableHead className="w-[20%] text-center tabular-nums">Tại máy trạm</TableHead>
              <TableHead className="w-[20%] text-right">Kết quả</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((r) => {
              const diff = r.server === undefined || r.edge === undefined ? null : r.server - r.edge;
              const result =
                diff === null
                  ? { text: 'Chưa biết', cls: 'border-border bg-muted text-muted-foreground' }
                  : diff === 0
                    ? { text: 'Đủ', cls: 'border-success-border bg-success-subtle text-success-subtle-foreground' }
                    : diff > 0
                      ? { text: `Máy trạm còn thiếu ${diff}`, cls: 'border-warning-border bg-warning-subtle text-warning-subtle-foreground' }
                      : { text: `Máy trạm đang thừa ${-diff}`, cls: 'border-warning-border bg-warning-subtle text-warning-subtle-foreground' };
              return (
                <TableRow key={r.label}>
                  <TableCell className="text-left font-medium">{r.label}</TableCell>
                  <TableCell className="text-center tabular-nums">{r.server ?? '—'}</TableCell>
                  <TableCell className="text-center tabular-nums">{r.edge ?? '—'}</TableCell>
                  <TableCell className="text-right">
                    <span className={`inline-flex items-center rounded border px-2 py-0.5 text-xs font-medium ${result.cls}`}>{result.text}</span>
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      </CardContent>
    </Card>
  );
}

/**
 * Thẻ "Máy trạm đã có đủ dữ liệu chưa?" dùng chung cho Bảng điều khiển và màn Dịch vụ: tự dựng các dòng so sánh
 * từ kết quả `sync_overview`, kèm nút Đồng bộ.
 */
export function CatalogCompareCard({
  overview,
  svcConf,
  serviceRunning,
  onSynced,
}: {
  overview: SyncOverview | null | undefined;
  svcConf: string;
  serviceRunning: boolean;
  onSynced: () => Promise<void> | void;
}) {
  const counts = overview?.local.counts;
  const server = overview?.server_counts;
  return (
    <CatalogCompareCardView
      rows={[
        { label: 'Trụ bơm', server: server?.pumps, edge: counts?.pumps },
        { label: 'Máy chấm công', server: server?.terminals, edge: counts?.terminals },
        { label: 'Tài xế', server: server?.drivers, edge: counts?.drivers },
        { label: 'Xe', server: server?.vehicles, edge: counts?.vehicles },
        { label: 'Thẻ và khuôn mặt', server: server?.credentials, edge: counts?.credentials },
      ]}
      pendingChanges={overview?.check.pending_changes ?? null}
      svcConf={svcConf}
      serviceRunning={serviceRunning}
      edgeCursor={overview?.local.cursor?.cursor ?? null}
      onSynced={onSynced}
    />
  );
}
