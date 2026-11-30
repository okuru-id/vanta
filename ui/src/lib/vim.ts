import type { IBuffer } from "@xterm/xterm";
import { t } from "@/lib/i18n";

// Vim dikenali dari isi layar, bukan dari prosesnya. Jadi cara yang sama berlaku untuk SSH
// (prosesnya ada di server) dan `sudo vim`.

/** vi/vim/nvim sebagai perintah, bukan sebagai argumen app layar penuh lain (mis. `man vim`). */
const COMMAND =
  /^(?!.*(?:^|\s)(?:man|less|more|most|bat|git|tig|nano|emacs|tmux|screen|watch|top|htop)\s).*(?:^|\s)(?:\S*bin\/)?(?:nvim|vimdiff|vim|vi)(?:\.(?:basic|tiny|nox))?(?:\s|$)/;

/** Pesan Vim saat file dibuka (`"a.txt" 60L, 171B`, `"a.txt" [New]`), atau baris status vi BusyBox. */
const MESSAGE =
  /^["<].*" (?:\[[^\]]*\]\s*)*(?:\d+L, \d+[BC]|\d+ lines?, \d+ (?:bytes?|characters?))|^".*" \[New(?: File)?\]|^[-IR] \S.* \d+\/\d+ \d+%$/;

/** Layar pembuka bila dijalankan tanpa file. */
const SPLASH = /^~\s+(?:VIM - Vi IMproved|NVIM v\d)/;

/** Perintah terakhir di layar biasa (prompt + perintah) menjalankan Vim. */
export function runsVim(normal: IBuffer): boolean {
  let y = normal.baseY + normal.cursorY;
  let line = "";
  for (; y >= 0; y--) {
    const row = normal.getLine(y);
    if (!row) return false;
    // Perintah panjang terpotong jadi beberapa baris.
    line = row.translateToString(!line) + line;
    if (row.isWrapped) continue;
    // Di antara perintah dan app-nya bisa ada pertanyaan password sudo.
    if (line.trim() && !/^(?:\[sudo|Sorry, try again)/.test(line)) break;
    line = "";
  }
  // Setelah `:!perintah`, Vim menunggu Enter di layar biasa sebelum kembali.
  if (/^Press ENTER or type command to continue/.test(line)) return true;
  // Dalam pipa, yang memakai layar adalah perintah terakhir (mis. `apt show vim | less`).
  return line.split(/&&|\|\||;/).some((cmd) => COMMAND.test(cmd.split("|").pop()!));
}

/** Layar penuh ini tampilan awal Vim. Untuk alias, `git commit`, `crontab -e`, dan sejenisnya. */
export function showsVim(screen: IBuffer, rows: number): boolean {
  const text = (i: number) => screen.getLine(screen.baseY + i)?.translateToString(true) ?? "";
  if (MESSAGE.test(text(rows - 1))) return true;
  for (let i = 0; i < rows; i++) if (SPLASH.test(text(i))) return true;
  return false;
}

/** Yang paling sering dipakai lebih dulu: saat ringkas, hanya baris pertama yang tampil. */
export const vimKeys = (): [key: string, label: string][] => [
  ["i", t("mulai mengetik", "start typing")],
  ["Esc", t("selesai mengetik", "stop typing")],
  [":w", t("simpan", "save")],
  [":wq", t("simpan & keluar", "save & quit")],
  [":q!", t("keluar tanpa simpan", "quit without saving")],
  ["u", t("urungkan", "undo")],
  ["Ctrl+R", t("ulangi", "redo")],
  ["dd", t("potong baris", "cut line")],
  ["yy", t("salin baris", "copy line")],
  ["p", t("tempel", "paste")],
  [t("/teks", "/text"), t("cari", "search")],
  ["n / N", t("hasil berikutnya / sebelumnya", "next / previous match")],
  [t(":%s/lama/baru/gc", ":%s/old/new/gc"), t("ganti semua, dengan konfirmasi", "replace all, with confirmation")],
  ["o", t("baris baru di bawah", "new line below")],
  ["x", t("hapus huruf", "delete character")],
  ["dw", t("hapus kata", "delete word")],
  ["cw", t("ganti kata", "change word")],
  ["D", t("hapus sampai akhir baris", "delete to end of line")],
  ["v / V", t("pilih huruf / baris, lalu y salin atau d potong", "select characters / lines, then y to copy or d to cut")],
  [">> / <<", t("geser baris ke kanan / kiri", "indent / unindent line")],
  [".", t("ulangi perubahan terakhir", "repeat the last change")],
  ["w / b", t("kata berikutnya / sebelumnya", "next / previous word")],
  ["0 / $", t("awal / akhir baris", "start / end of line")],
  ["gg / G", t("awal / akhir file", "start / end of file")],
  [":12", t("ke baris 12", "go to line 12")],
  [":set nu", t("tampilkan nomor baris", "show line numbers")],
];
