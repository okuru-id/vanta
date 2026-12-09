<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, ref } from "vue";
import { ChevronDown, Server, Settings2 } from "@lucide/vue";
import type { ClassValue } from "clsx";
import { Button } from "@/components/ui/button";
import {
  Combobox,
  ComboboxAnchor,
  ComboboxEmpty,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
  ComboboxTrigger,
  ComboboxViewport,
} from "@/components/ui/combobox";
import { t } from "@/lib/i18n";
import { endpoint, type Profile } from "@/types";

const props = defineProps<{ hosts: readonly Profile[]; triggerClass?: ClassValue }>();
const emit = defineEmits<{ connect: [profile: Profile]; manage: [] }>();

const open = ref(false);
const query = ref("");
const profiles = computed(() => props.hosts.filter(profile => profile.kind === "ssh"));
const label = computed(() => t("Pilih server SSH", "Choose SSH server"));
const searchLabel = computed(() => t("Cari server SSH", "Search SSH servers"));
const profileName = (profile: Profile) => profile.name || endpoint(profile);
const profileDetail = (profile: Profile) => [profile.group, endpoint(profile)].filter(Boolean).join(" · ");

function setOpen(value: boolean) {
  open.value = value;
  query.value = "";
}
function pick(id: unknown) {
  const profile = profiles.value.find(item => item.id === id);
  if (profile) emit("connect", profile);
}
function manage() {
  setOpen(false);
  emit("manage");
}
</script>

<template>
  <Combobox :model-value="null" :open="open" @update:open="setOpen" @update:model-value="pick">
    <ComboboxAnchor as-child class="w-auto">
      <AppTooltip :text="label">
        <ComboboxTrigger as-child :aria-label="label">
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            :class="['w-9 gap-0 text-muted-foreground hover:text-foreground data-[state=open]:bg-accent data-[state=open]:text-accent-foreground', triggerClass]"
          >
            <Server class="size-3.5" aria-hidden="true" />
            <ChevronDown class="size-2 opacity-70" aria-hidden="true" />
          </Button>
        </ComboboxTrigger>
      </AppTooltip>
    </ComboboxAnchor>
    <ComboboxList
      align="end"
      :collision-padding="8"
      class="w-68 max-h-[min(22rem,var(--reka-combobox-content-available-height))] max-w-[calc(100vw-1rem)]"
    >
      <div class="shrink-0">
        <ComboboxInput
          v-model="query"
          auto-focus
          :display-value="() => ''"
          :aria-label="searchLabel"
          :placeholder="t('Cari nama, host, atau grup…', 'Search by name, host, or group…')"
          spellcheck="false"
          class="h-9 py-0"
        />
      </div>
      <ComboboxViewport tabindex="-1" class="min-h-0 overflow-y-auto overscroll-contain p-1 [scrollbar-width:thin]">
        <ComboboxEmpty class="px-2 py-4 text-xs text-muted-foreground" role="status">
          {{ profiles.length ? t("Tidak ada server SSH yang cocok.", "No matching SSH servers.") : t("Belum ada profil SSH.", "No saved SSH profiles.") }}
        </ComboboxEmpty>
        <AppTooltip v-for="profile in profiles" :key="profile.id" :text="profileDetail(profile)">
          <ComboboxItem
            :value="profile.id"
            :text-value="`${profileName(profile)} ${profileDetail(profile)}`"
            class="cursor-pointer"
          >
            <Server class="size-4" aria-hidden="true" />
            <span class="grid min-w-0 flex-1 gap-0.5">
              <span class="truncate font-medium">{{ profileName(profile) }}</span>
              <span v-if="profileDetail(profile)" class="truncate text-xs text-muted-foreground">{{ profileDetail(profile) }}</span>
            </span>
          </ComboboxItem>
        </AppTooltip>
      </ComboboxViewport>
      <div class="shrink-0 border-t p-1">
        <Button
          type="button"
          variant="ghost"
          size="sm"
          class="w-full justify-start text-muted-foreground hover:text-foreground"
          @keydown.enter.stop
          @keydown.space.stop
          @click="manage"
        >
          <Settings2 class="size-4" aria-hidden="true" />
          {{ t("Kelola server SSH", "Manage SSH servers") }}
        </Button>
      </div>
    </ComboboxList>
  </Combobox>
</template>
