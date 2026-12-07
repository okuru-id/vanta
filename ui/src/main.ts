import "./preview-mock.js"; // harus paling atas; hanya aktif di browser
import "./lib/uiActivity";
import { initDb } from "./lib/db";
import { masterStatus, waitForUnlock } from "./lib/master";

// Pengaturan dibaca dari SQLite saat modul lain dimuat, jadi muat dulu database-nya. Bila
// terkunci, yang termuat baru pengaturan tampilan; sisanya dimuat setelah dibuka.
async function start() {
  const status = await masterStatus();
  await initDb();
  if (status.enabled && !status.unlocked) {
    await import("./style.css");
    (await import("./lib/theme")).applyTheme();
    await waitForUnlock();
    await masterStatus();
    await initDb();
  }
}
start().finally(() => import("./boot"));
