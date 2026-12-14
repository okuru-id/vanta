<script setup lang="ts">
import { ComboboxItem } from "@/components/ui/combobox";
import { Server, ShieldCheck, Terminal, Bot, MessagesSquare, File, Folder, Braces, LockKeyhole, KeyRound, Settings2, ArrowRight, Workflow, ScrollText, Route, CornerDownLeft, History, ChevronDown } from "@lucide/vue";
import { highlight } from "@/lib/global-search/ranking";
import type { SearchResult } from "@/lib/global-search/types";
defineProps<{ option: string; row: SearchResult; heading?: string; active: boolean; labels: Record<string,string>; query: string }>();
const emit = defineEmits<{ select: [row: SearchResult]; menu: [row: SearchResult] }>();
const icons = { ssh: Server, vpn: ShieldCheck, local: Terminal, agent: Bot, threads: MessagesSquare,
  files: File, snippets: Braces, vault: LockKeyhole, keys: KeyRound, preferences: Settings2,
  pages: ArrowRight, actions: ArrowRight, orchestrators: Workflow, logs: ScrollText, proxy: Route };
</script>

<template>
  <ComboboxItem :value="option" :text-value="row.title" :data-result="option" :disabled="row.disabled"
    class="group block w-full cursor-pointer rounded-none p-0 data-[highlighted]:bg-transparent data-[highlighted]:text-foreground"
    @select.prevent="emit('select', row)" @contextmenu.prevent.stop="emit('menu', row)">
    <div v-if="heading" class="flex h-7 items-end px-2.5 pb-1 text-[10px] font-semibold tracking-wider text-muted-foreground uppercase">{{ heading }}</div>
    <div class="flex h-[52px] items-center gap-3 rounded-lg px-2.5 motion-safe:transition-colors motion-safe:duration-75"
      :class="active ? 'bg-accent text-accent-foreground' : 'hover:bg-muted/50'">
      <component :is="row.icon || (row.primary === 'more' ? ChevronDown : row.id.startsWith('history-') ? History : row.file?.directory ? Folder : icons[row.kind])" class="size-[18px]! text-current!" aria-hidden="true" />
      <div class="grid min-w-0 flex-1 gap-0.5">
        <span class="truncate text-[13px] font-medium">
          <span v-for="(part,i) in highlight(row.title, query)" :key="i" :class="part.match && 'font-bold underline decoration-current/50 underline-offset-2'">{{ part.text }}</span>
        </span>
        <span v-if="row.primary !== 'more'" class="truncate text-[11.5px]" :class="active ? 'text-current' : 'text-muted-foreground'">
          <span v-for="(part,i) in highlight(row.subtitle || labels[row.kind], query)" :key="i" :class="part.match && 'font-semibold underline underline-offset-2'">{{ part.text }}</span>
        </span>
      </div>
      <span v-if="row.status" class="flex items-center gap-1.5 text-xs"><span v-if="row.online" class="size-1.5 rounded-full bg-success" />{{ row.status }}</span>
      <CornerDownLeft v-else aria-hidden="true" class="size-3.5! text-current! opacity-0 group-hover:opacity-60" :class="active && 'opacity-70'" />
    </div>
  </ComboboxItem>
</template>
