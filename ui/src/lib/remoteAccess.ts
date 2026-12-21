import { computed, ref } from "vue";
import { useDb } from "./db";
import { agentProfiles, agentQuotaSource, claudeQuota, isClaude, selectableProfiles, type AgentEntry, type AgentProfile, type AgentQuota } from "./agentThreads";
import { quotaCountdown, quotaLeft, quotas, requestQuota, resetAt } from "./agentQuota";

// Browser access stays opt-in, per desktop window. Never persisted.
export const remoteSharedIds = ref<string[]>([]);
export const remoteWrites = ref(false);
// Telegram settings persist in vanta.db (encrypted when master password is enabled).
export const telegramSharedIds = useDb<string[]>("vanta-telegram-shared-ids", []);
export const telegramWrites = useDb("vanta-telegram-writes", false);
export const telegramAllThreads = useDb("vanta-telegram-all-threads", false);
// Empty means the owner can choose via /agent. Null disables /agent and /new.
const telegramProfileState = useDb<{ value: string | null }>("vanta-telegram-profile", { value: "" });
export const telegramProfileId = computed<string | null>({
  get: () => telegramProfileState.value?.value ?? "",
  set: (value) => { telegramProfileState.value = { value }; },
});
const agentNumbers = new Map<string, number>();

export function clearTelegramRuntime() {
  agentNumbers.clear();
}

export const unsafeTeamOption = (value: string) => /(?:bypasspermissions|agent[-_]full[-_]access|danger[-_]full[-_]access|yolo|accept[-_]?edits|auto[-_]?approve)/i.test(value);
export const teamBypassFlag = /--(?:dangerously-skip-permissions|dangerously-bypass-approvals-and-sandbox|yolo|auto-approve|approval-mode(?:[=\s]+)(?:never|auto_edit)|sandbox(?:[=\s]+)danger-full-access)(?=$|[\s"';&|])/i;

export function remoteProfileAllowed(profile: AgentProfile) {
  return !profile.bypass && !teamBypassFlag.test(profile.command) &&
    !Object.values(profile.defaultOptions ?? {}).some(unsafeTeamOption);
}

export const telegramProfiles = computed(() => selectableProfiles(agentProfiles.value).filter(remoteProfileAllowed));
export const telegramProfile = computed(() => telegramProfiles.value.find(p => p.id === telegramProfileId.value));

async function telegramQuota(profile: AgentProfile) {
  let list: AgentQuota[];
  if (isClaude(profile.command)) {
    list = claudeQuota(profile.id);
  } else {
    const source = agentQuotaSource(profile);
    if (!source) return { quotaStatus: "unsupported" };
    // Leave time for the response inside the four-second Telegram IPC ticket.
    // A slow read can still populate the shared cache for the next selection.
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      await Promise.race([
        requestQuota(profile, source.key),
        new Promise<void>(resolve => { timer = setTimeout(resolve, 2000); }),
      ]);
    } finally {
      clearTimeout(timer);
    }
    const reading = quotas.get(source.key);
    if (reading?.loading) return { quotaStatus: "loading" };
    if (!reading || reading.failed) return { quotaStatus: "failed" };
    list = reading.list;
  }
  const now = Date.now();
  const quota = list.filter(q => Number.isFinite(q.remaining)).map(q => ({
    label: q.label,
    percent: Math.round(quotaLeft(q, now) * 100),
    resetIn: quotaCountdown(q, now),
    resetPassed: (resetAt(q)?.getTime() ?? Infinity) < now,
  }));
  return { quota };
}

export async function chooseTelegramAgent(choice: string) {
  const profiles = telegramProfiles.value;
  if (!choice) {
    // Keep numbers stable even when a profile is removed or temporarily signed out.
    return { agents: profiles.map(({ id, name }) => {
      if (!agentNumbers.has(id)) agentNumbers.set(id, agentNumbers.size + 1);
      return { number: agentNumbers.get(id), name, selected: id === telegramProfileId.value };
    }) };
  }
  const matches = /^\d+$/.test(choice)
    ? profiles.filter(p => agentNumbers.get(p.id) === Number(choice))
    : profiles.filter(p => p.name.trim().toLowerCase() === choice.toLowerCase());
  if (!matches.length) return { error: "Agent tidak tersedia. Kirim /agent untuk melihat daftar terbaru." };
  if (matches.length > 1) return { error: "Nama Agent sama. Kirim /agent lalu pilih dengan nomor." };
  if (!telegramWrites.value || telegramProfileId.value === null) {
    return { error: "Pilihan Agent atau izin berubah. Kirim /agent untuk memeriksa kembali." };
  }
  const profile = matches[0];
  telegramProfileId.value = profile.id;
  const quota = await telegramQuota(profile).catch(() => ({ quotaStatus: "failed" }));
  if (!telegramWrites.value || telegramProfile.value !== profile) {
    return { error: "Pilihan Agent atau izin berubah. Kirim /agent untuk memeriksa kembali." };
  }
  return { agent: profile.name, model: profile.defaultModel?.trim(), ...quota };
}

export type RemoteAction =
  | { action: "list" }
  | { action: "agent"; choice: string }
  | { action: "new"; text: string; project?: string }
  | { action: "use"; thread: string }
  | { action: "read"; thread: string }
  | { action: "cancel"; thread: string; operation: string }
  | { action: "reply"; thread: string; text: string }
  | { action: "approve" | "reject"; thread: string; proposal: string };

export function remoteTranscript(entries: readonly AgentEntry[]) {
  const messages: { role: string; text: string }[] = [];
  // Limit work and payload independently of the size of a thread.
  for (let i = entries.length - 1; i >= Math.max(0, entries.length - 250) && messages.length < 25; i--) {
    const item = entries[i];
    if ((item.role === "user" || item.role === "agent") && typeof item.text === "string") {
      messages.push({ role: item.role, text: item.text.length > 1800 ? item.text.slice(0, 1800) + "\n[…]" : item.text });
    }
  }
  return messages.reverse();
}
