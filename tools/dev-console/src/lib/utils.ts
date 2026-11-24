import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';
import { toast } from 'sonner';
import { copyToClipboard as safeCopyToClipboard } from './clipboard';

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function formatVND(amount: number, showSuffix = true): string {
  const formatted = (amount || 0).toLocaleString('vi-VN');
  return showSuffix ? `${formatted} ₫` : formatted;
}

export function randomCode(prefix: string, length = 6): string {
  const digits = Array.from({ length }, () =>
    Math.floor(Math.random() * 10)
  ).join('');
  return `${prefix}${digits}`;
}

export const copyToClipboard = async (text: string): Promise<void> => {
  try {
    const ok = await safeCopyToClipboard(text);
    if (ok) {
      toast.success('Sao chép thành công!');
    } else {
      toast.error('Sao chép thất bại!');
    }
  } catch (err) {
    toast.error('Sao chép thất bại!');
    console.error('Lỗi khi copy:', err);
  }
};
