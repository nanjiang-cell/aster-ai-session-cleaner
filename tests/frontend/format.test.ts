import { describe, expect, it } from 'vitest';

import { baseName, dirName, formatBytes, formatDuration, formatPercent, formatRelativeTime, truncate } from '@/utils/format';
import { IpcError } from '@/services/tauri/ipc';

describe('format helpers', () => {
  it('formats byte counts with binary units', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1024)).toBe('1.00 KB');
    expect(formatBytes(1024 * 1024 * 1.5)).toBe('1.50 MB');
    expect(formatBytes(5 * 1024 * 1024 * 1024)).toBe('5.00 GB');
  });

  it('formats percentages', () => {
    expect(formatPercent(0)).toBe('0%');
    expect(formatPercent(0.456)).toBe('46%');
    expect(formatPercent(1)).toBe('100%');
  });

  it('formats durations', () => {
    expect(formatDuration(30)).toBe('30 秒');
    expect(formatDuration(90)).toBe('1 分钟');
    expect(formatDuration(3660)).toBe('1 小时 1 分钟');
    expect(formatDuration(90_000)).toBe('1 天 1 小时');
  });

  it('extracts base and directory names from Windows paths', () => {
    expect(baseName('D:\\Projects\\demo-order-service\\src\\order_validator.rs')).toBe('order_validator.rs');
    expect(dirName('D:\\Projects\\demo-order-service\\src\\order_validator.rs')).toBe(
      'D:\\Projects\\demo-order-service\\src',
    );
  });

  it('truncates long text', () => {
    expect(truncate('abcdef', 4)).toBe('abc…');
    expect(truncate('abc', 10)).toBe('abc');
  });

  it('renders friendly relative times', () => {
    const now = new Date('2026-06-10T12:00:00Z');
    expect(formatRelativeTime('2026-06-10T11:55:00Z', now)).toBe('5 分钟前');
    expect(formatRelativeTime('2026-06-09T10:00:00Z', now)).toBe('昨天');
    expect(formatRelativeTime('2026-06-07T10:00:00Z', now)).toBe('3 天前');
    expect(formatRelativeTime(null, now)).toBe('—');
  });
});

describe('IPC error type', () => {
  it('keeps a stable code and readable message', () => {
    const error = new IpcError('database_error', '数据库错误：disk full');
    expect(error.code).toBe('database_error');
    expect(error.message).toContain('disk full');
    expect(error).toBeInstanceOf(Error);
  });
});
