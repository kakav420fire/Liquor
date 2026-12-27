import { defineConfig } from 'vite'

export default defineConfig({
  // Cargo locks files in src-tauri while building, which crashes the watcher on Windows
  server: { watch: { ignored: ['**/src-tauri/**', '**/.pnpm-store/**'] } },
})
