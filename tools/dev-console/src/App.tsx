'use client';

import * as React from 'react';
import { AdminShell } from '@/components/admin-shell';
import { NavTabId } from '@/components/app-sidebar';
import { DashboardView } from '@/features/dashboard/components/dashboard-view';
import { PeopleView } from '@/features/service/components/people-view';
import { ServiceView } from '@/features/service/components/service-view';
import { SessionsView } from '@/features/sessions/components/sessions-view';
import { StationView } from '@/features/station/components/station-view';
import { CatalogView } from '@/features/catalog/components/catalog-view';
import { SystemView } from '@/features/system/components/system-view';
import { Toaster, toast } from 'sonner';
import { tauriApi } from '@/services/tauri';
import { EMPTY_CATALOG, type Catalog } from '@/features/catalog/types';
import { bumpVersions, clone, validateCatalog } from '@/lib/catalog';
import type { ServiceStatus } from '@/features/service/types';
import { LoginScreen } from '@/features/auth/components/login-screen';
import type { AuthProfile } from '@/features/auth/types';

function AuthedApp({ me, onLogout }: { me: AuthProfile; onLogout: () => void }) {
  const [currentTab, setCurrentTab] = React.useState<NavTabId>('dashboard');

  // Paths
  // Tệp catalog (dev cũ) không còn dùng: danh mục lấy từ server qua edge-service
  const [catalogPath, setCatalogPath] = React.useState('');
  const [svcConf, setSvcConf] = React.useState(() =>
    localStorage.getItem('svcConf') || 'D:\\fuel-station\\dev\\edge-local.conf'
  );
  // DB của dịch vụ: nhớ lựa chọn trước, không thì tự tìm theo `data_dir` trong edge.conf (xem `discover`)
  const [dbPath, setDbPath] = React.useState(() => localStorage.getItem('dbPath') || '');

  // Global State
  const [catalog, setCatalog] = React.useState<Catalog>(EMPTY_CATALOG);
  // Bản lúc tải hoặc lưu gần nhất, để tăng `version` đúng chỗ đã sửa
  const originalCatalog = React.useRef<Catalog>(EMPTY_CATALOG);
  const [isSavingCatalog, setIsSavingCatalog] = React.useState(false);
  const [svcStatus, setSvcStatus] = React.useState<ServiceStatus | null>(null);
  const [isReloading, setIsReloading] = React.useState(false);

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

  // Load Catalog: lỗi thì báo, KHÔNG dựng dữ liệu giả
  const loadCatalog = React.useCallback(
    async (path = catalogPath) => {
      if (!path) return;
      try {
        const data = await tauriApi.loadCatalog(path);
        setCatalog(data);
        originalCatalog.current = clone(data);
        localStorage.setItem('catalogPath', path);
      } catch (e) {
        toast.error(`Không tải được catalog: ${String(e)}`);
      }
    },
    [catalogPath]
  );

  // Save Catalog: kiểm tra, tăng version đúng chỗ đã sửa, rồi lưu
  const saveCatalog = async () => {
    if (!catalogPath) return;
    const problem = validateCatalog(catalog);
    if (problem) {
      toast.error(problem);
      return;
    }
    setIsSavingCatalog(true);
    try {
      const bumped = bumpVersions(catalog, originalCatalog.current);
      const newRev = await tauriApi.saveCatalog(catalogPath, bumped);
      const saved = { ...bumped, revision: newRev };
      setCatalog(saved);
      originalCatalog.current = clone(saved);
      toast.success(`Đã lưu catalog revision ${newRev}. edge-service sẽ thấy ở lần đồng bộ kế tiếp (tối đa 60 giây).`);
    } catch (e) {
      toast.error(`Lỗi lưu catalog: ${String(e)}`);
    } finally {
      setIsSavingCatalog(false);
    }
  };

  // Open Catalog File
  const handleOpenCatalog = async () => {
    try {
      const path = await tauriApi.pickFile('json');
      if (path) {
        setCatalogPath(path);
        await loadCatalog(path);
        toast.success(`Đã mở catalog: ${path}`);
      }
    } catch (e: any) {
      toast.error(e.message || 'Lỗi chọn catalog');
    }
  };

  // Global Reload
  const handleReloadAll = async () => {
    setIsReloading(true);
    try {
      await Promise.all([catalogPath ? loadCatalog() : Promise.resolve(), loadSvcStatus()]);
      toast.success('Đã làm mới dữ liệu toàn hệ thống');
    } catch (e: any) {
      toast.error(`Lỗi làm mới: ${e.message || e}`);
    } finally {
      setIsReloading(false);
    }
  };

  // Initial Load & polling
  React.useEffect(() => {
    if (catalogPath) loadCatalog();
    loadSvcStatus();
    const interval = setInterval(loadSvcStatus, 5000);
    return () => clearInterval(interval);
  }, [loadCatalog, loadSvcStatus]);

  const catalogCount = {
    pumps: catalog?.pumps?.length || 0,
    people: catalog?.people?.length || 0,
    revision: catalog?.revision || 0,
  };

  return (
    <AdminShell
      currentTab={currentTab}
      onSelectTab={setCurrentTab}
      serviceStatus={svcStatus}
      catalogCount={catalogCount}
      me={me}
      onLogout={onLogout}
      catalogPath={catalogPath}
      onOpenCatalog={handleOpenCatalog}
      onReload={handleReloadAll}
      isReloading={isReloading}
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

      {currentTab === 'station' && (
        <StationView
          catalog={catalog}
          setCatalog={setCatalog}
          onSaveCatalog={saveCatalog}
          isSaving={isSavingCatalog}
        />
      )}

      {currentTab === 'catalog' && (
        <CatalogView
          catalog={catalog}
          setCatalog={setCatalog}
          onSaveCatalog={saveCatalog}
          isSaving={isSavingCatalog}
          catalogPath={catalogPath}
        />
      )}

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

  React.useEffect(() => {
    tauriApi.authStatus().then(setMe).catch(() => setMe(null));
    tauriApi
      .discover()
      .then((found) => found.edge_conf && setSvcConf(found.edge_conf))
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
        <LoginScreen svcConf={svcConf} onLoggedIn={setMe} />
      </>
    );
  }
  return <AuthedApp me={me} onLogout={() => void logout()} />;
}
