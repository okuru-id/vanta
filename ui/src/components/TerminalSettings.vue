<script setup lang="ts">
import { computed, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "@/components/ui/button";
import { FieldGroup } from "@/components/ui/field";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import SettingRow from "@/components/SettingRow.vue";
import ShortcutInput from "@/components/ShortcutInput.vue";
import { lang, t } from "@/lib/i18n";
import { THEMES, fontFamily, resetTermConfig, termConfig as c } from "@/lib/terminal";

defineProps<{shortcutsOnly?:boolean}>();
const fonts = ref<string[]>([]);
invoke<string[]>("mono_fonts").then((v) => (fonts.value = v)).catch(() => {});
/** Select tidak menerima nilai kosong, jadi font sistem ditandai "system". */
const font = computed({
  get: () => c.font || "system",
  set: (v: string) => (c.font = v === "system" ? "" : v),
});
/** Font tersimpan tetap muncul walau sudah tidak terpasang. */
const fontList = computed(() => [...new Set([...fonts.value, c.font])].filter(Boolean));

const colors = computed(() => THEMES[c.theme].colors);
const cursorStyle = computed(() => {
  const color = colors.value.cursor;
  return {
    block: { background: color },
    bar: { boxShadow: `inset 2px 0 0 ${color}` },
    underline: { boxShadow: `inset 0 -2px 0 ${color}` },
  }[c.cursor];
});

const KEYS = [
  "copyKey", "pasteKey", "splitRightKey", "splitDownKey", "closePaneKey",
  "focusLeftKey", "focusRightKey", "focusUpKey", "focusDownKey", "nextPaneKey",
] as const;
const taken = (self: (typeof KEYS)[number]) => KEYS.filter((k) => k !== self).map((k) => c[k]);

const section = "rounded-[15px] border bg-card p-6";
</script>

<template>
  <section v-if="!shortcutsOnly" :class="section">
    <h2 class="mb-5 text-xl font-bold">{{ t("Tampilan", "Appearance") }}</h2>
    <FieldGroup class="gap-5">
      <div
        class="overflow-hidden rounded-lg border p-4 whitespace-pre"
        :style="{
          background: colors.background,
          color: colors.foreground,
          fontFamily: fontFamily(),
          fontSize: `${c.fontSize}px`,
          lineHeight: c.lineHeight * 1.2,
        }"
      >
        <div><span :style="{ color: colors.green }">budi@server</span>:<span :style="{ color: colors.blue }">~/app</span>$ ls</div>
        <div><span :style="{ color: colors.cyan }">logs</span>  <span :style="{ color: colors.yellow }">config.yml</span>  <span :style="{ color: colors.magenta }">deploy.sh</span>  <span :style="{ color: colors.red }">error.log</span></div>
        <div><span :style="{ color: colors.green }">budi@server</span>:<span :style="{ color: colors.blue }">~/app</span>$ <span :class="{ 'animate-pulse': c.cursorBlink }" :style="cursorStyle">&nbsp;</span></div>
      </div>
      <SettingRow id="t-theme" :label="t('Tema warna', 'Color theme')">
        <Select v-model="c.theme">
          <SelectTrigger id="t-theme" class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="(x, key) in THEMES" :key="key" :value="key">{{ x.label }}</SelectItem>
          </SelectContent>
        </Select>
      </SettingRow>
      <SettingRow id="t-font" label="Font">
        <Select v-model="font">
          <SelectTrigger id="t-font" class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem value="system">{{ t("Bawaan sistem", "System default") }}</SelectItem>
            <SelectItem v-for="f in fontList" :key="f" :value="f">{{ f }}</SelectItem>
          </SelectContent>
        </Select>
      </SettingRow>
      <SettingRow id="t-size" :label="t('Ukuran font', 'Font size')">
        <Select v-model="c.fontSize">
          <SelectTrigger id="t-size" class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="n in [10, 11, 12, 13, 14, 15, 16, 18, 20, 24]" :key="n" :value="n">{{ n }} px</SelectItem>
          </SelectContent>
        </Select>
      </SettingRow>
      <SettingRow id="t-line" :label="t('Jarak baris', 'Line spacing')">
        <Select v-model="c.lineHeight">
          <SelectTrigger id="t-line" class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="n in [1, 1.1, 1.2, 1.3, 1.5]" :key="n" :value="n">{{ n }}×</SelectItem>
          </SelectContent>
        </Select>
      </SettingRow>
      <SettingRow id="t-cursor" :label="t('Bentuk kursor', 'Cursor shape')">
        <Select v-model="c.cursor">
          <SelectTrigger id="t-cursor" class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem value="block">{{ t("Kotak", "Block") }}</SelectItem>
            <SelectItem value="bar">{{ t("Garis tegak", "Bar") }}</SelectItem>
            <SelectItem value="underline">{{ t("Garis bawah", "Underline") }}</SelectItem>
          </SelectContent>
        </Select>
      </SettingRow>
      <SettingRow id="t-blink" :label="t('Kursor berkedip', 'Blinking cursor')">
        <Switch id="t-blink" v-model="c.cursorBlink" />
      </SettingRow>
      <SettingRow
        id="t-vim"
        :label="t('Bantuan Vim', 'Vim help')"
        :description="t('Tampilkan daftar tombol dan perintah di bawah terminal saat vi, Vim, atau Neovim dibuka, termasuk lewat SSH.', 'Show a list of keys and commands below the terminal when vi, Vim or Neovim is open, including over SSH.')"
      >
        <Switch id="t-vim" v-model="c.vimHelp" />
      </SettingRow>
    </FieldGroup>
  </section>

  <section v-if="!shortcutsOnly" :class="section">
    <h2 class="mb-5 text-xl font-bold">{{ t("Salin & tempel", "Copy & paste") }}</h2>
    <FieldGroup class="gap-5">
      <SettingRow
        id="t-copy"
        :label="t('Tombol salin', 'Copy shortcut')"
        :description="t('Ctrl+C tetap menghentikan proses bila tidak ada teks yang dipilih.', 'Ctrl+C still interrupts the running process when no text is selected.')"
      >
        <ShortcutInput id="t-copy" v-model="c.copyKey" :taken="taken('copyKey')" />
      </SettingRow>
      <SettingRow id="t-paste" :label="t('Tombol tempel', 'Paste shortcut')">
        <ShortcutInput id="t-paste" v-model="c.pasteKey" :taken="taken('pasteKey')" />
      </SettingRow>
      <SettingRow id="t-select" :label="t('Salin otomatis saat teks dipilih', 'Copy automatically when text is selected')">
        <Switch id="t-select" v-model="c.copyOnSelect" />
      </SettingRow>
      <SettingRow
        id="t-right"
        :label="t('Klik kanan untuk menempel', 'Right-click to paste')"
        :description="t('Menggantikan menu klik kanan di terminal.', 'Replaces the right-click menu in the terminal.')"
      >
        <Switch id="t-right" v-model="c.rightClickPaste" />
      </SettingRow>
    </FieldGroup>
  </section>

  <section :class="section">
    <h2 class="mb-5 text-xl font-bold">{{ t("Bagi terminal", "Split terminal") }}</h2>
    <FieldGroup class="gap-5">
      <SettingRow
        id="t-right-split"
        :label="t('Bagi ke kanan', 'Split right')"
        :description="t('Di terminal SSH, panel baru membuka sesi baru ke server yang sama.', 'In an SSH terminal, a new pane opens a new session to the same server.')"
      >
        <ShortcutInput id="t-right-split" v-model="c.splitRightKey" :taken="taken('splitRightKey')" />
      </SettingRow>
      <SettingRow id="t-down-split" :label="t('Bagi ke bawah', 'Split down')">
        <ShortcutInput id="t-down-split" v-model="c.splitDownKey" :taken="taken('splitDownKey')" />
      </SettingRow>
      <SettingRow
        id="t-close-pane"
        :label="t('Tutup panel yang aktif', 'Close the active pane')"
        :description="t('Hanya saat terminal dibagi. Kalau tidak, tombolnya dikirim ke terminal.', 'Only while the terminal is split. Otherwise the keys go to the terminal.')"
      >
        <ShortcutInput id="t-close-pane" v-model="c.closePaneKey" :taken="taken('closePaneKey')" />
      </SettingRow>
      <SettingRow
        id="t-focus-left"
        :label="t('Pindah ke panel kiri', 'Go to the left pane')"
        :description="t('Pintasan pindah arah juga hanya berlaku saat terminal dibagi.', 'The directional shortcuts also work only while the terminal is split.')"
      >
        <ShortcutInput id="t-focus-left" v-model="c.focusLeftKey" :taken="taken('focusLeftKey')" />
      </SettingRow>
      <SettingRow id="t-focus-right" :label="t('Pindah ke panel kanan', 'Go to the right pane')">
        <ShortcutInput id="t-focus-right" v-model="c.focusRightKey" :taken="taken('focusRightKey')" />
      </SettingRow>
      <SettingRow id="t-focus-up" :label="t('Pindah ke panel atas', 'Go to the pane above')">
        <ShortcutInput id="t-focus-up" v-model="c.focusUpKey" :taken="taken('focusUpKey')" />
      </SettingRow>
      <SettingRow id="t-focus-down" :label="t('Pindah ke panel bawah', 'Go to the pane below')">
        <ShortcutInput id="t-focus-down" v-model="c.focusDownKey" :taken="taken('focusDownKey')" />
      </SettingRow>
      <SettingRow id="t-next" :label="t('Pindah ke panel berikutnya', 'Go to the next pane')">
        <ShortcutInput id="t-next" v-model="c.nextPaneKey" :taken="taken('nextPaneKey')" />
      </SettingRow>
    </FieldGroup>
  </section>

  <section v-if="!shortcutsOnly" :class="section">
    <h2 class="mb-5 text-xl font-bold">{{ t("Sesi", "Session") }}</h2>
    <FieldGroup class="gap-5">
      <SettingRow
        id="t-close"
        :label="t('Tutup panel atau tab setelah exit', 'Close the pane or tab after exit')"
        :description="t('Tetap terbuka bila login SSH gagal atau koneksinya terputus, supaya pesannya terbaca.', 'It stays open if the SSH login fails or the connection drops, so you can read the message.')"
      >
        <Switch id="t-close" v-model="c.closeOnExit" />
      </SettingRow>
      <SettingRow id="t-scroll" :label="t('Riwayat scroll', 'Scrollback')">
        <Select v-model="c.scrollback">
          <SelectTrigger id="t-scroll" class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="n in [1000, 5000, 10000, 50000]" :key="n" :value="n">
              {{ n.toLocaleString(lang) }} {{ t("baris", "lines") }}
            </SelectItem>
          </SelectContent>
        </Select>
      </SettingRow>
    </FieldGroup>
  </section>

  <div class="flex flex-wrap items-center gap-3 text-sm text-muted-foreground">
    <span class="mr-auto">{{ t("Perubahan langsung tersimpan dan berlaku untuk semua terminal.", "Changes are saved right away and apply to all terminals.") }}</span>
    <Button variant="outline" @click="resetTermConfig">{{ t("Kembalikan ke bawaan", "Reset to defaults") }}</Button>
  </div>
</template>
