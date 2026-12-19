import { reactive } from "vue";
import { agentQuota, type AgentProfile, type AgentQuota } from "@/lib/agentThreads";

export const QUOTA_INTERVAL = 15_000;
interface QuotaReading {
  list: AgentQuota[];
  failed: string;
  loading: boolean;
  requestedAt: number;
}

// Footer, Preferensi, dan Telegram membaca hasil yang sama untuk akun yang sama.
export const quotas = reactive(new Map<string, QuotaReading>());
const pending = new Map<string, Promise<void>>();

export function requestQuota(profile: AgentProfile, key: string, force = false): Promise<void> {
  const existing = pending.get(key);
  if (existing) {
    // Jika giliran selesai saat sampel sebelumnya masih berjalan, ambil satu sampel lagi.
    return force ? existing.then(() => pending.get(key) ?? requestQuota(profile, key, true)) : existing;
  }
  let reading = quotas.get(key);
  if (!reading) {
    reading = reactive({ list: [], failed: "", loading: false, requestedAt: 0 });
    quotas.set(key, reading);
  }
  const interval = key === "codex" || key.startsWith("codex:") ? 60_000 : QUOTA_INTERVAL;
  if (!force && Date.now() - reading.requestedAt < interval) return Promise.resolve();
  const target = reading;
  target.requestedAt = Date.now();
  target.loading = true;
  const request = agentQuota(profile).then((list) => {
    target.list = list ?? [];
    target.failed = "";
  }, (error) => {
    target.failed = String(error);
  }).finally(() => {
    target.loading = false;
    pending.delete(key);
  });
  pending.set(key, request);
  return request;
}

export const resetAt = (q: AgentQuota) => (q.resets == null ? null : new Date(typeof q.resets === "number" ? q.resets * 1000 : q.resets));
/** Jendela yang sudah lewat waktu resetnya dianggap penuh lagi. */
export function quotaLeft(q: AgentQuota, now: number) {
  const at = resetAt(q);
  return at && at.getTime() < now ? 1 : Math.max(0, Math.min(1, q.remaining));
}
/** Sisa waktu ke reset, ringkas: "2h 13m", "6d 4h"; kosong bila sudah lewat. */
export function quotaCountdown(q: AgentQuota, now: number) {
  const at = resetAt(q);
  if (!at || !Number.isFinite(at.getTime()) || at.getTime() <= now) return "";
  const mins = Math.round((at.getTime() - now) / 60000);
  return mins >= 1440 ? `${Math.floor(mins / 1440)}d ${Math.floor((mins % 1440) / 60)}h` : mins >= 60 ? `${Math.floor(mins / 60)}h ${mins % 60}m` : `${mins}m`;
}
