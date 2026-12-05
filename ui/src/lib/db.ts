// Semua pengaturan dan data UI disimpan di SQLite lewat Rust, bukan localStorage.
// Semua isi dimuat sekali sebelum app di-mount, jadi pembacaan tetap sinkron seperti useStorage.
import { invoke } from "@tauri-apps/api/core";
import { effectScope, ref, watch, type Ref } from "vue";

const PREFIX = "vanta-";
const cache = new Map<string, string>();
const pending = new Map<string, () => unknown>();
/** Satu ref per key, supaya komponen yang memakai key yang sama tetap sinkron. */
const refs = new Map<string, Ref<any>>();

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

/** Simpan sekarang semua perubahan yang masih menunggu (mis. sebelum dikunci). */
export async function flushDb() {
  const writes: Promise<unknown>[] = [];
  for (const f of [...pending.values()]) writes.push(Promise.resolve(f()));
  await Promise.allSettled(writes);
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
    return invoke("kv_set", { key, value: v }).catch((e) => onError?.(e));
  };
  // Scope terpisah: tetap menyimpan walau komponen pertama yang memakainya sudah dilepas.
  effectScope(true).run(() => watch(state, () => {
    clearTimeout(timer);
    pending.set(key, flush);
    timer = setTimeout(flush, 300);
  }, { deep: true }));
  refs.set(key, state);
  return state;
}
