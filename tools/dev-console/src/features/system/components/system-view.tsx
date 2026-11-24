'use client';

import * as React from 'react';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { DatabaseView } from '@/features/database/components/database-view';
import { ConfView } from '@/features/conf/components/conf-view';

interface SystemViewProps {
  dbPath: string;
  setDbPath: (val: string) => void;
  svcConf: string;
  setSvcConf: (val: string) => void;
}

/** Một màn xem hai thứ của dịch vụ: dữ liệu trong SQLite và tệp cấu hình edge.conf (cả hai chỉ để xem). */
export function SystemView({ dbPath, setDbPath, svcConf, setSvcConf }: SystemViewProps) {
  return (
    <Tabs defaultValue="data" className="space-y-4">
      <TabsList>
        <TabsTrigger value="data">Dữ liệu SQLite</TabsTrigger>
        <TabsTrigger value="conf">Cấu hình edge.conf</TabsTrigger>
      </TabsList>
      <TabsContent value="data">
        <DatabaseView dbPath={dbPath} setDbPath={setDbPath} />
      </TabsContent>
      <TabsContent value="conf">
        <ConfView svcConf={svcConf} setSvcConf={setSvcConf} />
      </TabsContent>
    </Tabs>
  );
}
