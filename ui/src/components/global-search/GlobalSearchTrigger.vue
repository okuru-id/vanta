<script setup lang="ts">
import { Search } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { shortcutAria, shortcutLabel, withShortcut } from "@/lib/shortcuts";
import { t } from "@/lib/i18n";
import { locked } from "@/lib/master";
</script>

<template>
  <Button type="button" variant="ghost" data-window-no-drag :disabled="locked" aria-haspopup="dialog"
    :aria-keyshortcuts="shortcutAria('sidebarSearch')" :aria-label="t('Pencarian global', 'Global search')"
    :title="withShortcut(t('Pencarian global', 'Global search'), 'sidebarSearch')"
    class="h-8 w-full min-w-0 justify-start gap-2 border border-input bg-card px-2.5 text-[13px] font-normal text-muted-foreground transition-colors hover:border-ring/50 hover:bg-accent/60 focus-visible:ring-2">
    <Search aria-hidden="true" class="size-4" />
    <span class="min-w-0 flex-1 truncate text-left">{{ t("Cari apa saja...", "Search anything...") }}</span>
    <kbd v-if="shortcutLabel('sidebarSearch')" class="hidden rounded border bg-background/60 px-1.5 text-[10px] sm:block" aria-hidden="true">{{ shortcutLabel("sidebarSearch") }}</kbd>
  </Button>
</template>
