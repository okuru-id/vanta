import { computed, nextTick } from "vue";
import { flushDb, useDb } from "@/lib/db";
import type { AcpPromptResult } from "@/types";
import type { SessionContext } from "./sessionContext";

interface LegacyThreadTokens {
  agent: string;
  input: number;
  output: number;
  cacheRead: number;
  cacheWrite: number;
  contextUsed: number;
  contextSize: number;
  cost: number;
  turns: number;
  updated: number;
}

interface AgentUsage {
  tokens: number;
  turns: number;
  cost: number;
  contextUsed: number;
  contextSize: number;
  contextUpdated: number;
  session?: SessionContext;
}
interface ThreadUsage { agents: Record<string, AgentUsage> }
type StoredThreadUsage = ThreadUsage | LegacyThreadTokens;
const KEY = "vanta-agent-token-usage";
const savedUsage = useDb<Record<string, StoredThreadUsage>>(KEY, {});

function agentsOf(usage: StoredThreadUsage | undefined): Record<string, AgentUsage> {
  if (!usage) return {};
  if ("agents" in usage) return usage.agents;
  // Data lama hanya punya satu profil. Pertahankan angka dan atribusi yang tersimpan.
  return { [usage.agent]: {
    tokens: usage.input + usage.output + usage.cacheRead + usage.cacheWrite,
    turns: usage.turns,
    cost: usage.cost,
    contextUsed: usage.contextUsed,
    contextSize: usage.contextSize,
    contextUpdated: usage.contextSize > 0 ? usage.updated : 0,
  } };
}

function agentUsage(thread: string, agent: string): AgentUsage {
  const saved = savedUsage.value[thread];
  if (!saved || !("agents" in saved)) savedUsage.value[thread] = { agents: agentsOf(saved) };
  const usage = savedUsage.value[thread] as ThreadUsage;
  if (!Object.prototype.hasOwnProperty.call(usage.agents, agent)) {
    usage.agents = { ...usage.agents, [agent]: { tokens: 0, turns: 0, cost: 0, contextUsed: 0, contextSize: 0, contextUpdated: 0 } };
  }
  return usage.agents[agent];
}

/** Konteks terakhir yang dilaporkan agent di thread, sampai sesi barunya melaporkan usage sendiri. */
export function savedAgentContext(thread: string, agent: string): ContextUsage | undefined {
  const saved = savedUsage.value[thread];
  const usage = saved && agentsOf(saved)[agent];
  if (!usage?.contextUpdated) return undefined;
  return { used: usage.contextUsed || undefined, size: usage.contextSize };
}

/** Statistik konteks per giliran agent di thread, dipulihkan saat beralih agent. */
export function savedAgentSession(thread: string, agent: string): SessionContext | undefined {
  const saved = savedUsage.value[thread];
  return saved ? agentsOf(saved)[agent]?.session : undefined;
}

export function saveAgentSession(thread: string, agent: string, session: SessionContext) {
  agentUsage(thread, agent).session = session;
}

export const usageByThread = computed(() => Object.entries(savedUsage.value).flatMap(([id, usage]) => {
  const agents = Object.entries(agentsOf(usage))
    .filter(([, agent]) => agent.tokens > 0 || agent.cost > 0 || agent.contextSize > 0)
    .map(([agent, data]) => ({ agent, ...data }))
    .sort((a, b) => b.tokens - a.tokens);
  return agents.length ? [{ id, agents, tokens: agents.reduce((sum, agent) => sum + agent.tokens, 0) }] : [];
}));

/** Angka mentah dari agent, apa adanya. */
export interface UsageReport {
  total?: number;
  input?: number;
  output?: number;
  cacheRead?: number;
  cacheWrite?: number;
  thought?: number;
}

const num = (value: unknown): number | undefined =>
  typeof value === "number" && Number.isFinite(value) && value >= 0 ? Math.round(value) : undefined;

const pick = (source: Record<string, unknown>, names: string[]) => {
  for (const name of names) {
    const value = num(source[name]);
    if (value !== undefined) return value;
  }
  return undefined;
};

/** Baca pemakaian dari bentuk apa pun yang dikirim agent (Anthropic, OpenAI, ACP). */
export function readUsage(usage: unknown): UsageReport | undefined {
  if (!usage || typeof usage !== "object") return undefined;
  const source = usage as Record<string, unknown>;
  const report: UsageReport = {
    total: pick(source, ["totalTokens", "total_tokens"]),
    input: pick(source, ["inputTokens", "input_tokens", "promptTokens", "prompt_tokens"]),
    output: pick(source, ["outputTokens", "output_tokens", "completionTokens", "completion_tokens"]),
    cacheRead: pick(source, ["cachedReadTokens", "cacheReadTokens", "cached_read_tokens", "cache_read_input_tokens", "cachedTokens", "cached_tokens", "cacheRead"]),
    cacheWrite: pick(source, ["cachedWriteTokens", "cacheWriteTokens", "cached_write_tokens", "cache_creation_input_tokens", "cacheWrite"]),
    thought: pick(source, ["thoughtTokens", "thought_tokens"]),
  };
  return Object.values(report).some((value) => value !== undefined) ? report : undefined;
}

export function readPromptUsage(result: AcpPromptResult | null) {
  return readUsage(result?.usage) ?? readUsage(result?._meta?.usage) ?? readUsage(result?._meta?.quota?.token_count);
}

const usageFields = ["total", "input", "output", "cacheRead", "cacheWrite", "thought"] as const;
export type TurnUsage = ReturnType<ReturnType<typeof trackTokenSession>["startTurn"]>;

/** Setiap sesi ACP punya snapshot konteks dan biaya kumulatif sendiri. */
export interface ContextUsage {
  used?: number;
  size: number;
}

export function trackTokenSession(thread: string, agent: string) {
  let used: number | undefined;
  let contextUpdates = 0;
  let size = 0;
  let cost = 0;
  return {
    recordContext(report: { used?: number; size?: number; cost?: { amount?: number; currency?: string } | null }): ContextUsage | undefined {
      const usedNow = num(report.used);
      const sizeNow = num(report.size);
      const amount = report.cost?.amount;
      const nextCost = report.cost?.currency === "USD" && typeof amount === "number" && Number.isFinite(amount) ? Math.max(cost, amount) : cost;
      const costDelta = nextCost - cost;
      cost = nextCost;
      if (usedNow === undefined && sizeNow === undefined && !costDelta) return;
      const usage = agentUsage(thread, agent);
      usage.cost += costDelta;
      if (usedNow === undefined && sizeNow === undefined) return;
      if (usedNow !== undefined) {
        used = usedNow;
        contextUpdates += 1;
      }
      size = sizeNow ?? size;
      if (used !== undefined) usage.contextUsed = used;
      usage.contextSize = size;
      usage.contextUpdated = Date.now();
      return { used, size };
    },

    startTurn() {
      const startContextUsed = used ?? 0;
      const startContextUpdates = contextUpdates;
      let snapshot: UsageReport = {};
      let prior: UsageReport = {};
      let completed = 0;
      let reported = false;
      let estimated = false;
      let finished = false;
      let previousTotal = 0;
      let recorded = 0;
      let recordedIn: AgentUsage | undefined;
      function record(report: UsageReport, final = false) {
        reported = true;
        estimated = false;
        // Jika hasil akhir memuat kedua komponen, total sementara sudah kedaluwarsa.
        if (final && report.input !== undefined && report.output !== undefined) delete snapshot.total;
        for (const field of usageFields) {
          const value = report[field];
          if (value !== undefined) snapshot[field] = final ? value : Math.max(value, snapshot[field] ?? 0);
        }
        // Preferensi total eksplisit menghindari penjumlahan ulang cache atau thought yang sudah termasuk.
        const total = completed + (snapshot.total ?? (
          (snapshot.input ?? 0) + (snapshot.output ?? 0) + (snapshot.cacheRead ?? 0) + (snapshot.cacheWrite ?? 0) + (snapshot.thought ?? 0)
        ));
        const delta = total - previousTotal;
        previousTotal = total;
        if (!delta) return;
        const usage = agentUsage(thread, agent);
        const before = recordedIn === usage ? recorded : 0;
        // Reset saat agent bekerja tidak memasukkan kembali token yang sudah dilaporkan.
        recorded = Math.max(0, before + delta);
        recordedIn = usage;
        usage.tokens += recorded - before;
        usage.turns += Number(recorded > 0) - Number(before > 0);
      }
      // Fallback bila agent hanya mengirim usage_update konteks tanpa usage per prompt.
      function finish() {
        if (finished || reported) return;
        finished = true;
        if (contextUpdates === startContextUpdates || used === undefined) return;
        const delta = used - startContextUsed;
        if (delta <= 0) return;
        record({ total: delta }, true);
        estimated = true;
      }
      function counters() {
        const result = { ...prior };
        for (const field of usageFields) {
          const value = snapshot[field];
          if (value !== undefined) result[field] = (result[field] ?? 0) + value;
        }
        return result;
      }
      return {
        record,
        finish,
        get context() { return contextUpdates > startContextUpdates ? used : undefined; },
        get report() { return reported && !estimated ? counters() : undefined; },
        get tokens() { return reported ? previousTotal : null; },
        get estimated() { return estimated; },
        // Permintaan lanjutan otomatis masih bagian dari prompt yang sama.
        continuePrompt() {
          prior = counters();
          completed = previousTotal;
          snapshot = {};
        },
      };
    },
  };
}

/** Total gabungan semua thread dan semua agent. */
export const tokenTotals = computed(() => {
  const byAgent = new Map<string, { agent: string; tokens: number }>();
  let sum = 0;
  let turns = 0;
  let cost = 0;
  for (const thread of usageByThread.value) {
    for (const usage of thread.agents) {
      sum += usage.tokens;
      turns += usage.turns;
      cost += usage.cost;
      const agent = byAgent.get(usage.agent) ?? { agent: usage.agent, tokens: 0 };
      agent.tokens += usage.tokens;
      byAgent.set(usage.agent, agent);
    }
  }
  const agents = [...byAgent.values()].sort((a, b) => b.tokens - a.tokens);
  return { tokens: sum, turns, cost, threads: usageByThread.value.length, agents };
});

export async function flushTokenUsage() {
  await nextTick();
  await flushDb(KEY);
}

export function resetTokenUsage() {
  savedUsage.value = {};
  return flushTokenUsage();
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
