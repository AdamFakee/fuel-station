'use client';

import * as React from 'react';
import { Card, CardContent } from '@/components/ui/card';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table';
import { Button } from '@/components/ui/button';
import { EmptyState } from '@/components/empty';
import { tauriApi } from '@/services/tauri';
import { toast } from 'sonner';
import { FileText, FolderOpen, RefreshCw } from 'lucide-react';
import { ConfPair } from '../types';

interface ConfViewProps {
  svcConf: string;
  setSvcConf: (val: string) => void;
}

/** Ý nghĩa các khóa thường gặp, để người xem không phải đoán. */
const KEY_HELP: Record<string, string> = {
  server_url: 'Địa chỉ server mà trạm kết nối tới',
  station_id: 'Mã của trạm này trên server',
  token: 'Khóa API của trạm (ẩn vì là bí mật)',
  data_dir: 'Thư mục chứa dữ liệu của dịch vụ (edge.db, nhật ký)',
  cloud: 'Cách nối server: http là server thật, còn lại là dữ liệu giả',
};

const isSecret = (key: string) => /token|secret|password|api_?key/i.test(key);

/** Chỉ xem cấu hình của dịch vụ. Muốn đổi thì sửa tệp trực tiếp rồi khởi động lại dịch vụ, màn này không ghi gì. */
export function ConfView({ svcConf, setSvcConf }: ConfViewProps) {
  const [pairs, setPairs] = React.useState<ConfPair[]>([]);
  const [isLoading, setIsLoading] = React.useState(false);

  const loadConf = React.useCallback(async () => {
    if (!svcConf) return;
    setIsLoading(true);
    try {
      const res = await tauriApi.readEdgeConf(svcConf);
      setPairs(
        (res || []).map((item: any) =>
          Array.isArray(item) ? { key: item[0], value: String(item[1]) } : { key: item.key || '', value: String(item.value || '') }
        )
      );
    } catch (e: any) {
      toast.error(`Không thể đọc cấu hình: ${e.message || e}`);
    } finally {
      setIsLoading(false);
    }
  }, [svcConf]);

  React.useEffect(() => {
    void loadConf();
  }, [loadConf]);

  const pickFile = async () => {
    try {
      const path = await tauriApi.pickFile('conf');
      if (path) {
        setSvcConf(path);
        localStorage.setItem('svcConf', path);
        toast.success('Đã đổi tệp cấu hình');
      }
    } catch (e: any) {
      toast.error(e.message || 'Không thể chọn tệp');
    }
  };

  const fileName = svcConf.split(/[\\/]/).pop() || 'edge.conf';

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
            <FileText className="h-5 w-5" />
          </span>
          <div className="min-w-0">
            <p className="font-semibold leading-tight">{fileName}</p>
            <p className="truncate font-mono text-xs text-muted-foreground" title={svcConf}>
              {svcConf || 'Chưa chọn tệp'}
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <Button variant="outline" className="h-9" onClick={() => void loadConf()} disabled={isLoading}>
            <RefreshCw className={`mr-1.5 h-4 w-4 ${isLoading ? 'animate-spin' : ''}`} /> Đọc lại
          </Button>
          <Button variant="outline" className="h-9" onClick={() => void pickFile()}>
            <FolderOpen className="mr-1.5 h-4 w-4" /> Đổi tệp
          </Button>
        </div>
      </div>

      <p className="text-sm text-muted-foreground">Chỉ để xem. Muốn đổi cấu hình, hãy sửa trực tiếp tệp rồi khởi động lại dịch vụ.</p>

      <Card className="border py-0 shadow-xs">
        <CardContent className="p-0">
          {pairs.length === 0 ? (
            <EmptyState title="Không có tham số nào" description="Tệp cấu hình rỗng hoặc chưa được tải." className="py-8" />
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <TableHead>Tham số</TableHead>
                  <TableHead>Giá trị</TableHead>
                  <TableHead>Ý nghĩa</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {pairs.map((p) => (
                  <TableRow key={p.key}>
                    <TableCell className="font-mono text-xs font-semibold">{p.key}</TableCell>
                    <TableCell className="font-mono text-sm">{isSecret(p.key) ? '••••••••' : p.value || '—'}</TableCell>
                    <TableCell className="text-sm text-muted-foreground">{KEY_HELP[p.key] ?? ''}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </CardContent>
      </Card>
    </div>
  );
}
