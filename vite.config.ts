import { fileURLToPath, URL } from 'node:url';
import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

// Vite + Tauri development configuration.
// The dev server port is fixed (1420) and must match `build.devUrl` in
// src-tauri/tauri.conf.json.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  clearScreen: false,
  server: {
    host: '127.0.0.1',
    port: 1420,
    strictPort: true,
    watch: {
      // src-tauri is built by Cargo; data/ holds the runtime SQLite database
      // and the WebView2 profile (locked files would cause EBUSY spam).
      ignored: ['**/src-tauri/**', '**/data/**'],
    },
  },
  build: {
    target: 'es2021',
    sourcemap: false,
  },
  test: {
    environment: 'node',
    include: ['tests/frontend/**/*.test.ts'],
  },
});
