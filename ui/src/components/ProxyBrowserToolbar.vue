<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { ArrowLeft, ArrowRight, CornerDownLeft, RotateCw } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

const props = defineProps<{ language: "id" | "en" }>();
const t = (id: string, en: string) => props.language === "id" ? id : en;
const address = ref("https://ifconfig.io/");
const editing = ref(false);
const error = ref("");
let unlisten: UnlistenFn | undefined;
let disposed = false;

function updateAddress(value: string) {
  if (!editing.value && /^https?:\/\//.test(value)) address.value = value;
}

async function control(kind: "navigate" | "back" | "forward" | "reload" | "location") {
  error.value = "";
  try {
    const url = await invoke<string | null>("proxy_browser_control", {
      action: kind === "navigate" ? { kind, address: address.value } : { kind },
    });
    if (url) updateAddress(url);
  } catch (err) {
    error.value = typeof err === "string" ? err : t("Browser tidak dapat dibuka.", "Could not navigate.");
  }
}

function navigate() {
  editing.value = false;
  return control("navigate");
}

onMounted(async () => {
  const stop = await listen<string>("proxy-browser-location", event => updateAddress(event.payload));
  if (disposed) {
    stop();
    return;
  }
  unlisten = stop;
  await control("location");
});
onBeforeUnmount(() => {
  disposed = true;
  unlisten?.();
});
</script>

<template>
  <div class="h-screen border-b bg-background px-3 pt-2">
    <form class="flex min-w-0 items-center gap-1.5" @submit.prevent="navigate">
      <Button type="button" variant="ghost" size="icon-sm" :aria-label="t('Sebelumnya', 'Back')" @click="control('back')">
        <ArrowLeft aria-hidden="true" />
      </Button>
      <Button type="button" variant="ghost" size="icon-sm" :aria-label="t('Berikutnya', 'Forward')" @click="control('forward')">
        <ArrowRight aria-hidden="true" />
      </Button>
      <Button type="button" variant="ghost" size="icon-sm" :aria-label="t('Muat ulang', 'Reload')" @click="control('reload')">
        <RotateCw aria-hidden="true" />
      </Button>
      <Input
        v-model="address"
        class="h-8 min-w-0 flex-1 bg-card"
        :aria-label="t('Alamat situs', 'Website address')"
        :spellcheck="false"
        autocomplete="off"
        @focus="editing = true"
        @blur="editing = false"
      />
      <Button type="submit" size="icon-sm" :aria-label="t('Buka alamat', 'Go to address')">
        <CornerDownLeft aria-hidden="true" />
      </Button>
    </form>
    <p v-if="error" role="alert" class="mt-1 truncate text-xs text-destructive" :title="error">{{ error }}</p>
    <p v-else class="mt-1 px-1 text-xs text-muted-foreground">Proxy Exit</p>
  </div>
</template>
