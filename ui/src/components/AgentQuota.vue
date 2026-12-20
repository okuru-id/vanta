<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, onUnmounted, ref, watch } from "vue";
import { Boxes, Clock, LoaderCircle, RefreshCw, ShieldAlert } from "@lucide/vue";
import AgentLogo from "@/components/AgentLogo.vue";
import SpinIcon from "@/components/SpinIcon.vue";
import { toast } from "vue-sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { QUOTA_INTERVAL, quotas, requestQuota, resetAt, quotaLeft, quotaCountdown } from "@/lib/agentQuota";
import { type AgentProfile, type AgentQuota, agentQuotaSource, agyVerificationUrl, checkClaudeAuth, claudeAuthStatus, claudeQuotaLoading, reloadClaudeQuota, claudeQuota, isClaude, verifyAgyAccount } from "@/lib/agentThreads";
import { t } from "@/lib/i18n";

const props = defineProps<{ profile: AgentProfile; busy?: boolean; refresh?: unknown; dash?: boolean; embedded?: boolean }>();
const emit = defineEmits<{ verify: [url: string] }>();
const verifying = ref(false);
const key = computed(() => agentQuotaSource(props.profile)?.key);
const reading = computed(() => key.value ? quotas.get(key.value) : undefined);
const failed = computed(() => reading.value?.failed ?? "");
const claude = computed(() => isClaude(props.profile.command));
const loading = computed(() => claude.value ? claudeQuotaLoading.has(props.profile.id) : !!reading.value?.loading);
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

async function reload() {
  if (claude.value) {
    const profile = props.profile;
    try {
      const count = await reloadClaudeQuota(profile);
      if (count === 0 && profile.id === props.profile.id) {
        toast.info(t("Claude Code tidak menyediakan kuota paket untuk akun ini.", "Claude Code has no plan quota available for this account."));
      }
    } catch (error) {
      if (profile.id === props.profile.id) toast.error(String(error));
    }
    return;
  }
  const account = key.value;
  await load(true);
  const error = account && quotas.get(account)?.failed;
  if (error && account === key.value) toast.error(error);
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

const left = (q: AgentQuota) => quotaLeft(q, now.value);
const short = (q: AgentQuota) => quotaCountdown(q, now.value);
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

const hasCountdown = computed(() => list.value.some((q) => !!short(q)));
const showGroupHeader = computed(() => groups.value.length > 1 || groups.value.some((g) => g.partner));
function groupTitle(group: QuotaGroup) {
  const cleaned = group.name.replace(/\s+models?$/i, "").replace(/\s+and\s+/gi, " & ").trim();
  return cleaned || props.profile.name;
}
</script>

<template>
  <AppTooltip v-if="list.length" :text="[profile.name, ...list.map((q) => `${q.label}: ${Math.round(left(q) * 100)}% ${t('tersisa', 'left')}, ${until(q)}`), ...(failed ? [t('Pembaruan kuota terakhir gagal.', 'The last quota refresh failed.')] : [])].join('\n')">
    <div v-if="dash" class="w-full max-w-[18.5rem] rounded-lg border border-border/60 bg-muted/25 px-3 py-2 text-xs text-secondary-foreground">
      <div v-if="showGroupHeader" class="grid gap-2">
        <div
          v-for="(group, gi) in groups"
          :key="group.name || gi"
          class="grid gap-1"
          :class="gi > 0 && 'border-t border-border/60 pt-2'"
        >
          <div class="flex min-w-0 items-center justify-between gap-2">
            <span class="flex min-w-0 items-center gap-1.5 text-[11px] font-medium text-muted-foreground">
              <span v-if="group.partner" class="inline-flex shrink-0 items-center gap-1" aria-hidden="true">
                <template v-if="group.logos.length">
                  <AgentLogo v-for="logo in group.logos" :key="logo" :name="logo" command="" class="size-3 shrink-0" />
                </template>
                <Boxes v-else class="size-3 shrink-0" />
              </span>
              <AgentLogo v-else :name="profile.name" :command="profile.command" class="size-3 shrink-0" />
              <span class="truncate">{{ groupTitle(group) }}</span>
            </span>
            <AppTooltip v-if="gi === 0 && (key || claude)" :text="t('Muat ulang kuota', 'Reload quota')">
              <Button
                type="button"
                variant="ghost"
                size="icon-xs"
                class="-my-0.5 -mr-1 size-5 shrink-0 text-muted-foreground transition-colors hover:text-foreground"
                :disabled="loading"
                :aria-label="t('Muat ulang kuota', 'Reload quota')"
                @click="reload"
              >
                <SpinIcon :spinning="loading"><RefreshCw class="size-3" /></SpinIcon>
              </Button>
            </AppTooltip>
          </div>
          <div class="grid gap-1">
            <div
              v-for="{ quota: q, window } in group.items"
              :key="q.label"
              class="grid items-center gap-x-2"
              :class="hasCountdown ? 'grid-cols-[3rem_minmax(3rem,1fr)_2.35rem_4.25rem]' : 'grid-cols-[3rem_minmax(3rem,1fr)_2.35rem]'"
            >
              <span class="truncate text-[11px] text-muted-foreground">{{ window }}</span>
              <span class="h-1.5 w-full overflow-hidden rounded-full bg-secondary">
                <span class="block h-full rounded-full transition-[width]" :class="tone(left(q))" :style="{ width: `${left(q) * 100}%` }" />
              </span>
              <span class="text-right font-medium tabular-nums">{{ Math.round(left(q) * 100) }}%</span>
              <span v-if="hasCountdown" class="inline-flex items-center justify-end gap-1 text-[11px] text-muted-foreground tabular-nums whitespace-nowrap">
                <template v-if="short(q)">
                  <Clock class="size-2.5 shrink-0 opacity-70" aria-hidden="true" />
                  <span>{{ short(q) }}</span>
                </template>
              </span>
            </div>
          </div>
        </div>
      </div>
      <div v-else class="flex items-start gap-2">
        <div class="grid min-w-0 flex-1 gap-1">
          <div
            v-for="{ quota: q, window } in groups[0]?.items ?? []"
            :key="q.label"
            class="grid items-center gap-x-2"
            :class="hasCountdown ? 'grid-cols-[3rem_minmax(3rem,1fr)_2.35rem_4.25rem]' : 'grid-cols-[3rem_minmax(3rem,1fr)_2.35rem]'"
          >
            <span class="truncate text-[11px] text-muted-foreground">{{ window }}</span>
            <span class="h-1.5 w-full overflow-hidden rounded-full bg-secondary">
              <span class="block h-full rounded-full transition-[width]" :class="tone(left(q))" :style="{ width: `${left(q) * 100}%` }" />
            </span>
            <span class="text-right font-medium tabular-nums">{{ Math.round(left(q) * 100) }}%</span>
            <span v-if="hasCountdown" class="inline-flex items-center justify-end gap-1 text-[11px] text-muted-foreground tabular-nums whitespace-nowrap">
              <template v-if="short(q)">
                <Clock class="size-2.5 shrink-0 opacity-70" aria-hidden="true" />
                <span>{{ short(q) }}</span>
              </template>
            </span>
          </div>
        </div>
        <AppTooltip v-if="key || claude" :text="t('Muat ulang kuota', 'Reload quota')">
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            class="-my-0.5 -mr-1 size-5 shrink-0 text-muted-foreground transition-colors hover:text-foreground"
            :disabled="loading"
            :aria-label="t('Muat ulang kuota', 'Reload quota')"
            @click="reload"
          >
            <SpinIcon :spinning="loading"><RefreshCw class="size-3" /></SpinIcon>
          </Button>
        </AppTooltip>
      </div>
    </div>
    <span
      v-else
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
      <AppTooltip v-if="key || claude" :text="t('Muat ulang kuota', 'Reload quota')">
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          class="-mr-1 size-5 shrink-0 text-muted-foreground transition-colors hover:text-foreground"
          :disabled="loading"
          :aria-label="t('Muat ulang kuota', 'Reload quota')"
          @click="reload"
        >
          <SpinIcon :spinning="loading"><RefreshCw /></SpinIcon>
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
  <AppTooltip v-else-if="failed || dash || claude" :text="failed || (signedOut ? t('Claude belum login, jadi sisa kuota tidak ditampilkan', 'Claude is not signed in, so no quota is shown') : isClaude(profile.command) ? t('Tekan muat ulang untuk membaca kuota Claude', 'Reload to read Claude quota') : t('Agent ini tidak menyediakan info kuota', 'This agent does not report quota'))">
    <span class="inline-flex items-center gap-1">
      <span class="text-muted-foreground">—</span>
      <AppTooltip v-if="(key && failed) || claude" :text="t('Muat ulang kuota', 'Reload quota')">
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          class="size-5 shrink-0 text-muted-foreground transition-colors hover:text-foreground"
          :disabled="loading"
          :aria-label="t('Muat ulang kuota', 'Reload quota')"
          @click="reload"
        >
          <SpinIcon :spinning="loading"><RefreshCw /></SpinIcon>
        </Button>
      </AppTooltip>
    </span>
  </AppTooltip>
</template>
