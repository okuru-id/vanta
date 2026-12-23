// Pengaturan UI dimuat dari SQLite sebelum app di-mount. Riwayat dibaca saat thread dibuka.
import { invoke } from "@tauri-apps/api/core";
import { finished, toolCard, toolHasImage } from "./acpTimeline";
import { toolLength } from "./sessionContext";
import { flushStreams } from "./acpStream";
import type { AgentEntry } from "./agentThreads";
import { markRaw, effectScope, nextTick, ref, toRaw, watch, type EffectScope, type Ref } from "vue";

const PREFIX = "vanta-";
const HISTORY_PREFIX = "vanta-agent-history-";
const PROPOSAL_PREFIX = "vanta-agent-proposal-";
const cache = new Map<string, string>();
const failedWrites = new Set<string>();
const immediateWrites = new Set<Promise<void>>();
const pending = new Map<string, () => Promise<void>>();
const writing = new Map<string, Promise<void>>();
/** Satu ref per key, supaya komponen yang memakai key yang sama tetap sinkron. */
const refs = new Map<string, Ref<any>>();
const scopes = new Map<string, EffectScope>();

export async function initDb() {
  const rows = (await invoke<Record<string, string> | null>("kv_load_settings").catch(() => null)) ?? {};
  for (const [k, v] of Object.entries(rows)) cache.set(k, v);
  // Pindahkan data lama dari localStorage sekali.
  for (const k of Object.keys(localStorage)) {
    if (!k.startsWith(PREFIX)) continue;
    const v = localStorage.getItem(k);
    if (v != null && !cache.has(k)) {
      const threadData = k.startsWith(HISTORY_PREFIX) || k.startsWith(PROPOSAL_PREFIX);
      try {
        if (!threadData || await invoke<string | null>("kv_get", { key: k }) == null) {
          await invoke("kv_set", { key: k, value: v });
        }
      } catch { continue; }
      if (!threadData) cache.set(k, v);
    }
    localStorage.removeItem(k);
  }
}

/** Pengganti localStorage.getItem / setItem. */
export function dbGet(key: string) {
  void pending.get(key)?.().catch(() => {});
  return cache.get(key) ?? null;
}
export function dbSet(key: string, value: string | null) {
  if (value == null) cache.delete(key); else cache.set(key, value);
  const write = invoke<void>("kv_set", { key, value })
    .then(() => { failedWrites.delete(key); }, () => { failedWrites.add(key); })
    .finally(() => immediateWrites.delete(write));
  immediateWrites.add(write);
}

addEventListener("beforeunload", () => void flushDb());

/** Hapus key dari database dan dari memori (ref, watcher, cache), contoh riwayat thread yang dihapus. */
export async function dbDelete(key: string) {
  if (key.startsWith(HISTORY_PREFIX)) {
    const prefix = "acp-events/" + key.slice(HISTORY_PREFIX.length) + "/";
    const batches = [...new Set([...pending.keys(), ...writing.keys()])].filter(k => k.startsWith(prefix));
    await Promise.all(batches.map(flushDb));
    for (const batch of batches) pending.delete(batch);
  }
  await flushDb(key).catch(() => {});
  pending.delete(key);
  scopes.get(key)?.stop();
  scopes.delete(key);
  refs.delete(key);
  cache.delete(key);
  await invoke("kv_set", { key, value: null });
}

/** Simpan perubahan untuk satu key, atau tunggu seluruh penulisan sebelum aplikasi dikunci. */
export async function flushDb(key?: string) {
  if (key !== undefined) {
    await (pending.get(key)?.() ?? writing.get(key));
    return;
  }
  flushStreams();
  const writes = [...pending.values()].map(flush => flush());
  await Promise.allSettled([...writes, ...writing.values()]);
}

/** A failed or newly queued write must keep the UI alive. */
export async function prepareForSleep() {
  await nextTick();
  await Promise.all([flushDb(), ...immediateWrites]);
  await nextTick();
  return !failedWrites.size && !pending.size && !writing.size && !immediateWrites.size;
}

export function useDb<T>(key: string, initial: T, onError?: (e: unknown) => void, prepare?: (value: T) => void): Ref<T> {
  const known = refs.get(key);
  if (known) return known;
  let value = initial;
  const raw = cache.get(key);
  if (raw != null) {
    // Nilai string lama dari useStorage tersimpan apa adanya, bukan JSON.
    try { value = JSON.parse(raw); } catch { if (typeof initial === "string") value = raw as T; }
    if (typeof initial === "string" && typeof value !== "string") value = raw as T;
  }
  const state = ref(value) as Ref<T>;
  // Scope terpisah: tetap menyimpan walau komponen pertama yang memakainya sudah dilepas.
  const scope = effectScope(true);
  scope.run(() => watchDb(key, state, onError, false, prepare));
  scopes.set(key, scope);
  refs.set(key, state);
  return state;
}

function watchDb<T>(key: string, state: Ref<T>, onError?: (e: unknown) => void, threadData = false, prepare?: (value: T) => void) {
  // Mark immutable subtrees before Vue traverses the initial value or a replacement.
  const source = prepare ? () => {
    prepare(state.value);
    return state.value;
  } : state;
  watch(source, scheduleDbSave(key, state, onError, threadData), { deep: true });
}

function scheduleDbSave<T>(key: string, state: Ref<T>, onError?: (e: unknown) => void, threadData = false) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    clearTimeout(timer);
    pending.delete(key);
    const v = state.value == null ? null : JSON.stringify(threadData ? toRaw(state.value) : state.value);
    if (!threadData) {
      if (v == null) cache.delete(key); else cache.set(key, v);
    }
    const previous = writing.get(key);
    const persist = () => invoke<void>("kv_set", { key, value: v });
    const write = (previous ? previous.catch(() => {}).then(persist) : persist())
      .then(() => { failedWrites.delete(key); })
      .catch((e) => {
        failedWrites.add(key);
        onError?.(e);
        if (threadData) {
          // Pertahankan perubahan yang belum tersimpan sampai percobaan berikutnya.
          if (!pending.has(key) && writing.get(key) === write) pending.set(key, flush);
        }
        // Penulisan otomatis ditangani timer. Pemanggil flushDb(key) perlu tahu jika gagal.
        throw e;
      })
      .finally(() => { if (writing.get(key) === write) writing.delete(key); });
    writing.set(key, write);
    return write;
  };
  return () => {
    clearTimeout(timer);
    pending.set(key, flush);
    timer = setTimeout(() => void flush().catch(() => {}), 300);
  };
}

/** Jawaban AI lebih panjang dari ini diringkas di memori bila di luar jendela terakhir,
 *  sama seperti kartu tool; teks penuh diisi ulang saat rentangnya terlihat. */
const TEXT_PREVIEW_LIMIT = 4096;
const TEXT_PREVIEW_CHARS = 160;
/** Hasil tool lebih besar dari ini diganti kartu ringan selama giliran masih berjalan. */
const TOOL_CARD_LIMIT = 4096;
/** Entri terakhir tetap utuh karena agent mungkin masih memperbaruinya. */
const LIVE_TAIL = 6;

/** Chat memiliki riwayatnya selama masih terpasang. Hanya penulisan yang tertunda
 *  boleh menahan referensi setelah chat dilepas. */
export function useThreadChat<Proposal>(id: string, onSaveError: (e: unknown) => void) {
  const historyKey = HISTORY_PREFIX + id;
  const proposalKey = PROPOSAL_PREFIX + id;
  const keys = [historyKey, proposalKey];
  const entries = ref<AgentEntry[]>([]) as Ref<AgentEntry[]>;
  const proposal = ref<Proposal | null>(null) as Ref<Proposal | null>;
  const loaded = ref(false);
  const scope = effectScope(true);
  let closed = false;
  let loading: Promise<boolean> | undefined;
  const dirtyEntries = new Set<number>();
  let saveTimer: ReturnType<typeof setTimeout> | undefined;

  async function saveHistory(): Promise<void> {
    clearTimeout(saveTimer);
    const previous = writing.get(historyKey);
    if (previous) {
      await previous.catch(() => {});
      await (pending.get(historyKey)?.() ?? writing.get(historyKey));
      return;
    }

    const indexes = [...dirtyEntries];
    if (!indexes.length) return;
    const history = toRaw(entries.value);
    const updates = indexes.map((index): [number, string] => {
      const entry = toRaw(history[index]);
      // A collapsed card must never overwrite its full tool output.
      if (isPreview(entry) || (entry.role === "tool" && entry.tool.detailIndex != null)) {
        throw new Error("Cannot persist a history preview");
      }
      return [index, JSON.stringify(entry)];
    });
    dirtyEntries.clear();
    pending.delete(historyKey);
    const write = invoke<void>("chat_history_save", { thread: id, updates })
      .then(() => compactLive(updates))
      .catch(e => {
        for (const index of indexes) dirtyEntries.add(index);
        pending.set(historyKey, saveHistory);
        onSaveError(e);
        throw e;
      })
      .finally(() => writing.delete(historyKey));
    writing.set(historyKey, write);
    await write;
  }

  // A single turn can run for hours. Release its large tool results once they are saved.
  const largeTools = new Set<number>();
  function compactLive(updates: [number, string][]) {
    if (closed) return;
    for (const [index, json] of updates) if (json.length > TOOL_CARD_LIMIT) largeTools.add(index);
    for (const index of largeTools) {
      if (index >= entries.value.length - LIVE_TAIL) continue;
      const entry = toRaw(entries.value[index]);
      if (index < savedEnd || entry.role !== "tool" || entry.tool.detailIndex != null) largeTools.delete(index);
      else if (finished(entry.tool.status) && !dirtyEntries.has(index)) {
        entries.value[index] = markRaw({ role: "tool", tool: toolCard(entry.tool, index, toolLength(entry.tool)) });
        largeTools.delete(index);
      }
    }
  }

  // Rare: the agent updates a tool that is already a card. Restore the full result before changing it.
  const lateChanges = new Map<number, (() => void)[]>();
  async function changeCard(index: number, apply: () => void) {
    const waiting = lateChanges.get(index);
    if (waiting) return void waiting.push(apply);
    const queue = [apply];
    lateChanges.set(index, queue);
    try {
      const data = await invoke<ArrayBuffer>("chat_history_detail", { thread: id, index });
      if (closed) return;
      entries.value[index] = JSON.parse(new TextDecoder().decode(data));
      for (const change of queue) change();
      historyChanged(index);
    } catch (e) { onSaveError(e); }
    finally { lateChanges.delete(index); }
  }

  // Keep the original dirty indexes on retry and serialize their latest versions.
  function historyChanged(start: number, count = 1) {
    if (!loaded.value || closed || !count) return;
    for (let i = start; i < start + count; i++) dirtyEntries.add(i);
    clearTimeout(saveTimer);
    pending.set(historyKey, saveHistory);
    saveTimer = setTimeout(() => void saveHistory().catch(() => {}), 300);
  }

  function appendEntries(...items: AgentEntry[]) {
    const start = entries.value.length;
    entries.value.push(...items);
    historyChanged(start, items.length);
  }

  async function page(before?: number, visibleFrom?: number) {
    const data = await invoke<ArrayBuffer>("chat_history_page", { thread: id, before, visibleFrom });
    const result: { start: number; entries: AgentEntry[] } = JSON.parse(new TextDecoder().decode(data));
    if (!Array.isArray(result.entries) || !Number.isSafeInteger(result.start) || result.start < 0 ||
        (before && !result.entries.length) ||
        (before != null && result.start + result.entries.length !== before)) throw new Error("Invalid history page");
    for (const entry of result.entries) {
      if (entry.role !== "system") markRaw(entry);
    }
    return result;
  }

  // Keep absolute indexes stable for quotes, execution records and concurrent saves.
  const loads = new Map<number, Promise<number>>();
  const previews = new Map<number, AgentEntry>();
  let savedEnd = 0;
  let visibleStart = 0, visibleEnd = 0;
  function isPreview(entry: AgentEntry) {
    return entry.role === "tool" ? entry.tool.pendingCard : "pendingContent" in entry && entry.pendingContent;
  }
  function textPreview(entry: { text: string; promptTokens?: number | null; promptTokensEstimated?: boolean }): AgentEntry {
    return markRaw<AgentEntry>({
      role: "agent",
      text: entry.text.trim().slice(0, TEXT_PREVIEW_CHARS),
      promptTokens: entry.promptTokens,
      ...(entry.promptTokensEstimated && { promptTokensEstimated: true }),
      pendingContent: true,
    });
  }

  async function ensureCards(from: number, to: number) {
    visibleStart = from;
    visibleEnd = to;
    for (const [i, preview] of previews) {
      if (i >= from && i < to) continue;
      entries.value[i] = preview;
      previews.delete(i);
    }
    for (let i = Math.min(savedEnd, to) - 1; i >= from && !closed; i--) {
      if (i < visibleStart || i >= visibleEnd || !isPreview(entries.value[i])) continue;
      const before = i + 1;
      let loadingPage = loads.get(before);
      if (!loadingPage) {
        loadingPage = page(before, visibleStart).then(({ start, entries: cards }) => {
          if (closed) return start;
          cards.forEach((card, offset) => {
            const index = start + offset;
            if (index < visibleStart || index >= visibleEnd || !isPreview(entries.value[index])) return;
            previews.set(index, entries.value[index]);
            entries.value[index] = card;
          });
          return start;
        }).finally(() => loads.delete(before));
        loads.set(before, loadingPage);
      }
      i = await loadingPage;
    }
  }

  // Replace immutable entries only after their final version was committed.
  async function compactSaved(end: number) {
    if (end <= savedEnd || closed) return;
    await flushDb(historyKey);
    if (closed || dirtyEntries.size || writing.has(historyKey)) return;
    for (let i = savedEnd; i < end; i++) {
      const entry = entries.value[i];
      let preview: AgentEntry | undefined;
      if (entry.role === "tool") {
        // Match the initial SQLite index. Only visible tools need a card,
        // and scrolling away must release even newly completed cards.
        preview = markRaw<AgentEntry>({
          role: "tool", tool: { toolCallId: "", hasImage: toolHasImage(entry.tool), pendingCard: true },
        });
        entries.value[i] = preview;
        continue;
      } else if (entry.role === "user" && (entry.picks?.some(Boolean) || entry.quotes?.some(q => q.image?.url))) {
        preview = markRaw({
          ...toRaw(entry),
          picks: undefined,
          quotes: entry.quotes?.map(q => q.image ? { ...q, image: { ...q.image, url: undefined } } : q),
          pendingContent: true,
        });
      } else if (entry.role === "thought" && entry.text.length > 4096) {
        preview = markRaw<AgentEntry>({ role: "thought", text: entry.text.trim().slice(0, 160), pendingContent: true });
      } else if (entry.role === "agent" && entry.text.length > TEXT_PREVIEW_LIMIT) {
        preview = textPreview(entry);
      }
      if (!preview) continue;
      if (i >= visibleStart && i < visibleEnd) previews.set(i, preview);
      else entries.value[i] = preview;
    }
    savedEnd = Math.max(savedEnd, end);
    await ensureCards(visibleStart, visibleEnd);
  }

  async function read() {
    // Tunggu watcher proposal komponen lama sebelum membaca ulang.
    await nextTick();
    await Promise.all(keys.map(flushDb));
    if (closed) return false;
    const [history, proposed] = await Promise.all([
      page(),
      invoke<string | null>("kv_get", { key: proposalKey }),
    ]);
    if (closed) return false;
    const parsed = history.entries;
    savedEnd = parsed.length;
    const parsedProposal = proposed == null ? null : JSON.parse(proposed);
    entries.value = parsed;
    proposal.value = parsedProposal;
    scope.run(() => watchDb(proposalKey, proposal, onSaveError, true));
    loaded.value = true;
    return true;
  }

  function load() {
    if (closed) return Promise.resolve(false);
    if (loaded.value) return Promise.resolve(true);
    return loading ??= read().finally(() => { loading = undefined; });
  }

  async function release() {
    closed = true;
    await nextTick();
    scope.stop();
    await Promise.allSettled(keys.map(flushDb));
  }

  return { entries, appendEntries, historyChanged, changeCard, ensureCards, compactSaved, proposal, loaded, load, release };
}
