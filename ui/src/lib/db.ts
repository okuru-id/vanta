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
