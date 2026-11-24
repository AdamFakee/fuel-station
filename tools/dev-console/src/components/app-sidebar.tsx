'use client';

import * as React from 'react';
import {
  Sidebar,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
  SidebarRail,
} from '@/components/ui/sidebar';
import { Badge } from '@/components/ui/badge';
import {
  HomeIcon,
  ServerIcon,
  ClockIcon,
  AdjustmentsHorizontalIcon,
  UserGroupIcon,
  CircleStackIcon,
  SunIcon,
  MoonIcon,
  SignalIcon,
} from '@heroicons/react/24/outline';
import { Fuel, LogOut, RefreshCw } from 'lucide-react';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';

export type NavTabId = 'dashboard' | 'service' | 'people' | 'sessions' | 'station' | 'catalog' | 'database';

interface NavItem {
  title: string;
  id: NavTabId;
  icon: React.ComponentType<{ className?: string }>;
  badge?: string | number;
}

interface NavGroup {
  label: string;
  hideLabel?: boolean;
  items: NavItem[];
}

interface AppSidebarProps {
  currentTab: NavTabId;
  onSelectTab: (tab: NavTabId) => void;
  serviceStatus?: { running: boolean; pid?: number; mode?: string } | null;
  catalogCount?: { pumps: number; people: number; revision: number };
  /** Người đang đăng nhập và hàm đăng xuất. */
  me?: { full_name: string; role_name: string } | null;
  onLogout?: () => void;
}

export function AppSidebar({
  currentTab,
  onSelectTab,
  serviceStatus,
  me,
  onLogout,
}: AppSidebarProps) {
  const navigationGroups: NavGroup[] = [
    {
      label: 'Tổng quan',
      hideLabel: true,
      items: [
        {
          title: 'Bảng điều khiển',
          id: 'dashboard',
          icon: HomeIcon,
        },
      ],
    },
    {
      label: 'Vận hành Edge',
      items: [
        {
          title: 'Dịch vụ Core Service',
          id: 'service',
          icon: ServerIcon,
          badge: serviceStatus?.running ? 'Chạy' : 'Dừng',
        },
        {
          title: 'Tài xế & Xe',
          id: 'people',
          icon: UserGroupIcon,
        },
        {
          title: 'Phiên đổ & Cấp phát',
          id: 'sessions',
          icon: ClockIcon,
        },
        {
          title: 'Dữ liệu và cấu hình',
          id: 'database',
          icon: CircleStackIcon,
        },
      ],
    },
  ];

  return (
    <Sidebar collapsible="icon" className="border-r border-sidebar-border select-none">
      {/* Brand Header */}
      <SidebarHeader className="h-14 justify-center border-b border-sidebar-border px-4">
        <div className="flex items-center gap-3">
          <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-sidebar-primary text-sidebar-primary-foreground shadow-xs">
            <Fuel className="h-5 w-5" />
          </div>
          <div className="flex flex-col min-w-0 flex-1">
            <span className="truncate text-sm font-semibold tracking-tight text-sidebar-foreground">
              Fuel Station Console
            </span>
            <span className="truncate font-mono text-xs text-sidebar-muted-foreground">Dev Console</span>
          </div>
        </div>
      </SidebarHeader>

      {/* Navigation Content */}
      <SidebarContent>
        {navigationGroups.map((group) => (
          <SidebarGroup key={group.label}>
            {!group.hideLabel && (
              <SidebarGroupLabel className="text-xs font-medium uppercase tracking-wider text-sidebar-muted-foreground">
                {group.label}
              </SidebarGroupLabel>
            )}
            <SidebarMenu>
              {group.items.map((item) => {
                const isActive = currentTab === item.id;
                const Icon = item.icon;
                return (
                  <SidebarMenuItem key={item.id}>
                    <SidebarMenuButton
                      isActive={isActive}
                      onClick={() => onSelectTab(item.id)}
                      tooltip={item.title}
                      className="justify-between transition-colors"
                    >
                      <div className="flex items-center gap-3 min-w-0">
                        <Icon className="h-4.5 w-4.5 shrink-0" />
                        <span className="truncate">{item.title}</span>
                      </div>
                      {item.badge && (
                        <span className="rounded-full bg-sidebar-primary px-1.5 py-0.5 text-[10px] font-semibold text-sidebar-primary-foreground">
                          {item.badge}
                        </span>
                      )}
                    </SidebarMenuButton>
                  </SidebarMenuItem>
                );
              })}
            </SidebarMenu>
          </SidebarGroup>
        ))}
      </SidebarContent>

      {/* Footer */}
      <SidebarFooter className="border-t border-sidebar-border p-3">
        {me && (
          <div className="flex items-center gap-2 rounded-md border border-sidebar-border bg-sidebar-accent/40 p-2">
            <div className="min-w-0 flex-1">
              <p className="truncate text-sm font-medium text-sidebar-foreground">{me.full_name}</p>
              <p className="truncate text-xs text-sidebar-muted-foreground">{me.role_name}</p>
            </div>
            <button
              type="button"
              onClick={onLogout}
              title="Đăng xuất"
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md text-sidebar-muted-foreground transition-colors hover:bg-sidebar-accent hover:text-sidebar-foreground"
            >
              <LogOut className="h-4 w-4" />
            </button>
          </div>
        )}
      </SidebarFooter>

      <SidebarRail />
    </Sidebar>
  );
}
