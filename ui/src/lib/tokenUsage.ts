// Pemakaian token agent, dijumlahkan per thread lalu ditampilkan di footer.
// Sumbernya hanya laporan agent sendiri (`session/update` jenis `usage_update`,
// `_meta.usage`, atau `usage` di hasil prompt). Agent yang tidak melaporkan
// tidak dikira-kira: nilainya tetap 0 dan UI menandainya belum ada data.
import { computed } from "vue";
import { useDb } from "@/lib/db";
import type { AcpTokenUsage } from "@/types";

export interface ThreadTokens {
  /** Id profil agent yang terakhir melaporkan. */
  agent: string;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  /** Snapshot context window terakhir; 0 bila agent tidak melaporkannya. */
  contextUsed: number;
  contextSize: number;
  /** Biaya kumulatif dalam USD bila agent melaporkannya. */
  cost: number;
  /** Jumlah giliran yang melaporkan pemakaian. */
  turns: number;
  /** Waktu laporan terakhir (ms). */
  updated: number;
}

export const threadTokens = useDb<Record<string, ThreadTokens>>("vanta-agent-token-usage", {});

const empty = (agent: string): ThreadTokens => ({
  agent, input: 0, output: 0, cacheRead: 0, cacheWrite: 0,
  contextUsed: 0, contextSize: 0, cost: 0, turns: 0, updated: 0,
});

/** Angka mentah dari agent, apa adanya. */
export interface UsageReport {
  input?: number;
  output?: number;
  cacheRead?: number;
  cacheWrite?: number;
  contextUsed?: number;
  contextSize?: number;
  cost?: number;
}

const num = (value: unknown): number | undefined =>
  typeof value === "number" && Number.isFinite(value) && value >= 0 ? Math.round(value) : undefined;

const pick = (source: Record<string, unknown> | null | undefined, names: string[]) => {
  if (!source) return undefined;
  for (const name of names) {
    const value = num(source[name]);
    if (value !== undefined) return value;
  }
  return undefined;
};

/** Baca pemakaian dari bentuk apa pun yang dikirim agent (Anthropic, OpenAI, ACP). */
export function readUsage(usage: AcpTokenUsage | Record<string, unknown> | null | undefined): UsageReport | undefined {
  if (!usage || typeof usage !== "object") return undefined;
  const source = usage as Record<string, unknown>;
  const report: UsageReport = {
    input: pick(source, ["inputTokens", "input_tokens", "promptTokens", "prompt_tokens"]),
    output: pick(source, ["outputTokens", "output_tokens", "completionTokens", "completion_tokens"]),
    cacheRead: pick(source, ["cacheReadTokens", "cache_read_input_tokens", "cachedTokens", "cached_tokens", "cacheRead"]),
    cacheWrite: pick(source, ["cacheWriteTokens", "cache_creation_input_tokens", "cacheWrite"]),
  };
  return Object.values(report).some((value) => value !== undefined) ? report : undefined;
}

/** Satu permintaan model bisa dilaporkan berkali-kali dengan angka kumulatif;
 *  simpan angka terakhir per giliran supaya penjumlahannya tidak dobel. */
const turnSnapshots = new Map<string, UsageReport>();

export function recordUsage(threadId: string, agent: string, turnKey: string, report: UsageReport) {
  const snapKey = `${threadId}#${turnKey}`;
  const previous = turnSnapshots.get(snapKey) ?? {};
  const delta: UsageReport = {};
  let grows = false;
  for (const field of ["input", "output", "cacheRead", "cacheWrite"] as const) {
    const next = report[field];
    if (next === undefined) continue;
    const before = previous[field] ?? 0;
    // Angka mundur berarti giliran baru memakai kunci yang sama: hitung ulang dari nol.
    const step = next >= before ? next - before : next;
    if (step > 0) grows = true;
    delta[field] = step;
  }
  turnSnapshots.set(snapKey, { ...previous, ...report });
  if (turnSnapshots.size > 400) turnSnapshots.delete(turnSnapshots.keys().next().value as string);
  if (!grows) return;
  const usage = (threadTokens.value[threadId] ??= empty(agent));
  usage.agent = agent;
  usage.input += delta.input ?? 0;
  usage.output += delta.output ?? 0;
  usage.cacheRead += delta.cacheRead ?? 0;
  usage.cacheWrite += delta.cacheWrite ?? 0;
  usage.turns += 1;
  usage.updated = Date.now();
}

/** Snapshot context window dan biaya: bukan angka kumulatif, jadi ditimpa. */
export function recordContext(threadId: string, agent: string, report: UsageReport) {
  if (report.contextUsed === undefined && report.contextSize === undefined && report.cost === undefined) return;
  const usage = (threadTokens.value[threadId] ??= empty(agent));
  usage.agent = agent;
  if (report.contextUsed !== undefined) usage.contextUsed = report.contextUsed;
  if (report.contextSize !== undefined) usage.contextSize = report.contextSize;
  if (report.cost !== undefined) usage.cost = report.cost;
  usage.updated = Date.now();
}

export const total = (usage: ThreadTokens) => usage.input + usage.output + usage.cacheRead + usage.cacheWrite;

/** Total gabungan semua thread dan semua agent. */
export const tokenTotals = computed(() => {
  const byAgent = new Map<string, number>();
  let sum = 0;
  let turns = 0;
  let cost = 0;
  let threads = 0;
  for (const usage of Object.values(threadTokens.value)) {
    const tokens = total(usage);
    if (!tokens && !usage.cost) continue;
    threads += 1;
    sum += tokens;
    turns += usage.turns;
    cost += usage.cost;
    byAgent.set(usage.agent, (byAgent.get(usage.agent) ?? 0) + tokens);
  }
  const agents = [...byAgent].map(([agent, tokens]) => ({ agent, tokens })).sort((a, b) => b.tokens - a.tokens);
  return { tokens: sum, turns, cost, threads, agents };
});

export function resetTokenUsage() {
  turnSnapshots.clear();
  threadTokens.value = {};
}

const formatters = new Map<string, Intl.NumberFormat>();
/** Angka ringkas untuk footer: 1.2k, 3.4M. */
export function formatTokens(tokens: number, lang = "en") {
  const shrink = (value: number, unit: string) => {
    const fixed = value >= 100 ? 0 : 1;
    return `${new Intl.NumberFormat(lang, { maximumFractionDigits: fixed }).format(value)}${unit}`;
  };
  if (tokens >= 1_000_000) return shrink(tokens / 1_000_000, "M");
  if (tokens >= 1_000) return shrink(tokens / 1_000, "k");
  return String(Math.round(tokens));
}

/** Angka lengkap dengan pemisah ribuan. */
export function fullTokens(tokens: number, lang = "en") {
  let format = formatters.get(lang);
  if (!format) {
    format = new Intl.NumberFormat(lang);
    formatters.set(lang, format);
  }
  return format.format(Math.round(tokens));
}

/** `1.234 dari 200.000` untuk context window. */
export function formatContext(used: number, size: number, lang = "en") {
  const left = `${fullTokens(used, lang)} / ${fullTokens(size, lang)}`;
  return size > 0 ? `${left} (${Math.round((used / size) * 100)}%)` : left;
}
