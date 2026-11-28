import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// Tauri ожидает фиксированный порт и не должен очищать экран при перезапуске.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // Rust-сборка пишет тысячи файлов в src-tauri/target* — без этого Vite перезагружает окна.
    watch: { ignored: ['**/src-tauri/**'] },
  },
  envPrefix: ['VITE_', 'TAURI_'],
  build: {
    target: 'chrome105', // WebView2 на Windows 10/11 — Chromium
    outDir: 'dist',
    sourcemap: false,
    chunkSizeWarningLimit: 1500, // десктоп-приложение: один бандл грузится локально
  },
});
