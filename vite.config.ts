/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { resolve } from 'node:path';

const root = import.meta.dirname;

// Multi-page app: the widget (index.html) and settings window are shipped;
// the dev gallery (dev.html, src/dev/**) only exists outside production.
export default defineConfig(({ mode }) => {
  const input: Record<string, string> = {
    widget: resolve(root, 'index.html'),
    settings: resolve(root, 'settings.html'),
  };
  if (mode !== 'production') input.dev = resolve(root, 'dev.html');

  return {
    plugins: [svelte()],
    clearScreen: false,
    server: {
      port: 1420,
      strictPort: true,
      watch: { ignored: ['**/src-tauri/**'] },
    },
    build: {
      outDir: 'dist',
      emptyOutDir: true,
      target: 'safari16',
      rolldownOptions: { input },
    },
    resolve: process.env.VITEST ? { conditions: ['browser'] } : undefined,
    test: {
      environment: 'jsdom',
      include: ['src/**/*.test.ts'],
      setupFiles: ['src/test-setup.ts'],
    },
  };
});
