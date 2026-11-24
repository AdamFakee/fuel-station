'use client';

import * as React from 'react';
import { AdminShell } from '@/components/admin-shell';
import { NavTabId } from '@/components/app-sidebar';
import { DashboardView } from '@/features/dashboard/components/dashboard-view';
import { PeopleView } from '@/features/service/components/people-view';
import { ServiceView } from '@/features/service/components/service-view';
import { SessionsView } from '@/features/sessions/components/sessions-view';
import { SystemView } from '@/features/system/components/system-view';
import { Toaster, toast } from 'sonner';
import { tauriApi } from '@/services/tauri';
import type { ServiceStatus } from '@/features/service/types';
import { LoginScreen } from '@/features/auth/components/login-screen';
import type { AuthProfile } from '@/features/auth/types';

function AuthedApp({ me, onLogout }: { me: AuthProfile; onLogout: () => void }) {
  const [currentTab, setCurrentTab] = React.useState<NavTabId>('dashboard');

  // Đường dẫn
  const [svcConf, setSvcConf] = React.useState(() =>
    localStorage.getItem('svcConf') || ''
  );
  // DB của dịch vụ: nhớ lựa chọn trước, không thì tự tìm theo `data_dir` trong edge.conf (xem `discover`)
  const [dbPath, setDbPath] = React.useState(() => localStorage.getItem('dbPath') || '');

  const [svcStatus, setSvcStatus] = React.useState<ServiceStatus | null>(null);

  // Load Service Status
  const loadSvcStatus = React.useCallback(async () => {
    if (!svcConf) return;
    try {
      const status = await tauriApi.serviceStatus(svcConf);
      setSvcStatus(status);
    } catch {
      // ignore
    }
  }, [svcConf]);

  // Tự tìm đường dẫn DB (và edge.conf) khi chưa có
  React.useEffect(() => {
    tauriApi
      .discover()
      .then((found) => {
        // Luôn theo dịch vụ đang cấu hình (không giữ đường dẫn cũ trong bộ nhớ trình duyệt)
        if (found.db) {
          setDbPath(found.db);
          localStorage.setItem('dbPath', found.db);
        }
        if (found.edge_conf) {
          setSvcConf(found.edge_conf);
          localStorage.setItem('svcConf', found.edge_conf);
        }
      })
      .catch(() => undefined);
  }, []);

  // Initial Load & polling
  React.useEffect(() => {
    loadSvcStatus();
    const interval = setInterval(loadSvcStatus, 5000);
    return () => clearInterval(interval);
  }, [loadSvcStatus]);

  return (
    <AdminShell
      currentTab={currentTab}
      onSelectTab={setCurrentTab}
      serviceStatus={svcStatus}
      me={me}
      onLogout={onLogout}
    >
      <Toaster position="top-right" richColors />

      {currentTab === 'dashboard' && <DashboardView dbPath={dbPath} svcConf={svcConf} serviceRunning={Boolean(svcStatus?.running)} servicePid={svcStatus?.pid ?? null} />}

      {currentTab === 'service' && (
        <ServiceView
          svcConf={svcConf}
          setSvcConf={setSvcConf}
          svcStatus={svcStatus}
          loadSvcStatus={loadSvcStatus}
          dbPath={dbPath}
        />
      )}

      {currentTab === 'people' && <PeopleView dbPath={dbPath} svcConf={svcConf} serviceRunning={Boolean(svcStatus?.running)} />}

      {currentTab === 'sessions' && <SessionsView dbPath={dbPath} />}

      {currentTab === 'database' && <SystemView dbPath={dbPath} setDbPath={setDbPath} svcConf={svcConf} setSvcConf={setSvcConf} />}
    </AdminShell>
  );
}

/**
 * Cổng đăng nhập: chưa đăng nhập thì chỉ thấy màn đăng nhập (và lớp Rust cũng từ chối mọi lệnh khác).
 * Phiên nằm trong bộ nhớ của app nên tắt app là phải đăng nhập lại.
 */
export default function App() {
  // undefined: đang hỏi trạng thái, null: chưa đăng nhập
  const [me, setMe] = React.useState<AuthProfile | null | undefined>(undefined);
  const [svcConf, setSvcConf] = React.useState(() => localStorage.getItem('svcConf') || '');
  const [defaultConf, setDefaultConf] = React.useState('');

  React.useEffect(() => {
    tauriApi.authStatus().then(setMe).catch(() => setMe(null));
    tauriApi
      .discover()
      .then((found) => {
        setDefaultConf(found.default_conf);
        if (found.edge_conf) setSvcConf(found.edge_conf);
      })
      .catch(() => undefined);
  }, []);

  const logout = React.useCallback(async () => {
    await tauriApi.authLogout().catch(() => undefined);
    setMe(null);
  }, []);

  if (me === undefined) return null;
  if (me === null) {
    return (
      <>
        <Toaster position="top-right" richColors />
        <LoginScreen
          svcConf={svcConf}
          defaultConf={defaultConf}
          onConfChange={(path) => {
            setSvcConf(path);
            localStorage.setItem('svcConf', path);
          }}
          onLoggedIn={setMe}
        />
      </>
    );
  }
  return <AuthedApp me={me} onLogout={() => void logout()} />;
}
