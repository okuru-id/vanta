import { createApp, h } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./style.css";
import "vue-sonner/style.css";
import App from "./App.vue";
import { TooltipProvider } from "@/components/ui/tooltip";
import { applyTheme } from "./lib/theme";
import { lang, setLang } from "./lib/i18n";
import "./lib/notify";
import { failureCode, reportActivity } from "./lib/activityIpc";

applyTheme();
// Saat dimaksimalkan, sudut jendela dibuat kotak lagi (lihat style.css).
const win = getCurrentWindow();
const syncMaximized = async () =>
  document.documentElement.classList.toggle("maximized", await win.isMaximized().catch(() => false));
syncMaximized();
win.onResized(syncMaximized).catch(() => {});
setLang(lang.value);

const app = createApp({
  render: () => h(TooltipProvider, { delayDuration: 350 }, { default: () => h(App) }),
});
app.config.errorHandler = (error, _instance, info) => {
  reportActivity("vue_error", { detail: failureCode(error) });
  console.error(info, error);
};
app.mount("#app");
