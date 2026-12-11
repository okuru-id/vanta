// Semua pengaturan dan data UI disimpan di SQLite lewat Rust, bukan localStorage.
// Semua isi dimuat sekali sebelum app di-mount, jadi pembacaan tetap sinkron seperti useStorage.
import { invoke } from "@tauri-apps/api/core";
import { effectScope, ref, watch, type EffectScope, type Ref } from "vue";

const PREFIX = "vanta-";
const cache = new Map<string, string>();
const pending = new Map<string, () => Promise<void>>();
const writing = new Map<string, Promise<void>>();
/** Satu ref per key, supaya komponen yang memakai key yang sama tetap sinkron. */
const refs = new Map<string, Ref<any>>();
const scopes = new Map<string, EffectScope>();

export async function initDb() {
  const rows = (await invoke<Record<string, string> | null>("kv_load", { prefix: PREFIX }).catch(() => null)) ?? {};
  for (const [k, v] of Object.entries(rows)) cache.set(k, v);
  // Pindahkan data lama dari localStorage sekali.
  for (const k of Object.keys(localStorage)) {
    if (!k.startsWith(PREFIX)) continue;
    const v = localStorage.getItem(k);
    if (v != null && !cache.has(k)) {
      try { await invoke("kv_set", { key: k, value: v }); } catch { continue; }
      cache.set(k, v);
    }
    localStorage.removeItem(k);
  }
}

/** Pengganti localStorage.getItem / setItem. */
export function dbGet(key: string) {
  pending.get(key)?.();
  return cache.get(key) ?? null;
}
export function dbSet(key: string, value: string | null) {
  if (value == null) cache.delete(key); else cache.set(key, value);
  invoke("kv_set", { key, value }).catch(() => {});
}

addEventListener("beforeunload", () => pending.forEach((f) => f()));

/** Hapus key dari database dan dari memori (ref, watcher, cache), contoh riwayat thread yang dihapus. */
export async function dbDelete(key: string) {
  if (key.startsWith("vanta-agent-history-")) {
    const prefix = "acp-events/" + key.slice("vanta-agent-history-".length) + "/";
    const batches = [...new Set([...pending.keys(), ...writing.keys()])].filter(k => k.startsWith(prefix));
    await Promise.all(batches.map(flushDb));
    for (const batch of batches) pending.delete(batch);
  }
  await flushDb(key);
  scopes.get(key)?.stop();
  scopes.delete(key);
  refs.delete(key);
  dbSet(key, null);
}

/** Simpan perubahan untuk satu key, atau tunggu seluruh penulisan sebelum aplikasi dikunci. */
export async function flushDb(key?: string) {
  if (key !== undefined) {
    await (pending.get(key)?.() ?? writing.get(key));
    return;
  }
  for (const flush of [...pending.values()]) flush();
  await Promise.allSettled(writing.values());
}

export function useDb<T>(key: string, initial: T, onError?: (e: unknown) => void): Ref<T> {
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
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    clearTimeout(timer);
    pending.delete(key);
    const v = state.value == null ? null : JSON.stringify(state.value);
    if (v == null) cache.delete(key); else cache.set(key, v);
    const previous = writing.get(key);
    const persist = () => invoke<void>("kv_set", { key, value: v });
    const write = (previous ? previous.then(persist) : persist())
      .catch((e) => onError?.(e))
      .finally(() => { if (writing.get(key) === write) writing.delete(key); });
    writing.set(key, write);
    return write;
  };
  // Scope terpisah: tetap menyimpan walau komponen pertama yang memakainya sudah dilepas.
  const scope = effectScope(true);
  scope.run(() => watch(state, () => {
    clearTimeout(timer);
    pending.set(key, flush);
    timer = setTimeout(flush, 300);
  }, { deep: true }));
  scopes.set(key, scope);
  refs.set(key, state);
  return state;
}

/** Store immutable batches outside the startup prefix so opening the app doesn't load
 * every raw stream. Register writes with flushDb for window lock and thread deletion. */
export function eventJournal(thread: string, onError: (e: unknown) => void) {
  const prefix = `acp-events/${thread}/${Date.now()}-${crypto.randomUUID()}/`;
  let sequence = 0;
  let batch: { events: unknown[]; flush: () => Promise<void> } | undefined;
  function startBatch() {
    const key = prefix + String(sequence++).padStart(10, "0");
    const events: unknown[] = [];
    const timer = setTimeout(() => void flush(), 250);
    async function flush() {
      clearTimeout(timer);
      if (batch?.events === events) batch = undefined;
      pending.delete(key);
      const write = invoke<void>("kv_set", { key, value: JSON.stringify(events) })
        .catch(e => {
          pending.set(key, flush);
          onError(e);
        })
        .finally(() => writing.delete(key));
      writing.set(key, write);
      await write;
    }
    pending.set(key, flush);
    return { events, flush };
  }
  return (event: unknown) => {
    batch ??= startBatch();
    batch.events.push(event);
    if (batch.events.length >= 128) void batch.flush();
  };
}
