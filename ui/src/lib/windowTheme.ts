import { reactive, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  accent, applyTheme, background, font, fontLigatures, fontSize, mode, windowBorder, windowRadius,
} from "./theme";

// Bagikan hanya preferensi tampilan. Browser tidak perlu memuat database aplikasi.
export function initWindowTheme() {
  const win = getCurrentWindow();
  const preferences = reactive({
    mode, accent, background, font, fontLigatures, fontSize, windowBorder, windowRadius,
  });
  applyTheme();
  if (typeof BroadcastChannel !== "undefined") {
    const channel = new BroadcastChannel("vanta-window-theme");
    if (win.label === "main") {
      const publish = () => channel.postMessage({ ...preferences });
      channel.onmessage = ({ data }) => {
        if (data === "request") publish();
      };
      watch(preferences, publish, { immediate: true });
    } else {
      channel.onmessage = ({ data }) => {
        if (data === "request") return;
        Object.assign(preferences, data);
        applyTheme();
      };
      channel.postMessage("request");
    }
    window.addEventListener("pagehide", () => channel.close(), { once: true });
  }

  const syncMaximized = async () =>
    document.documentElement.classList.toggle("maximized", await win.isMaximized().catch(() => false));
  void syncMaximized();
  win.onResized(syncMaximized).catch(() => {});
}
