<script setup lang="ts">
import { LoaderCircle } from "@lucide/vue";
import { t } from "@/lib/i18n";
</script>

<template>
  <div role="status" class="absolute inset-0 z-50 flex flex-col items-center justify-center gap-3 border-t bg-background">
    <LoaderCircle aria-hidden="true" class="size-7 text-primary motion-safe:animate-spin" />
    <span class="text-sm text-muted-foreground">{{ t("Memuat Vanta Studio…", "Loading Vanta Studio…") }}</span>
  </div>
</template>
