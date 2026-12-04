<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from "vue";
import { Gauge, LoaderCircle } from "@lucide/vue";
import { agentQuota, claudeWindows, isClaude, type AgentProfile, type AgentQuota } from "@/lib/agentThreads";
import { t } from "@/lib/i18n";

/** `refresh` berubah = baca ulang, mis. tiap giliran agent selesai. */
const props = defineProps<{ profile: AgentProfile; refresh?: unknown; dash?: boolean }>();
const list = ref<AgentQuota[]>([]);
const failed = ref("");
const loading = ref(false);

async function load() {
  loading.value = true;
  try {
    list.value = await agentQuota(props.profile);
    failed.value = "";
  } catch (e) {
    failed.value = String(e);
  } finally {
    loading.value = false;
  }
}
onMounted(load);
watch(() => [props.profile.id, props.profile.command, props.profile.account, props.refresh, claudeWindows.value[props.profile.id]], load);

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
</script>

<template>
  <span
    v-if="list.length"
    class="inline-flex shrink-0 items-center gap-2.5 rounded-md bg-secondary px-2 py-0.5 text-xs text-secondary-foreground"
    :title="list.map((q) => `${q.label}: ${Math.round(left(q) * 100)}% ${t('tersisa', 'left')}, ${until(q)}`).join('\n')"
  >
    <Gauge class="size-3.5 shrink-0" />
    <span v-for="q in list" :key="q.label" class="flex items-center gap-1.5">
      <span class="text-muted-foreground">{{ q.label.split(" · ").pop() }}</span>
      <span class="h-1.5 w-10 overflow-hidden rounded-full bg-background/70">
        <span class="block h-full rounded-full" :class="tone(left(q))" :style="{ width: `${left(q) * 100}%` }" />
      </span>
      <span class="font-medium tabular-nums">{{ Math.round(left(q) * 100) }}%</span>
      <span v-if="short(q)" class="text-muted-foreground tabular-nums">↻ {{ short(q) }}</span>
    </span>
  </span>
  <span v-else-if="loading" class="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
    <LoaderCircle class="size-3.5 animate-spin" />{{ t("Membaca kuota…", "Reading quota…") }}
  </span>
  <span v-else-if="failed || dash" class="text-muted-foreground" :title="failed || (isClaude(profile.command) ? t('Kuota Claude muncul setelah sesi pertama berjalan', 'Claude quota appears after the first session runs') : t('Agent ini tidak menyediakan info kuota', 'This agent does not report quota'))">—</span>
</template>
