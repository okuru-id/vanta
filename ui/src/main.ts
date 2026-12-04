import "./preview-mock.js"; // harus paling atas; hanya aktif di browser
import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./style.css";
import "vue-sonner/style.css";
import App from "./App.vue";
import { applyTheme } from "./lib/theme";
import { lang, setLang } from "./lib/i18n";

applyTheme();
// Saat dimaksimalkan, sudut jendela dibuat kotak lagi (lihat style.css).
const win = getCurrentWindow();
const syncMaximized = async () =>
  document.documentElement.classList.toggle("maximized", await win.isMaximized().catch(() => false));
syncMaximized();
win.onResized(syncMaximized).catch(() => {});
setLang(lang.value);

createApp(App).mount("#app");
