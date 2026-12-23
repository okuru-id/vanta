<script setup lang="ts">
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { homeDir, join } from "@tauri-apps/api/path";
import { toast } from "vue-sonner";
import { Download, Eraser, LoaderCircle, Upload } from "@lucide/vue";
import SettingRow from "@/components/SettingRow.vue";
import SwitchField from "@/components/SwitchField.vue";
import { Button } from "@/components/ui/button";
import { confirm } from "@/lib/confirm";
import { flushDb, useDb } from "@/lib/db";
import { t } from "@/lib/i18n";

interface BackupInfo { path: string; bytes: number; compressed: number }
interface HistoryTrim { entries: number; saved_bytes: number }

const autoTrim = useDb("vanta-history-auto-trim", false);
const busy = ref<"backup" | "restore" | "trim" | null>(null);

function stamp() {
  const d = new Date();
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
}
function size(bytes: number) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

async function backup() {
  let dest: string | null;
  try {
    const dir = await homeDir().catch(() => "");
    dest = await save({
      defaultPath: dir ? await join(dir, `vanta-backup-${stamp()}.db.gz`) : `vanta-backup-${stamp()}.db.gz`,
      filters: [{ name: "Vanta backup", extensions: ["gz"] }],
    });
  } catch (e) { toast.error(String(e)); return; }
  if (!dest) return;
  if (!dest.toLowerCase().endsWith(".gz")) dest += ".gz";
  busy.value = "backup";
  try {
    await flushDb();
    const info = await invoke<BackupInfo>("db_backup", { dest });
    toast.success(t(
      `Backup disimpan: ${size(info.bytes)} → ${size(info.compressed)}`,
      `Backup saved: ${size(info.bytes)} → ${size(info.compressed)}`,
    ));
  } catch (e) {
    toast.error(String(e));
  } finally {
    busy.value = null;
  }
}

async function restore() {
  let picked: string | null;
  try {
    picked = await open({ multiple: false, directory: false, filters: [{ name: "Vanta backup", extensions: ["gz", "db"] }] });
  } catch (e) { toast.error(String(e)); return; }
  if (!picked) return;
  const src = Array.isArray(picked) ? picked[0] : picked;
  const ok = await confirm({
    title: t("Pulihkan database?", "Restore the database?"),
    description: t(
      "Semua koneksi, rahasia, pengaturan, dan riwayat agent diganti dengan isi file backup. Data sekarang disimpan dulu sebagai vanta-before-restore-….db di folder konfigurasi Vanta (3 salinan terakhir) dan dikembalikan otomatis bila pemulihan gagal. Vanta akan dimulai ulang.",
      "All connections, secrets, settings and agent history are replaced with the backup. Your current data is first kept as vanta-before-restore-….db in the Vanta config folder (last 3 copies) and put back automatically if the restore fails. Vanta will restart.",
    ),
    action: t("Pulihkan", "Restore"),
    destructive: true,
  });
  if (!ok) return;
  busy.value = "restore";
  try {
    await flushDb();
    // Perintah ini memulai ulang Vanta setelah database diganti.
    await invoke("db_restore", { src });
  } catch (e) {
    toast.error(String(e));
    busy.value = null;
  }
}
async function trimHistory() {
  const ok = await confirm({
    title: t("Bersihkan riwayat agent lama?", "Compact old agent history?"),
    description: t(
      "Riwayat tiap thread tetap ada, tetapi isi tool lama (gambar, diff, keluaran) dan pesan yang sangat panjang dipotong permanen. 50 entri terbaru tiap thread tidak diubah.",
      "Every thread keeps its history, but old tool payloads (images, diffs, output) and very long messages are permanently cut. The newest 50 entries of each thread stay untouched.",
    ),
    action: t("Bersihkan", "Compact"),
    destructive: true,
  });
  if (!ok) return;
  busy.value = "trim";
  try {
    await flushDb();
    const info = await invoke<HistoryTrim>("chat_history_trim");
    toast.success(info.entries
      ? t(`${info.entries} entri diringkas · ${size(info.saved_bytes)} dihemat`, `${info.entries} entries compacted · ${size(info.saved_bytes)} freed`)
      : t("Riwayat sudah ringkas.", "History is already compact."));
  } catch (e) {
    toast.error(String(e));
  } finally {
    busy.value = null;
  }
}
</script>

<template>
  <SettingRow
    id="pref-db-backup"
    :label="t('Backup database', 'Database backup')"
    :description="t('Simpan salinan terkompresi vanta.db (.db.gz) atau pulihkan dari file backup. Bila master password terpasang, isi backup tetap terenkripsi; tanpanya file backup berisi rahasia apa adanya.', 'Save a compressed copy of vanta.db (.db.gz) or restore from a backup file. With a master password set the backup stays encrypted; without one the file holds your secrets as-is.')"
  >
    <div class="flex flex-wrap gap-2">
      <Button id="pref-db-backup" variant="outline" :disabled="busy !== null" @click="backup">
        <LoaderCircle v-if="busy === 'backup'" class="animate-spin" /><Download v-else />{{ t("Backup…", "Back up…") }}
      </Button>
      <Button variant="outline" :disabled="busy !== null" @click="restore">
        <LoaderCircle v-if="busy === 'restore'" class="animate-spin" /><Upload v-else />{{ t("Pulihkan…", "Restore…") }}
      </Button>
      <Button variant="outline" :disabled="busy !== null" @click="trimHistory">
        <LoaderCircle v-if="busy === 'trim'" class="animate-spin" /><Eraser v-else />{{ t("Bersihkan riwayat lama", "Compact old history") }}
      </Button>
    </div>
  </SettingRow>
  <SwitchField
    id="pref-history-auto-trim"
    v-model="autoTrim"
    :label="t('Ringkas riwayat lama otomatis', 'Compact old history automatically')"
    :description="t('Paling sering sekali seminggu, saat Vanta dibuka atau dibuka kuncinya. Isi tool dan pesan panjang di luar 50 entri terbaru tiap thread dipotong permanen.', 'At most once a week, when Vanta starts or is unlocked. Tool payloads and long messages beyond the newest 50 entries of each thread are permanently cut.')"
  />
</template>
