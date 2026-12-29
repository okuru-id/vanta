import { computed, ref } from "vue";
import { useDb } from "./db";
import { groupSwitcherProviders, type PickerProvider } from "./agentPicker";
import { agentProfiles, agentQuotaSource, claudeQuota, isClaude, knownAgentModels, selectableProfiles, type AgentEntry, type AgentProfile, type AgentQuota } from "./agentThreads";
import { quotaCountdown, quotaLeft, quotas, requestQuota, resetAt } from "./agentQuota";

// Browser access stays opt-in, per desktop window. Never persisted.
export const remoteSharedIds = ref<string[]>([]);
export const remoteWrites = ref(false);
// Telegram settings persist in vanta.db (encrypted when master password is enabled).
export const telegramSharedIds = useDb<string[]>("vanta-telegram-shared-ids", []);
export const telegramWrites = useDb("vanta-telegram-writes", false);
export const telegramAllThreads = useDb("vanta-telegram-all-threads", false);
// Read by telegram_access.rs before every telegram_send call.
export const telegramAgentSend = useDb("vanta-telegram-agent-send", false);
// Empty means the owner can choose via /agent. Null disables /agent and /new.
const telegramProfileState = useDb<{ value: string | null }>("vanta-telegram-profile", { value: "" });
export const telegramProfileId = computed<string | null>({
  get: () => telegramProfileState.value?.value ?? "",
  set: (value) => { telegramProfileState.value = { value }; },
});
const providerNumbers = new Map<string, number>();
const accountNumbers = new Map<string, number>();
const modelNumbers = new Map<string, number>();

export function clearTelegramRuntime() {
  providerNumbers.clear();
  accountNumbers.clear();
  modelNumbers.clear();
}

function stableNumber(map: Map<string, number>, key: string) {
  let num = map.get(key);
  if (!num) {
    num = map.size + 1;
    map.set(key, num);
  }
  return num;
}

function telegramProviderGroups(profiles: readonly AgentProfile[]) {
  return groupSwitcherProviders([{
    label: "",
    items: profiles.map(p => ({
      value: p.id,
      name: p.name,
      command: p.command,
      account: p.account,
    })),
  }], "Default").providers;
}

function accountMenuResponse(provider: PickerProvider, providerNumber: number) {
  return {
    provider: provider.label,
    providerNumber,
    accounts: provider.accounts.map(acc => ({
      number: stableNumber(accountNumbers, acc.value),
      name: acc.accountLabel,
      selected: acc.value === telegramProfileId.value,
    })),
  };
}

export const unsafeTeamOption = (value: string) => /(?:bypasspermissions|agent[-_]full[-_]access|danger[-_]full[-_]access|yolo|accept[-_]?edits|auto[-_]?approve)/i.test(value);
export const teamBypassFlag = /--(?:dangerously-skip-permissions|dangerously-bypass-approvals-and-sandbox|yolo|auto-approve|approval-mode(?:[=\s]+)(?:never|auto_edit)|sandbox(?:[=\s]+)danger-full-access)(?=$|[\s"';&|])/i;

/** Pilihan akses penuh dari Telegram untuk akun yang sedang dipilih. */
export const telegramFullAccess = useDb<boolean>("vanta-telegram-full-access", false);

export function remoteProfileAllowed(profile: AgentProfile) {
  return profile.telegramFullAccess === true || (!profile.bypass && !teamBypassFlag.test(profile.command) &&
    !Object.values(profile.defaultOptions ?? {}).some(unsafeTeamOption));
}

/** Semua akun tampil di Telegram; mode akses dipilih per akun. */
export const telegramProfiles = computed(() => selectableProfiles(agentProfiles.value));
export const telegramProfile = computed(() => telegramProfiles.value.find(p => p.id === telegramProfileId.value));

/** Profil yang dipakai thread baru: mode aman membuang bypass, mode penuh menandai izin eksplisit. */
export function telegramProfileChoice(profile: AgentProfile, fullAccess: boolean): AgentProfile {
  if (fullAccess) return { ...profile, bypass: true, telegramFullAccess: true };
  const command = profile.command.replace(new RegExp(teamBypassFlag.source, "gi"), "").replace(/[ \t]{2,}/g, " ").trim();
  const defaultOptions = Object.fromEntries(Object.entries(profile.defaultOptions ?? {}).filter(([, value]) => !unsafeTeamOption(value)));
  return { ...profile, bypass: false, command, defaultOptions };
}

export const telegramAccessProfile = computed(() => {
  const profile = telegramProfile.value;
  return profile ? telegramProfileChoice(profile, telegramFullAccess.value) : undefined;
});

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

async function selectTelegramAccount(profile: AgentProfile, fullAccess: boolean) {
  if (!telegramWrites.value || telegramProfileId.value === null) {
    return { error: "Pilihan Agent atau izin berubah. Kirim /agent untuk memeriksa kembali." };
  }
  telegramProfileId.value = profile.id;
  telegramFullAccess.value = fullAccess;
  const quota = await telegramQuota(profile).catch(() => ({ quotaStatus: "failed" }));
  if (!telegramWrites.value || telegramProfile.value !== profile) {
    return { error: "Pilihan Agent atau izin berubah. Kirim /agent untuk memeriksa kembali." };
  }
  return { agent: profile.name, model: profile.defaultModel?.trim(), fullAccess, ...quota };
}

/** Minta pengguna memilih akses penuh atau tidak sebelum akun diikat. */
function telegramAccessPrompt(profile: AgentProfile, provider: PickerProvider, providerNumber: number) {
  return {
    provider: provider.label,
    providerNumber,
    fullAccessChoice: {
      number: stableNumber(accountNumbers, profile.id),
      name: provider.accounts.find(acc => acc.value === profile.id)?.accountLabel || profile.name,
      defaultFullAccess: !remoteProfileAllowed(profile),
    },
  };
}

function parseAccessChoice(profiles: readonly AgentProfile[], trimmed: string) {
  const match = /^([sf]):(\d+)$/.exec(trimmed);
  if (!match) return undefined;
  const target = profiles.find(p => accountNumbers.get(p.id) === Number(match[2]));
  return target ? { target, fullAccess: match[1] === "f" } : null;
}

export async function chooseTelegramAgent(choice: string) {
  const profiles = telegramProfiles.value;
  const providers = telegramProviderGroups(profiles);
  const trimmed = choice.trim();

  // Keep numbers stable even when a profile is removed or temporarily signed out.
  // Choosing an agent never binds an account: it always opens the account step.
  if (!trimmed) {
    return {
      agents: providers.map(provider => ({
        number: stableNumber(providerNumbers, provider.key),
        name: provider.label,
        selected: provider.accounts.some(acc => acc.value === telegramProfileId.value),
        accounts: provider.accounts.length,
      })),
    };
  }

  const accountMatch = /^a:(\d+)$/.exec(trimmed);
  if (accountMatch) {
    const num = Number(accountMatch[1]);
    const target = profiles.find(p => accountNumbers.get(p.id) === num);
    if (!target) return { error: "Akun tidak tersedia. Kirim /agent untuk melihat daftar terbaru." };
    const owner = providers.find(p => p.accounts.some(acc => acc.value === target.id));
    if (!owner) return { error: "Akun tidak tersedia. Kirim /agent untuk melihat daftar terbaru." };
    return telegramAccessPrompt(target, owner, stableNumber(providerNumbers, owner.key));
  }

  const access = parseAccessChoice(profiles, trimmed);
  if (access === null) return { error: "Akun tidak tersedia. Kirim /agent untuk melihat daftar terbaru." };
  if (access) return selectTelegramAccount(access.target, access.fullAccess);

  const providerMatch = /^(?:p:)?(\d+)$/.exec(trimmed);
  if (providerMatch) {
    const num = Number(providerMatch[1]);
    const provider = providers.find(p => providerNumbers.get(p.key) === num);
    if (!provider) return { error: "Agent tidak tersedia. Kirim /agent untuk melihat daftar terbaru." };
    return accountMenuResponse(provider, num);
  }

  const lower = trimmed.toLowerCase();
  const providerHits = providers.filter(p => p.label.trim().toLowerCase() === lower);
  if (providerHits.length === 1) {
    const provider = providerHits[0];
    return accountMenuResponse(provider, stableNumber(providerNumbers, provider.key));
  }
  if (providerHits.length > 1) {
    return { error: "Nama Agent sama. Kirim /agent lalu pilih dengan tombol." };
  }

  const profileHits = profiles.filter(p => p.name.trim().toLowerCase() === lower);
  if (!profileHits.length) return { error: "Agent tidak tersedia. Kirim /agent untuk melihat daftar terbaru." };
  if (profileHits.length > 1) return { error: "Nama Agent sama. Kirim /agent lalu pilih dengan tombol." };
  const owner = providers.find(p => p.accounts.some(acc => acc.value === profileHits[0].id));
  if (!owner) return { error: "Agent tidak tersedia. Kirim /agent untuk melihat daftar terbaru." };
  return accountMenuResponse(owner, stableNumber(providerNumbers, owner.key));
}

// /account: pilih akun untuk Agent yang sedang digunakan.
export async function chooseTelegramAccount(choice: string) {
  const profiles = telegramProfiles.value;
  const current = profiles.find(p => p.id === telegramProfileId.value);
  if (!current) return { error: "Belum ada Agent yang dipakai. Kirim /agent untuk memilih Agent." };
  const providers = telegramProviderGroups(profiles);
  const provider = providers.find(p => p.accounts.some(acc => acc.value === current.id));
  if (!provider) return { error: "Agent tidak tersedia. Kirim /agent untuk melihat daftar terbaru." };
  const providerNumber = stableNumber(providerNumbers, provider.key);
  const trimmed = choice.trim();
  if (!trimmed) return accountMenuResponse(provider, providerNumber);

  const unavailable = { error: "Akun tidak tersedia untuk Agent ini. Kirim /account untuk melihat daftar terbaru." };
  const inProvider = (id: string) => provider.accounts.some(acc => acc.value === id);
  const access = parseAccessChoice(profiles, trimmed);
  if (access === null) return unavailable;
  if (access) return inProvider(access.target.id) ? selectTelegramAccount(access.target, access.fullAccess) : unavailable;
  const numberMatch = /^(?:a:)?(\d+)$/.exec(trimmed);
  if (numberMatch) {
    const num = Number(numberMatch[1]);
    const target = profiles.find(p => inProvider(p.id) && accountNumbers.get(p.id) === num);
    return target ? telegramAccessPrompt(target, provider, providerNumber) : unavailable;
  }
  const lower = trimmed.toLowerCase();
  const hits = provider.accounts.filter(acc => acc.accountLabel.trim().toLowerCase() === lower);
  const target = hits.length === 1 ? profiles.find(p => p.id === hits[0].value) : undefined;
  return target ? telegramAccessPrompt(target, provider, providerNumber) : unavailable;
}

export type RemoteAction =
  | { action: "list" }
  | { action: "agent"; choice: string }
  | { action: "account"; choice: string }
  | { action: "model"; choice: string; thread?: string }
  | { action: "new"; text: string; project?: string }
  | { action: "use"; thread: string }
  | { action: "read"; thread: string }
  | { action: "cancel"; thread: string; operation: string }
  | { action: "reply"; thread: string; text: string }
  | { action: "approve" | "reject"; thread: string; proposal: string };

/** Daftar model Agent untuk /model: model sesi berjalan, cache sesi, default, dan model aktif. */
export function telegramModels(profile: AgentProfile, current: string, live: { id: string; label: string }[] = []) {
  const models: { id: string; label: string }[] = [];
  const seen = new Set<string>();
  const add = (id?: string, label?: string) => {
    const value = id?.trim();
    if (!value || seen.has(value)) return;
    seen.add(value);
    models.push({ id: value, label: label?.trim() || value });
  };
  for (const model of live) add(model.id, model.label);
  for (const model of knownAgentModels.value[profile.id] ?? []) add(model.id, model.label);
  add(profile.defaultModel);
  add(current);
  return models.map(model => ({
    number: stableNumber(modelNumbers, `${profile.id}\u0000${model.id}`),
    ...model,
    selected: model.id === current,
  }));
}

/** Cocokkan pilihan /model dengan nomor stabil, id model, atau labelnya. */
export function telegramModelPick(profile: AgentProfile, current: string, choice: string, live: { id: string; label: string }[] = []) {
  const models = telegramModels(profile, current, live);
  const trimmed = choice.trim();
  const numberMatch = /^m?:(\d+)$/.exec(trimmed) ?? /^m?(\d+)$/.exec(trimmed);
  if (numberMatch) {
    const number = Number(numberMatch[1]);
    return models.find(model => model.number === number) ?? null;
  }
  const lower = trimmed.toLowerCase();
  const hits = models.filter(model => model.id.toLowerCase() === lower || model.label.toLowerCase() === lower);
  return hits.length === 1 ? hits[0] : null;
}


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
