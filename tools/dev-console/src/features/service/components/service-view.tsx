'use client';

import * as React from 'react';
import { toast } from 'sonner';
import { Cpu, Play, RotateCw, Send, Square, Users, Wifi } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { StatCard } from '@/components/stat-card';
import { tauriApi } from '@/services/tauri';
import type { ServiceStatus } from '../types';
import { CatalogCompareCard } from '@/features/dashboard/components/catalog-compare-card';
import { ConnectionDiagnosis, DeviceCardView, PeopleTable, SalesTable, SyncChips, useSyncOverview } from './sync-parts';

interface ServiceViewProps {
  svcConf: string;
  setSvcConf: (val: string) => void;
  svcStatus: ServiceStatus | null;
  loadSvcStatus: () => Promise<void>;
  dbPath: string;
}

const formatUptime = (seconds: number | null) => {
  if (seconds == null) return '';
  const minutes = Math.floor(seconds / 60);
  return minutes >= 60 ? `${Math.floor(minutes / 60)} giờ ${minutes % 60} phút` : `${minutes} phút`;
};

export function ServiceView({ svcConf, setSvcConf, svcStatus, loadSvcStatus, dbPath }: ServiceViewProps) {
  const [logs, setLogs] = React.useState('');
  const [isBusy, setIsBusy] = React.useState(false);
  const { data, error, loading, reload } = useSyncOverview(svcConf, dbPath, 5000);
  const running = Boolean(svcStatus?.running);

  const fetchLogs = React.useCallback(async () => {
    try {
      const lines = await tauriApi.serviceLog(svcConf, 200);
      if (lines && lines.length > 0) setLogs(lines.join('\n'));
    } catch {
      // chưa có nhật ký
    }
  }, [svcConf]);

  React.useEffect(() => {
    void fetchLogs();
    const timer = setInterval(() => {
      void loadSvcStatus();
      if (running) void fetchLogs();
    }, 3000);
    return () => clearInterval(timer);
  }, [running, fetchLogs, loadSvcStatus]);

  const refreshAll = async () => {
    await loadSvcStatus();
    await fetchLogs();
    await reload();
  };

  /** Chạy một thao tác dịch vụ: khóa nút trong lúc chạy, báo kết quả bằng toast. */
  const run = async (start: string, action: () => Promise<string>) => {
    setIsBusy(true);
    try {
      toast.info(start);
      toast.success(await action());
      await refreshAll();
    } catch (e) {
      toast.error(String(e));
    } finally {
      setIsBusy(false);
    }
  };

  const handleStart = () =>
    run('Đang bật dịch vụ (lần đầu có thể phải build, vài phút)...', async () => {
      const res = await tauriApi.serviceStart(svcConf);
      return `Đã bật dịch vụ (PID ${res.pid})`;
    });
  const handleStop = () =>
    run('Đang dừng êm, có thể mất vài chục giây...', async () => {
      const res = await tauriApi.serviceStop(svcConf);
      return `Đã dừng dịch vụ (${res.how})`;
    });
  const handleRestart = () =>
    run('Đang khởi động lại...', async () => {
      if (running) await tauriApi.serviceStop(svcConf);
      await tauriApi.serviceStart(svcConf);
      return 'Đã khởi động lại dịch vụ';
    });

  const handlePickConf = async () => {
    try {
      const path = await tauriApi.pickFile('conf');
      if (path) {
        setSvcConf(path);
        localStorage.setItem('svcConf', path);
      }
    } catch (e) {
      toast.error(String(e));
    }
  };

  const handleRetry = async () => {
    try {
      const n = await tauriApi.outboxRetry(dbPath, undefined);
      if (n === 0) toast.info('Không có giao dịch nào cần gửi lại');
      else toast.success(`Đang gửi lại ${n} giao dịch lên server`);
      await reload();
    } catch (e) {
      toast.error(String(e));
    }
  };

  const devices = data?.devices ?? [];
  const okPumps = devices.filter((d) => d.enabled && d.terminal.reachable && (running ? d.sensor.state === 'chạy' : false)).length;
  const outboxFailed = data?.local.outbox.find((o) => o.status === 'dead')?.n ?? 0;

  return (
    <div className="space-y-4">
      {/* Thanh điều khiển: trạng thái dịch vụ bên trái, nút bấm bên phải (cùng cỡ) */}
      <Card className="border shadow-xs">
        <CardContent className="flex flex-wrap items-center justify-between gap-4 p-5">
          <div className="flex items-center gap-4">
            <span
              className={`flex h-11 w-11 shrink-0 items-center justify-center rounded-xl ${
                running ? 'bg-success-subtle text-success' : 'bg-muted text-muted-foreground'
              }`}
            >
              <span className={`h-3 w-3 rounded-full ${running ? 'animate-pulse bg-success' : 'bg-muted-foreground/50'}`} />
            </span>
            <div>
              <p className="text-base font-semibold leading-tight">{running ? 'Dịch vụ đang chạy' : 'Dịch vụ đang tắt'}</p>
              <p className="mt-1 text-sm text-muted-foreground">
                {running
                  ? [
                      svcStatus?.uptime_s != null ? `Đã chạy ${formatUptime(svcStatus.uptime_s)}` : null,
                      svcStatus?.pid ? `PID ${svcStatus.pid}` : null,
                    ]
                      .filter(Boolean)
                      .join(' · ')
                  : 'Bấm "Bật dịch vụ" để kéo danh mục từ server và điều khiển các trụ'}
                {svcStatus && (
                  <>
                    {' · '}{svcStatus.cloud === 'http' ? 'nối server thật' : 'dùng dữ liệu giả'}
                    {svcConf && <> · File cấu hình: <span className="font-mono text-xs">{svcConf.split(/[\\/]/).pop()}</span></>}
                  </>
                )}
              </p>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {running ? (
              <>
                <Button variant="outline" disabled={isBusy} onClick={() => void handleRestart()}>
                  <RotateCw className="mr-2 h-4 w-4" /> Khởi động lại
                </Button>
                <Button variant="destructive" disabled={isBusy} onClick={() => void handleStop()}>
                  <Square className="mr-2 h-4 w-4" /> Dừng dịch vụ
                </Button>
              </>
            ) : (
              <Button disabled={isBusy || !svcConf} onClick={() => void handleStart()}>
                <Play className="mr-2 h-4 w-4" /> Bật dịch vụ
              </Button>
            )}
          </div>
        </CardContent>
      </Card>

      {error && <p className="rounded-md border border-destructive-border bg-destructive-subtle px-3 py-2 text-sm text-destructive-subtle-foreground">{error}</p>}

      <Tabs defaultValue="overview">
        <TabsList>
          <TabsTrigger value="overview">Trụ và thiết bị</TabsTrigger>
          <TabsTrigger value="data">Dữ liệu local và server</TabsTrigger>
          <TabsTrigger value="log">Nhật ký</TabsTrigger>
        </TabsList>

        <TabsContent value="overview" className="space-y-4 pt-2">
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <StatCard
              title="Trụ hoạt động đầy đủ"
              value={`${okPumps}/${devices.length}`}
              subtitle="bộ số và máy chấm công đều ổn"
              icon={<Cpu className="h-5 w-5" />}
              tone={devices.length > 0 && okPumps < devices.length ? 'warning' : 'success'}
            />
            <StatCard
              title="Máy chấm công"
              value={`${devices.filter((d) => d.terminal.reachable).length}/${devices.length}`}
              subtitle="đã kết nối"
              icon={<Wifi className="h-5 w-5" />}
              tone={devices.some((d) => !d.terminal.reachable) ? 'warning' : 'success'}
            />
            <StatCard
              title="Người, xe chưa lên máy"
              value={devices.reduce((sum, d) => sum + d.terminal.pending + d.terminal.failed, 0)}
              subtitle="mục đang chờ hoặc lỗi"
              icon={<Users className="h-5 w-5" />}
              tone={devices.some((d) => d.terminal.failed > 0) ? 'danger' : devices.some((d) => d.terminal.pending > 0) ? 'warning' : 'neutral'}
            />
          </div>
          {devices.length === 0 && (
            <p className="text-sm text-muted-foreground">{loading ? 'Đang tải...' : 'Chưa có trụ nào trong dữ liệu local. Bật dịch vụ để kéo danh mục từ server.'}</p>
          )}
          <div className="grid grid-cols-1 gap-3 lg:grid-cols-2 xl:grid-cols-3">
            {devices.map((d) => (
              <DeviceCardView key={d.id} device={d} serviceRunning={running} dbPath={dbPath} />
            ))}
          </div>
        </TabsContent>

        <TabsContent value="data" className="space-y-4 pt-2">
          {data && <SyncChips overview={data} />}
          {data && <ConnectionDiagnosis overview={data} />}
          <CatalogCompareCard overview={data} svcConf={svcConf} serviceRunning={running} onSynced={reload} />
          <Card className="border shadow-xs">
            <CardHeader className="pb-2">
              <CardTitle className="text-sm font-semibold">Tài xế và xe trên trạm</CardTitle>
            </CardHeader>
            <CardContent>
              <PeopleTable people={data?.local.people ?? []} devices={data?.devices ?? []} dbPath={dbPath} onChanged={() => void reload()} />
            </CardContent>
          </Card>
          <Card className="border shadow-xs">
            <CardHeader className="flex flex-row items-center justify-between pb-2">
              <CardTitle className="text-sm font-semibold">Giao dịch gần nhất</CardTitle>
              {outboxFailed > 0 && (
                <Button size="sm" variant="outline" onClick={() => void handleRetry()}>
                  <Send className="mr-1.5 h-4 w-4" /> Gửi lại {outboxFailed} giao dịch lỗi
                </Button>
              )}
            </CardHeader>
            <CardContent>
              <SalesTable sales={data?.local.sales ?? []} />
            </CardContent>
          </Card>
        </TabsContent>

        <TabsContent value="log" className="pt-2">
          <Card className="border shadow-xs">
            <CardHeader className="flex flex-row items-center justify-between pb-2">
              <CardTitle className="text-sm font-semibold">Nhật ký dịch vụ</CardTitle>
              <div className="flex items-center gap-1">
                <Button
                  variant="ghost"
                  size="sm"
                  className="h-7 text-xs"
                  onClick={() => {
                    navigator.clipboard
                      .writeText(logs)
                      .then(() => toast.success('Đã sao chép nhật ký'))
                      .catch(() => toast.error('Không sao chép được, hãy bôi đen rồi Ctrl+C'));
                  }}
                >
                  Sao chép
                </Button>
                <Button variant="ghost" size="sm" className="h-7 text-xs" onClick={() => void fetchLogs()}>
                  Tải lại
                </Button>
              </div>
            </CardHeader>
            <CardContent>
              <div
                tabIndex={0}
                style={{ userSelect: 'text', WebkitUserSelect: 'text' }}
                className="h-[28rem] cursor-text overflow-y-auto whitespace-pre-wrap break-words rounded-md border border-zinc-800 bg-zinc-950 p-4 font-mono text-xs leading-relaxed text-zinc-100 select-text"
              >
                {logs || 'Chưa có nhật ký. Bật dịch vụ để xem.'}
              </div>
            </CardContent>
          </Card>
        </TabsContent>
      </Tabs>
    </div>
  );
}
