import "./preview-mock.js"; // harus paling atas; hanya aktif di browser
import "./lib/uiActivity";

// Tandai jendela yang tersembunyi atau tidak fokus; style.css menghentikan animasi selama itu.
const markIdle = () => document.documentElement.classList.toggle("idle", document.hidden || !document.hasFocus());
for (const e of ["visibilitychange", "blur", "focus"]) (e === "visibilitychange" ? document : window).addEventListener(e, markIdle);
markIdle();
import { initDb } from "./lib/db";
import { masterStatus, waitForUnlock } from "./lib/master";
import { failureCode, reportActivity } from "./lib/activityIpc";

// Pengaturan dibaca dari SQLite saat modul lain dimuat, jadi muat dulu database-nya. Bila
// terkunci, yang termuat baru pengaturan tampilan; sisanya dimuat setelah dibuka.
async function start() {
  const status = await masterStatus();
  await initDb();
  if (status.enabled && !status.unlocked) {
    await import("./style.css");
    const theme = await import("./lib/theme");
    theme.applyTheme();
    await waitForUnlock();
    await masterStatus();
    await initDb();
    theme.restoreThemeAfterUnlock();
  }
}
const browserLanguage = new URLSearchParams(location.search).get("browser-window");
if (browserLanguage === "id" || browserLanguage === "en") {
  document.documentElement.lang = browserLanguage;
  void Promise.all([import("vue"), import("./components/BrowserWindow.vue"), import("./style.css")])
    .then(([{ createApp }, { default: BrowserWindow }]) => createApp(BrowserWindow, { language: browserLanguage }).mount("#app"));
} else {
  window.addEventListener("error", (event) => {
    if (event instanceof ErrorEvent) reportActivity("exception", { detail: failureCode(event.error) });
    else reportActivity("asset_error");
  }, true);
  window.addEventListener("unhandledrejection", event => {
    reportActivity("unhandled_rejection", { detail: failureCode(event.reason) });
  });
  start().finally(() => import("./boot"));
}
