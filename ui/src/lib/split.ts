import { invoke } from "@tauri-apps/api/core";
import type { Transfer } from "@/types";
import type { ProxyAgentLaunch } from "@/lib/proxy-apps";

// Satu tab terminal bisa dibagi jadi beberapa panel. Susunannya pohon biner, tetapi digambar
// sebagai daftar datar (`place`): panel tidak pernah pindah induk, jadi sesi SSH-nya tetap hidup.

export interface Split {
  /** true = berdampingan, false = atas-bawah. */
  row: boolean;
  /** Bagian untuk `a`, 0 sampai 1. */
  ratio: number;
  a: Layout;
  b: Layout;
}
/** Nomor panel, atau area yang dibagi dua. */
export type Layout = number | Split;

/** Posisi dalam persen. */
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type UbuntuUpgradeStatus =
  | { state: "opening" | "running" }
  | { state: "completed"; reboot_required: boolean }
  | { state: "failed"; exit_code: number | null };

export interface TermTab {
  key: number;
  /** ID profil SSH, atau kosong untuk shell lokal. Berlaku untuk semua panel. */
  id: string;
  name: string;
  root: Layout;
  /** Panel yang aktif. */
  pane: number;
  /** Snippet yang menunggu dikirim ke panel `pane` saat prompt siap. */
  snippet?: { pane: number; command: string };
  /** Tunggu tab MCP ditampilkan sebelum meminta input interaktif. */
  background?: boolean;
  ubuntuUpgrade?: UbuntuUpgradeStatus;
  /** App yang sedang berjalan di tiap panel. */
  apps: Record<number, string>;
  /** Tab ini menjalankan scp, bukan shell; tidak bisa dibagi. */
  transfer?: Transfer;
  /** CLI sementara yang diluncurkan dari ProxyFinder. */
  proxyAgent?: ProxyAgentLaunch;
}

let last = 0;

export function newTab(id: string, name: string, transfer?: Transfer): TermTab {
  const pane = ++last;
  return { key: ++last, id, name, root: pane, pane, apps: {}, transfer };
}

/** Mengikuti app di panel yang aktif. Nama server tetap tampil, supaya tab SSH tidak tertukar. */
export function tabTitle(tab: TermTab) {
  const app = tab.apps[tab.pane];
  return !app ? tab.name : tab.id ? `${app} · ${tab.name}` : app;
}

/** Ganti satu panel. `null` = hapus, dan tetangganya mengisi tempatnya. */
function replace(node: Layout, pane: number, to: Layout | null): Layout | null {
  if (typeof node === "number") return node === pane ? to : node;
  const a = replace(node.a, pane, to);
  const b = replace(node.b, pane, to);
  if (a === null || b === null) return a ?? b;
  node.a = a;
  node.b = b;
  return node;
}

function panes(node: Layout): number[] {
  return typeof node === "number" ? [node] : [...panes(node.a), ...panes(node.b)];
}

/** Bagi panel yang aktif; panel baru ada di kanan atau bawahnya. */
/** Sesi backend tiap panel shell lokal, untuk membaca folder kerjanya saat dibagi. */
export const paneSessions = new Map<number, number>();
/** Folder awal panel baru: sama dengan panel asal saat dibagi. */
export const paneDirs = new Map<number, string>();

export async function splitPane(tab: TermTab, row: boolean) {
  if (tab.transfer || tab.proxyAgent || tab.ubuntuUpgrade) return;
  const from = tab.pane;
  const session = tab.id ? 0 : paneSessions.get(from);
  const dir = session ? await invoke<string | null>("shell_cwd", { session }).catch(() => null) : null;
  if (!panes(tab.root).includes(from)) return; // panel asal ditutup selagi menunggu
  const pane = ++last;
  if (dir) paneDirs.set(pane, dir);
  tab.root = replace(tab.root, from, { row, ratio: 0.5, a: from, b: pane })!;
  tab.pane = pane;
}

/** Hasilnya false bila ini panel terakhir: tab-nya yang perlu ditutup. */
export function closePane(tab: TermTab, pane: number) {
  const i = panes(tab.root).indexOf(pane);
  const root = replace(tab.root, pane, null);
  if (root === null) return false;
  tab.root = root;
  const left = panes(root);
  if (tab.pane === pane) tab.pane = left[i] ?? left[i - 1];
  return true;
}

export function nextPane(tab: TermTab) {
  const all = panes(tab.root);
  tab.pane = all[(all.indexOf(tab.pane) + 1) % all.length];
}

/** Pindah ke panel di sebelahnya, kalau ada. `dx` dan `dy`: -1, 0, atau 1. */
export function focusPane(tab: TermTab, dx: number, dy: number) {
  const all = place(tab.root).panes;
  const { x, y, w, h } = all.find((p) => p.key === tab.pane)!.box;
  // Titik sedikit di luar tengah sisi panel. Bila jatuh tepat di pembatas, pilih yang kiri atau atas.
  const px = x + w / 2 + dx * (w / 2 + 0.01);
  const py = y + h / 2 + dy * (h / 2 + 0.01);
  const to = all.find(({ box: b }) => px > b.x && px <= b.x + b.w && py > b.y && py <= b.y + b.h);
  if (to) tab.pane = to.key;
}

export interface Bar {
  split: Split;
  /** Area yang dibagi. */
  box: Box;
}

/** Posisi setiap panel dan garis pembatas. */
export function place(
  node: Layout,
  box: Box = { x: 0, y: 0, w: 100, h: 100 },
): { panes: { key: number; box: Box }[]; bars: Bar[] } {
  if (typeof node === "number") return { panes: [{ key: node, box }], bars: [] };
  const { x, y, w, h } = box;
  const r = node.ratio;
  const a = place(node.a, node.row ? { x, y, w: w * r, h } : { x, y, w, h: h * r });
  const b = place(node.b, node.row ? { x: x + w * r, y, w: w * (1 - r), h } : { x, y: y + h * r, w, h: h * (1 - r) });
  return { panes: [...a.panes, ...b.panes], bars: [{ split: node, box }, ...a.bars, ...b.bars] };
}

/** Tab shell lokal yang disimpan: susunan panel dan folder kerja tiap panel. */
export interface SavedTab {
  name: string;
  root: Layout;
  pane: number;
  dirs: Record<number, string>;
}

/** Keadaan tab shell lokal sekarang, dengan folder kerja terbaru tiap panel. */
export async function saveLocalTabs(tabs: TermTab[]): Promise<SavedTab[]> {
  return Promise.all(
    tabs.filter((t) => !t.id && !t.transfer && !t.proxyAgent).map(async (t) => {
      const dirs: Record<number, string> = {};
      for (const p of panes(t.root)) {
        const session = paneSessions.get(p);
        const dir = (session && (await invoke<string | null>("shell_cwd", { session }).catch(() => null))) || paneDirs.get(p);
        if (dir) dirs[p] = dir;
      }
      return { name: t.name, root: t.root, pane: t.pane, dirs };
    }),
  );
}

/** Buka lagi tab yang disimpan. Nomor panel diganti baru, supaya tidak bentrok. */
export function restoreTab(saved: SavedTab): TermTab {
  const map = new Map<number, number>();
  const renumber = (node: Layout): Layout =>
    typeof node === "number" ? (map.set(node, ++last), last) : { ...node, a: renumber(node.a), b: renumber(node.b) };
  const root = renumber(saved.root);
  for (const [from, to] of map) if (saved.dirs[from]) paneDirs.set(to, saved.dirs[from]);
  return { key: ++last, id: "", name: saved.name, root, pane: map.get(saved.pane) ?? map.values().next().value!, apps: {} };
}
