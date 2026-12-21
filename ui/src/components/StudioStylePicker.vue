<script setup lang="ts">
import { computed } from "vue";
import { Check, Grid2X2, Plus, Unlink } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import type { Layer, StudioStyle } from "@/lib/studio";
import { stylePatch } from "@/lib/studioLibrary";
import { fillPaint } from "@/lib/studioStyle";
import { t } from "@/lib/i18n";

const props = defineProps<{ item: Layer; styles: StudioStyle[]; kind: StudioStyle["kind"] }>();
const emit = defineEmits<{ patch: [change: Partial<Layer>]; create: [kind: StudioStyle["kind"]] }>();
const options = computed(() => props.styles.filter(s => s.kind === props.kind));
const key = computed(() => props.kind === "color" ? "colorStyleId" : "textStyleId");
const linked = computed(() => options.value.find(s => s.id === props.item[key.value]));
const label = computed(() => props.kind === "color" ? t("Gaya warna", "Color styles") : t("Gaya teks", "Text styles"));
</script>

<template>
  <DropdownMenu>
    <DropdownMenuTrigger as-child>
      <Button size="icon-xs" :variant="linked ? 'secondary' : 'ghost'" :title="linked?.name ?? label" :aria-label="label"><Grid2X2 /></Button>
    </DropdownMenuTrigger>
    <DropdownMenuContent align="end" class="max-h-72 w-52 overflow-y-auto">
      <DropdownMenuGroup v-if="options.length">
        <DropdownMenuItem v-for="style in options" :key="style.id" @select="emit('patch', stylePatch(style))">
          <span v-if="style.kind === 'color'" class="size-4 shrink-0 rounded-sm border" :style="{ background: fillPaint(style.value) }" />
          <span class="flex-1 truncate">{{ style.name }}</span><Check v-if="style.id === linked?.id" />
        </DropdownMenuItem>
        <DropdownMenuSeparator />
      </DropdownMenuGroup>
      <DropdownMenuGroup>
        <DropdownMenuItem :disabled="kind === 'color' && item.fill === 'transparent'" @select="emit('create', kind)">
          <Plus />{{ t("Buat gaya", "Create style") }}
        </DropdownMenuItem>
        <DropdownMenuItem v-if="linked" @select="emit('patch', { [key]: undefined })">
          <Unlink />{{ t("Lepas gaya", "Detach style") }}
        </DropdownMenuItem>
      </DropdownMenuGroup>
    </DropdownMenuContent>
  </DropdownMenu>
</template>
