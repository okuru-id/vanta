<script setup lang="ts">
import AppLogo from "./AppLogo.vue";
import { t } from "@/lib/i18n";
</script>

<template>
  <div role="status" class="absolute inset-0 z-50 flex flex-col items-center justify-center gap-3 border-t bg-background">
    <AppLogo class="size-12 motion-safe:animate-pulse" />
    <span class="text-sm text-muted-foreground">{{ t("Memuat Vanta Studio…", "Loading Vanta Studio…") }}</span>
  </div>
</template>
