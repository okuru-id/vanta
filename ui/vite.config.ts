import { fileURLToPath, URL } from "node:url";
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import tailwindcss from "@tailwindcss/vite";

// Tauri membuka dist/ hasil build; dev server dipakai oleh `cargo tauri dev`.
export default defineConfig({
  plugins: [
    vue(),
    tailwindcss(),
    {
      // Dev-only: allows preview-mock.js to intercept @tauri-apps/api inside agent-browser-*
      // where Tauri locks window.__TAURI_INTERNALS__ as non-writable.
      name: "vanta-preview-mock-bridge",
      apply: "serve",
      transform(code, id) {
        const cleanId = id.split("?")[0].replace(/\\/g, "/");
        if (cleanId.endsWith("/@tauri-apps/api/core.js")) {
          return code.replace(/window\.__TAURI_INTERNALS__/g, "(window.__VANTA_MOCK_INTERNALS__ || window.__TAURI_INTERNALS__)");
        }
        if (cleanId.endsWith("/@tauri-apps/api/event.js")) {
          return code.replace(/window\.__TAURI_EVENT_PLUGIN_INTERNALS__/g, "(window.__VANTA_MOCK_EVENT_INTERNALS__ || window.__TAURI_EVENT_PLUGIN_INTERNALS__)");
        }
      },
    },
  ],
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
    exclude: ["@tauri-apps/api", "@tauri-apps/plugin-dialog"],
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
