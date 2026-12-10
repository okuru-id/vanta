<script lang="ts">
import { reactive } from "vue";
import { agentQuota, type AgentProfile, type AgentQuota } from "@/lib/agentThreads";

const QUOTA_INTERVAL = 15_000;
interface QuotaReading {
  list: AgentQuota[];
  failed: string;
  loading: boolean;
  requestedAt: number;
}

// Footer dan Preferences membaca hasil yang sama untuk akun yang sama.
const quotas = reactive(new Map<string, QuotaReading>());
const pending = new Map<string, Promise<void>>();

function requestQuota(profile: AgentProfile, key: string, force = false): Promise<void> {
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
  if (!force && Date.now() - reading.requestedAt < QUOTA_INTERVAL) return Promise.resolve();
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
</script>

<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, onUnmounted, ref, watch } from "vue";
import { Boxes, LoaderCircle, RefreshCw, ShieldAlert } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import { toast } from "vue-sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { agentQuotaSource, agyVerificationUrl, checkClaudeAuth, claudeAuthStatus, claudeQuota, isClaude, verifyAgyAccount } from "@/lib/agentThreads";
import { t } from "@/lib/i18n";

const props = defineProps<{ profile: AgentProfile; busy?: boolean; refresh?: unknown; dash?: boolean; embedded?: boolean }>();
const emit = defineEmits<{ verify: [url: string] }>();
const verifying = ref(false);
const key = computed(() => agentQuotaSource(props.profile)?.key);
const reading = computed(() => key.value ? quotas.get(key.value) : undefined);
const failed = computed(() => reading.value?.failed ?? "");
const loading = computed(() => reading.value?.loading ?? false);
const verifyUrl = computed(() => agyVerificationUrl(failed.value));
const list = computed(() => {
  if (isClaude(props.profile.command)) return claudeQuota(props.profile.id);
  return verifyUrl.value ? [] : reading.value?.list ?? [];
});

/** Claude yang belum login tidak punya sisa kuota; angka dari sesi lama tidak ditampilkan. */
const signedOut = computed(() => {
  const auth = claudeAuthStatus(props.profile.id);
  return isClaude(props.profile.command) && !!auth?.supported && !auth.loggedIn;
});
watch(() => [props.profile.id, props.refresh] as [string, unknown], ([, refresh], previous) => {
  void checkClaudeAuth(props.profile, !!previous && refresh !== previous[1]);
}, { immediate: true });

function load(force = false) {
  return key.value ? requestQuota(props.profile, key.value, force) : Promise.resolve();
}

async function verifyNow() {
  verifying.value = true;
  try {
    const res = await verifyAgyAccount(props.profile, verifyUrl.value);
    if (res.verified) {
      await load(true);
      toast.success(t(`Akun ${props.profile.name} sudah terverifikasi`, `Account ${props.profile.name} is verified`));
    } else {
      toast.info(t("Selesaikan verifikasi di browser, lalu cek ulang.", "Complete verification in your browser, then check again."));
    }
  } catch (e) {
    toast.error(String(e));
  } finally {
    verifying.value = false;
  }
}
watch(verifyUrl, url => emit("verify", url), { immediate: true });
watch([key, () => props.busy, () => props.refresh], ([account, busy, refresh], [previous, wasBusy, previousRefresh]) => {
  if (account) void load(account === previous && ((wasBusy && !busy) || refresh !== previousRefresh));
}, { immediate: true });
watch(() => props.busy && !!key.value, (polling, _, onCleanup) => {
  if (!polling) return;
  const poll = setInterval(() => void load(), QUOTA_INTERVAL);
  onCleanup(() => clearInterval(poll));
}, { immediate: true });

// Waktu sekarang per menit, supaya hitung mundur reset ikut berjalan.
const now = ref(Date.now());
const tick = setInterval(() => (now.value = Date.now()), 60_000);
onUnmounted(() => clearInterval(tick));

const resetAt = (q: AgentQuota) => (q.resets == null ? null : new Date(typeof q.resets === "number" ? q.resets * 1000 : q.resets));
/** Jendela yang sudah lewat waktu resetnya dianggap penuh lagi. */
function left(q: AgentQuota) {
  const at = resetAt(q);
  return at && at.getTime() < now.value ? 1 : Math.max(0, Math.min(1, q.remaining));
}
/** Sisa waktu ke reset, ringkas: "2h 13m", "6d 4h"; kosong bila sudah lewat. */
function short(q: AgentQuota) {
  const at = resetAt(q);
  if (!at || at.getTime() <= now.value) return "";
  const mins = Math.round((at.getTime() - now.value) / 60000);
  return mins >= 1440 ? `${Math.floor(mins / 1440)}d ${Math.floor((mins % 1440) / 60)}h` : mins >= 60 ? `${Math.floor(mins / 60)}h ${mins % 60}m` : `${mins}m`;
}
function until(q: AgentQuota) {
  const at = resetAt(q);
  if (!at || !short(q)) return t("sudah reset", "already reset");
  const when = at.toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  return t(`reset dalam ${short(q)} (${when})`, `resets in ${short(q)} (${when})`);
}
const tone = (v: number) => (v < 0.15 ? "bg-destructive" : v < 0.4 ? "bg-amber-500" : "bg-success");

interface QuotaGroup {
  name: string;
  partner: boolean;
  logos: string[];
  items: { quota: AgentQuota; window: string }[];
}

// Grup kuota di luar model bawaan (mis. "Claude and GPT models" di Antigravity) diberi ikon penyedia.
const PARTNER_BRANDS: [RegExp, string][] = [
  [/claude|anthropic/i, "claude"],
  [/openai|\bgpt\b/i, "openai"],
  [/deepseek/i, "deepseek"],
  [/qwen/i, "qwen"],
  [/mistral/i, "mistral"],
];
const isNativeGroup = (name: string) => !name || /gemini|antigravity/i.test(name);
function partnerLogos(name: string): string[] {
  const matches = PARTNER_BRANDS.filter(([re]) => re.test(name)).map(([, brand]) => brand);
  return [...new Set(matches)];
}

const groups = computed<QuotaGroup[]>(() => {
  const map = new Map<string, QuotaGroup>();
  for (const quota of list.value) {
    const parts = quota.label.split(" · ");
    const name = parts.length > 1 ? parts.slice(0, -1).join(" · ") : "";
    const window = parts[parts.length - 1];
    let group = map.get(name);
    if (!group) {
      const partner = !isNativeGroup(name);
      group = { name, partner, logos: partner ? partnerLogos(name) : [], items: [] };
      map.set(name, group);
    }
    group.items.push({ quota, window });
  }
  return [...map.values()];
});
</script>

<template>
  <AppTooltip v-if="list.length" :text="[profile.name, ...list.map((q) => `${q.label}: ${Math.round(left(q) * 100)}% ${t('tersisa', 'left')}, ${until(q)}`), ...(failed ? [t('Pembaruan kuota terakhir gagal.', 'The last quota refresh failed.')] : [])].join('\n')">
    <span
      class="inline-flex shrink-0 items-center text-xs text-secondary-foreground"
      :class="embedded ? (list.length > 2 ? 'gap-1.5 px-1.5 xl:gap-2.5' : 'gap-2.5 px-1.5') : 'gap-2.5 rounded-md bg-secondary px-2 py-0.5'"
    >
      <AgentLogo :name="profile.name" :command="profile.command" class="size-3.5 shrink-0" />
      <span
        v-for="(group, gi) in groups"
        :key="group.name || gi"
        class="inline-flex items-center"
        :class="[
          embedded && list.length > 2 ? 'gap-1.5 xl:gap-2.5' : 'gap-2.5',
          gi > 0 && (embedded && list.length > 2 ? 'border-l border-border/70 pl-1.5 xl:pl-2.5' : 'border-l border-border/70 pl-2.5'),
        ]"
      >
        <span v-if="group.partner" class="inline-flex shrink-0 items-center gap-1" aria-hidden="true">
          <template v-if="group.logos.length">
            <AgentLogo v-for="logo in group.logos" :key="logo" :name="logo" command="" class="size-3.5 shrink-0" />
          </template>
          <Boxes v-else class="size-3.5 shrink-0 text-muted-foreground" />
        </span>
        <span v-for="{ quota: q, window } in group.items" :key="q.label" class="flex items-center gap-1.5">
          <span class="text-muted-foreground">{{ window }}</span>
          <span
            class="h-1.5 overflow-hidden rounded-full bg-background/70"
            :class="embedded && list.length > 2 ? 'w-7 xl:w-10' : 'w-10'"
          >
            <span class="block h-full rounded-full" :class="tone(left(q))" :style="{ width: `${left(q) * 100}%` }" />
          </span>
          <span class="font-medium tabular-nums">{{ Math.round(left(q) * 100) }}%</span>
          <span
            v-if="short(q)"
            class="text-muted-foreground tabular-nums"
            :class="embedded && list.length > 2 && 'hidden xl:inline'"
          >↻ {{ short(q) }}</span>
        </span>
      </span>
      <AppTooltip v-if="key" :text="t('Muat ulang kuota', 'Reload quota')">
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          class="-mr-1 size-5 shrink-0 text-muted-foreground hover:text-foreground"
          :disabled="loading"
          :aria-label="t('Muat ulang kuota', 'Reload quota')"
          @click="load(true)"
        >
          <RefreshCw :class="loading && 'animate-spin'" />
        </Button>
      </AppTooltip>
    </span>
  </AppTooltip>
  <span v-else-if="loading" class="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
    <LoaderCircle class="size-3.5 animate-spin" />{{ t("Membaca kuota…", "Reading quota…") }}
  </span>
  <AppTooltip v-else-if="verifyUrl && dash" :text="failed">
    <Badge
      variant="outline"
      class="border-amber-500/40 text-amber-600 dark:text-amber-400"
    >
      <ShieldAlert />{{ t("Perlu verifikasi", "Needs verification") }}
    </Badge>
  </AppTooltip>
  <AppTooltip v-else-if="verifyUrl" :text="failed">
    <Button
      variant="outline"
      size="xs"
      class="border-amber-500/40 text-amber-600 hover:text-amber-700 dark:text-amber-400"
      :disabled="verifying"
      @click="verifyNow"
    >
      <LoaderCircle v-if="verifying" class="animate-spin" />
      <ShieldAlert v-else />
      {{ t("Verifikasi", "Verify") }}
    </Button>
  </AppTooltip>
  <AppTooltip v-else-if="failed || dash" :text="failed || (signedOut ? t('Claude belum login, jadi sisa kuota tidak ditampilkan', 'Claude is not signed in, so no quota is shown') : isClaude(profile.command) ? t('Kuota Claude muncul setelah sesi pertama berjalan', 'Claude quota appears after the first session runs') : t('Agent ini tidak menyediakan info kuota', 'This agent does not report quota'))">
    <span class="inline-flex items-center gap-1">
      <span class="text-muted-foreground">—</span>
      <AppTooltip v-if="key && failed" :text="t('Muat ulang kuota', 'Reload quota')">
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          class="size-5 shrink-0 text-muted-foreground hover:text-foreground"
          :disabled="loading"
          :aria-label="t('Muat ulang kuota', 'Reload quota')"
          @click="load(true)"
        >
          <RefreshCw :class="loading && 'animate-spin'" />
        </Button>
      </AppTooltip>
    </span>
  </AppTooltip>
</template>
