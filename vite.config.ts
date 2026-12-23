// The interface is built by Vite; Tauri loads it from the dev server while developing and from dist/ when built.
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

declare const process: { env: Record<string, string | undefined> }

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // No live reload under the self-test: a file saved meanwhile would restart the page in the middle of it.
  server: { port: 1420, strictPort: true, host: '127.0.0.1', ...(process.env.SHANNON_SELFTEST ? { hmr: false, watch: null } : {}) },
  build: { target: 'es2022', outDir: 'dist', emptyOutDir: true },
})
