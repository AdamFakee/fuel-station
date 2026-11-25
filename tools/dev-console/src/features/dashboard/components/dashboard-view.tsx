'use client';

import * as React from 'react';
import { Droplet, Fuel, Server, Wifi } from 'lucide-react';
import { StatCard } from '@/components/stat-card';
import { CatalogCompareCard } from './catalog-compare-card';
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card';
import {
  DeviceCardView,
  SalesTable,
  SyncChips,
  ConnectionDiagnosis,
  formatLiters,
  useSyncOverview,
} from '@/features/service/components/sync-parts';

interface DashboardViewProps {
  dbPath: string;
  svcConf: string;
  serviceRunning: boolean;
  /** Mã tiến trình của dịch vụ đang chạy, hiện ở đầu bên phải. */
  servicePid?: number | null;
}

/** Dashboard không tự làm mới liên tục: chỉ tải khi mở và khi bấm Làm mới. */
export function DashboardView({ dbPath, svcConf, serviceRunning, servicePid }: DashboardViewProps) {
  const { data, error, loading, reload } = useSyncOverview(svcConf, dbPath, 10000);
  const counts = data?.local.counts;
  const devices = data?.devices ?? [];
  const reachable = devices.filter((d) => d.terminal.reachable).length;
  const outbox = (status: string) => data?.local.outbox.find((o) => o.status === status)?.n ?? 0;

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        {data ? <div className="space-y-3"><SyncChips overview={data} /><ConnectionDiagnosis overview={data} /></div> : <span className="text-sm text-muted-foreground">{loading ? 'Đang tải...' : 'Chưa có dữ liệu'}</span>}
        <span
          className={`inline-flex items-center gap-2 rounded border px-3 py-1 text-sm font-medium ${
            serviceRunning
              ? 'border-success-border bg-success-subtle text-success-subtle-foreground'
              : 'border-border bg-muted text-muted-foreground'
          }`}
        >
          <span className={`h-2 w-2 rounded-full ${serviceRunning ? 'bg-success animate-pulse' : 'bg-muted-foreground/50'}`} />
          {serviceRunning ? `Service: PID ${servicePid ?? '—'}` : 'Service: Tắt'}
        </span>
      </div>
      {error && <p className="rounded-md border border-destructive-border bg-destructive-subtle px-3 py-2 text-sm text-destructive-subtle-foreground">{error}</p>}

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <StatCard title="Hôm nay" value={`${counts?.sales_today ?? 0} lượt`} subtitle={formatLiters(counts?.ml_today ?? 0)} icon={<Fuel className="h-5 w-5" />} tone="primary" />
        <StatCard title="Tổng từ trước tới nay" value={formatLiters(counts?.ml_total ?? 0)} subtitle={`${counts?.sales ?? 0} giao dịch`} icon={<Droplet className="h-5 w-5" />} tone="success" />
        <StatCard title="Máy chấm công" value={`${reachable}/${devices.length}`} subtitle="đã kết nối" icon={<Wifi className="h-5 w-5" />} tone={devices.length > 0 && reachable < devices.length ? 'warning' : 'success'} />
        <StatCard
          title="Giao dịch chưa đồng bộ"
          value={outbox('pending') + outbox('dead')}
          subtitle={
            outbox('dead') > 0
              ? `${outbox('pending')} chờ gửi · ${outbox('dead')} lỗi`
              : outbox('pending') > 0
                ? `${outbox('pending')} chờ gửi`
                : 'đã đồng bộ hết'
          }
          icon={<Server className="h-5 w-5" />}
          tone={outbox('dead') > 0 ? 'danger' : outbox('pending') > 0 ? 'warning' : 'neutral'}
        />
      </div>

      <CatalogCompareCard overview={data} svcConf={svcConf} serviceRunning={serviceRunning} onSynced={reload} />

      <div className="grid grid-cols-1 gap-3 lg:grid-cols-2 xl:grid-cols-3">
        {devices.map((d) => (
          <DeviceCardView key={d.id} device={d} serviceRunning={serviceRunning} dbPath={dbPath} />
        ))}
      </div>

      <Card className="border shadow-xs">
        <CardHeader className="pb-2">
          <CardTitle className="text-sm font-semibold">Giao dịch gần nhất</CardTitle>
        </CardHeader>
        <CardContent>
          <SalesTable sales={data?.local.sales ?? []} limit={10} />
        </CardContent>
      </Card>
    </div>
  );
}
