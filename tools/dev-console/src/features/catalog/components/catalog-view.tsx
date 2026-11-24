'use client';

import * as React from 'react';
import { toast } from 'sonner';
import { Plus, Save, Trash2, Upload, UserMinus } from 'lucide-react';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { StatusBadge } from '@/components/status-badge';
import { EmptyState } from '@/components/empty';
import { tauriApi } from '@/services/tauri';
import type { Catalog, CredentialEntry, CredentialMethod, PersonEntry, PersonKind, PersonStatus, StepOutcome } from '@/features/catalog/types';
import { localToSeconds, nextCredentialId, newPerson, secondsToLocal, validatePerson } from '@/lib/catalog';

interface CatalogViewProps {
  catalog: Catalog;
  setCatalog: React.Dispatch<React.SetStateAction<Catalog>>;
  onSaveCatalog: () => Promise<void>;
  isSaving: boolean;
  catalogPath: string;
}

const KIND_LABEL: Record<PersonKind, string> = { driver: 'Tài xế', vehicle: 'Xe' };
const STATUS_LABEL: Record<PersonStatus, string> = { active: 'Hoạt động', blocked: 'Bị cấm', inactive: 'Ngừng' };
const METHOD_LABEL: Record<CredentialMethod, string> = { card: 'Thẻ', face: 'Mặt', fingerprint: 'Vân tay' };
const STATUS_TONE: Record<PersonStatus, 'success' | 'danger' | 'neutral'> = { active: 'success', blocked: 'danger', inactive: 'neutral' };
const MAX_LIST = 300;

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <label className="block space-y-1">
      <span className="text-xs font-medium text-muted-foreground">{label}</span>
      {children}
    </label>
  );
}

const selectClass = 'h-9 w-full rounded-md border border-input bg-background px-2 text-sm disabled:opacity-50';

export function CatalogView({ catalog, setCatalog, onSaveCatalog, isSaving, catalogPath }: CatalogViewProps) {
  const [selectedId, setSelectedId] = React.useState<number | null>(null);
  const [filter, setFilter] = React.useState('');
  const [checkedTerminals, setCheckedTerminals] = React.useState<Record<string, boolean>>({});
  const [pushLog, setPushLog] = React.useState<{ title: string; steps: StepOutcome[] } | null>(null);
  const [isPushing, setIsPushing] = React.useState(false);
  const [previews, setPreviews] = React.useState<Record<number, { url?: string; kb?: number; warnings: string[]; error?: string }>>({});

  const person = catalog.people.find((p) => p.id === selectedId) ?? null;
  const terminalPumps = catalog.pumps.filter((p) => p.terminal);

  const visible = React.useMemo(() => {
    const q = filter.trim().toLowerCase();
    return catalog.people.filter((p) => !q || [p.code, p.name, p.plate].some((v) => (v ?? '').toLowerCase().includes(q)));
  }, [catalog.people, filter]);

  const updatePerson = (id: number, change: (p: PersonEntry) => PersonEntry) =>
    setCatalog((prev) => ({ ...prev, people: prev.people.map((p) => (p.id === id ? change(p) : p)) }));

  /** Đổi mã thì mặt và vân tay đi theo (employeeNo trên máy là mã). */
  const setCode = (p: PersonEntry, code: string) =>
    updatePerson(p.id, (x) => ({ ...x, code, credentials: x.credentials.map((c) => (c.method === 'card' ? c : { ...c, external_id: code })) }));

  const addPerson = async (kind: PersonKind) => {
    try {
      const code = await tauriApi.nextCode(catalog, kind);
      const created = newPerson(catalog, kind, code);
      setCatalog((prev) => ({ ...prev, people: [...prev.people, created] }));
      setSelectedId(created.id);
    } catch (e) {
      toast.error(String(e));
    }
  };

  const deletePerson = (p: PersonEntry) => {
    if (!window.confirm(`Xóa ${p.code} khỏi catalog? (Chưa gỡ khỏi máy chấm công: bấm “Gỡ khỏi máy” trước nếu cần.)`)) return;
    setCatalog((prev) => ({ ...prev, people: prev.people.filter((x) => x.id !== p.id) }));
    setSelectedId(null);
  };

  const addCredential = (p: PersonEntry, method: CredentialMethod) => {
    if (method !== 'card' && p.credentials.some((c) => c.method === method && c.status === 'active')) {
      toast.warning(`Người này đã có ${METHOD_LABEL[method].toLowerCase()} đang dùng. Thu hồi cái cũ trước.`);
      return;
    }
    const credential: CredentialEntry = {
      id: nextCredentialId(catalog),
      method,
      external_id: method === 'card' ? '' : p.code,
      status: 'active',
      image: null,
      version: 1,
    };
    updatePerson(p.id, (x) => ({ ...x, credentials: [...x.credentials, credential] }));
  };

  const updateCredential = (p: PersonEntry, id: number, patch: Partial<CredentialEntry>) =>
    updatePerson(p.id, (x) => ({ ...x, credentials: x.credentials.map((c) => (c.id === id ? { ...c, ...patch } : c)) }));

  const removeCredential = (p: PersonEntry, id: number) =>
    updatePerson(p.id, (x) => ({ ...x, credentials: x.credentials.filter((c) => c.id !== id) }));

  const loadPreview = React.useCallback(async (credentialId: number, path: string) => {
    try {
      const r = await tauriApi.imagePreview(path);
      setPreviews((prev) => ({ ...prev, [credentialId]: { url: r.data_url, kb: r.kilobytes, warnings: r.warnings } }));
    } catch (e) {
      setPreviews((prev) => ({ ...prev, [credentialId]: { warnings: [], error: String(e) } }));
    }
  }, []);

  // Xem trước ảnh mặt của người đang chọn
  React.useEffect(() => {
    for (const c of person?.credentials ?? []) {
      if (c.method === 'face' && c.image) void loadPreview(c.id, c.image);
    }
  }, [person?.id, person?.credentials, loadPreview]);

  const pickImage = async (p: PersonEntry, credentialId: number) => {
    const path = await tauriApi.pickFile('image');
    if (path) updateCredential(p, credentialId, { image: path });
  };

  const push = async (p: PersonEntry, remove: boolean) => {
    const problem = validatePerson(p);
    if (problem) return toast.error(problem);
    const terminals = terminalPumps.filter((x) => checkedTerminals[String(x.id)] !== false).map((x) => x.terminal!);
    if (terminals.length === 0) return toast.warning('Chưa chọn máy chấm công nào.');
    setIsPushing(true);
    try {
      const steps = remove ? await tauriApi.removePerson(p, terminals) : await tauriApi.pushPerson(p, terminals);
      setPushLog({ title: `${remove ? 'Gỡ' : 'Đẩy'} ${p.code} · ${p.name}`, steps });
      const failed = steps.filter((s) => !s.ok).length;
      if (failed) toast.error(`${failed}/${steps.length} bước lỗi, xem bảng kết quả.`);
      else toast.success(remove ? 'Đã gỡ khỏi các máy' : 'Đã đẩy xuống các máy');
    } catch (e) {
      toast.error(String(e));
    } finally {
      setIsPushing(false);
    }
  };

  return (
    <div className="space-y-6">
      <p className="rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-sm text-amber-800">
        Tab này sửa <b>tệp catalog</b> <code>{catalogPath || '(chưa chọn)'}</code> (nguồn danh mục dùng thay server khi dev) và đẩy người thẳng xuống máy chấm công.
        Khi edge-service chạy với <code>cloud = http</code> (server thật) thì nó KHÔNG đọc tệp này: danh mục thật nằm trên backend, xem ở tab <b>Dịch vụ</b>
        và sửa ở trang admin.
      </p>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-[360px_1fr]">
        <Card className="border border-border shadow-xs">
          <CardHeader className="pb-3">
            <div className="flex items-center justify-between">
              <div>
                <CardTitle className="text-base font-semibold">Người và xe</CardTitle>
                <CardDescription className="text-xs">
                  {visible.length}/{catalog.people.length} · revision {catalog.revision}
                </CardDescription>
              </div>
              <div className="flex gap-1.5">
                <Button size="sm" variant="outline" className="gap-1" onClick={() => void addPerson('driver')}>
                  <Plus className="h-3.5 w-3.5" />
                  Tài xế
                </Button>
                <Button size="sm" variant="outline" className="gap-1" onClick={() => void addPerson('vehicle')}>
                  <Plus className="h-3.5 w-3.5" />
                  Xe
                </Button>
              </div>
            </div>
            <Input className="mt-2" placeholder="Lọc theo mã, tên, biển số..." value={filter} onChange={(e) => setFilter(e.target.value)} />
          </CardHeader>
          <CardContent className="max-h-[640px] overflow-y-auto p-0">
            {visible.length === 0 ? (
              <EmptyState title="Chưa có người hoặc xe" description="Bấm “+ Tài xế” hoặc “+ Xe”." className="py-8" />
            ) : (
              <>
                {visible.slice(0, MAX_LIST).map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => setSelectedId(p.id)}
                    className={`flex w-full items-center justify-between gap-2 border-b px-4 py-2.5 text-left text-sm hover:bg-muted/40 ${p.id === selectedId ? 'bg-primary-subtle' : ''}`}
                  >
                    <span className="min-w-0 truncate">
                      <b>{p.code}</b> {p.name} {p.plate && <span className="text-muted-foreground">{p.plate}</span>}
                    </span>
                    <span className="shrink-0 text-xs text-muted-foreground">
                      {KIND_LABEL[p.kind]} · {STATUS_LABEL[p.status]}
                    </span>
                  </button>
                ))}
                {visible.length > MAX_LIST && <p className="px-4 py-2 text-xs text-muted-foreground">… còn nữa, hãy lọc để thu hẹp</p>}
              </>
            )}
          </CardContent>
        </Card>

        <div className="space-y-6">
          {!person ? (
            <Card className="border border-border shadow-xs">
              <CardContent className="p-0">
                <EmptyState title="Chọn một người hoặc xe" description="Chọn bên trái, hoặc thêm mới." className="py-16" />
              </CardContent>
            </Card>
          ) : (
            <>
              <Card className="border border-border shadow-xs">
                <CardHeader className="pb-3">
                  <div className="flex items-center justify-between gap-3">
                    <div className="flex items-center gap-2">
                      <CardTitle className="text-base font-semibold">
                        {person.code} · {person.name || '(chưa có tên)'}
                      </CardTitle>
                      <Badge variant="outline" className="text-[10px]">
                        id {person.id} · version {person.version}
                      </Badge>
                      <StatusBadge tone={STATUS_TONE[person.status]}>{STATUS_LABEL[person.status]}</StatusBadge>
                    </div>
                    <div className="flex gap-2">
                      <Button size="sm" className="gap-1.5" onClick={() => void onSaveCatalog()} disabled={isSaving}>
                        <Save className="h-4 w-4" />
                        {isSaving ? 'Đang lưu...' : 'Lưu catalog'}
                      </Button>
                      <Button size="sm" variant="outline" className="gap-1.5 text-destructive" onClick={() => deletePerson(person)}>
                        <Trash2 className="h-4 w-4" />
                        Xóa khỏi catalog
                      </Button>
                    </div>
                  </div>
                </CardHeader>
                <CardContent className="space-y-4">
                  <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
                    <Field label="Loại">
                      <select
                        className={selectClass}
                        value={person.kind}
                        onChange={(e) => {
                          const kind = e.target.value as PersonKind;
                          updatePerson(person.id, (x) => ({ ...x, kind, plate: kind === 'vehicle' ? x.plate : null, allowed_here: kind === 'vehicle' ? x.allowed_here : true }));
                        }}
                      >
                        {Object.entries(KIND_LABEL).map(([k, v]) => (
                          <option key={k} value={k}>
                            {v}
                          </option>
                        ))}
                      </select>
                    </Field>
                    <Field label="Mã (employeeNo trên máy)">
                      <Input maxLength={32} value={person.code} onChange={(e) => setCode(person, e.target.value.trim())} />
                    </Field>
                    <Field label={person.kind === 'driver' ? 'Họ tên' : 'Mô tả xe'}>
                      <Input value={person.name} onChange={(e) => updatePerson(person.id, (x) => ({ ...x, name: e.target.value }))} />
                    </Field>
                    <Field label="Biển số (chỉ xe)">
                      <Input
                        disabled={person.kind === 'driver'}
                        value={person.plate ?? ''}
                        onChange={(e) => updatePerson(person.id, (x) => ({ ...x, plate: e.target.value || null }))}
                      />
                    </Field>
                    <Field label="Trạng thái">
                      <select className={selectClass} value={person.status} onChange={(e) => updatePerson(person.id, (x) => ({ ...x, status: e.target.value as PersonStatus }))}>
                        {Object.entries(STATUS_LABEL).map(([k, v]) => (
                          <option key={k} value={k}>
                            {v}
                          </option>
                        ))}
                      </select>
                    </Field>
                    <Field label="Được phép đổ ở trạm này (xe)">
                      <select
                        className={selectClass}
                        disabled={person.kind === 'driver'}
                        value={person.allowed_here ? '1' : '0'}
                        onChange={(e) => updatePerson(person.id, (x) => ({ ...x, allowed_here: e.target.value === '1' }))}
                      >
                        <option value="1">Được phép</option>
                        <option value="0">Không được phép</option>
                      </select>
                    </Field>
                    <Field label="Hiệu lực từ">
                      <Input type="datetime-local" value={secondsToLocal(person.valid_from)} onChange={(e) => updatePerson(person.id, (x) => ({ ...x, valid_from: localToSeconds(e.target.value) }))} />
                    </Field>
                    <Field label="Hiệu lực đến">
                      <Input type="datetime-local" value={secondsToLocal(person.valid_to)} onChange={(e) => updatePerson(person.id, (x) => ({ ...x, valid_to: localToSeconds(e.target.value) }))} />
                    </Field>
                  </div>
                  <p className="text-xs text-muted-foreground">
                    Bị cấm hoặc ngừng hoạt động: khi đẩy sẽ GỠ khỏi máy chấm công. Bỏ trống hiệu lực = không giới hạn. Xe “không được phép” vẫn có trong danh mục nhưng
                    Edge Agent từ chối (NotAllowedHere).
                  </p>

                  <h3 className="pt-2 text-sm font-semibold">Thẻ, khuôn mặt, vân tay</h3>
                  <div className="overflow-hidden rounded-md border">
                    <Table>
                      <TableHeader>
                        <TableRow className="bg-muted/30">
                          <TableHead>Cách</TableHead>
                          <TableHead>Số thẻ / mã</TableHead>
                          <TableHead>Trạng thái</TableHead>
                          <TableHead>Ảnh mặt</TableHead>
                          <TableHead>version</TableHead>
                          <TableHead />
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {person.credentials.length === 0 ? (
                          <TableRow>
                            <TableCell colSpan={6} className="py-6 text-center text-sm text-muted-foreground">
                              Chưa có thẻ, mặt hay vân tay.
                            </TableCell>
                          </TableRow>
                        ) : (
                          person.credentials.map((c) => {
                            const preview = previews[c.id];
                            return (
                              <TableRow key={c.id}>
                                <TableCell>{METHOD_LABEL[c.method]}</TableCell>
                                <TableCell className="min-w-[160px]">
                                  {c.method === 'card' ? (
                                    <Input className="h-8 font-mono" value={c.external_id} onChange={(e) => updateCredential(person, c.id, { external_id: e.target.value.trim() })} />
                                  ) : (
                                    <span className="font-mono text-xs text-muted-foreground">{person.code}</span>
                                  )}
                                </TableCell>
                                <TableCell>
                                  <select className={`${selectClass} h-8`} value={c.status} onChange={(e) => updateCredential(person, c.id, { status: e.target.value as CredentialEntry['status'] })}>
                                    <option value="active">Còn dùng</option>
                                    <option value="revoked">Đã thu hồi</option>
                                  </select>
                                </TableCell>
                                <TableCell>
                                  {c.method === 'face' ? (
                                    <div className="space-y-1">
                                      <div className="flex items-center gap-2">
                                        <Button size="sm" variant="outline" className="h-7" onClick={() => void pickImage(person, c.id)}>
                                          Chọn ảnh…
                                        </Button>
                                        <span className="max-w-[180px] truncate text-xs text-muted-foreground" title={c.image ?? ''}>
                                          {c.image ?? 'chưa chọn'}
                                        </span>
                                      </div>
                                      {preview?.url && (
                                        <div className="flex items-start gap-2">
                                          <img src={preview.url} alt="Ảnh mặt" className="h-24 w-24 rounded-md border object-cover" />
                                          <span className="text-xs text-muted-foreground">{preview.kb} KB</span>
                                        </div>
                                      )}
                                      {preview?.warnings.map((w) => (
                                        <p key={w} className="text-xs text-amber-600">
                                          ⚠ {w}
                                        </p>
                                      ))}
                                      {preview?.error && <p className="text-xs text-destructive">{preview.error}</p>}
                                    </div>
                                  ) : c.method === 'fingerprint' ? (
                                    <span className="text-xs text-amber-600">chưa đẩy được xuống máy</span>
                                  ) : null}
                                </TableCell>
                                <TableCell className="text-xs text-muted-foreground">{c.version}</TableCell>
                                <TableCell>
                                  <Button size="sm" variant="ghost" className="h-7 text-destructive" onClick={() => removeCredential(person, c.id)}>
                                    Xóa
                                  </Button>
                                </TableCell>
                              </TableRow>
                            );
                          })
                        )}
                      </TableBody>
                    </Table>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <Button size="sm" variant="outline" onClick={() => addCredential(person, 'card')}>
                      + Thẻ
                    </Button>
                    {person.kind === 'driver' ? (
                      <>
                        <Button size="sm" variant="outline" onClick={() => addCredential(person, 'face')}>
                          + Khuôn mặt
                        </Button>
                        <Button size="sm" variant="outline" onClick={() => addCredential(person, 'fingerprint')}>
                          + Vân tay
                        </Button>
                      </>
                    ) : (
                      <span className="text-xs text-muted-foreground">Xe chỉ có thẻ.</span>
                    )}
                  </div>
                </CardContent>
              </Card>

              <Card className="border border-border shadow-xs">
                <CardHeader className="pb-3">
                  <CardTitle className="text-base font-semibold">Đẩy xuống máy chấm công</CardTitle>
                  <CardDescription className="text-xs">Đi thẳng tới máy (không qua edge-service), dùng dữ liệu đang hiện kể cả chưa lưu catalog.</CardDescription>
                </CardHeader>
                <CardContent className="space-y-3">
                  <div className="flex flex-wrap gap-4">
                    {terminalPumps.length === 0 ? (
                      <span className="text-sm text-muted-foreground">Chưa có máy chấm công nào trong tab Trạm.</span>
                    ) : (
                      terminalPumps.map((x) => (
                        <label key={x.id} className="flex items-center gap-2 text-sm">
                          <input
                            type="checkbox"
                            checked={checkedTerminals[String(x.id)] !== false}
                            onChange={(e) => setCheckedTerminals((prev) => ({ ...prev, [String(x.id)]: e.target.checked }))}
                          />
                          {x.name} ({x.terminal!.id} · {x.terminal!.host})
                        </label>
                      ))
                    )}
                  </div>
                  <div className="flex gap-2">
                    <Button size="sm" className="gap-1.5" disabled={isPushing} onClick={() => void push(person, false)}>
                      <Upload className="h-4 w-4" />
                      Đẩy người này xuống
                    </Button>
                    <Button size="sm" variant="outline" className="gap-1.5 text-destructive" disabled={isPushing} onClick={() => void push(person, true)}>
                      <UserMinus className="h-4 w-4" />
                      Gỡ khỏi máy
                    </Button>
                  </div>
                  {pushLog && (
                    <div className="rounded-md border">
                      <p className="border-b bg-muted/30 px-3 py-2 text-xs font-semibold">{pushLog.title}</p>
                      <Table>
                        <TableHeader>
                          <TableRow>
                            <TableHead>Máy</TableHead>
                            <TableHead>Bước</TableHead>
                            <TableHead>Kết quả</TableHead>
                            <TableHead>Lý do lỗi</TableHead>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {pushLog.steps.map((s, i) => (
                            <TableRow key={i}>
                              <TableCell className="font-mono text-xs">{s.terminal}</TableCell>
                              <TableCell className="text-xs">{s.step}</TableCell>
                              <TableCell>
                                <StatusBadge tone={s.ok ? 'success' : 'danger'}>{s.ok ? 'thành công' : 'thất bại'}</StatusBadge>
                              </TableCell>
                              <TableCell className="text-xs text-muted-foreground">{s.error}</TableCell>
                            </TableRow>
                          ))}
                        </TableBody>
                      </Table>
                    </div>
                  )}
                </CardContent>
              </Card>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
