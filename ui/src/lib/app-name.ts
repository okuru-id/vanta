import type { IBuffer } from "@xterm/xterm";

// Nama app untuk judul tab, dibaca dari baris prompt di layar. Jadi cara yang sama berlaku untuk
// shell lokal dan SSH (prosesnya ada di server).

/** Prompt shell yang umum (`user@host:~$ `, `[root@x ~]# `, `kurob in ~ λ `, `➜  app git:(main) ✗ `), lalu perintahnya. */
const PROMPT = /^(?:➜\s+\S+\s+(?:git:\(\S*\)\s+(?:✗\s+)?)?|.*?(?:[$#>❯λ»›]|(?:^|\D)%)\s+)(.*)$/;
/** Prompt milik app, bukan shell: Python, MySQL, MariaDB, psql, dan sejenisnya. */
const APP_PROMPT = /^(?:>+ |\S+> |.*\]> |\S+[=-][#>] )/;

/** Perintah setelah prompt shell; "" = prompt masih kosong, null = bukan prompt shell. */
function commandIn(line: string) {
  return APP_PROMPT.test(line) ? null : (PROMPT.exec(line)?.[1] ?? null);
}

/** Baris ke-`y`, digabung dengan awalnya bila terlalu panjang untuk satu baris. `end` = kolom terakhir. */
function lineAt(buffer: IBuffer, y: number, end?: number) {
  let row = buffer.getLine(y);
  let line = row?.translateToString(end === undefined, 0, end) ?? "";
  while (row?.isWrapped && (row = buffer.getLine(--y))) line = row.translateToString() + line;
  return line;
}

/** Kursor ada di prompt shell yang masih kosong, jadi tidak ada app yang berjalan. */
export function atPrompt(buffer: IBuffer) {
  return commandIn(lineAt(buffer, buffer.baseY + buffer.cursorY, buffer.cursorX)) === "";
}

/** App yang dijalankan dari baris di atas kursor. Hanya namanya: argumennya bisa berisi password. */
export function startedApp(buffer: IBuffer) {
  return appName(commandIn(lineAt(buffer, buffer.baseY + buffer.cursorY - 1)) ?? "");
}

/** Dalam rangkaian perintah, yang dipakai adalah yang terakhir (mis. `cd app && npm run dev`). */
export function appName(command: string) {
  const last = command.replace(/"[^"]*"|'[^']*'/g, "_").split(/&&|\|\||[;|]/).pop()!.trim();
  // Lewati VAR=nilai, juga sudo dan sejenisnya beserta opsinya.
  const name = last
    .replace(/^(?:(?:\w+=\S*|(?:sudo|doas|env|time|nohup|exec|command)(?:\s+(?:-[ugCh]\s+\S+|-\S+))*)\s+)+/, "")
    .split(/\s/, 1)[0]
    .split(/[\\/]/)
    .pop()!
    .replace(/\.exe$/i, "");
  return /^\w[\w.+-]*$/.test(name) ? name : "";
}
