'use client';

import * as React from 'react';
import { ArrowRight, Eye, EyeOff } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { AnimatedBlocksBackground } from '@/components/animated-blocks-background';
import { tauriApi } from '@/services/tauri';
import type { AuthProfile } from '../types';

/**
 * Màn đăng nhập, cùng kiểu với trang đăng nhập của admin. Dùng chung tài khoản của admin (đăng nhập bằng email).
 * Phiên chỉ nằm trong bộ nhớ của app, tắt app là mất; không có "ghi nhớ đăng nhập" và không lưu mật khẩu ở đâu cả.
 */
export function LoginScreen({
  svcConf,
  defaultConf,
  onConfChange,
  onLoggedIn,
}: {
  svcConf: string;
  /** Nơi edge.conf nên nằm trên máy này, để báo khi không tìm thấy. */
  defaultConf: string;
  onConfChange: (path: string) => void;
  onLoggedIn: (profile: AuthProfile) => void;
}) {
  // Địa chỉ server lấy từ edge.conf của trạm, không cho nhập tay ở màn này
  const [server, setServer] = React.useState('');
  const [tenant, setTenant] = React.useState('');
  const [needTenant, setNeedTenant] = React.useState(false);
  const [email, setEmail] = React.useState('');
  const [password, setPassword] = React.useState('');
  const [showPassword, setShowPassword] = React.useState(false);
  const [busy, setBusy] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);

  // Điền sẵn địa chỉ server từ edge.conf của trạm
  React.useEffect(() => {
    if (!svcConf) return;
    tauriApi.authServerUrl(svcConf).then((url) => url && setServer((current) => current || url)).catch(() => undefined);
  }, [svcConf]);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      onLoggedIn(await tauriApi.authLogin(server, tenant, email, password));
    } catch (err) {
      const message = String((err as any)?.message ?? err);
      setError(message);
      if (/mã công ty|tenant/i.test(message)) setNeedTenant(true);
      setPassword('');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="login-backdrop fixed inset-0 overflow-hidden">
      <AnimatedBlocksBackground />

      <div className="relative z-10 flex h-full w-full items-center justify-center p-4">
        <div style={{ zoom: 1.15 }} className="w-full max-w-sm rounded-2xl border border-white/60 bg-white/85 p-8 shadow-2xl shadow-indigo-900/10 backdrop-blur-md">
          <div className="mb-6 flex flex-col items-center gap-3 text-center">
            <img src="/biwase-logo.png" alt="BIWASE" width={96} height={116} className="h-auto w-20" />
            <h1 className="text-lg font-semibold tracking-tight text-foreground">Quản lý trạm xăng</h1>
          </div>

          <form onSubmit={submit} className="space-y-4">
            {needTenant && (
              <div className="space-y-1.5">
                <label htmlFor="tenant" className="text-sm font-medium">
                  Mã công ty
                </label>
                <Input id="tenant" value={tenant} onChange={(e) => setTenant(e.target.value)} disabled={busy} autoFocus />
              </div>
            )}

            <div className="space-y-1.5">
              <label htmlFor="email" className="text-sm font-medium">
                Email
              </label>
              <Input
                id="email"
                type="email"
                placeholder="ten@congty.vn"
                autoComplete="off"
                value={email}
                onChange={(e) => setEmail(e.target.value)}
                disabled={busy}
                autoFocus={!needTenant}
              />
            </div>

            <div className="space-y-1.5">
              <label htmlFor="password" className="text-sm font-medium">
                Mật khẩu
              </label>
              <div className="relative">
                <Input
                  id="password"
                  type={showPassword ? 'text' : 'password'}
                  placeholder="••••••••"
                  autoComplete="off"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  disabled={busy}
                  className="pr-10"
                />
                <button
                  type="button"
                  onClick={() => setShowPassword((v) => !v)}
                  tabIndex={-1}
                  className="absolute right-3 top-1/2 -translate-y-1/2 text-muted-foreground transition-colors hover:text-foreground"
                  title={showPassword ? 'Ẩn mật khẩu' : 'Hiện mật khẩu'}
                >
                  {showPassword ? <EyeOff className="h-4 w-4" /> : <Eye className="h-4 w-4" />}
                </button>
              </div>
            </div>

            {error && <p className="rounded-md border border-destructive-border bg-destructive-subtle px-3 py-2 text-sm text-destructive-subtle-foreground">{error}</p>}

            <Button type="submit" className="mt-2 w-full" disabled={busy || !email || !password}>
              {busy ? (
                <div className="flex items-center gap-2">
                  <div className="h-4 w-4 animate-spin rounded-full border-2 border-primary-foreground border-t-transparent" />
                  <span>Đang xác thực...</span>
                </div>
              ) : (
                <div className="flex items-center justify-center gap-2">
                  <span>Đăng nhập</span>
                  <ArrowRight className="h-4 w-4" />
                </div>
              )}
            </Button>
          </form>

          {!server && (
            <div className="mt-5 rounded-md bg-muted px-3 py-2 text-center text-xs text-muted-foreground">
              Chưa tìm thấy tệp cấu hình của trạm{defaultConf ? ` (mặc định: ${defaultConf})` : ''}.{' '}
              <button
                type="button"
                className="text-primary hover:underline"
                onClick={async () => {
                  const path = await tauriApi.pickFile('conf').catch(() => null);
                  if (path) onConfChange(path);
                }}
              >
                Chọn tệp edge.conf
              </button>
            </div>
          )}
          <p className="mt-5 text-center text-xs text-muted-foreground">Chỉ dành cho tài khoản quản trị hoặc kỹ thuật (IT).</p>
        </div>
      </div>
    </div>
  );
}
