import "./preview-mock.js"; // harus paling atas; hanya aktif di browser
import "./lib/uiActivity";

// Tandai jendela yang tersembunyi atau tidak fokus; style.css menghentikan animasi selama itu.
const markIdle = () => document.documentElement.classList.toggle("idle", document.hidden || !document.hasFocus());
for (const e of ["visibilitychange", "blur", "focus"]) (e === "visibilitychange" ? document : window).addEventListener(e, markIdle);
markIdle();
import { initDb } from "./lib/db";
import { masterStatus, waitForUnlock } from "./lib/master";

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
    theme.restoreBackground();
  }
}
const browserLanguage = new URLSearchParams(location.search).get("proxy-browser");
if (browserLanguage === "id" || browserLanguage === "en") {
  document.documentElement.lang = browserLanguage;
  void Promise.all([import("vue"), import("./components/ProxyBrowserToolbar.vue"), import("./style.css")])
    .then(([{ createApp }, { default: Toolbar }]) => createApp(Toolbar, { language: browserLanguage }).mount("#app"));
} else {
  start().finally(() => import("./boot"));
}
