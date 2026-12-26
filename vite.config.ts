import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

// @ts-expect-error process is a nodejs global
const host = process.env.TAURI_DEV_HOST;

// https://vitejs.dev/config/
export default defineConfig(async () => ({
  plugins: [vue(), {
    name: 'swen-markdown-unmount-guard',
    enforce: 'pre' as const,
    transform(source: string, id: string) {
      // The streaming preview may unmount before the editor's deferred DOM work.
      if (!id.endsWith('/md-editor-v3/lib/es/chunks/index.mjs')) return null;
      const code = source.replace(
        'const replaceMermaid = async () => {',
        '$& if (!rootRef.value) return;'
      ).replace(
        'const initCopyEntry = () => {',
        '$& if (!rootRef.value) return;'
      );
      return { code, map: null };
    },
  }],
  optimizeDeps: { exclude: ['md-editor-v3'] },
  base: './',

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 3000,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
