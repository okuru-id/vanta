<script setup lang="ts">
import { computed } from "vue";
import SettingRow from "@/components/SettingRow.vue";
import ShortcutInput from "@/components/ShortcutInput.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { FieldGroup } from "@/components/ui/field";
import { t } from "@/lib/i18n";
import { isMac } from "@/lib/os";
import { modelPickActions, defaultShortcutLabel, isGlobalShortcut, reservedShortcuts, resetAppShortcuts, setShortcut, shortcutKeys, type ShortcutAction } from "@/lib/shortcuts";
import { resetTermShortcuts, termConfig, type TerminalShortcutKey } from "@/lib/terminal";

const mod = isMac ? "Cmd" : "Ctrl";
const terminalRows = computed<Record<TerminalShortcutKey, { id: string; label: string; description?: string }>>(() => ({
  copyKey: {
    id: "t-copy", label: t("Salin teks terminal", "Copy terminal text"),
    description: t("Ctrl+C tetap menghentikan proses bila tidak ada teks yang dipilih.", "Ctrl+C still interrupts the running process when no text is selected."),
  },
  pasteKey: { id: "t-paste", label: t("Tempel ke terminal", "Paste into terminal") },
  splitRightKey: {
    id: "t-right-split", label: t("Bagi ke kanan", "Split right"),
    description: t("Di terminal SSH, panel baru membuka sesi baru ke server yang sama.", "In an SSH terminal, a new pane opens a new session to the same server."),
  },
  splitDownKey: { id: "t-down-split", label: t("Bagi ke bawah", "Split down") },
  closePaneKey: {
    id: "t-close-pane", label: t("Tutup panel yang aktif", "Close the active pane"),
    description: t("Saat terminal terbagi. Jika hanya ada satu panel, tombol diteruskan ke terminal.", "Works in a split terminal. With one pane, the keys go to the terminal."),
  },
  focusLeftKey: { id: "t-focus-left", label: t("Pindah ke panel kiri", "Go to the left pane") },
  focusRightKey: { id: "t-focus-right", label: t("Pindah ke panel kanan", "Go to the right pane") },
  focusUpKey: { id: "t-focus-up", label: t("Pindah ke panel atas", "Go to the pane above") },
  focusDownKey: { id: "t-focus-down", label: t("Pindah ke panel bawah", "Go to the pane below") },
  nextPaneKey: { id: "t-next", label: t("Pindah ke panel berikutnya", "Go to the next pane") },
}));

function terminalKeys(except?: TerminalShortcutKey) {
  return (Object.keys(terminalRows.value) as TerminalShortcutKey[]).filter(key => key !== except).map(key => termConfig[key]);
}

function taken(action: ShortcutAction, index: number) {
  return [...reservedShortcuts(action, index), ...(action === "switchWorkspace" || action === "commandPalette" ? terminalKeys() : [])];
}

function resetAll() {
  resetAppShortcuts();
  resetTermShortcuts();
}

type ShortcutRow = { label: string; actions: [ShortcutAction, ...ShortcutAction[]] } | { label: string; keys: string[] };
const editable = (label: string, ...actions: [ShortcutAction, ...ShortcutAction[]]): ShortcutRow => ({ label, actions });
const reference = (label: string, ...keys: string[]): ShortcutRow => ({ label, keys });
type ShortcutGroup = { id: string; title: string; rows: ShortcutRow[] };
const groups = computed<ShortcutGroup[]>(() => [
  { id: "navigation", title: t("Navigasi", "Navigation"), rows: [
    editable(t("Buka palet perintah", "Open command palette"), "commandPalette"),
    editable(t("Beralih antara Agent dan Terminal", "Switch between Agent and Terminal"), "switchWorkspace"),
    editable(t("Fokus ke pencarian sidebar", "Focus the sidebar search"), "sidebarSearch"),
    editable(t("Ubah lebar sidebar saat pembatas difokuskan", "Resize the sidebar while its divider is focused"), "sidebarNarrower", "sidebarWider"),
    editable(t("Ubah lebar sidebar dengan langkah lebih besar", "Resize the sidebar in larger steps"), "sidebarNarrowerFast", "sidebarWiderFast"),
    editable(t("Atur sidebar ke lebar minimum atau maksimum", "Set the sidebar to its minimum or maximum width"), "sidebarMinimum", "sidebarMaximum"),
  ] },
  { id: "terminal", title: "Terminal", rows: [
    editable(t("Konfirmasi nama tab terminal", "Confirm a terminal tab name"), "renameConfirm"),
    editable(t("Batalkan penggantian nama tab terminal", "Cancel renaming a terminal tab"), "renameCancel"),
  ] },
  { id: "agent", title: t("Chat Agent", "Agent Chat"), rows: [
    ...modelPickActions.map((action, i) => editable(t(`Pilih model ke-${i + 1} di popup`, `Select model ${i + 1} in picker`), action)),
    editable(t("Cari jawaban agent di thread aktif", "Find agent responses in the active thread"), "chatFind"),
    editable(t("Kirim pesan atau masukkan ke antrean", "Send or queue a message"), "chatSend"),
    editable(t("Hentikan giliran agent yang sedang berjalan", "Stop the agent turn currently running"), "chatStop"),
    editable(t("Tambah baris di kotak pesan", "Insert a new line in the composer"), "chatNewline"),
    reference(t("Lampirkan file atau gambar dari clipboard", "Attach files or images from the clipboard"), `${mod} + V`),
    editable(t("Telusuri riwayat pesan dari kotak pesan kosong", "Browse message history from an empty composer"), "historyOlder", "historyNewer"),
    editable(t("Pindah di daftar saran file, skill, dan perintah", "Navigate file, skill, and command suggestions"), "suggestionPrevious", "suggestionNext"),
    editable(t("Pilih saran file, skill, atau perintah", "Accept a file, skill, or command suggestion"), "suggestionAccept"),
    editable(t("Tutup daftar saran", "Dismiss suggestions"), "suggestionDismiss"),
    editable(t("Urungkan perubahan draf", "Undo a draft change"), "chatUndo"),
    editable(t("Ulangi perubahan draf", "Redo a draft change"), "chatRedo"),
    reference(t("Buka tautan yang difokuskan dalam pesan", "Open a focused link in a message"), "Enter"),
    editable(t("Simpan / batalkan edit pesan antrean", "Save / cancel an edit to a queued message"), "queueSave", "queueCancel"),
    editable(t("Kosongkan pencarian thread atau tutup daftar thread dan riwayat delegasi", "Clear thread search or dismiss the thread list and delegation history"), "threadDismiss"),
  ] },
  { id: "files", title: t("File dan editor", "Files and editors"), rows: [
    editable(t("Pindah pilihan dalam daftar file", "Move the selection in the file list"), "filesUp", "filesDown"),
    editable(t("Perluas rentang pilihan file", "Extend the file selection"), "filesExtendUp", "filesExtendDown"),
    editable(t("Tambah atau keluarkan file dari pilihan", "Toggle the focused file's selection"), "filesToggle"),
    editable(t("Pilih atau hapus pilihan semua file", "Select or deselect all files"), "filesSelectAll"),
    editable(t("Buka folder atau file lokal yang dipilih", "Open the selected folder or local file"), "filesOpen"),
    editable(t("Kembali ke folder induk", "Go to the parent folder"), "filesParent"),
    editable(t("Fokus ke kotak pencarian file", "Focus the file search box"), "filesFind"),
    editable(t("Cari di semua subfolder dari kotak pencarian", "Search all subfolders from the search box"), "fileSearchSubmit"),
    editable(t("Hapus pilihan file", "Clear the file selection"), "filesClear"),
    editable(t("Kosongkan pencarian file", "Clear the file search"), "fileSearchClear"),
    editable(t("Simpan file di editor", "Save the file in the editor"), "fileSave"),
    editable(t("Tutup editor file lokal", "Close the local file editor"), "localEditorClose"),
    editable(t("Pindah ke tab editor thread di sebelah", "Switch to the adjacent thread editor tab"), "editorTabPrevious", "editorTabNext"),
    editable(t("Buka tab editor thread pertama atau terakhir", "Go to the first or last thread editor tab"), "editorTabFirst", "editorTabLast"),
    editable(t("Tutup tab editor thread yang difokuskan", "Close the focused thread editor tab"), "editorTabClose"),
  ] },
  { id: "code-editor", title: t("Editor kode thread", "Thread code editor"), rows: [
    editable(t("Buka file proyek dengan cepat", "Quickly open a project file"), "threadFileQuickOpen"),
    editable(t("Cari isi file di proyek", "Search file contents in the project"), "threadFileSearch"),
    editable(t("Cari atau ganti teks di editor", "Find or replace text in the editor"), "codeFind", "codeReplace"),
    editable(t("Lompat ke baris", "Go to line"), "codeGoToLine"),
    editable(t("Tambahkan kemunculan berikutnya ke pilihan", "Add the next occurrence to the selection"), "codeAddOccurrence"),
    editable(t("Tampilkan saran kode", "Show code suggestions"), "codeSuggest"),
    editable(t("Alihkan bungkus baris", "Toggle word wrap"), "codeWrap"),
    editable(t("Urungkan perubahan kode", "Undo a code edit"), "codeUndo"),
    editable(t("Ulangi perubahan kode", "Redo a code edit"), "codeRedo"),
    editable(t("Urungkan perubahan pilihan", "Undo a selection change"), "codeUndoSelection"),
    editable(t("Ulangi perubahan pilihan", "Redo a selection change"), "codeRedoSelection"),
    editable(t("Pindahkan kursor ke batas sintaks", "Move the cursor to a syntax boundary"), "codeSyntaxLeft", "codeSyntaxRight"),
    editable(t("Pilih teks hingga batas sintaks", "Select text up to a syntax boundary"), "codeSelectSyntaxLeft", "codeSelectSyntaxRight"),
    editable(t("Geser baris ke atas atau bawah", "Move the line up or down"), "codeMoveUp", "codeMoveDown"),
    editable(t("Duplikasi baris ke atas atau bawah", "Duplicate the line above or below"), "codeCopyUp", "codeCopyDown"),
    editable(t("Tambah kursor di atas atau bawah", "Add a cursor above or below"), "codeAddCursorUp", "codeAddCursorDown"),
    editable(t("Sederhanakan pilihan dan beberapa kursor", "Simplify the selection and multiple cursors"), "codeSimplifySelection"),
    editable(t("Sisipkan baris kosong", "Insert a blank line"), "codeBlankLine"),
    editable(t("Pilih baris aktif", "Select the active line"), "codeSelectLine"),
    editable(t("Perluas pilihan ke struktur sintaks induk", "Expand the selection to the parent syntax node"), "codeSelectParent"),
    editable(t("Kurangi / tambah indentasi", "Decrease / increase indentation"), "codeIndentLess", "codeIndentMore"),
    editable(t("Sesuaikan indentasi pilihan", "Reindent the selection"), "codeIndent"),
    editable(t("Hapus baris", "Delete the line"), "codeDeleteLine"),
    editable(t("Lompat ke kurung pasangannya", "Jump to the matching bracket"), "codeMatchingBracket"),
    editable(t("Aktifkan / hapus komentar baris", "Toggle line comments"), "codeLineComment"),
    editable(t("Aktifkan / hapus komentar blok", "Toggle block comments"), "codeBlockComment"),
    editable(t("Alihkan mode fokus dengan Tab", "Toggle Tab focus mode"), "codeTabFocus"),
  ] },
  { id: "workspace", title: t("Browser dan orkestrasi", "Browser and orchestration"), rows: [
    editable(t("Batalkan pemilihan elemen browser", "Cancel browser element picking"), "browserCancel"),
    editable(t("Ubah lebar chat atau browser saat pembatas difokuskan", "Resize the chat or browser while its divider is focused"), "panelWider", "panelNarrower"),
    editable(t("Kembalikan lebar chat atau browser dari pembatas", "Reset the chat or browser width from its divider"), "panelReset"),
    editable(t("Pindah worker di peta agent", "Move between workers on the agent map"), "workerPrevious", "workerNext"),
    editable(t("Geser node diagram orkestrasi", "Move an orchestration diagram node"), "diagramUp", "diagramDown", "diagramLeft", "diagramRight"),
    editable(t("Geser node diagram dengan langkah kecil", "Move a diagram node in smaller steps"), "diagramFineUp", "diagramFineDown", "diagramFineLeft", "diagramFineRight"),
  ] },
  { id: "text", title: t("Pintasan teks sistem", "System text shortcuts"), rows: [
    reference(t("Potong teks", "Cut text"), `${mod} + X`),
    reference(t("Salin teks", "Copy text"), `${mod} + C`),
    reference(t("Tempel teks", "Paste text"), `${mod} + V`),
    reference(t("Pilih semua teks", "Select all text"), `${mod} + A`),
  ] },
]);
</script>

<template>
  <div class="grid gap-5">
    <div class="flex flex-wrap items-center justify-between gap-3">
      <p class="text-sm text-muted-foreground">{{ t("Klik kombinasi tombol untuk merekam pintasan baru.", "Click a key combination to record a new shortcut.") }}</p>
      <Button variant="outline" @click="resetAll">{{ t("Pulihkan semua pintasan", "Reset all shortcuts") }}</Button>
    </div>
    <section v-for="group in groups" :key="group.id" class="rounded-[15px] border bg-card p-4 sm:p-6">
      <h2 class="mb-4 text-xl font-bold">{{ group.title }}</h2>
      <template v-if="group.id === 'terminal'">
        <FieldGroup class="mb-4 gap-4">
          <SettingRow v-for="(row, key) in terminalRows" :id="row.id" :key="key" :label="row.label" :description="row.description">
            <ShortcutInput :id="row.id" v-model="termConfig[key]" :taken="[...terminalKeys(key), ...reservedShortcuts()]" />
          </SettingRow>
        </FieldGroup>
      </template>
      <div class="divide-y" :class="{ 'border-t': group.id === 'terminal' }">
        <div v-for="row in group.rows" :key="row.label" class="py-2.5">
          <SettingRow v-if="'actions' in row" :id="`shortcut-${row.actions[0]}-0`" :label="row.label">
            <div class="flex flex-wrap justify-end gap-2">
              <template v-for="action in row.actions" :key="action">
                <ShortcutInput
                  v-for="(key, index) in shortcutKeys(action)"
                  :id="`shortcut-${action}-${index}`"
                  :key="index"
                  :label="`${row.label} (${defaultShortcutLabel(action, index)})`"
                  :model-value="key"
                  :taken="taken(action, index)"
                  :allow-unmodified="!isGlobalShortcut(action)"
                  class="min-w-20 flex-1 basis-28"
                  @update:model-value="setShortcut(action, index, $event)"
                />
              </template>
            </div>
          </SettingRow>
          <div v-else class="flex flex-wrap items-center justify-between gap-2 text-sm">
            <span>{{ row.label }}</span>
            <Badge v-for="key in row.keys" :key="key" as-child variant="outline"><kbd class="font-mono">{{ key }}</kbd></Badge>
          </div>
        </div>
      </div>
      <div v-if="group.id === 'terminal'" class="mt-3 flex justify-end">
        <Button variant="outline" @click="resetTermShortcuts">{{ t("Pulihkan pintasan terminal", "Reset terminal shortcuts") }}</Button>
      </div>
    </section>
  </div>
</template>
