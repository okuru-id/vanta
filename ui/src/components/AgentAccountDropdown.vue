<script setup lang="ts">
import { computed } from "vue";
import { Check, ChevronDown } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { t } from "@/lib/i18n";
import type { PickerAccount, PickerProvider } from "@/lib/agentPicker";

const props = defineProps<{
  provider: PickerProvider;
  accounts: PickerAccount[];
  activeValue?: string;
  switchDisabled?: boolean;
}>();
const emit = defineEmits<{ select: [value: string] }>();

const activeAccount = computed(() => props.provider.accounts.find(account => account.value === props.activeValue));
const placeholder = computed(() => props.provider.team
  ? t("Pilih orkestrator", "Select orchestrator")
  : t("Pilih akun", "Select account"));
const label = computed(() => [props.provider.label, placeholder.value, activeAccount.value?.accountLabel].filter(Boolean).join(" · "));

function defaultModelLabel(account: PickerAccount) {
  return account.knownModels?.find(model => model.id === account.defaultModel)?.label || account.defaultModel;
}
</script>

<template>
  <DropdownMenu :modal="false">
    <DropdownMenuTrigger as-child>
      <Button variant="outline" size="sm" :aria-label="label" class="h-7 w-full justify-between gap-2 px-2 font-mono text-xs">
        <span class="truncate">{{ activeAccount?.accountLabel ?? placeholder }}</span>
        <ChevronDown class="size-3 shrink-0 text-muted-foreground" />
      </Button>
    </DropdownMenuTrigger>
    <DropdownMenuContent :aria-label="label" align="start" class="w-(--reka-dropdown-menu-trigger-width) max-w-[calc(100vw-1rem)] font-mono">
      <DropdownMenuRadioGroup :model-value="activeValue ?? ''">
        <DropdownMenuRadioItem
          v-for="account in accounts"
          :key="account.value"
          :value="account.value"
          :text-value="account.accountLabel"
          :disabled="switchDisabled && account.value !== activeValue"
          class="text-xs"
          @select="emit('select', account.value)"
        >
          <template #indicator-icon><Check class="size-3" /></template>
          <span class="min-w-0 truncate" :title="account.name">{{ account.accountLabel }}</span>
          <span v-if="account.defaultModel" class="ml-auto max-w-[45%] shrink-0 truncate text-[10px] text-muted-foreground">{{ defaultModelLabel(account) }}</span>
        </DropdownMenuRadioItem>
      </DropdownMenuRadioGroup>
    </DropdownMenuContent>
  </DropdownMenu>
</template>
