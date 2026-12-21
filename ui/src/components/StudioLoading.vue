<script setup lang="ts">
import { LoaderCircle } from "@lucide/vue";
import { t } from "@/lib/i18n";
</script>

<template>
  <div role="status" class="relative flex min-w-0 flex-1 items-center justify-center gap-2 border-t bg-muted/60 text-sm text-muted-foreground">
    <LoaderCircle class="size-4 motion-safe:animate-spin" />
    {{ t("Memuat Studio…", "Loading Studio…") }}
    <div aria-hidden="true" class="absolute bottom-4 h-12 w-2/3 max-w-xl rounded-2xl border bg-popover shadow-sm" />
  </div>
</template>
