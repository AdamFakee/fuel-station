'use client';

import * as React from 'react';
import { Plus, RefreshCw, Save, Trash2, Volume2, Wifi, Activity, Radio } from 'lucide-react';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { Switch } from '@/components/ui/switch';
import { EmptyState } from '@/components/empty';
import { tauriApi } from '@/services/tauri';
import type { Catalog, PumpEntry, SensorEntry, TerminalEntry } from '@/features/catalog/types';
import { blankSensor, blankTerminal, newPump } from '@/lib/catalog';

interface StationViewProps {
  catalog: Catalog;
  setCatalog: React.Dispatch<React.SetStateAction<Catalog>>;
  onSaveCatalog: () => Promise<void>;
  isSaving: boolean;
}

/** Kết quả thử một thiết bị, hiện ngay dưới nút. */
interface Probe {
  ok: boolean;
  text: string;
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="block space-y-1">
      <span className="text-xs font-medium text-muted-foreground">{label}</span>
      {children}
    </label>
  );
}

export function StationView({ catalog, setCatalog, onSaveCatalog, isSaving }: StationViewProps) {
  const [serialPorts, setSerialPorts] = React.useState<string[]>([]);
  const [busy, setBusy] = React.useState<Record<string, boolean>>({});
  const [probes, setProbes] = React.useState<Record<string, Probe>>({});

  const refreshPorts = React.useCallback(async () => {
    try {
      setSerialPorts((await tauriApi.listSerialPorts()) ?? []);
    } catch {
      setSerialPorts([]);
    }
  }, []);
  React.useEffect(() => {
    void refreshPorts();
  }, [refreshPorts]);

  const updatePump = (id: number, change: (pump: PumpEntry) => PumpEntry) =>
    setCatalog((prev) => ({ ...prev, pumps: prev.pumps.map((p) => (p.id === id ? change(p) : p)) }));
  const setSensor = (id: number, patch: Partial<SensorEntry>) =>
    updatePump(id, (p) => ({ ...p, sensor: p.sensor ? { ...p.sensor, ...patch } : p.sensor }));
  const setTerminal = (id: number, patch: Partial<TerminalEntry>) =>
    updatePump(id, (p) => ({ ...p, terminal: p.terminal ? { ...p.terminal, ...patch } : p.terminal }));

  const addPump = () => setCatalog((prev) => ({ ...prev, pumps: [...prev.pumps, newPump(prev)] }));
  const removePump = (pump: PumpEntry) => {
    if (!window.confirm(`Xóa ${pump.name} khỏi catalog?`)) return;
    setCatalog((prev) => ({ ...prev, pumps: prev.pumps.filter((p) => p.id !== pump.id) }));
  };

  const run = async (key: string, action: () => Promise<Probe>) => {
    setBusy((b) => ({ ...b, [key]: true }));
    setProbes((p) => ({ ...p, [key]: { ok: true, text: 'đang thực hiện…' } }));
    try {
      const result = await action();
      setProbes((p) => ({ ...p, [key]: result }));
    } catch (e) {
      setProbes((p) => ({ ...p, [key]: { ok: false, text: String(e) } }));
    } finally {
      setBusy((b) => ({ ...b, [key]: false }));
    }
  };

  const testTerminal = (pump: PumpEntry) =>
    run(`t${pump.id}`, async () => {
      const d = await tauriApi.testTerminal(pump.terminal as TerminalEntry);
      return { ok: true, text: `OK: ${d.model ?? '?'} · ${d.device_name ?? ''} · firmware ${d.firmware ?? '?'} · serial ${d.serial_number ?? '?'}` };
    });
  const beepTerminal = (pump: PumpEntry) =>
    run(`t${pump.id}`, async () => {
      await tauriApi.beepTerminal(pump.terminal as TerminalEntry);
      return { ok: true, text: 'đã phát (nghe loa máy)' };
    });
  const readSensor = (pump: PumpEntry) =>
    run(`s${pump.id}`, async () => {
      const r = await tauriApi.readPumpStatus(pump.sensor as SensorEntry);
      return { ok: true, text: `trạng thái ${r.state}, đã bơm ${(r.dispensed_ml / 1000).toLocaleString('vi-VN')} lít, lần bơm số ${r.sale_seq}` };
    });

  const probe = (key: string) =>
    probes[key] ? <p className={`text-xs ${probes[key].ok ? 'text-emerald-600' : 'text-destructive'}`}>{probes[key].text}</p> : null;

  return (
    <div className="space-y-6">
      <p className="rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-800">
        Tab này sửa <b>tệp catalog</b> (nguồn danh mục dùng thay server khi dev). Khi edge-service chạy với <code>cloud = http</code> (server thật) thì nó
        KHÔNG đọc tệp này: danh mục thật nằm trên backend, xem ở tab <b>Dịch vụ</b> và sửa ở trang admin.
      </p>

      <Card className="border border-border shadow-xs">
        <CardContent className="flex flex-col items-center justify-between gap-3 p-4 sm:flex-row">
          <div className="flex items-center gap-2">
            <Radio className="h-5 w-5 text-primary" />
            <div>
              <h2 className="text-sm font-semibold text-foreground">Trụ bơm và thiết bị ngoại vi (catalog)</h2>
              <p className="text-xs text-muted-foreground">
                Sửa catalog dùng thay server khi dev. Bấm Lưu thì tăng version đúng chỗ đã sửa, edge-service đồng bộ ở lần kế tiếp.
              </p>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="outline" size="sm" onClick={addPump} className="gap-1.5 text-xs">
              <Plus className="h-4 w-4" />
              Thêm trụ
            </Button>
            <Button variant="ghost" size="sm" onClick={() => void refreshPorts()} className="gap-1.5 text-xs text-muted-foreground">
              <RefreshCw className="h-3.5 w-3.5" />
              {serialPorts.length ? `Cổng COM trên máy: ${serialPorts.join(', ')}` : 'Không thấy cổng COM nào'}
            </Button>
            <Button onClick={() => void onSaveCatalog()} disabled={isSaving} size="sm" className="gap-1.5 text-xs">
              <Save className="h-4 w-4" />
              {isSaving ? 'Đang lưu...' : 'Lưu catalog'}
            </Button>
          </div>
        </CardContent>
      </Card>

      {catalog.pumps.length === 0 ? (
        <Card className="border border-border shadow-xs">
          <CardContent className="p-0">
            <EmptyState title="Chưa có trụ bơm nào" description="Bấm “Thêm trụ” để bắt đầu." className="py-10" />
          </CardContent>
        </Card>
      ) : (
        catalog.pumps.map((pump) => (
          <Card key={pump.id} className="border border-border shadow-xs">
            <CardHeader className="pb-3">
              <div className="flex items-center justify-between gap-3">
                <div className="flex items-center gap-2">
                  <CardTitle className="text-base font-semibold">Trụ {pump.id}</CardTitle>
                  <Badge variant="outline" className="text-[10px]">
                    version {pump.version}
                  </Badge>
                </div>
                <div className="flex items-center gap-3">
                  <label className="flex items-center gap-2 text-xs text-muted-foreground">
                    <Switch checked={pump.enabled} onCheckedChange={(enabled) => updatePump(pump.id, (p) => ({ ...p, enabled }))} />
                    bật
                  </label>
                  <Button variant="outline" size="sm" className="gap-1.5 text-destructive" onClick={() => removePump(pump)}>
                    <Trash2 className="h-4 w-4" />
                    Xóa trụ
                  </Button>
                </div>
              </div>
              <CardDescription className="sr-only">Cấu hình trụ {pump.id}</CardDescription>
            </CardHeader>
            <CardContent className="space-y-5">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <Field label="Tên trụ">
                  <Input value={pump.name} onChange={(e) => updatePump(pump.id, (p) => ({ ...p, name: e.target.value }))} />
                </Field>
                <Field label="Ghi chú">
                  <Input value={pump.note ?? ''} onChange={(e) => updatePump(pump.id, (p) => ({ ...p, note: e.target.value || null }))} />
                </Field>
              </div>

              <div className="space-y-3 rounded-lg border p-4">
                <h3 className="text-sm font-semibold">Bộ số Montech (RS-485)</h3>
                {pump.sensor ? (
                  <>
                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                      <Field label="Serial bộ số">
                        <Input type="number" value={pump.sensor.serial} onChange={(e) => setSensor(pump.id, { serial: Number(e.target.value) })} />
                      </Field>
                      <Field label="Cổng COM">
                        <Input list="com-ports" className="font-mono" value={pump.sensor.com_port} onChange={(e) => setSensor(pump.id, { com_port: e.target.value })} />
                      </Field>
                      <Field label="Baud">
                        <Input type="number" value={pump.sensor.baud} onChange={(e) => setSensor(pump.id, { baud: Number(e.target.value) })} />
                      </Field>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                      <Button variant="secondary" size="sm" className="gap-1.5" disabled={busy[`s${pump.id}`]} onClick={() => void readSensor(pump)}>
                        <Activity className="h-4 w-4" />
                        Đọc trạng thái
                      </Button>
                      <Button variant="ghost" size="sm" className="text-destructive" onClick={() => updatePump(pump.id, (p) => ({ ...p, sensor: null }))}>
                        Bỏ bộ số
                      </Button>
                    </div>
                    {probe(`s${pump.id}`)}
                  </>
                ) : (
                  <Button variant="outline" size="sm" onClick={() => updatePump(pump.id, (p) => ({ ...p, sensor: blankSensor(p.id) }))}>
                    + Thêm bộ số
                  </Button>
                )}
              </div>

              <div className="space-y-3 rounded-lg border p-4">
                <h3 className="text-sm font-semibold">Máy chấm công Hikvision</h3>
                {pump.terminal ? (
                  <>
                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                      <Field label="Mã máy">
                        <Input value={pump.terminal.id} onChange={(e) => setTerminal(pump.id, { id: e.target.value })} />
                      </Field>
                      <Field label="Địa chỉ IP">
                        <Input className="font-mono" value={pump.terminal.host} onChange={(e) => setTerminal(pump.id, { host: e.target.value })} />
                      </Field>
                      <Field label="Cổng">
                        <Input type="number" value={pump.terminal.port} onChange={(e) => setTerminal(pump.id, { port: Number(e.target.value) })} />
                      </Field>
                      <Field label="Tài khoản">
                        <Input value={pump.terminal.username} onChange={(e) => setTerminal(pump.id, { username: e.target.value })} />
                      </Field>
                      <Field label="Mật khẩu">
                        <Input type="password" value={pump.terminal.password} onChange={(e) => setTerminal(pump.id, { password: e.target.value })} />
                      </Field>
                      <Field label="https">
                        <div className="pt-2">
                          <Switch checked={pump.terminal.https} onCheckedChange={(https) => setTerminal(pump.id, { https })} />
                        </div>
                      </Field>
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                      <Button variant="outline" size="sm" className="gap-1.5" disabled={busy[`t${pump.id}`]} onClick={() => void testTerminal(pump)}>
                        <Wifi className="h-4 w-4 text-primary" />
                        Thử kết nối
                      </Button>
                      <Button variant="secondary" size="sm" className="gap-1.5" disabled={busy[`t${pump.id}`]} onClick={() => void beepTerminal(pump)}>
                        <Volume2 className="h-4 w-4 text-amber-500" />
                        Phát tiếng bíp
                      </Button>
                      <Button variant="ghost" size="sm" className="text-destructive" onClick={() => updatePump(pump.id, (p) => ({ ...p, terminal: null }))}>
                        Bỏ máy chấm công
                      </Button>
                    </div>
                    {probe(`t${pump.id}`)}
                  </>
                ) : (
                  <Button variant="outline" size="sm" onClick={() => updatePump(pump.id, (p) => ({ ...p, terminal: blankTerminal(p.id) }))}>
                    + Thêm máy chấm công
                  </Button>
                )}
              </div>
            </CardContent>
          </Card>
        ))
      )}
      <datalist id="com-ports">
        {serialPorts.map((port) => (
          <option key={port} value={port} />
        ))}
      </datalist>
    </div>
  );
}

