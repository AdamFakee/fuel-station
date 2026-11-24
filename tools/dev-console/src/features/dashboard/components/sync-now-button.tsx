'use client';

import * as React from 'react';
import { RefreshCw } from 'lucide-react';
import { toast } from 'sonner';
import { Button } from '@/components/ui/button';
import { Dialog, DialogBody, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { StatusBadge } from '@/components/status-badge';
import { tauriApi } from '@/services/tauri';
import type { ServerConfig, ServerCredential } from '@/features/service/types';

/** Cuộn được nhưng không hiện thanh cuộn. */
const NO_SCROLLBAR = '[scrollbar-width:none] [&::-webkit-scrollbar]:hidden';

const METHOD_LABEL: Record<string, string> = { card: 'Thẻ NFC', face: 'Khuôn mặt', fingerprint: 'Vân tay' };
const STATUS: Record<string, { tone: 'success' | 'danger' | 'neutral' | 'warning'; label: string }> = {
  active: { tone: 'success', label: 'Hoạt động' },
  blocked: { tone: 'danger', label: 'Bị khóa' },
  inactive: { tone: 'neutral', label: 'Ngưng' },
  revoked: { tone: 'neutral', label: 'Đã thu hồi' },
};
const statusBadge = (status: string) => {
  const s = STATUS[status] ?? { tone: 'neutral' as const, label: status };
  return <StatusBadge tone={s.tone}>{s.label}</StatusBadge>;
};
const credentials = (list: ServerCredential[]) =>
  list.length === 0 ? '—' : list.map((c) => `${METHOD_LABEL[c.method] ?? c.method}${c.method === 'card' ? ' ' + c.external_id : ''}`).join(' · ');

interface SyncResult {
  at: number;
  /** Cursor của Edge trước lúc bấm. */
  cursorBefore: string | null;
  serviceRan: boolean;
  config: ServerConfig;
}

/**
 * Nút "Đồng bộ": bảo dịch vụ kéo từ server và đẩy xuống máy chấm công ngay (`sync.flag`), đồng thời GỌI SERVER lấy
 * danh mục hiện có rồi hiện ra dữ liệu lấy được. Gọi server chỉ để xem, không áp vào DB của dịch vụ.
 */
export function SyncNowButton({
  svcConf,
  serviceRunning,
  edgeCursor,
  onSynced,
}: {
  svcConf: string;
  serviceRunning: boolean;
  /** Cursor hiện tại của Edge (đọc từ DB), để so trước và sau. */
  edgeCursor: string | null;
  onSynced: () => Promise<void> | void;
}) {
  const [busy, setBusy] = React.useState(false);
  const [result, setResult] = React.useState<SyncResult | null>(null);
  const [open, setOpen] = React.useState(false);

  const run = async () => {
    setBusy(true);
    try {
      const cursorBefore = edgeCursor;
      if (serviceRunning) await tauriApi.serviceSyncNow(svcConf);
      const config = await tauriApi.serverConfig(svcConf, false);
      // Dịch vụ nhận sync.flag ở vòng kế tiếp (nhịp 0,5 giây) rồi mới kéo xong: chờ một chút trước khi đọc lại
      if (serviceRunning) await new Promise((r) => setTimeout(r, 2500));
      await onSynced();
      setResult({ at: Date.now(), cursorBefore, serviceRan: serviceRunning, config });
      setOpen(true);
    } catch (error) {
      toast.error('Không đồng bộ được', { description: String(error) });
    } finally {
      setBusy(false);
    }
  };

  const c = result?.config;
  return (
    <>
      <Button variant="outline" size="sm" onClick={() => void run()} disabled={busy} className="gap-1.5">
        <RefreshCw className={`h-4 w-4 ${busy ? 'animate-spin' : ''}`} />
        {busy ? 'Đang đồng bộ...' : 'Đồng bộ'}
      </Button>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent size="2xl" className="max-h-[88vh]">
          <DialogHeader>
            <DialogTitle>Dữ liệu lấy được từ server</DialogTitle>
            <DialogDescription>
              {result &&
                `Gọi server lúc ${new Date(result.at).toLocaleTimeString('vi-VN', { hour12: false })}. ${
                  result.serviceRan ? 'Đã yêu cầu dịch vụ kéo và đẩy xuống máy chấm công.' : 'Dịch vụ chưa chạy nên máy trạm chưa kéo dữ liệu này về.'
                }`}
            </DialogDescription>
          </DialogHeader>
          {c && (
            <DialogBody className={`space-y-4 py-2 ${NO_SCROLLBAR}`}>
              <div className="flex flex-wrap gap-2 text-sm">
                <StatusBadge tone="info">Con trỏ server: {c.cursor}</StatusBadge>
                <StatusBadge tone="neutral">Con trỏ máy trạm: {result?.cursorBefore ?? '—'} → {edgeCursor ?? '—'}</StatusBadge>
                <StatusBadge tone="neutral">
                  {c.counts.pumps} trụ · {c.counts.terminals} máy chấm công · {c.counts.drivers} tài xế · {c.counts.vehicles} xe · {c.counts.credentials} thẻ, mặt
                </StatusBadge>
              </div>

              <Tabs defaultValue="drivers">
                <TabsList>
                  <TabsTrigger value="drivers">Tài xế ({c.drivers.length})</TabsTrigger>
                  <TabsTrigger value="vehicles">Xe ({c.vehicles.length})</TabsTrigger>
                  <TabsTrigger value="pumps">Trụ và máy chấm công ({c.pumps.length})</TabsTrigger>
                </TabsList>

                <TabsContent value="drivers" className={`max-h-[46vh] overflow-auto pt-3 ${NO_SCROLLBAR}`}>
                  <Table>
                    <TableHeader>
                      <TableRow>
                        <TableHead className="text-left">Mã</TableHead>
                        <TableHead className="text-left">Họ và tên</TableHead>
                        <TableHead className="text-left">Trạng thái</TableHead>
                        <TableHead className="text-left">Thẻ, mặt</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {c.drivers.map((d) => (
                        <TableRow key={d.code}>
                          <TableCell className="font-mono text-xs">{d.code}</TableCell>
                          <TableCell className="font-medium">{d.full_name}</TableCell>
                          <TableCell>{statusBadge(d.status)}</TableCell>
                          <TableCell className="text-xs text-muted-foreground">{credentials(d.credentials)}</TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </TabsContent>

                <TabsContent value="vehicles" className={`max-h-[46vh] overflow-auto pt-3 ${NO_SCROLLBAR}`}>
                  <Table>
                    <TableHeader>
                      <TableRow>
                        <TableHead className="text-left">Mã</TableHead>
                        <TableHead className="text-left">Biển số</TableHead>
                        <TableHead className="text-left">Trạng thái</TableHead>
                        <TableHead className="text-left">Được đổ ở trạm này</TableHead>
                        <TableHead className="text-left">Thẻ</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {c.vehicles.map((v) => (
                        <TableRow key={v.code}>
                          <TableCell className="font-mono text-xs">{v.code}</TableCell>
                          <TableCell className="font-medium">{v.plate}</TableCell>
                          <TableCell>{statusBadge(v.status)}</TableCell>
                          <TableCell>{v.allowed_here ? 'Có' : 'Không'}</TableCell>
                          <TableCell className="text-xs text-muted-foreground">{credentials(v.credentials)}</TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </TabsContent>

                <TabsContent value="pumps" className={`max-h-[46vh] overflow-auto pt-3 ${NO_SCROLLBAR}`}>
                  <Table>
                    <TableHeader>
                      <TableRow>
                        <TableHead className="text-left">Trụ</TableHead>
                        <TableHead className="text-left">Bật</TableHead>
                        <TableHead className="text-left">Bộ số</TableHead>
                        <TableHead className="text-left">Máy chấm công</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {c.pumps.map((p) => (
                        <TableRow key={p.pump.edge_pump_id}>
                          <TableCell className="font-medium">{p.pump.name}</TableCell>
                          <TableCell>{p.pump.enabled ? 'Bật' : 'Tắt'}</TableCell>
                          <TableCell className="text-xs text-muted-foreground">{p.sensor ? `${p.sensor.com_port} · serial ${p.sensor.serial}` : '—'}</TableCell>
                          <TableCell className="text-xs text-muted-foreground">{p.terminal ? `${p.terminal.terminal_code} · ${p.terminal.host}:${p.terminal.port}` : '—'}</TableCell>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </TabsContent>
              </Tabs>
            </DialogBody>
          )}
        </DialogContent>
      </Dialog>
    </>
  );
}
