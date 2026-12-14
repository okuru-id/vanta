import { fileURLToPath, URL } from "node:url";
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import tailwindcss from "@tailwindcss/vite";

// Tauri membuka dist/ hasil build; dev server dipakai oleh `cargo tauri dev`.
export default defineConfig({
  plugins: [vue(), tailwindcss()],
  resolve: {
    alias: [
      { find: "@", replacement: fileURLToPath(new URL("./src", import.meta.url)) },
      // Keep app IPC outcome reporting in one place. Tauri's own plugin calls keep their original API.
      { find: /^@tauri-apps\/api\/core$/, replacement: fileURLToPath(new URL("./src/lib/activityIpc.ts", import.meta.url)) },
    ],
  },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  // CodeMirror extensions are loaded after opening Files. Optimize them together
  // so the first editor does not mix prebundled and freshly discovered modules.
  optimizeDeps: {
    include: [
      "@codemirror/state", "@codemirror/view", "@codemirror/language", "@codemirror/commands",
      "@codemirror/autocomplete", "@codemirror/search", "@codemirror/lint",
      "@codemirror/lang-css", "@codemirror/lang-html", "@codemirror/lang-javascript", "@codemirror/lang-json",
      "@codemirror/lang-markdown", "@codemirror/lang-php", "@codemirror/lang-python", "@codemirror/lang-rust",
      "@codemirror/lang-vue", "@codemirror/lang-yaml",
    ],
  },
  build: { outDir: "dist", emptyOutDir: true, target: "es2020" },
});
