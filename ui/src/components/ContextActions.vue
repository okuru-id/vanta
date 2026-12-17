<script setup lang="ts">
// Context menu (klik kanan) untuk elemen di slot. Isinya dibuat saat dibuka, jadi selalu sesuai keadaan terbaru.
import { ref, shallowRef } from "vue";
import AppTooltip from "@/components/AppTooltip.vue";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuShortcut,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import type { MenuEntry, MenuItem } from "@/lib/context-menu";

const props = defineProps<{ items: () => MenuEntry[]; disabled?: boolean; contentClass?: string }>();

const open = ref(false);
const list = shallowRef<MenuEntry[]>([]);
/** Elemen yang fokus saat menu dibuka; aksi seperti Tempel ditujukan ke sini. */
let back: HTMLElement | null = null;
let picked = false;

function toggle(v: boolean) {
  if (v) {
    back = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    list.value = props.items();
    picked = false;
  }
  // Tanpa isi, menu tidak dibuka. Menu bawaan WebKit tetap tidak muncul.
  open.value = v && list.value.length > 0;
}
function pick(x: MenuItem) {
  picked = true;
  back?.focus();
  x.action?.();
}
function closed(e: Event) {
  // Fokus sudah diatur aksinya (mis. Ganti nama memfokuskan kolomnya sendiri).
  if (picked) e.preventDefault();
}
</script>

<template>
  <ContextMenu :open="open" :modal="false" @update:open="toggle">
    <ContextMenuTrigger as-child :disabled="disabled">
      <slot />
    </ContextMenuTrigger>
    <ContextMenuContent v-if="list.length" class="min-w-52" :class="contentClass" @close-auto-focus="closed">
      <template v-for="(x, i) in list" :key="i">
        <ContextMenuSeparator v-if="x === '-'" />
        <ContextMenuSub v-else-if="x.children">
          <ContextMenuSubTrigger :disabled="x.disabled">
            <component :is="x.icon" v-if="x.icon" />
            {{ x.label }}
          </ContextMenuSubTrigger>
          <ContextMenuSubContent class="max-h-80 max-w-72 overflow-y-auto" :class="contentClass">
            <template v-for="(y, j) in x.children" :key="j">
              <ContextMenuSeparator v-if="y === '-'" />
              <AppTooltip v-else :text="y.shortcut" side="right">
                <ContextMenuItem :disabled="y.disabled" @select="pick(y)">
                  <component :is="y.icon" v-if="y.icon" />
                  <span class="truncate">{{ y.label }}</span>
                </ContextMenuItem>
              </AppTooltip>
            </template>
          </ContextMenuSubContent>
        </ContextMenuSub>
        <ContextMenuItem v-else :disabled="x.disabled" :variant="x.destructive ? 'destructive' : 'default'" @select="pick(x)">
          <component :is="x.icon" v-if="x.icon" />
          {{ x.label }}
          <ContextMenuShortcut v-if="x.shortcut">{{ x.shortcut }}</ContextMenuShortcut>
        </ContextMenuItem>
      </template>
    </ContextMenuContent>
  </ContextMenu>
</template>
