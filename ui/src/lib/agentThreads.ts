import { useDb } from "@/lib/db";
import { invoke } from "@tauri-apps/api/core";
import { appDataDir, join } from "@tauri-apps/api/path";
import type { AcpPlanEntry, AcpToolCall } from "@/types";

export interface AgentProfile {
  id: string;
  name: string;
  command: string;
  cwd: string;
  /** Nama variabel lingkungan; nilainya disimpan di keyring (lihat `readAgentEnv`). */
  envKeys?: string[];
  /** Akun Antigravity (agy); kosong = akun bawaan. Lihat `agyAccountDir`. */
  account?: string;
  /** Semua permintaan izin tool disetujui otomatis (agy juga dijalankan dengan --dangerously-skip-permissions). */
  bypass?: boolean;
}

export interface AgentThread {
  id: string;
  parentId?: string;
  pendingTask?: string;
  profile: AgentProfile;
  cwd: string;
  title: string;
  /** Id profil agent yang pernah dipakai di thread ini, urut pemakaian (untuk tumpukan ikon). */
  agents?: string[];
}

export type AgentEntry =
  | { role: "user" | "agent" | "thought" | "system" | "report"; text: string; id?: string; /** Path lampiran pesan user. */ files?: string[]; /** Id profil asal dan tujuan saat ganti agent. */ switch?: [string, string] }
  | { role: "tool"; tool: AcpToolCall }
  | { role: "plan"; plan: AcpPlanEntry[] };

export interface ThreadState {
  running: boolean;
  busy: boolean;
  connecting: boolean;
  permission: boolean;
}

export const presets: AgentProfile[] = [
  ["Claude", "npx -y @agentclientprotocol/claude-agent-acp"],
  ["Codex", "npx -y @agentclientprotocol/codex-acp"],
  ["Pi", "npx -y pi-acp"],
  ["OpenCode", "opencode acp"],
  ["Gemini CLI", "gemini --acp"],
  ["Antigravity", "agy acp"],
  ["MiniMax Code", "mcode acp"],
  ["Qoder", "qodercli --acp"],
].map(([name, command]) => ({ id: name, name, command, cwd: "" }));

/** Agent ACP yang dikenal, untuk "Tambah dari preset". `env` = variabel yang biasanya diperlukan. */
export const catalog = [
  { name: "Claude", command: "npx -y @agentclientprotocol/claude-agent-acp", env: ["ANTHROPIC_API_KEY"] },
  { name: "Codex", command: "npx -y @agentclientprotocol/codex-acp", env: ["OPENAI_API_KEY"] },
  { name: "Gemini CLI", command: "gemini --acp", env: ["GEMINI_API_KEY"] },
  { name: "Antigravity", command: "agy acp", env: [] },
  { name: "MiniMax Code", command: "mcode acp", env: [] },
  { name: "Qoder", command: "qodercli --acp", env: [] },
  { name: "Qwen Code", command: "qwen --experimental-acp", env: ["OPENAI_API_KEY", "OPENAI_BASE_URL", "OPENAI_MODEL"] },
  { name: "OpenCode", command: "opencode acp", env: [] },
  { name: "Goose", command: "goose acp", env: [] },
  { name: "Auggie", command: "auggie --acp", env: [] },
  { name: "Pi", command: "npx -y pi-acp", env: [] },
];

/** Daftar profil bersama untuk halaman Agent dan Preferensi. */
export const agentProfiles = useDb<AgentProfile[]>("vanta-agent-profiles", presets);
// Preset baru (mis. Antigravity, MiniMax Code) ditambahkan sekali ke daftar yang sudah tersimpan.
// Yang sudah pernah ditawarkan dicatat, jadi preset yang dihapus pengguna tidak muncul lagi.
const offered = useDb<string[]>("vanta-agent-presets-offered", ["Claude", "Codex", "Pi", "OpenCode", "Gemini CLI"]);
const fresh = presets.filter((p) => !offered.value.includes(p.id));
if (fresh.length) {
  agentProfiles.value = [...agentProfiles.value, ...fresh.filter((p) => !agentProfiles.value.some((x) => x.id === p.id || x.command === p.command))];
  offered.value = [...offered.value, ...fresh.map((p) => p.id)];
}

// Nilai variabel lingkungan (sering berisi API key) disimpan di tabel rahasia vanta.db (lewat vault_value), bukan di kv.
const envId = (id: string) => `agent-env:${id}`.slice(0, 80);
export async function readAgentEnv(id: string): Promise<Record<string, string>> {
  try {
    return JSON.parse(await invoke<string>("vault_value", { id: envId(id), action: "read", value: null }));
  } catch {
    return {};
  }
}
export async function writeAgentEnv(id: string, env: Record<string, string>) {
  if (Object.keys(env).length) await invoke("vault_value", { id: envId(id), action: "write", value: JSON.stringify(env) });
  else await invoke("vault_value", { id: envId(id), action: "delete", value: null }).catch(() => {});
}

let sequence = Date.now() * 1000;
export const nextRun = () => ++sequence;

export function delegationInstructions(profiles: AgentProfile[]) {
  return [
    "You are the coordinator of a local Vanta project. Answer the user's request directly unless delegating useful work.",
    "To delegate, end your response with a fenced vanta-delegate block containing one JSON object with profileId and task strings.",
    "Vanta will show the proposal to the user, run the approved child in this working folder, and return its result to you.",
    "Available profiles (id and name): " + JSON.stringify(profiles.map(({ id, name }) => ({ id, name }))),
  ].join("\n");
}

export function readDelegation(text: string, profiles: AgentProfile[]) {
  const match = /(?:^|\n)```vanta-delegate\s*\n([^]*?)\n```\s*$/.exec(text);
  if (!match) return;
  try {
    const { profileId, task } = JSON.parse(match[1]);
    if (typeof task === "string" && task.trim() && profiles.some(p => p.id === profileId)) {
      return { profileId: String(profileId), task: task.trim(), message: text.slice(0, match.index).trimEnd() };
    }
  } catch { /* Teks biasa jika format balasan tidak sesuai. */ }
}

// Multi akun Antigravity: agy menyimpan login di keyring sistem (satu slot untuk semua) atau di
// file token dalam folder gemini (~/.gemini). Jadi tiap akun mendapat keyring sendiri (sesi D-Bus
// + gnome-keyring, Linux) dan folder gemini sendiri (`<folder akun>/.gemini`).
export const isAgy = (command: string) => /^agy(\s|$)/.test(command.trim());
const slug = (s: string) => s.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "akun";
export async function agyAccountDir(account: string) {
  return join(await appDataDir(), "agy-accounts", slug(account));
}
const quote = (s: string) => `'${s.replace(/'/g, "'\\''")}'`;
/** Jalankan `command` dengan keyring akun agy di `dir`. Keyring berpassword kosong agar bisa dibuka
 *  tanpa interaksi; isinya hanya login agy akun itu. */
function inAccount(dir: string, command: string, browser = false) {
  // Login: `gio`/`xdg-open` dibungkus agar membuka browser lewat D-Bus desktop asli
  // (VANTA_HOST_BUS); D-Bus sesi ini hanya untuk keyring akun.
  const open = browser
    ? `b="$XDG_DATA_HOME/bin"; mkdir -p "$b"; for c in gio xdg-open; do p=$(command -v $c) && printf '#!/bin/sh\\nDBUS_SESSION_BUS_ADDRESS="%s" exec %s "$@"\\n' "$VANTA_HOST_BUS" "$p" > "$b/$c" && chmod +x "$b/$c"; done; export PATH="$b:$PATH"; `
    : "";
  const inner = `mkdir -p "$XDG_DATA_HOME" && printf '' | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1; ${open}exec ${command}`;
  return `${browser ? 'VANTA_HOST_BUS="$DBUS_SESSION_BUS_ADDRESS" ' : ""}XDG_DATA_HOME=${quote(dir)} dbus-run-session -- sh -c ${quote(inner)}`;
}
/** Perintah saat agent dijalankan. Akun agy dipasang di depan perintah (bukan di lingkungan
 *  shell login), jadi hanya agy yang memakai folder config akun itu. */
export async function launchCommand(p: AgentProfile) {
  let command = p.command.trim();
  // Adapter Claude dari npx sering tanpa binary bawaan (dependensi opsional) dan gagal dengan
  // "Claude native binary not found"; pakai `claude` yang terpasang bila variabelnya belum diisi.
  if (/claude-(agent|code)-acp/.test(command) && !command.includes("CLAUDE_CODE_EXECUTABLE=")) {
    return `CLAUDE_CODE_EXECUTABLE="\${CLAUDE_CODE_EXECUTABLE:-$(command -v claude)}" ${command}`;
  }
  if (!isAgy(command)) return command;
  if (p.bypass && !command.includes("--dangerously-skip-permissions")) command += " --dangerously-skip-permissions";
  if (!p.account?.trim()) return command;
  const dir = await agyAccountDir(p.account);
  return inAccount(dir, `${command} --gemini-dir ${quote(dir + "/.gemini")}`);
}
export interface AgentQuota {
  label: string;
  remaining: number;
  /** Waktu reset: ISO (agy) atau detik unix (Codex). */
  resets?: string | number | null;
}
/** Claude tidak punya perintah kuota; jendela rate limit terakhir yang dikirim Claude ACP saat
 *  sesi (`usage_update._meta["_claude/rateLimit"].unifiedWindows`) disimpan per profil. */
export const claudeWindows = useDb<Record<string, Record<string, { utilization: number; resetsAt?: number }>>>("vanta-claude-quota", {});
const CLAUDE_LABELS: Record<string, string> = { five_hour: "5h", seven_day: "7d", seven_day_opus: "7d Opus", seven_day_sonnet: "7d Sonnet" };
export const isClaude = (command: string) => /claude/i.test(command);

/** Sisa kuota akun: agy dan Codex dibaca langsung (lihat `agent_quota` di acp.rs), Claude dari
 *  data sesi terakhir. */
export async function agentQuota(p: AgentProfile): Promise<AgentQuota[]> {
  if (isClaude(p.command)) {
    return Object.entries(claudeWindows.value[p.id] ?? {}).map(([type, w]) => ({
      label: CLAUDE_LABELS[type] ?? type,
      remaining: 1 - (w.utilization > 1 ? w.utilization / 100 : w.utilization),
      resets: w.resetsAt,
    }));
  }
  const kind = isAgy(p.command) ? "agy" : /\bcodex\b/.test(p.command) ? "codex" : "";
  if (!kind) return [];
  const command = kind === "agy" && p.account?.trim() ? await agyUsageCommand(p.account) : null;
  return invoke<AgentQuota[]>("agent_quota", { kind, command });
}
/** Perintah terminal untuk login akun agy (Google) di folder akunnya. */
export async function agyLoginCommand(account: string) {
  const dir = await agyAccountDir(account);
  return inAccount(dir, `agy acp --gemini-dir ${quote(dir + "/.gemini")} --login`, true);
}
/** `agy usage` tidak punya --gemini-dir, jadi HOME diarahkan ke folder akun (~/.gemini ikut). */
async function agyUsageCommand(account: string) {
  const dir = await agyAccountDir(account);
  return inAccount(dir, `env HOME=${quote(dir)} agy usage --json`);
}
/** Ambil tautan verifikasi akun Google dari pesan error `agy` (bila perlu verifikasi). */
export function agyVerificationUrl(message: string): string {
  if (!/verif|eligibility/i.test(message)) return "";
  return message.match(/https:\/\/[^\s"'<>]+/)?.[0]?.replace(/[.,;)]+$/, "") ?? "";
}
/** Cek ulang status verifikasi akun `agy` dan buka tautan verifikasi terbaru di browser bila masih diperlukan. */
export async function verifyAgyAccount(p: AgentProfile, fallbackUrl = ""): Promise<{ verified: boolean; url: string }> {
  try {
    await agentQuota(p);
    return { verified: true, url: "" };
  } catch (e) {
    const url = agyVerificationUrl(String(e)) || fallbackUrl;
    if (!url) throw e;
    await invoke("open_link", { url });
    return { verified: false, url };
  }
}
