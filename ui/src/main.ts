import "./preview-mock.js"; // harus paling atas; hanya aktif di browser
import { initDb } from "./lib/db";

// Pengaturan dibaca dari SQLite saat modul lain dimuat, jadi muat dulu database-nya.
initDb().finally(() => import("./boot"));
