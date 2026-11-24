'use client';

import * as React from 'react';
import { SidebarProvider, SidebarInset, SidebarTrigger } from '@/components/ui/sidebar';
import { AppSidebar, NavTabId } from '@/components/app-sidebar';
import { Server, CheckCircle2, XCircle } from 'lucide-react';

interface AdminShellProps {
  currentTab: NavTabId;
  onSelectTab: (tab: NavTabId) => void;
  serviceStatus?: { running: boolean; pid?: number; mode?: string } | null;
  catalogCount?: { pumps: number; people: number; revision: number };
  me?: { full_name: string; role_name: string } | null;
  onLogout?: () => void;
  catalogPath: string;
  onOpenCatalog?: () => void;
  onReload?: () => void;
  isReloading?: boolean;
  children: React.ReactNode;
}

export function AdminShell({
  currentTab,
  onSelectTab,
  serviceStatus,
  catalogCount,
  me,
  onLogout,
  catalogPath,
  onOpenCatalog,
  onReload,
  isReloading,
  children,
}: AdminShellProps) {
  return (
    <SidebarProvider defaultOpen>
      <div className="flex h-screen w-screen overflow-hidden bg-background text-foreground">
        <AppSidebar
          currentTab={currentTab}
          onSelectTab={onSelectTab}
          serviceStatus={serviceStatus}
          catalogCount={catalogCount}
          me={me}
          onLogout={onLogout}
        />

        <SidebarInset className="flex flex-col flex-1 min-w-0 h-screen overflow-hidden bg-background">
          {/* Main Workspace Body */}
          <main className="flex-1 min-h-0 flex flex-col overflow-y-auto bg-muted/10 p-4 md:p-6">
            {children}
          </main>
        </SidebarInset>
      </div>
    </SidebarProvider>
  );
}
