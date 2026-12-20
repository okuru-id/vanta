<script setup lang="ts">
import { computed, inject, provide } from "vue";
import { Ellipsis } from "@lucide/vue";
import { compactActionsKey, tableWidthKey } from "@/lib/tableActions";
import { t } from "@/lib/i18n";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";

defineOptions({ inheritAttrs: false });
const props = defineProps<{ name: string; inlineAt?: number }>();
const width = inject(tableWidthKey)!;
const compact = computed(() => width.value < (props.inlineAt ?? 768));
provide(compactActionsKey, compact);
</script>

<template>
  <div class="flex items-center justify-end gap-1.5" @click.stop>
    <DropdownMenu v-if="compact" :modal="false">
      <DropdownMenuTrigger as-child>
        <Button v-bind="$attrs" variant="ghost" size="icon-sm" :aria-label="t('Aksi untuk ', 'Actions for ') + name">
          <Ellipsis />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" class="min-w-44">
        <slot name="menu"><slot /></slot>
      </DropdownMenuContent>
    </DropdownMenu>
    <slot v-else />
  </div>
</template>
