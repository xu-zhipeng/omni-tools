import { invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';

export function App() {
  const [message, setMessage] = useState<string>('正在初始化 Omini Tools...');

  useEffect(() => {
    void invoke<string>('hello').then(setMessage).catch(() => {
      setMessage('Omini Tools 已启动，但尚未完成完整初始化。');
    });
  }, []);

  return (
    <main className="min-h-screen bg-background text-foreground">
      <div className="mx-auto flex min-h-screen max-w-3xl flex-col items-center justify-center px-6 py-12">
        <div className="w-full rounded-2xl border border-border bg-card p-8 shadow-sm">
          <p className="text-sm text-muted">Omini Tools / 桌面端工程初始化完成</p>
          <h1 className="mt-3 text-3xl font-semibold tracking-tight">统一搜索入口骨架已就绪</h1>
          <p className="mt-4 text-base text-muted">{message}</p>
        </div>
      </div>
    </main>
  );
}
