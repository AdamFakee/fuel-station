'use client';

import * as React from 'react';
import { toast } from 'sonner';
import { ArrowDownUp, RefreshCw, Send } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Card, CardContent } from '@/components/ui/card';
import { Input } from '@/components/ui/input';
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { tauriApi } from '@/services/tauri';
import { ConnectionDiagnosis, PeopleTable, SyncChips, useSyncOverview } from './sync-parts';
import { TerminalDirectoryPanel } from './terminal-directory';
import { SyncChangesPanel } from './sync-changes';

interface PeopleViewProps {
  dbPath: string;
  svcConf: string;
  serviceRunning: boolean;
}

/** Tài xế và xe trên trạm: xem, đẩy xuống máy chấm công, xoá khỏi máy, đồng bộ với server, đều bằng tay. */
export function PeopleView({ dbPath, svcConf, serviceRunning }: PeopleViewProps) {
  const { data, error, loading, reload } = useSyncOverview(svcConf, dbPath, 8000);
  const [kind, setKind] = React.useState<'all' | 'driver' | 'vehicle'>('all');
  const [search, setSearch] = React.useState('');
  const [mode, setMode] = React.useState<'catalog' | 'device' | 'changes'>('catalog');

  // Trụ đã tắt hoặc chưa có địa chỉ máy thì không tính là máy lỗi.
  const offlineDevices = (data?.devices ?? []).filter((d) => d.enabled && d.terminal.host && !d.terminal.reachable);
  const people = (data?.local.people ?? []).filter((p) => {
    if (kind !== 'all' && p.kind !== kind) return false;
    const text = `${p.code} ${p.name} ${p.plate ?? ''}`.toLowerCase();
    return text.includes(search.trim().toLowerCase());
  });

  const syncNow = async () => {
    try {
      await tauriApi.serviceSyncNow(svcConf);
      toast.success('Đã yêu cầu đồng bộ ngay: kéo danh mục từ server, đẩy xuống máy, gửi giao dịch');
      setTimeout(() => void reload(), 4000);
    } catch (e) {
      toast.error(String(e));
    }
  };

  const pushAll = async () => {
    try {
      const n = await tauriApi.terminalSyncRetry(dbPath);
      toast.success(`Đang gửi ${n} mục xuống các máy chấm công`);
      await syncNow();
    } catch (e) {
      toast.error(String(e));
    }
  };

  return (
    <div className="space-y-4">
      <Card className="border py-0 shadow-xs">
        <CardContent className="flex flex-wrap items-center justify-between gap-3 p-3">
          {data ? <div className="space-y-3"><SyncChips overview={data} /><ConnectionDiagnosis overview={data} /></div> : <span className="text-sm text-muted-foreground">{loading ? 'Đang tải...' : 'Chưa có dữ liệu'}</span>}
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="outline" className="h-9" onClick={() => void reload()} disabled={loading}>
              <RefreshCw className={`mr-1.5 h-4 w-4 ${loading ? 'animate-spin' : ''}`} /> Làm mới
            </Button>
            <Button variant="outline" className="h-9" onClick={() => void pushAll()} disabled={!serviceRunning}>
              <Send className="mr-1.5 h-4 w-4" /> Đẩy tất cả xuống máy
            </Button>
            <Button className="h-9" onClick={() => void syncNow()} disabled={!serviceRunning}>
              <ArrowDownUp className="mr-1.5 h-4 w-4" /> Đồng bộ ngay
            </Button>
          </div>
        </CardContent>
      </Card>
      {offlineDevices.length > 0 && (
        <p className="rounded-md border border-warning-border bg-warning-subtle px-3 py-2 text-sm text-warning-subtle-foreground">
          {offlineDevices.length} máy chấm công mất kết nối ({offlineDevices.map((d) => `${d.name} ${d.terminal.host}`).join(', ')}). Các mục của máy này đang chờ máy kết nối lại, không tính là lỗi.
        </p>
      )}
      {!serviceRunning && <p className="text-sm text-muted-foreground">Dịch vụ đang tắt: bật dịch vụ để đồng bộ và đẩy xuống máy.</p>}
      {error && <p className="rounded-md border border-destructive-border bg-destructive-subtle px-3 py-2 text-sm text-destructive-subtle-foreground">{error}</p>}

      <Tabs value={mode} onValueChange={(v) => setMode(v as typeof mode)}>
        <TabsList>
          <TabsTrigger value="catalog">Danh mục của trạm</TabsTrigger>
          <TabsTrigger value="device">Đang nằm trên máy chấm công</TabsTrigger>
          <TabsTrigger value="changes">Thay đổi từ server</TabsTrigger>
        </TabsList>
      </Tabs>

      {mode === 'changes' ? (
        <SyncChangesPanel svcConf={svcConf} />
      ) : mode === 'device' ? (
        <TerminalDirectoryPanel dbPath={dbPath} devices={data?.devices ?? []} />
      ) : (
        <>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Tabs value={kind} onValueChange={(v) => setKind(v as typeof kind)}>
          <TabsList>
            <TabsTrigger value="all">Tất cả ({data?.local.people.length ?? 0})</TabsTrigger>
            <TabsTrigger value="driver">Tài xế ({data?.local.counts.drivers ?? 0})</TabsTrigger>
            <TabsTrigger value="vehicle">Xe ({data?.local.counts.vehicles ?? 0})</TabsTrigger>
          </TabsList>
        </Tabs>
        <Input className="h-8 w-64" placeholder="Tìm theo mã, tên, biển số" value={search} onChange={(e) => setSearch(e.target.value)} />
      </div>

      <Card className="border shadow-xs">
        <CardContent className="p-2">
          <PeopleTable people={people} devices={data?.devices ?? []} dbPath={dbPath} onChanged={() => void reload()} manual />
        </CardContent>
      </Card>
        </>
      )}
    </div>
  );
}
